//! android.* builtins: Log, TextUtils, Uri, Intent, Context family,
//! SharedPreferences, Resources, Handler/Looper (inline), PackageManager.
#![allow(unsafe_code)]

use super::*;
use std::ffi::c_void;
use crate::value::{
    CanvasOp, HostState, JsonFrame, JsonReaderState, JsonValue, Obj, PaintState, V,
};
use crate::E;

const P_SCR_START_X: u32 = u32::MAX - 300;
const P_SCR_START_Y: u32 = u32::MAX - 301;
const P_SCR_FINAL_X: u32 = u32::MAX - 302;
const P_SCR_FINAL_Y: u32 = u32::MAX - 303;
const P_SCR_CURR_X: u32 = u32::MAX - 304;
const P_SCR_CURR_Y: u32 = u32::MAX - 305;
const P_SCR_START_T: u32 = u32::MAX - 306;
const P_SCR_DURATION: u32 = u32::MAX - 307;
const P_SCR_STATE: u32 = u32::MAX - 308;
const P_EE_DISTANCE: u32 = u32::MAX - 5058;
const P_EE_STATE: u32 = u32::MAX - 5059;
const P_TASK_CANCELLED: u64 = 0xFFFD_FD00;
const P_AUDIO_SAMPLE_RATE: u32 = u32::MAX - 320;
const P_AUDIO_CHANNEL_MASK: u32 = u32::MAX - 321;
const P_AUDIO_ENCODING: u32 = u32::MAX - 322;
const P_AUDIO_BUFFER_SIZE: u32 = u32::MAX - 323;
const P_AUDIO_SESSION: u32 = u32::MAX - 324;
const P_AUDIO_TRANSFER: u32 = u32::MAX - 325;
const P_AUDIO_PLAYING: u32 = u32::MAX - 326;
const P_SOUNDPOOL_NEXT_SOUND: u32 = u32::MAX - 5060;
const P_SOUNDPOOL_NEXT_STREAM: u32 = u32::MAX - 5061;
const P_AUDIO_START_MS: u32 = u32::MAX - 327;
const P_AUDIO_WRITTEN: u32 = u32::MAX - 328;
const P_AUDIO_CONSUMED_BASE: u32 = u32::MAX - 5032;
const P_AUDIO_PLAY_STATE: u32 = 0xFFFD_FE50;
const P_AUDIO_RESUME_ON_WRITE: u32 = 0xFFFD_FE51;
const P_PLAY_STATE: u32 = u32::MAX - 329;
const P_PLAY_POSITION: u32 = u32::MAX - 330;
const P_PLAY_SPEED: u32 = u32::MAX - 331;
const P_PLAY_ACTIONS: u32 = u32::MAX - 332;
const P_NET_CAPS: u32 = u32::MAX - 5033;
const P_NET_TRANSPORTS: u32 = u32::MAX - 5034;
const P_CLIP_LABEL: u32 = u32::MAX - 821;
const P_CLIP_TEXT: u32 = u32::MAX - 822;
const P_CLIP_URI: u32 = u32::MAX - 823;
const P_CLIP_INTENT: u32 = u32::MAX - 824;
const P_MEDIA_PREPARED: u32 = u32::MAX - 825;
const P_MEDIA_COMPLETION: u32 = u32::MAX - 826;

fn flt32(v: V) -> f32 {
    f64v(v) as f32
}

pub(crate) fn async_task_cancelled(vm: &Vm, this: u32) -> bool {
    pseudo_get(vm, this, P_TASK_CANCELLED)
        .map(i32v)
        .unwrap_or(0)
        != 0
}

fn has_virtual(vm: &mut Vm, this: u32, name: &str, args: &[V]) -> bool {
    let Some(ci) = vm.heap.class_of(this) else {
        return false;
    };
    vm.resolve_call_args(ci, name, args)
        .map(|(m, _)| m.is_some())
        .unwrap_or(false)
}

pub(crate) fn call_async_task_cancelled(vm: &mut Vm, this: u32, result: V) -> Rt<()> {
    // AsyncTask's result-taking default delegates to the no-arg
    // overload. The framework base is host-side here, so reproduce
    // that fallback explicitly for subclasses overriding either form.
    if has_virtual(vm, this, "onCancelled", &[result]) {
        let _ = vm.call_virtual_rt(this, "onCancelled", &[result])?;
    } else {
        let _ = vm.call_virtual_rt(this, "onCancelled", &[])?;
    }
    Ok(())
}

struct JsonParser<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> JsonParser<'a> {
    fn ws(&mut self) {
        while matches!(self.s.get(self.i), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.i += 1;
        }
    }
    fn value(&mut self) -> Option<JsonValue> {
        self.ws();
        match *self.s.get(self.i)? {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => self.string().map(JsonValue::Str),
            b't' if self.s[self.i..].starts_with(b"true") => {
                self.i += 4;
                Some(JsonValue::Bool(true))
            }
            b'f' if self.s[self.i..].starts_with(b"false") => {
                self.i += 5;
                Some(JsonValue::Bool(false))
            }
            b'n' if self.s[self.i..].starts_with(b"null") => {
                self.i += 4;
                Some(JsonValue::Null)
            }
            b'-' | b'0'..=b'9' => self.number(),
            _ => None,
        }
    }
    fn object(&mut self) -> Option<JsonValue> {
        self.i += 1;
        let mut out = Vec::new();
        loop {
            self.ws();
            if self.s.get(self.i) == Some(&b'}') {
                self.i += 1;
                return Some(JsonValue::Obj(out));
            }
            let k = self.string()?;
            self.ws();
            if self.s.get(self.i) != Some(&b':') {
                return None;
            }
            self.i += 1;
            let v = self.value()?;
            out.push((k, v));
            self.ws();
            match self.s.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return Some(JsonValue::Obj(out));
                }
                _ => return None,
            }
        }
    }
    fn array(&mut self) -> Option<JsonValue> {
        self.i += 1;
        let mut out = Vec::new();
        loop {
            self.ws();
            if self.s.get(self.i) == Some(&b']') {
                self.i += 1;
                return Some(JsonValue::Arr(out));
            }
            out.push(self.value()?);
            self.ws();
            match self.s.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return Some(JsonValue::Arr(out));
                }
                _ => return None,
            }
        }
    }
    fn string(&mut self) -> Option<String> {
        if self.s.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut out = String::new();
        while let Some(&b) = self.s.get(self.i) {
            self.i += 1;
            match b {
                b'"' => return Some(out),
                b'\\' => {
                    let e = *self.s.get(self.i)?;
                    self.i += 1;
                    let c = match e {
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'u' => {
                            let h = self.s.get(self.i..self.i + 4)?;
                            let n = u32::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()?;
                            self.i += 4;
                            char::from_u32(n).unwrap_or('\u{fffd}')
                        }
                        _ => e as char,
                    };
                    out.push(c);
                }
                _ => out.push(b as char),
            }
        }
        None
    }
    fn number(&mut self) -> Option<JsonValue> {
        let st = self.i;
        if self.s.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        while matches!(
            self.s.get(self.i),
            Some(b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
        ) {
            self.i += 1;
        }
        std::str::from_utf8(&self.s[st..self.i])
            .ok()?
            .parse()
            .ok()
            .map(JsonValue::Num)
    }
}

fn json_peek(st: &JsonReaderState) -> (String, Option<JsonValue>) {
    match st.stack.last() {
        Some(JsonFrame::Obj {
            entries,
            idx,
            pending,
        }) => {
            if let Some(&pi) = pending.as_ref() {
                return json_token(entries.get(pi).map(|(_, v)| v));
            }
            if *idx < entries.len() {
                ("NAME".into(), None)
            } else {
                ("END_OBJECT".into(), None)
            }
        }
        Some(JsonFrame::Arr { items, idx }) => {
            if *idx < items.len() {
                json_token(items.get(*idx))
            } else {
                ("END_ARRAY".into(), None)
            }
        }
        None if !st.root_used => json_token(Some(&st.root)),
        None => ("END_DOCUMENT".into(), None),
    }
}

fn json_token(v: Option<&JsonValue>) -> (String, Option<JsonValue>) {
    match v {
        Some(JsonValue::Obj(_)) => ("BEGIN_OBJECT".into(), v.cloned()),
        Some(JsonValue::Arr(_)) => ("BEGIN_ARRAY".into(), v.cloned()),
        Some(JsonValue::Str(_)) => ("STRING".into(), v.cloned()),
        Some(JsonValue::Num(_)) => ("NUMBER".into(), v.cloned()),
        Some(JsonValue::Bool(_)) => ("BOOLEAN".into(), v.cloned()),
        Some(JsonValue::Null) => ("NULL".into(), v.cloned()),
        None => ("END_DOCUMENT".into(), None),
    }
}

fn json_take(st: &mut JsonReaderState) -> Option<JsonValue> {
    match st.stack.last_mut() {
        Some(JsonFrame::Obj {
            entries,
            idx,
            pending,
        }) => {
            let pi = pending.take()?;
            *idx = (*idx + 1).max(pi + 1);
            entries.get(pi).map(|(_, v)| v.clone())
        }
        Some(JsonFrame::Arr { items, idx }) => {
            let v = items.get(*idx)?.clone();
            *idx += 1;
            Some(v)
        }
        None if !st.root_used => {
            st.root_used = true;
            Some(st.root.clone())
        }
        None => None,
    }
}

fn json_boolish(v: Option<JsonValue>) -> bool {
    match v {
        Some(JsonValue::Bool(b)) => b,
        Some(JsonValue::Str(s)) => s == "true",
        _ => false,
    }
}

fn jsonreader_call(vm: &mut Vm, name: &str, args: &[V]) -> Result<Option<Option<V>>, crate::E> {
    let this = match args.first().copied() {
        Some(V::Ref(h)) => h,
        _ => return Ok(Some(None)),
    };
    if name == "<init>" {
        let chars = match args.get(1).copied() {
            Some(V::Ref(rh)) => match vm.heap.get(rh) {
                Some(Obj::Host {
                    state: HostState::Chars(chars, pos, _),
                    ..
                }) => Some(String::from_utf16_lossy(&chars[*pos..])),
                _ => None,
            },
            _ => None,
        };
        if let Some(text) = chars {
            if let Some(root) = (JsonParser {
                s: text.as_bytes(),
                i: 0,
            })
            .value()
            {
                let st = JsonReaderState {
                    root,
                    stack: Vec::new(),
                    root_used: false,
                };
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                    *state = HostState::JsonReader(Box::new(st));
                }
            }
        }
        return Ok(Some(None));
    }
    let mut st = match vm.heap.get(this) {
        Some(Obj::Host {
            state: HostState::JsonReader(st),
            ..
        }) => st.as_ref().clone(),
        _ => return Ok(Some(None)),
    };
    let out = match name {
        "beginObject" => {
            if let Some(JsonValue::Obj(entries)) = json_take(&mut st) {
                st.stack.push(JsonFrame::Obj {
                    entries,
                    idx: 0,
                    pending: None,
                });
            }
            None
        }
        "beginArray" => {
            if let Some(JsonValue::Arr(items)) = json_take(&mut st) {
                st.stack.push(JsonFrame::Arr { items, idx: 0 });
            }
            None
        }
        "endObject" | "endArray" => {
            st.stack.pop();
            None
        }
        "hasNext" => Some(V::I32(match st.stack.last() {
            Some(JsonFrame::Obj {
                entries,
                idx,
                pending,
            }) => (pending.is_none() && *idx < entries.len()) as i32,
            Some(JsonFrame::Arr { items, idx }) => (*idx < items.len()) as i32,
            None => (!st.root_used) as i32,
        })),
        "nextName" => {
            let name = match st.stack.last_mut() {
                Some(JsonFrame::Obj {
                    entries,
                    idx,
                    pending,
                }) if *idx < entries.len() => {
                    *pending = Some(*idx);
                    Some(entries[*idx].0.clone())
                }
                _ => None,
            };
            name.map(|n| jstr(vm, &n)).unwrap_or(V::Ref(0)).into()
        }
        "nextString" => Some(match json_take(&mut st) {
            Some(JsonValue::Str(s)) => jstr(vm, &s),
            Some(JsonValue::Num(n)) => jstr(vm, &n.to_string()),
            Some(JsonValue::Bool(b)) => jstr(vm, if b { "true" } else { "false" }),
            _ => V::Ref(0),
        }),
        "nextDouble" => {
            let v = match json_take(&mut st) {
                Some(JsonValue::Num(n)) => Some(n),
                Some(JsonValue::Str(s)) => s.trim().parse().ok(),
                _ => None,
            };
            match v {
                Some(n) => Some(V::F64(n)),
                None => return Err(vm.throw_builtin(
                    "Ljava/lang/NumberFormatException;",
                    "not a double",
                )),
            }
        }
        "nextLong" => {
            let v = match json_take(&mut st) {
                Some(JsonValue::Num(n)) => Some(n as i64),
                Some(JsonValue::Str(s)) => s.trim().parse().ok(),
                _ => None,
            };
            match v {
                Some(n) => Some(V::I64(n)),
                None => return Err(vm.throw_builtin(
                    "Ljava/lang/NumberFormatException;",
                    "not a long",
                )),
            }
        }
        "nextInt" => {
            let v = match json_take(&mut st) {
                Some(JsonValue::Num(n)) => Some(n as i32),
                Some(JsonValue::Str(s)) => s.trim().parse().ok(),
                _ => None,
            };
            match v {
                Some(n) => Some(V::I32(n)),
                None => return Err(vm.throw_builtin(
                    "Ljava/lang/NumberFormatException;",
                    "not an int",
                )),
            }
        }
        "nextBoolean" => Some(V::I32(json_boolish(json_take(&mut st)) as i32)),
        "nextNull" | "skipValue" => {
            let _ = json_take(&mut st);
            None
        }
        "peek" => {
            let tok = json_peek(&st).0;
            return Ok(Some(Some(lang::enum_const(vm, "Landroid/util/JsonToken;", &tok))));
        }
        "close" => {
            st.stack.clear();
            st.root_used = true;
            None
        }
        "setLenient" | "promoteNameToValue" => None,
        _ => None,
    };
    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
        *state = HostState::JsonReader(Box::new(st));
    }
    Ok(Some(out))
}

fn installed_apk_info(vm: &Vm, pkg: &str) -> Option<std::rc::Rc<ovelo_apk::ApkInfo>> {
    if let Some(hit) = vm.installed_apk_info_cache.borrow().get(pkg) {
        return Some(hit.clone());
    }
    let info = vm
        .installed_apk_paths
        .get(pkg)
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| ovelo_apk::inspect_apk(&b).ok())
        .map(std::rc::Rc::new)?;
    vm.installed_apk_info_cache
        .borrow_mut()
        .insert(pkg.to_string(), info.clone());
    Some(info)
}

/// Resource index for an installed package. The running APK uses the
/// already-loaded global index; other installed packages are parsed
/// lazily and cached because manifest/resource inspection otherwise
/// re-reads and reparses the whole APK for every lookup.
pub(crate) fn resources_for_package<'a>(vm: &'a mut Vm, pkg: &str) -> Option<&'a crate::res::ApkResources> {
    if pkg.is_empty() || vm.guest_package.as_deref() == Some(pkg) {
        return vm.apk_res.as_deref();
    }
    if !vm.installed_apk_res.contains_key(pkg) {
        let bytes = vm
            .installed_apk_paths
            .get(pkg)
            .and_then(|p| std::fs::read(p).ok())?;
        let res = crate::res::ApkResources::open(bytes)?;
        vm.installed_apk_res.insert(pkg.to_string(), Box::new(res));
    }
    vm.installed_apk_res.get(pkg).map(Box::as_ref)
}

fn asset_file_bytes(vm: &mut Vm, asset: u32, path: &str) -> Option<Vec<u8>> {
    let res = match pseudo_package(vm, asset) {
        Some(pkg) => resources_for_package(vm, &pkg),
        None => vm.apk_res.as_deref(),
    }?;
    res.read(&format!("assets/{path}"))
        .or_else(|| res.read(path))
}

fn pseudo_package(vm: &Vm, h: u32) -> Option<String> {
    pseudo_get(vm, h, P_PACKAGE).and_then(|v| sv(vm, v))
}

fn inherit_package(vm: &mut Vm, from: u32, to: u32) {
    if from != 0 && to != 0 {
        if let Some(pkg) = context_package(vm, from) {
            let pkg_v = jstr(vm, &pkg);
            pseudo_set(vm, to, P_PACKAGE, pkg_v);
        }
    }
}

pub(crate) fn context_package(vm: &Vm, mut h: u32) -> Option<String> {
    for _ in 0..8 {
        if h == 0 {
            break;
        }
        if let Some(pkg) = pseudo_package(vm, h) {
            return Some(pkg);
        }
        match pseudo_get(vm, h, view::P_CONTEXT) {
            Some(V::Ref(base)) if base != 0 && base != h => h = base,
            _ => break,
        }
    }
    None
}

const P_CONTEXT_ATTRIBUTION: u32 = u32::MAX - 1200;

fn context_attribution_tag(vm: &Vm, mut h: u32) -> Option<V> {
    for _ in 0..8 {
        if h == 0 {
            break;
        }
        if let Some(tag) = pseudo_get(vm, h, P_CONTEXT_ATTRIBUTION) {
            return Some(tag);
        }
        match pseudo_get(vm, h, view::P_CONTEXT) {
            Some(V::Ref(base)) if base != 0 && base != h => h = base,
            _ => break,
        }
    }
    None
}

const P_CONTEXT_RESOURCES: u32 = u32::MAX - 1201;
const P_RESOURCES_ASSETS: u32 = u32::MAX - 1202;
const P_RESOURCES_DISPLAY_METRICS: u32 = u32::MAX - 1203;
const P_RESOURCES_CONFIGURATION: u32 = u32::MAX - 1204;

fn resources_cached(vm: &Vm, resources: u32, key: u32) -> Option<V> {
    if resources == 0 {
        return None;
    }
    pseudo_get(vm, resources, key).filter(|v| matches!(v, V::Ref(h) if *h != 0))
}

fn resources_cache(vm: &mut Vm, resources: u32, key: u32, value: V) {
    if resources != 0 && matches!(value, V::Ref(h) if h != 0) {
        pseudo_set(vm, resources, key, value);
    }
}

fn context_resource_owner(vm: &Vm, mut h: u32) -> u32 {
    for _ in 0..8 {
        if h == 0 || pseudo_package(vm, h).is_some() {
            break;
        }
        match pseudo_get(vm, h, view::P_CONTEXT) {
            Some(V::Ref(base)) if base != 0 && base != h => h = base,
            _ => break,
        }
    }
    h
}

fn context_resources(vm: &mut Vm, cx: u32) -> V {
    let cx = context_resource_owner(vm, cx);
    if cx != 0 {
        if let Some(V::Ref(cached)) = pseudo_get(vm, cx, P_CONTEXT_RESOURCES) {
            if cached != 0 {
                inherit_package(vm, cx, cached);
                return V::Ref(cached);
            }
        }
    }
    let resources = host(vm, "Landroid/content/res/Resources;", HostState::Empty);
    if cx != 0 {
        if let V::Ref(rh) = resources {
            inherit_package(vm, cx, rh);
            pseudo_set(vm, cx, P_CONTEXT_RESOURCES, V::Ref(rh));
        }
    }
    resources
}

fn resources_assets(vm: &mut Vm, resources: u32) -> V {
    if resources != 0 {
        if let Some(V::Ref(cached)) = pseudo_get(vm, resources, P_RESOURCES_ASSETS) {
            if cached != 0 {
                inherit_package(vm, resources, cached);
                return V::Ref(cached);
            }
        }
    }
    let assets = host(vm, "Landroid/content/res/AssetManager;", HostState::Empty);
    if resources != 0 {
        if let V::Ref(ah) = assets {
            inherit_package(vm, resources, ah);
            pseudo_set(vm, resources, P_RESOURCES_ASSETS, V::Ref(ah));
        }
    }
    assets
}

fn resources_for_object(vm: &mut Vm, h: u32) -> Option<&crate::res::ApkResources> {
    match pseudo_package(vm, h) {
        Some(pkg) => resources_for_package(vm, &pkg),
        None => vm.apk_res.as_deref(),
    }
}

fn resources_for_args<'a>(vm: &'a mut Vm, args: &[V]) -> Option<&'a crate::res::ApkResources> {
    let h = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    resources_for_object(vm, h)
}

fn installed_package_names(vm: &Vm) -> Vec<String> {
    let mut names = vm.installed_apk_paths.keys().cloned().collect::<std::collections::BTreeSet<_>>();
    if let Some(pkg) = vm.guest_package.as_ref() {
        names.insert(pkg.clone());
    }
    names.into_iter().collect()
}

fn mint_component_info(vm: &mut Vm, class: &str, pkg: &str, name: &str) -> V {
    let out = host(vm, class, HostState::Empty);
    let V::Ref(h) = out else { return out };
    let pkg_v = jstr(vm, pkg);
    let name_v = jstr(vm, name);
    pseudo_set(vm, h, P_COMPONENT, pkg_v);
    pseudo_set(vm, h, P_DATA, name_v);
    named_field_write(vm, h, class, "packageName", pkg_v);
    named_field_write(vm, h, class, "name", name_v);
    named_field_write(vm, h, class, "taskAffinity", pkg_v);
    named_field_write(vm, h, class, "exported", V::I32(1));
    named_field_write(vm, h, class, "enabled", V::I32(1));
    named_field_write(vm, h, class, "flags", V::I32(0));
    named_field_write(vm, h, class, "launchMode", V::I32(0));
    named_field_write(vm, h, class, "screenOrientation", V::I32(-1));
    named_field_write(vm, h, class, "softInputMode", V::I32(0));
    out
}

fn mint_package_info(vm: &mut Vm, pkg: &str) -> V {
    let installed = installed_apk_info(vm, pkg);
    let updated_ms = vm
        .installed_apk_updated_at_ms
        .get(pkg)
        .copied()
        .or_else(|| {
            vm.installed_apk_paths
                .get(pkg)
                .and_then(|p| std::fs::metadata(p).ok())
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
        })
        .unwrap_or(0);
    let h = vm.alloc_host("Landroid/content/pm/PackageInfo;", HostState::Empty);
    let pv = jstr(vm, pkg);
    pseudo_set(vm, h, P_ACTION, pv);
    pseudo_set(vm, h, P_COMPONENT, pv);
    pseudo_set(vm, h, P_PKG_FIRST_INSTALL_MS, V::I64(updated_ms));
    pseudo_set(vm, h, P_PKG_LAST_UPDATE_MS, V::I64(updated_ms));
    pseudo_set(
        vm,
        h,
        P_FLAGS,
        V::I64(
            installed
                .as_ref()
                .map(|i| i.manifest.version_code)
                .unwrap_or(1),
        ),
    );
    for (field, value) in [
        ("packageName", pv),
        (
            "versionCode",
            V::I32(
                installed
                    .as_ref()
                    .map(|i| i.manifest.version_code as i32)
                    .unwrap_or(1),
            ),
        ),
        (
            "longVersionCode",
            V::I64(
                installed
                    .as_ref()
                    .map(|i| i.manifest.version_code)
                    .unwrap_or(1),
            ),
        ),
    ] {
        if let Some(fidx) = vm
            .field_index_of("Landroid/content/pm/PackageInfo;", field)
            .map(|g| vm.canon_field(g))
        {
            pseudo_set(vm, h, fidx, value);
        }
    }
    let vn = installed
        .as_ref()
        .and_then(|i| i.manifest.version_name.clone())
        .unwrap_or_default();
    let vv = jstr(vm, &vn);
    pseudo_set(vm, h, P_META, vv);
    if let Some(fidx) = vm
        .field_index_of("Landroid/content/pm/PackageInfo;", "versionName")
        .map(|g| vm.canon_field(g))
    {
        pseudo_set(vm, h, fidx, vv);
    }
    let ai = app_info_for_package(vm, pkg);
    pseudo_set(vm, h, P_APPINFO, ai);
    if let Some(fidx) = vm
        .field_index_of("Landroid/content/pm/PackageInfo;", "applicationInfo")
        .map(|g| vm.canon_field(g))
    {
        pseudo_set(vm, h, fidx, ai);
    }
    for (class, key) in [
        ("Landroid/content/pm/ActivityInfo;", P_PKG_ACTIVITIES),
        ("Landroid/content/pm/ServiceInfo;", P_PKG_SERVICES),
        ("Landroid/content/pm/ActivityInfo;", P_PKG_RECEIVERS),
        ("Landroid/content/pm/ProviderInfo;", P_PKG_PROVIDERS),
        ("Ljava/lang/String;", P_PKG_REQ_PERMS),
        ("I", P_PKG_REQ_PERM_FLAGS),
        ("Landroid/content/pm/PermissionInfo;", P_PKG_PERMISSIONS),
        ("Landroid/content/pm/FeatureInfo;", P_PKG_FEATURES),
        ("Landroid/content/pm/ConfigurationInfo;", P_PKG_CONFIGS),
    ] {
        let empty = arr(vm, class, vec![]);
        pseudo_set(vm, h, key, empty);
    }
    // Installed packages always carry at least one signer in real Android —
    // apps read `signatures[0]` for fingerprint checks (NetGuard's
    // Util.getFingerprint et al.) and an empty array crashes them with
    // ArrayIndexOutOfBoundsException. Mirror the SigningInfo surface.
    let sig = host(vm, "Landroid/content/pm/Signature;", HostState::Empty);
    let sigs = arr(vm, "Landroid/content/pm/Signature;", vec![sig]);
    pseudo_set(vm, h, P_PKG_SIGNATURES, sigs);
    if let Some(info) = installed.as_ref() {
        let write_array = |vm: &mut Vm, field: &str, value: V| {
            named_field_write(vm, h, "Landroid/content/pm/PackageInfo;", field, value);
        };
        let activities = info
            .manifest
            .activities
            .iter()
            .map(|name| mint_component_info(vm, "Landroid/content/pm/ActivityInfo;", pkg, name))
            .collect();
        let av = arr(vm, "Landroid/content/pm/ActivityInfo;", activities);
        pseudo_set(vm, h, P_PKG_ACTIVITIES, av);
        write_array(vm, "activities", av);
        let services = info
            .manifest
            .services
            .iter()
            .map(|name| mint_component_info(vm, "Landroid/content/pm/ServiceInfo;", pkg, name))
            .collect();
        let svcs = arr(vm, "Landroid/content/pm/ServiceInfo;", services);
        pseudo_set(vm, h, P_PKG_SERVICES, svcs);
        write_array(vm, "services", svcs);
        let receivers = info
            .manifest
            .receivers
            .iter()
            .map(|name| mint_component_info(vm, "Landroid/content/pm/ActivityInfo;", pkg, name))
            .collect();
        let rv = arr(vm, "Landroid/content/pm/ActivityInfo;", receivers);
        pseudo_set(vm, h, P_PKG_RECEIVERS, rv);
        write_array(vm, "receivers", rv);
        let providers = info
            .manifest
            .providers
            .iter()
            .map(|name| mint_component_info(vm, "Landroid/content/pm/ProviderInfo;", pkg, name))
            .collect();
        let pv = arr(vm, "Landroid/content/pm/ProviderInfo;", providers);
        pseudo_set(vm, h, P_PKG_PROVIDERS, pv);
        write_array(vm, "providers", pv);
        let permissions = info
            .manifest
            .permissions
            .iter()
            .map(|p| jstr(vm, p))
            .collect::<Vec<_>>();
        let granted = info
            .manifest
            .permissions
            .iter()
            .map(|p| V::I32(if vm.granted_permissions.contains(p) { 2 } else { 0 }))
            .collect::<Vec<_>>();
        let pa = arr(vm, "Ljava/lang/String;", permissions);
        pseudo_set(vm, h, P_PKG_REQ_PERMS, pa);
        write_array(vm, "requestedPermissions", pa);
        let pf = arr(vm, "I", granted);
        pseudo_set(vm, h, P_PKG_REQ_PERM_FLAGS, pf);
        write_array(vm, "requestedPermissionsFlags", pf);
        let features = info
            .manifest
            .features
            .iter()
            .map(|name| {
                let fv = host(vm, "Landroid/content/pm/FeatureInfo;", HostState::Empty);
                if let V::Ref(fh) = fv {
                    let nv = jstr(vm, name);
                    pseudo_set(vm, fh, P_DATA, nv);
                    named_field_write(vm, fh, "Landroid/content/pm/FeatureInfo;", "name", nv);
                }
                fv
            })
            .collect();
        let fvals = arr(vm, "Landroid/content/pm/FeatureInfo;", features);
        pseudo_set(vm, h, P_PKG_FEATURES, fvals);
        write_array(vm, "reqFeatures", fvals);
    }
    if let Some(fidx) = vm
        .field_index_of("Landroid/content/pm/PackageInfo;", "signingInfo")
        .map(|g| vm.canon_field(g))
    {
        let si = host(vm, "Landroid/content/pm/SigningInfo;", HostState::Empty);
        pseudo_set(vm, h, fidx, si);
    }
    V::Ref(h)
}

fn send_package_added(vm: &mut Vm, pkg: &str) {
    let intent = host(vm, "Landroid/content/Intent;", HostState::Map(vec![]));
    if let V::Ref(ih) = intent {
        let action = jstr(vm, "android.intent.action.PACKAGE_ADDED");
        pseudo_set(vm, ih, P_ACTION, action);
        let uri = host(
            vm,
            "Landroid/net/Uri;",
            HostState::StrBuf(format!("package:{pkg}")),
        );
        pseudo_set(vm, ih, P_DATA, uri);
    }
    send_action_broadcast(vm, "android.intent.action.PACKAGE_ADDED", intent);
}

fn install_guest_apk(vm: &mut Vm, guest: &str) -> std::result::Result<(), String> {
    let path = super::io::fspath(vm, guest);
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    let home = std::env::var_os("HOME").ok_or_else(|| "missing HOME".to_string())?;
    let store = ovelo_apk::install::InstallStore::open(
        std::path::PathBuf::from(home).join(".ovelo").join("store"),
    )
    .map_err(|e| e.to_string())?;
    let info = ovelo_apk::inspect_apk(&bytes).map_err(|e| e.to_string())?;
    let rec = ovelo_apk::install_apk(&store, &bytes).map_err(|e| e.to_string())?;
    if let Some(act) = info.manifest.launcher_activity {
        let pkg = info.manifest.package.clone();
        vm.installed_launchers.retain(|(p, _)| *p != pkg);
        vm.installed_launchers.push((pkg, act));
    }
    vm.installed_apk_updated_at_ms.insert(
        info.manifest.package.clone(),
        i64::try_from(rec.installed_at.saturating_mul(1000)).unwrap_or(i64::MAX),
    );
    vm.installed_apk_paths
        .insert(info.manifest.package.clone(), rec.apk_path);
    // Guest-driven installs mutate the package set mid-session (F-Droid
    // installs through this path), so the per-package info/resource
    // caches must not serve entries parsed from the superseded APK.
    vm.installed_apk_info_cache
        .borrow_mut()
        .remove(&info.manifest.package);
    vm.installed_apk_res.remove(&info.manifest.package);
    Ok(())
}

fn send_install_result(vm: &mut Vm, session_id: i32, pkg: &str, status: i32, msg: &str) {
    let intent = host(vm, "Landroid/content/Intent;", HostState::Map(vec![]));
    if let V::Ref(ih) = intent {
        let action = jstr(vm, "org.fdroid.install.SessionInstallManager.install");
        pseudo_set(vm, ih, P_ACTION, action);
        for (key, val) in [
            ("android.content.pm.extra.SESSION_ID", V::I32(session_id)),
            ("android.content.pm.extra.STATUS", V::I32(status)),
        ] {
            let k = jstr(vm, key);
            intent_map_put(vm, ih, k, val);
        }
        let k = jstr(vm, "android.content.pm.extra.PACKAGE_NAME");
        let v = jstr(vm, pkg);
        intent_map_put(vm, ih, k, v);
        let k = jstr(vm, "android.content.pm.extra.STATUS_MESSAGE");
        let v = jstr(vm, msg);
        intent_map_put(vm, ih, k, v);
    }
    send_action_broadcast(
        vm,
        "org.fdroid.install.SessionInstallManager.install",
        intent,
    );
}

fn send_action_broadcast(vm: &mut Vm, action: &str, intent: V) {
    let receivers = vm.broadcast_receivers.clone();
    for (receiver, ctx, actions) in receivers {
        if actions.iter().any(|a| a == action) {
            let _ = vm.call_virtual(receiver, "onReceive", &[V::Ref(ctx), intent]);
        }
    }
}

/// Fire a PendingIntent exactly as its direct `send()` would — shared by
/// the send arm, the AlarmManager pump and notification taps. Broadcast
/// pendings deliver through the receiver machinery; activity pendings
/// queue the same pending launch `Context.startActivity` uses so the
/// runner drains a real activity dispatch; other kinds stay inert.
pub(crate) fn fire_pending_intent(vm: &mut Vm, pi: u32) {
    let kind = pseudo_get(vm, pi, P_ACTION).and_then(|k| sv(vm, k));
    let intent = pseudo_get(vm, pi, P_DATA).unwrap_or(V::Ref(0));
    match kind.as_deref() {
        Some("activity") => {
            let V::Ref(ih) = intent else { return };
            if ih == 0 {
                return;
            }
            // Explicit components carry the dotted target class in
            // P_DATA of the component object — the common shape for
            // notification content intents.
            let desc = pseudo_get(vm, ih, P_COMPONENT).and_then(|c| match c {
                V::Ref(ch) if ch != 0 => pseudo_get(vm, ch, P_DATA)
                    .and_then(|v| sv(vm, v))
                    .or_else(|| vm.class_descriptor_of(ch))
                    .or_else(|| sv(vm, V::Ref(ch)))
                    .map(|d| {
                        if d.starts_with('L') && d.ends_with(';') {
                            d
                        } else {
                            format!("L{};", d.replace('.', "/"))
                        }
                    }),
                _ => None,
            });
            let target_package = pseudo_get(vm, ih, P_COMPONENT).and_then(|c| match c {
                V::Ref(ch) if ch != 0 => pseudo_get(vm, ch, P_COMPONENT).and_then(|v| sv(vm, v)),
                _ => None,
            });
            if let Some(d) = desc {
                vm.pending_activity_caller = None;
                vm.pending_activity = Some((d, clone_intent(vm, ih), target_package));
            }
        }
        Some("broadcast") => {
            let action = match intent {
                V::Ref(ih) => pseudo_get(vm, ih, P_ACTION).and_then(|a| sv(vm, a)),
                _ => None,
            };
            if let Some(action) = action {
                send_action_broadcast(vm, &action, intent);
            }
        }
        // service/foregroundservice pendings stay inert — the service
        // start path is a separate contract.
        _ => {}
    }
}

fn deliver_pending_broadcast(vm: &mut Vm, sender: u32) {
    let pending = pseudo_get(vm, sender, P_DATA).unwrap_or(V::Ref(0));
    let intent = match pending {
        V::Ref(ph) => pseudo_get(vm, ph, P_DATA).unwrap_or(V::Ref(0)),
        _ => V::Ref(0),
    };
    let action = match intent {
        V::Ref(ih) => pseudo_get(vm, ih, P_ACTION).and_then(|a| sv(vm, a)),
        _ => None,
    };
    if let Some(action) = action {
        send_action_broadcast(vm, &action, intent);
    }
}

fn new_clip_item(vm: &mut Vm, text: V, uri: V, intent: V) -> u32 {
    let item = vm.alloc_host("Landroid/content/ClipData$Item;", HostState::Empty);
    pseudo_set(vm, item, P_CLIP_TEXT, text);
    pseudo_set(vm, item, P_CLIP_URI, uri);
    pseudo_set(vm, item, P_CLIP_INTENT, intent);
    item
}

fn clip_text_snapshot(vm: &mut Vm, text: V) -> V {
    if text == V::Ref(0) {
        return text;
    }
    let snapshot = v_to_s(vm, text);
    jdynstr(vm, &snapshot)
}

fn copy_clip_data(vm: &mut Vm, clip: u32) -> V {
    let label = pseudo_get(vm, clip, P_CLIP_LABEL).unwrap_or(V::Ref(0));
    let items = clip_items(vm, clip);
    let mut copies = Vec::new();
    for old in items {
        let text = pseudo_get(vm, old, P_CLIP_TEXT).unwrap_or(V::Ref(0));
        let text = clip_text_snapshot(vm, text);
        let uri = pseudo_get(vm, old, P_CLIP_URI).unwrap_or(V::Ref(0));
        let intent = pseudo_get(vm, old, P_CLIP_INTENT).unwrap_or(V::Ref(0));
        copies.push(V::Ref(new_clip_item(vm, text, uri, intent)));
    }
    let copy = vm.alloc_host("Landroid/content/ClipData;", HostState::List(copies));
    pseudo_set(vm, copy, P_CLIP_LABEL, label);
    V::Ref(copy)
}

fn new_clip_data(vm: &mut Vm, label: V, item: u32) -> V {
    let clip = vm.alloc_host(
        "Landroid/content/ClipData;",
        HostState::List(vec![V::Ref(item)]),
    );
    pseudo_set(vm, clip, P_CLIP_LABEL, label);
    V::Ref(clip)
}

fn clip_items(vm: &Vm, clip: u32) -> Vec<u32> {
    match vm.heap.get(clip) {
        Some(Obj::Host {
            state: HostState::List(items),
            ..
        }) => items
            .iter()
            .filter_map(|v| match v {
                V::Ref(h) if *h != 0 => Some(*h),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn clip_text_value(vm: &Vm, clip: u32) -> Option<V> {
    clip_items(vm, clip)
        .first()
        .and_then(|item| pseudo_get(vm, *item, P_CLIP_TEXT))
        .filter(|v| *v != V::Ref(0))
}

fn clip_coerced_text_value(vm: &mut Vm, clip: u32) -> Option<V> {
    if let Some(text) = clip_text_value(vm, clip) {
        return Some(text);
    }
    let uri = clip_items(vm, clip)
        .first()
        .and_then(|item| pseudo_get(vm, *item, P_CLIP_URI))
        .filter(|v| *v != V::Ref(0))?;
    let text = v_to_s(vm, uri);
    Some(jdynstr(vm, &text))
}

/// Plain-text write for the ctrl+C/X/V editing shortcuts (cont.324) —
/// same shape as ClipboardManager.setText.
pub(crate) fn clipboard_set_plain_text(vm: &mut Vm, text: &str) {
    let v = jdynstr(vm, text);
    let item = new_clip_item(vm, v, V::Ref(0), V::Ref(0));
    let label = jstr(vm, "text");
    if let V::Ref(clip) = new_clip_data(vm, label, item) {
        vm.clipboard_clip = Some(clip);
    }
}

/// Plain-text read for the ctrl+V editing shortcut — falls back to the
/// coerced uri text like ClipboardManager.getText consumers do.
pub(crate) fn clipboard_plain_text(vm: &mut Vm) -> Option<String> {
    let clip = vm.clipboard_clip?;
    clip_coerced_text_value(vm, clip).map(|v| v_to_s(vm, v))
}

fn clip_mime_types(vm: &Vm, clip: u32) -> Vec<&'static str> {
    let mut out = Vec::new();
    if let Some(item) = clip_items(vm, clip).first().copied() {
        if pseudo_get(vm, item, P_CLIP_TEXT).is_some_and(|v| v != V::Ref(0)) {
            out.push("text/plain");
        }
        if pseudo_get(vm, item, P_CLIP_URI).is_some_and(|v| v != V::Ref(0)) {
            out.push("text/uri-list");
        }
        if pseudo_get(vm, item, P_CLIP_INTENT).is_some_and(|v| v != V::Ref(0)) {
            out.push("vnd.android.intent");
        }
    }
    out
}

fn clip_description(vm: &mut Vm, clip: u32) -> V {
    let desc = vm.alloc_host("Landroid/content/ClipDescription;", HostState::Empty);
    let label = pseudo_get(vm, clip, P_CLIP_LABEL).unwrap_or(V::Ref(0));
    pseudo_set(vm, desc, P_CLIP_LABEL, label);
    let types: Vec<V> = clip_mime_types(vm, clip)
        .into_iter()
        .map(|mime| jstr(vm, mime))
        .collect();
    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(desc) {
        *state = HostState::List(types);
    }
    V::Ref(desc)
}

fn write_u64s(addr: usize, vals: &[(usize, u64)]) {
    for (off, val) in vals {
        unsafe { ((addr + off) as *mut u64).write_unaligned(*val) };
    }
}

fn guest_cstr(text: &str) -> usize {
    let p = crate::native::guest_malloc(text.len() + 1);
    unsafe {
        std::ptr::copy_nonoverlapping(text.as_ptr(), p as *mut u8, text.len());
        *((p + text.len()) as *mut u8) = 0;
    }
    p
}

fn native_activity_lib_name(vm: &Vm) -> Option<String> {
    let xml = vm.apk_res.as_ref()?.read("AndroidManifest.xml")?;
    let elems = ovelo_apk::manifest::parse_axml(&xml).ok()?;
    elems.iter().find_map(|e| {
        if e.name == "meta-data" && e.android_str("name") == Some("android.app.lib_name") {
            e.android_str("value").map(str::to_string)
        } else {
            None
        }
    })
}

/// Bootstrap the NDK `ANativeActivity` contract enough for a native
/// game library to install its callbacks and start its threads. The
/// callback table is zero-filled: the native side owns and fills it,
/// exactly as on Android.
fn native_activity_on_create(vm: &mut Vm, activity: u32) {
    const P_NATIVE_BOOTED: u32 = u32::MAX - 603;
    if pseudo_get(vm, activity, P_NATIVE_BOOTED).is_some() {
        return;
    }
    pseudo_set(vm, activity, P_NATIVE_BOOTED, V::I32(1));
    let libname = native_activity_lib_name(vm).unwrap_or_else(|| "main".into());
    let loaded = crate::jni::load_native_lib(vm, &libname, false);
    let Some(entry) = loaded.and_then(|base| {
        vm.natives
            .iter()
            .find(|l| l.base() == base)
            .and_then(|l| l.exports.get("ANativeActivity_onCreate").copied())
    }) else {
        eprintln!("[native-activity] {libname}: ANativeActivity_onCreate missing");
        return;
    };
    let callbacks = crate::native::guest_malloc(17 * 8);
    write_u64s(callbacks, &[(0, 0)]);
    unsafe { std::ptr::write_bytes(callbacks as *mut u8, 0, 17 * 8) };
    let pkg = vm.guest_package.clone().unwrap_or_else(|| "app".into());
    let internal = guest_cstr("/data/local/ovelo/files");
    let external = guest_cstr(&format!("/storage/emulated/0/Android/data/{pkg}/files"));
    let act = crate::native::guest_malloc(80);
    unsafe { std::ptr::write_bytes(act as *mut u8, 0, 80) };
    write_u64s(
        act,
        &[
            (0, callbacks as u64),
            (8, crate::jni::vm_ptr() as u64),
            (16, crate::jni::env_ptr() as u64),
            (24, activity as u64),
            (32, internal as u64),
            (40, external as u64),
            (48, 36),
            (56, 0),
            (64, 1),
            (72, 0),
        ],
    );
    eprintln!("[native-activity] calling {libname} entry={entry:#x} act={act:#x}");
    let iargs = [act as u64, 0, 0, 0, 0, 0, 0, 0];
    let fargs = [0f64; 8];
    let (rc, _) = crate::jni::with_vm(vm, |_| crate::jni::call_native(entry, &iargs, &fargs, &[]));
    eprintln!("[native-activity] {libname} onCreate -> {rc:#x}");

    let mut call_cb = |slot: usize, label: &str, second: u64| {
        let cb = unsafe { ((callbacks + slot * 8) as *const u64).read_unaligned() };
        if cb == 0 {
            eprintln!("[native-activity] {label} missing");
            return;
        }
        let args = [act as u64, second, 0, 0, 0, 0, 0, 0];
        let (crc, _) = crate::jni::with_vm(vm, |_| {
            crate::jni::call_native(cb as usize, &args, &fargs, &[])
        });
        eprintln!("[native-activity] {label} -> {crc:#x}");
    };
    call_cb(0, "onStart", 0);
    call_cb(1, "onResume", 0);
    let input_cb = unsafe { ((callbacks + 11 * 8) as *const u64).read_unaligned() };
    let input_queue = if input_cb != 0 {
        crate::native::native_input_queue_create()
    } else {
        0
    };
    call_cb(11, "onInputQueueCreated", input_queue as u64);
    let window = crate::native::guest_malloc(64);
    unsafe { std::ptr::write_bytes(window as *mut u8, 0, 64) };
    call_cb(7, "onNativeWindowCreated", window as u64);
    call_cb(6, "onWindowFocusChanged", 1);
}

fn saf_permissions_path(vm: &Vm) -> std::path::PathBuf {
    vm.guest_root.join("saf-uri-permissions")
}

fn load_saf_permissions(vm: &mut Vm) {
    if vm.saf_uri_permissions_loaded {
        return;
    }
    vm.saf_uri_permissions_loaded = true;
    if let Ok(text) = std::fs::read_to_string(saf_permissions_path(vm)) {
        for uri in text.lines().map(str::trim).filter(|u| !u.is_empty()) {
            // Top-level shared-storage grants are implicit in the desktop
            // storage model. Older builds mistakenly persisted them after
            // merely listing permissions; do not let those stale rows keep
            // a deleted folder granted.
            if implicit_top_level_saf_grant(uri) {
                continue;
            }
            if !vm.saf_uri_permissions.iter().any(|u| u == uri) {
                vm.saf_uri_permissions.push(uri.to_string());
            }
        }
    }
}

fn persist_saf_permission(vm: &Vm, uri: &str) {
    use std::io::Write as _;
    let _ = std::fs::create_dir_all(&vm.guest_root);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(saf_permissions_path(vm))
    {
        let _ = writeln!(f, "{uri}");
    }
}

/// Host-side animator state (see `Vm::animators`). Animations apply
/// their end state on start: update listeners receive the final value,
/// ObjectAnimator property setters are invoked on the target, and end
/// listeners fire — so animation-gated machinery completes rather than
/// leaving views permanently invisible (MF's RecyclerView item views
/// stuck at the animator's initial alpha=0).
pub(crate) struct AnimState {
    /// Configured float values; the last is applied as the end state.
    pub values: Vec<f32>,
    /// ObjectAnimator target object (0 when unset).
    pub target: u32,
    /// ObjectAnimator property name.
    pub property: String,
    /// AnimatorUpdateListener handles.
    pub update_listeners: Vec<u32>,
    /// AnimatorListener handles.
    pub listeners: Vec<u32>,
    /// Wall-clock start ms once `start`/`end` fires (0 = not started).
    pub started_at: u64,
    /// Configured duration ms (completion deadline from started_at).
    pub duration: u64,
}

/// Read the elements of a guest float[]/int[] array object, or None
/// when the handle is not one.
fn float_array_values(vm: &Vm, h: u32) -> Option<Vec<f32>> {
    match vm.heap.get(h) {
        Some(Obj::Array { data, .. }) => {
            let out: Vec<f32> = data.iter().map(|v| f64v(*v) as f32).collect();
            Some(out)
        }
        _ => None,
    }
}

/// Drive an animator straight to its end state: ObjectAnimator applies
/// the final property value on the target, update listeners receive the
/// end fraction value, and end listeners fire. Instant completion —
/// animation-gated machinery (RecyclerView item animator alpha) must
/// reach its final state rather than leaving views permanently
/// invisible when frames never interpolate.
fn run_animator_to_end(vm: &mut Vm, this: u32) {
    let Some(st) = vm.animators.get_mut(&this) else {
        return;
    };
    st.started_at = 0;
    let final_v = st.values.last().copied().unwrap_or(1.0);
    let (target, property, update_listeners, listeners) = (
        st.target,
        st.property.clone(),
        st.update_listeners.clone(),
        st.listeners.clone(),
    );
    // ObjectAnimator: apply the property directly on the target.
    if target != 0 && !property.is_empty() {
        let mut chars = property.chars();
        if let Some(first) = chars.next() {
            let setter = format!("set{}{}", first.to_uppercase(), chars.as_str());
            let _ = vm.call_virtual(target, &setter, &[V::F32(final_v)]);
        }
    }
    // Update listeners receive the animator with its final value.
    for l in &update_listeners {
        let _ = vm.call_virtual(*l, "onAnimationUpdate", &[V::Ref(this)]);
    }
    // End listeners fire so animation completion machinery proceeds.
    for l in &listeners {
        let _ = vm.call_virtual(*l, "onAnimationEnd", &[V::Ref(this)]);
    }
}

/// Complete due animators — called once per drain pass. Started
/// animators whose duration has elapsed apply their end state here
/// rather than synchronously inside `start`, matching the platform's
/// asynchronous frame-driven completion closely enough for animation-
/// gated machinery without re-entering guest state mid-layout.
pub(crate) fn drain_animators(vm: &mut Vm) {
    let now = crate::jdk::now_ms() as u64;
    let due: Vec<u32> = vm
        .animators
        .iter()
        .filter(|(_, st)| st.started_at != 0 && now.saturating_sub(st.started_at) >= st.duration)
        .map(|(h, _)| *h)
        .collect();
    for h in due {
        run_animator_to_end(vm, h);
    }
}

fn implicit_top_level_saf_grant(uri: &str) -> bool {
    if !uri.starts_with("content://com.android.externalstorage.documents/tree/") {
        return false;
    }
    let (_id, rel) = db::saf_doc_rel(uri);
    !rel.is_empty() && !rel.contains('/')
}

const SENSOR_REGISTRATION: &str = "Landroid/hardware/SensorManager$ListenerRegistration;";
const SENSOR_RUNNER: &str = "Landroid/hardware/SensorManager$SensorEventRunnable;";

fn write_named_guest_field(vm: &mut Vm, h: u32, name: &str, ty: &str, v: V) {
    let keys = vm.field_keys_named(name, ty);
    match vm.heap.get_mut(h) {
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
            for (_, key) in keys {
                fields.insert(key, v);
            }
        }
        _ => {}
    }
}

fn sensor_type(vm: &Vm, sensor: u32) -> i32 {
    match vm.heap.get(sensor) {
        Some(Obj::Host {
            state: HostState::Slot(v),
            ..
        }) => i32v(*v),
        _ => 0,
    }
}

fn make_sensor(vm: &mut Vm, ty: i32) -> V {
    host(vm, "Landroid/hardware/Sensor;", HostState::Slot(V::I32(ty)))
}

fn sensor_tilt_values(vm: &Vm) -> [f32; 3] {
    let mask = vm.sensor_key_mask;
    // Android reports gravity in device coordinates. DPAD direction is
    // the direction the ball should move: right/down are positive screen
    // motion, which corresponds to negative x / positive y gravity in the
    // coordinate convention used by sensor games.
    let x = if mask & 4 != 0 { 4.9 } else { 0.0 } + if mask & 8 != 0 { -4.9 } else { 0.0 };
    let y = if mask & 2 != 0 { 4.9 } else { 0.0 } + if mask & 1 != 0 { -4.9 } else { 0.0 };
    [x, y, 9.81]
}

fn sensor_registrations(vm: &Vm, manager: u32) -> Vec<V> {
    match vm.heap.get(manager) {
        Some(Obj::Host {
            state: HostState::List(items),
            ..
        }) => items.clone(),
        _ => Vec::new(),
    }
}

fn set_sensor_registrations(vm: &mut Vm, manager: u32, items: Vec<V>) {
    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(manager) {
        *state = HostState::List(items);
    }
}

fn registration_parts(vm: &Vm, reg: u32) -> (u32, u32, u32) {
    let items = match vm.heap.get(reg) {
        Some(Obj::Host {
            state: HostState::List(items),
            ..
        }) => items.clone(),
        _ => return (0, 0, 0),
    };
    let get = |i: usize| match items.get(i) {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    (get(0), get(1), get(2))
}

fn sensor_registered(vm: &Vm, manager: u32, reg: u32) -> bool {
    sensor_registrations(vm, manager).contains(&V::Ref(reg))
}

fn sensor_manager_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "getDefaultSensor" => {
            let ty = args.get(1).copied().map(i32v).unwrap_or(0);
            Some(match ty {
                // Expose the motion sensors apps commonly probe. Values are
                // synthesized; magnetic/rotation-vector sensors are fixed
                // rather than absent so compass-style apps stay interactive.
                1 | 2 | 9 | 11 => Some(make_sensor(vm, ty)),
                _ => Some(V::Ref(0)),
            })
        }
        "getSensorList" => {
            let ty = args.get(1).copied().map(i32v).unwrap_or(0);
            let sensors = match ty {
                1 | 2 | 9 | 11 => vec![make_sensor(vm, ty)],
                -1 => vec![
                    make_sensor(vm, 1),
                    make_sensor(vm, 2),
                    make_sensor(vm, 9),
                    make_sensor(vm, 11),
                ],
                _ => vec![],
            };
            Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::List(sensors),
            )))
        }
        "registerListener" => {
            let (manager, listener, sensor) = match (args.first(), args.get(1), args.get(2)) {
                (Some(V::Ref(m)), Some(V::Ref(l)), Some(V::Ref(s))) => (*m, *l, *s),
                _ => (0, 0, 0),
            };
            if manager == 0
                || listener == 0
                || sensor == 0
                || !matches!(sensor_type(vm, sensor), 1 | 2 | 9 | 11)
            {
                Some(Some(V::I32(0)))
            } else {
                let duplicate = sensor_registrations(vm, manager).iter().any(|v| {
                    let V::Ref(reg) = v else { return false };
                    let (l, s, _) = registration_parts(vm, *reg);
                    // Sensor objects are service handles rather than identity
                    // keys: a fresh getDefaultSensor(type) handle must match
                    // an existing registration for the same sensor type.
                    l == listener && sensor_type(vm, s) == sensor_type(vm, sensor)
                });
                if !duplicate {
                    let reg = vm.alloc_host(
                        SENSOR_REGISTRATION,
                        HostState::List(vec![V::Ref(listener), V::Ref(sensor)]),
                    );
                    let delay_ms =
                        (args.get(3).copied().map(i64v).unwrap_or(20_000) / 1_000).clamp(20, 1_000);
                    let runner = vm.alloc_host(
                        SENSOR_RUNNER,
                        HostState::List(vec![
                            V::Ref(manager),
                            V::Ref(reg),
                            V::I32(delay_ms as i32),
                        ]),
                    );
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap.get_mut(reg)
                    {
                        items.push(V::Ref(runner));
                    }
                    let mut regs = sensor_registrations(vm, manager);
                    regs.push(V::Ref(reg));
                    set_sensor_registrations(vm, manager, regs);
                    vm.enqueue_runnable_delayed(runner, true, delay_ms);
                }
                Some(Some(V::I32(1)))
            }
        }
        "unregisterListener" => {
            let (manager, listener, sensor) = match (args.first(), args.get(1), args.get(2)) {
                (Some(V::Ref(m)), Some(V::Ref(l)), sensor) => (
                    *m,
                    *l,
                    match sensor {
                        Some(V::Ref(s)) => *s,
                        _ => 0,
                    },
                ),
                _ => (0, 0, 0),
            };
            let regs = sensor_registrations(vm, manager)
                .into_iter()
                .filter(|v| {
                    let V::Ref(reg) = v else { return false };
                    let (l, s, _) = registration_parts(vm, *reg);
                    !(l == listener
                        && (sensor == 0 || sensor_type(vm, s) == sensor_type(vm, sensor)))
                })
                .collect();
            set_sensor_registrations(vm, manager, regs);
            Some(None)
        }
        "getRotationMatrixFromVector" => {
            let (r, q) = match (args.first(), args.get(1)) {
                (Some(V::Ref(r)), Some(V::Ref(q))) => (*r, *q),
                _ => (0, 0),
            };
            let qv: Vec<f32> = match vm.heap.get(q) {
                Some(Obj::Array { data, .. }) => data.iter().map(|v| f64v(*v) as f32).collect(),
                _ => Vec::new(),
            };
            let (x, y, z) = (
                qv.first().copied().unwrap_or(0.0),
                qv.get(1).copied().unwrap_or(0.0),
                qv.get(2).copied().unwrap_or(0.0),
            );
            let w = qv
                .get(3)
                .copied()
                .unwrap_or((1.0 - x * x - y * y - z * z).max(0.0).sqrt());
            let m = [
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y - z * w),
                2.0 * (x * z + y * w),
                2.0 * (x * y + z * w),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z - x * w),
                2.0 * (x * z - y * w),
                2.0 * (y * z + x * w),
                1.0 - 2.0 * (x * x + y * y),
            ];
            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(r) {
                for (i, v) in m.into_iter().enumerate() {
                    if let Some(slot) = data.get_mut(i) {
                        *slot = V::F32(v);
                    }
                }
            }
            Some(None)
        }
        "getRotationMatrix" => {
            let r = match args.first() {
                Some(V::Ref(r)) => *r,
                _ => 0,
            };
            // Gravity is predominantly +z in the synthetic sensor model.
            // Emit the identity rotation, which is the correct upright
            // device orientation and keeps compass math total rather than
            // returning failure for partially sampled sensors.
            let m = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(r) {
                for (i, v) in m.into_iter().enumerate() {
                    if let Some(slot) = data.get_mut(i) {
                        *slot = V::F32(v);
                    }
                }
            }
            Some(Some(V::I32(1)))
        }
        "flush" => Some(Some(V::I32(1))),
        _ => None,
    })
}

fn sensor_runner_run(vm: &mut Vm, args: &[V]) -> Option<Option<V>> {
    let runner = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => return Some(None),
    };
    let (manager, reg, delay_ms) = match vm.heap.get(runner) {
        Some(Obj::Host {
            state: HostState::List(items),
            ..
        }) => {
            let get = |i| match items.get(i) {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            (
                get(0),
                get(1),
                match items.get(2) {
                    Some(v) => i64v(*v).max(20),
                    _ => 20,
                },
            )
        }
        _ => (0, 0, 20),
    };
    if manager == 0 || reg == 0 || !sensor_registered(vm, manager, reg) {
        return Some(None);
    }
    let (listener, sensor, _) = registration_parts(vm, reg);
    if listener == 0 || sensor == 0 {
        return Some(None);
    }
    let ty = sensor_type(vm, sensor);
    let vals: Vec<f32> = match ty {
        // A simple fixed geomagnetic vector: enough for rotation-matrix
        // fusion and a steady north-pointing compass on a host without
        // magnetometer hardware.
        2 => vec![0.0, 35.0, 25.0],
        // Identity rotation vector (x,y,z,w). Apps that prefer the fused
        // sensor therefore see a stable upright orientation.
        11 => vec![0.0, 0.0, 0.0, 1.0],
        _ => sensor_tilt_values(vm).to_vec(),
    };
    let values = vm.alloc_array("F", vals.into_iter().map(V::F32).collect());
    let event = host(vm, "Landroid/hardware/SensorEvent;", HostState::Empty);
    if let V::Ref(eh) = event {
        write_named_guest_field(vm, eh, "values", "[F", values);
        write_named_guest_field(
            vm,
            eh,
            "sensor",
            "Landroid/hardware/Sensor;",
            V::Ref(sensor),
        );
        write_named_guest_field(vm, eh, "accuracy", "I", V::I32(3));
        write_named_guest_field(
            vm,
            eh,
            "timestamp",
            "J",
            V::I64(crate::jdk::now_mono_ms() * 1_000_000),
        );
    }
    let _ = vm.call_virtual(listener, "onSensorChanged", &[event]);
    // The callback may unregister itself. Keep the runner object alive in
    // the delayed queue only while its registration remains current.
    if sensor_registered(vm, manager, reg) {
        vm.enqueue_runnable_delayed(runner, true, delay_ms);
    }
    Some(None)
}

/// `Observable.mObservers` resolved owner-independently: R8 rebinds
/// the dex field refs to androidx subclasses, so exact-owner lookups
/// miss and every observer list silently no-ops.
fn observable_list(vm: &Vm, this: u32) -> Option<V> {
    let keys = vm.field_keys_named("mObservers", "Ljava/util/ArrayList;");
    match vm.heap.get(this) {
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
            keys.iter().find_map(|(_, cg)| fields.get(cg).copied())
        }
        _ => None,
    }
}

const P_FILTER_ACTIONS: u32 = u32::MAX - 1040;
const P_FILTER_CATEGORIES: u32 = u32::MAX - 1041;

fn filter_string_list(vm: &mut Vm, h: u32, key: u32) -> u32 {
    if let Some(V::Ref(l)) = pseudo_get(vm, h, key) {
        if l != 0 {
            return l;
        }
    }
    let v = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
    let V::Ref(l) = v else { unreachable!() };
    pseudo_set(vm, h, key, V::Ref(l));
    l
}

fn filter_list_contains(vm: &Vm, h: u32, key: u32, probe: Option<&str>) -> bool {
    let Some(probe) = probe else { return false };
    let Some(V::Ref(l)) = pseudo_get(vm, h, key) else {
        return false;
    };
    match vm.heap.get(l) {
        Some(Obj::Host {
            state: HostState::List(items),
            ..
        }) => items.iter().any(|v| sv(vm, *v).as_deref() == Some(probe)),
        _ => false,
    }
}

fn filter_list_len(vm: &Vm, h: u32, key: u32) -> usize {
    let Some(V::Ref(l)) = pseudo_get(vm, h, key) else {
        return 0;
    };
    match vm.heap.get(l) {
        Some(Obj::Host {
            state: HostState::List(items),
            ..
        }) => items.len(),
        _ => 0,
    }
}

pub(crate) fn call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    // Picture and its canvas playback have real implementations in gfx;
    // the broad setter/getter/draw fallbacks below must not swallow them.
    if matches!(
        (class, name),
        ("Landroid/graphics/Picture;", "draw")
            | ("Landroid/graphics/Picture;", "getWidth")
            | ("Landroid/graphics/Picture;", "getHeight")
            | ("Landroid/graphics/drawable/PictureDrawable;", "setPicture")
            | ("Landroid/graphics/drawable/PictureDrawable;", "getPicture")
            | ("Landroid/graphics/drawable/PictureDrawable;", "draw")
            | ("Landroid/graphics/Canvas;", "drawPicture")
    ) {
        return Ok(None);
    }
    if name == "onCreate" {
        if let Some(V::Ref(h)) = args.first().copied() {
            if class_of(vm, V::Ref(h)) == "Landroid/app/NativeActivity;" {
                native_activity_on_create(vm, h);
                return Ok(Some(None));
            }
        }
    }
    if name == "onStartCommand" {
        if let Some(V::Ref(h)) = args.first().copied() {
            let desc = class_of(vm, V::Ref(h));
            if vm.assignable_desc(&desc, "Landroid/app/IntentService;") {
                // IntentService queues work onto a worker and stops when a
                // start request is fully handled. The runtime scheduler is
                // cooperative, so run the unit synchronously here and mirror
                // the completion/result semantics for small command services.
                let intent = args.get(1).copied().unwrap_or(V::Ref(0));
                let start_id = args.get(3).copied().unwrap_or(V::I32(0));
                let _ = vm.call_virtual(h, "onHandleIntent", &[intent]);
                let _ = vm.call_virtual(h, "stopSelf", &[start_id]);
                return Ok(Some(Some(V::I32(1))));
            }
            if vm.assignable_desc(&desc, "Landroid/app/Service;") {
                // AOSP Service.onStartCommand base implementation: dex
                // subclasses that call super.onStartCommand through a chain
                // of abstract dex superclasses (keepassdx
                // DatabaseTaskNotificationService → LockNotificationServiceParam)
                // resolve to the host Service class, which has no dex body —
                // without this arm the invoke fell through every builtin and
                // died unresolved, killing the service's work at +0004.
                // Base semantics: START_STICKY.
                return Ok(Some(Some(V::I32(1))));
            }
        }
    }
    if class == SENSOR_RUNNER && name == "run" {
        return Ok(sensor_runner_run(vm, args));
    }
    if crate::dbg_flag("OVELO_FRAGDBG")
        && (class == "Landroid/app/FragmentManager;" || class == "Landroid/app/FragmentTransaction;")
    {
        let argdesc: Vec<String> = args
            .iter()
            .map(|a| match a {
                V::I32(i) => format!("i32:{i:#x}"),
                V::Ref(h) if *h != 0 => format!("ref:h{}({})", h, class_of(vm, *a)),
                other => format!("{other:?}"),
            })
            .collect();
        eprintln!("[fragdbg] call {class}.{name} argc={} args=[{}]", args.len(), argdesc.join(", "));
    }
    Ok(if class == "Landroid/app/FragmentManager;" {
        fragment_manager_call(vm, name, args)
    } else if class == "Landroid/app/FragmentTransaction;" {
        fragment_tx_call(vm, name, args)
    } else if class == "Landroid/view/ViewGroupOverlay;" || class == "Landroid/view/ViewOverlay;" {
        // Transient decoration layer above the hierarchy (drag shadows,
        // press ripples in legacy widgets) — content there is ephemeral
        // by design, so add/remove are visually correct no-ops.
        match name {
            "add" | "remove" | "clear" | "<init>" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/accounts/AccountManager;" {
        match name {
            // get(context): the service instance — host-backed so
            // getAccounts/addOnAccountsUpdatedListener have somewhere
            // coherent to land. tasks.org only probes it for sync setup.
            "get" => {
                let h = vm.alloc_host(
                    "Landroid/accounts/AccountManager;",
                    crate::value::HostState::Empty,
                );
                Some(Some(V::Ref(h)))
            }
            "getAccounts" | "getAccountsByType" | "getAccountsByTypeAndFeatures" => {
                Some(Some(vm.alloc_array("Landroid/accounts/Account;", vec![])))
            }
            "addOnAccountsUpdatedListener" | "removeOnAccountsUpdatedListener" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/view/inputmethod/InputMethodManager;" {
        // IME state is host-driven; in-band selection/scroll updates are
        // advisory hints the runtime's keyboard injection does not need.
        match name {
            "updateSelection" | "updateExtractedText" | "updateCursor"
            | "updateCursorAnchorInfo" | "notifyImeHidden"
            | "hideSoftInputFromWindow" | "hideSoftInputFromInputMethod"
            | "toggleSoftInput" | "hideStatusIcon" | "showInputMethodPicker"
            | "showInputMethodPickerFromSystem" => Some(None),
            "showSoftInput" => {
                let view = match args.get(1) {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                Some(Some(V::I32(
                    view::offer_input_connection(vm, view).map_err(crate::E::Vm)? as i32,
                )))
            }
            "restartInput" => {
                // OVELO_RESTART_NOOP=1 — diagnostic counterfactual for the
                // input write-path investigation (cont.275): the synchronous
                // offer re-enters dex deep inside the caller's frame
                // (updateState inside the IME edit consumer). If no-oping
                // restores typing, the reentrancy is the root cause.
                if crate::dbg_flag("OVELO_RESTART_NOOP") {
                    eprintln!("[restartnoop] restartInput skipped");
                    return Ok(Some(None));
                }
                let view = match args.get(1) {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let _ = view::offer_input_connection(vm, view).map_err(crate::E::Vm)?;
                Some(None)
            }
            "isActive" => {
                let active = match args.get(1) {
                    Some(V::Ref(h)) => view::has_input_connection(vm, *h),
                    _ => false,
                };
                Some(Some(V::I32(active as i32)))
            }
            "isFullscreenMode" => Some(Some(V::I32(0))),
            "getEnabledInputMethodList" | "getInputMethodList" => {
                // No IMEs are installed in the guest model — empty rather
                // than null, keyboards enumerate this at startup.
                Some(Some(host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]))))
            }
            "getEnabledInputMethodSubtypeList" => Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::List(vec![]),
            ))),
            _ => None,
        }
    } else if class == "Landroid/view/inputmethod/EditorInfo;" {
        // IME configuration writes — the host keyboard does not read them.
        if name.starts_with("set") || name == "<init>" || name == "makeCompatible" {
            Some(None)
        } else {
            None
        }
    } else if class == "Landroid/view/autofill/AutofillManager;" {
        match name {
            // Autofill service is absent; notify* are correctly no-ops,
            // and callback registration never fires (no service exists
            // to produce autofill events).
            n if n.starts_with("notify") => Some(None),
            "registerCallback" | "unregisterCallback" | "commit" | "cancel" => Some(None),
            "isEnabled" | "hasAutofillFeature" | "isAutofillSupported" => Some(Some(V::I32(0))),
            _ => None,
        }
    } else if class == "Landroid/view/autofill/AutofillValue;" {
        match name {
            // forText/forToggle/forList/forDate: constructors in factory
            // form — null is fine because no autofill service consumes it.
            n if n.starts_with("for") => Some(Some(V::Ref(0))),
            _ => None,
        }
    } else if class == "Landroid/app/Fragment;"
        || class == "Landroid/app/ListFragment;"
        || class == "Landroid/app/DialogFragment;"
        || class == "Landroid/preference/PreferenceFragment;"
    {
        fragment_call(vm, name, args)
    } else if class == "Landroid/hardware/SensorManager;" {
        sensor_manager_call(vm, name, args)?
    } else if class == "Landroid/hardware/Sensor;" {
        match name {
            "getType" => Some(Some(V::I32(match args.first() {
                Some(V::Ref(h)) => sensor_type(vm, *h),
                _ => 0,
            }))),
            "getName" => Some(Some(jstr(vm, "Ovelo motion sensor"))),
            "getVendor" => Some(Some(jstr(vm, "ovelo"))),
            "getVersion" => Some(Some(V::I32(1))),
            "getMaximumRange" => Some(Some(V::F32(9.81))),
            "getResolution" => Some(Some(V::F32(0.01))),
            "getPower" => Some(Some(V::F32(0.1))),
            "getMinDelay" => Some(Some(V::I32(20_000))),
            _ => None,
        }
    } else if class == "Landroid/hardware/SensorEvent;" {
        match name {
            "<init>" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/location/LocationManager;" {
        // ovelo surfaces no location hardware, so the correct-negative
        // contract is: no providers, registration/removal are no-ops,
        // and last-known locations are absent. A stub here previously
        // made removeUpdates unhandled noise in the census.
        match name {
            "getProviders" => Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::List(Vec::new()),
            ))),
            "isProviderEnabled" => Some(Some(V::I32(0))),
            "getLastKnownLocation" | "getCurrentLocation" => Some(Some(V::Ref(0))),
            "requestLocationUpdates" | "removeUpdates" | "remove"
            | "registerGnssStatusCallback" | "unregisterGnssStatusCallback" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/util/StateSet;" {
        // trimStateSet(states, newSize): copy the prefix into an exact-size
        // array — drawable state resolution depends on the length match.
        if name == "trimStateSet" {
            let arr = args.first().copied().unwrap_or(V::Ref(0));
            let n = i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize;
            let mut out: Vec<V> = Vec::new();
            if let V::Ref(h) = arr {
                if let Some(Obj::Array { data, .. }) = vm.heap.get(h) {
                    out = data.iter().copied().take(n).collect();
                }
            }
            while out.len() < n {
                out.push(V::I32(0));
            }
            let h = vm.heap.alloc(Obj::Array {
                elem: "I".into(),
                data: out,
            });
            return Ok(Some(Some(V::Ref(h))));
        }
        // StateSet.isWildcard/stateSetMatches: default-permissive true.
        if name.starts_with("stateSetMatches") || name == "isWildcard" {
            return Ok(Some(Some(V::I32(1))));
        }
        return Ok(None);
    } else if class == "Landroid/util/Log;" {
        log_call(vm, name, args)
    } else if class == "Landroid/window/OnBackInvokedDispatcher;" {
        match name {
            "registerOnBackInvokedCallback" | "unregisterOnBackInvokedCallback" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/app/ActivityThread;" {
        // Framework class reached only reflectively — apps use it to
        // fish out the Application or system context. Identity-stable
        // singletons, behavior stays surface-limited.
        match name {
            "currentActivityThread" => Some(Some(fw_singleton(vm, "Landroid/app/ActivityThread;"))),
            "currentApplication" | "getApplication" | "currentActivityThreadOrNull" => {
                Some(Some(fw_singleton(vm, "Landroid/app/Application;")))
            }
            "getSystemContext" | "getSystemUiContext" => {
                Some(Some(fw_singleton(vm, "Landroid/app/ContextImpl;")))
            }
            "getPackageManager" => Some(Some(fw_singleton(
                vm,
                "Landroid/content/pm/IPackageManager$Stub$Proxy;",
            ))),
            "isSystemMainThread" | "inCafeSanUser" => Some(Some(V::I32(1))),
            "getProcessName" => {
                let p = vm.guest_package.clone().unwrap_or_default();
                Some(Some(jstr(vm, &p)))
            }
            _ => None,
        }
    } else if class == "Landroid/view/WindowManagerGlobal;" {
        match name {
            "getInstance" => Some(Some(fw_singleton(vm, "Landroid/view/WindowManagerGlobal;"))),
            "getWindowManagerService" => Some(Some(fw_singleton(
                vm,
                "Landroid/view/IWindowManager$Stub$Proxy;",
            ))),
            "getWindowSession" => Some(Some(fw_singleton(
                vm,
                "Landroid/view/IWindowSession$Stub$Proxy;",
            ))),
            "getViewRootImplCount" | "getRootViewsSize" => Some(Some(V::I32(0))),
            "getRootViews" | "getRootView" => {
                Some(Some(host(vm, "Ljava/util/ArrayList;", HostState::Empty)))
            }
            _ => None,
        }
    } else if class == "Landroid/webkit/WebSettings;" {
        match name {
            // A plausible desktop UA — apps concatenate this into request
            // headers; null would NPE their sync setup.
            "getDefaultUserAgent" => Some(Some(jstr(
                vm,
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36",
            ))),
            _ => Some(Some(V::Ref(0))),
        }
    } else if class == "Landroid/webkit/CookieManager;" {
        match name {
            // Single shared cookie jar — in-memory only, no persistence.
            "getInstance" => Some(Some(host(vm, "Landroid/webkit/CookieManager;", HostState::Empty))),
            "setCookie" | "removeAllCookie" | "removeSessionCookie" | "flush"
            | "setAcceptCookie" | "acceptCookie" | "setAcceptThirdPartyCookies" => Some(None),
            "getCookie" => Some(Some(V::Ref(0))),
            _ => Some(Some(V::I32(1))),
        }
    } else if class == "Landroid/webkit/MimeTypeMap;" {
        fn mime_of(ext: &str) -> Option<&'static str> {
            Some(match ext {
                "jpg" | "jpeg" => "image/jpeg",
                "png" => "image/png",
                "gif" => "image/gif",
                "webp" => "image/webp",
                "bmp" => "image/bmp",
                "svg" => "image/svg+xml",
                "mp3" => "audio/mpeg",
                "m4a" => "audio/mp4",
                "aac" => "audio/aac",
                "ogg" | "oga" => "audio/ogg",
                "opus" => "audio/opus",
                "wav" => "audio/wav",
                "flac" => "audio/flac",
                "mp4" | "m4v" => "video/mp4",
                "mkv" => "video/x-matroska",
                "webm" => "video/webm",
                "avi" => "video/x-msvideo",
                "mov" => "video/quicktime",
                "txt" | "log" | "md" => "text/plain",
                "html" | "htm" => "text/html",
                "css" => "text/css",
                "xml" => "text/xml",
                "json" => "application/json",
                "pdf" => "application/pdf",
                "zip" => "application/zip",
                "gz" => "application/gzip",
                "tar" => "application/x-tar",
                "apk" => "application/vnd.android.package-archive",
                _ => return None,
            })
        }
        fn ext_of(mime: &str) -> Option<&'static str> {
            Some(match mime {
                "image/jpeg" => "jpg",
                "image/png" => "png",
                "image/gif" => "gif",
                "image/webp" => "webp",
                "image/bmp" => "bmp",
                "image/svg+xml" => "svg",
                "audio/mpeg" => "mp3",
                "audio/mp4" => "m4a",
                "audio/aac" => "aac",
                "audio/ogg" => "ogg",
                "audio/opus" => "opus",
                "audio/wav" => "wav",
                "audio/flac" => "flac",
                "video/mp4" => "mp4",
                "video/x-matroska" => "mkv",
                "video/webm" => "webm",
                "video/x-msvideo" => "avi",
                "video/quicktime" => "mov",
                "text/plain" => "txt",
                "text/html" => "html",
                "text/css" => "css",
                "text/xml" => "xml",
                "application/json" => "json",
                "application/pdf" => "pdf",
                "application/zip" => "zip",
                "application/gzip" => "gz",
                "application/x-tar" => "tar",
                "application/vnd.android.package-archive" => "apk",
                _ => return None,
            })
        }
        match name {
            "getSingleton" => Some(Some(host(vm, class, HostState::Empty))),
            "getMimeTypeFromExtension" => {
                let ext = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                Some(Some(match mime_of(&ext) {
                    Some(m) => jdynstr(vm, m),
                    None => V::Ref(0),
                }))
            }
            "getExtensionFromMimeType" => {
                let mime = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let ext = ext_of(&mime);
                Some(Some(match ext {
                    Some(e) => jdynstr(vm, e),
                    None => V::Ref(0),
                }))
            }
            "hasMimeType" => {
                let mime = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                Some(Some(V::I32(ext_of(&mime).is_some() as i32)))
            }
            "hasExtension" => {
                let ext = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                Some(Some(V::I32(mime_of(&ext).is_some() as i32)))
            }
            _ => None,
        }
    } else if class == "Landroid/telephony/PhoneNumberUtils;" {
        // Keep the input number when no locale formatter exists; returning
        // a stub object makes Fossify render blank phone rows.
        match name {
            "formatNumber"
            | "normalizeNumber"
            | "stripSeparators"
            | "extractNetworkPortion"
            | "extractPostPortion" => Some(Some(args[0])),
            "isNonSeparator" => Some(Some(V::I32(
                sv(vm, args[0])
                    .and_then(|t| t.chars().next())
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '*') as i32,
            ))),
            "isReallyDialable" => Some(Some(V::I32(1))),
            _ => None,
        }
    } else if class == "Landroid/app/TabActivity;" {
        match name {
            // The TabHost is the activity's inflated content root (or a
            // child of it) — TabActivity onCreate calls getTabHost right
            // after setContentView, so the tree already exists.
            "getTabHost" => {
                let act = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let root = view::content_root(vm, act).unwrap_or(0);
                let hit = if root != 0 && view::is_tabhost(vm, root) {
                    Some(root)
                } else if root != 0 {
                    view::find_tabhost_in_tree(vm, root)
                } else {
                    None
                };
                Some(Some(V::Ref(hit.unwrap_or(0))))
            }
            "getTabWidget" => {
                let act = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let hit = view::content_root(vm, act)
                    .and_then(|r| view::find_in_tree(vm, r, 0x0102_0013));
                Some(Some(V::Ref(hit.unwrap_or(0))))
            }
            "setDefaultTab" | "setDefaultTabIndex" | "onContentChanged" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/widget/TabHost;" {
        match name {
            "setup" | "setOnTabChangedListener" => Some(None),
            "newTabSpec" => {
                let spec = vm.alloc_host("Landroid/widget/TabHost$TabSpec;", HostState::Empty);
                pseudo_set(vm, spec, P_DATA, args.get(1).copied().unwrap_or(V::Ref(0)));
                Some(Some(V::Ref(spec)))
            }
            "addTab" => {
                if let (Some(V::Ref(this)), Some(V::Ref(spec))) =
                    (args.first().copied(), args.get(1).copied())
                {
                    view::tabhost_add_tab(vm, this, spec);
                }
                Some(None)
            }
            "setCurrentTab" => {
                if let Some(V::Ref(this)) = args.first().copied() {
                    let idx = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                    view::tabhost_select(vm, this, idx);
                }
                Some(None)
            }
            "setCurrentTabByTag" => Some(None),
            "getCurrentTab" => {
                let cur = match args.first().copied() {
                    Some(V::Ref(this)) => pseudo_get(vm, this, P_CURRENT_TAB)
                        .map(|v| match v {
                            V::I32(i) => i,
                            _ => 0,
                        })
                        .unwrap_or(0),
                    _ => 0,
                };
                Some(Some(V::I32(cur)))
            }
            "getTabWidget" => {
                let hit = match args.first().copied() {
                    Some(V::Ref(this)) => view::find_in_tree(vm, this, 0x0102_0013).unwrap_or(0),
                    _ => 0,
                };
                Some(Some(V::Ref(hit)))
            }
            "getTabContentView" => {
                let hit = match args.first().copied() {
                    Some(V::Ref(this)) => view::find_in_tree(vm, this, 0x0102_0011).unwrap_or(0),
                    _ => 0,
                };
                Some(Some(V::Ref(hit)))
            }
            "clearAllTabs" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/widget/TabHost$TabSpec;" {
        match name {
            "setIndicator" => {
                if let (Some(V::Ref(spec)), Some(label)) =
                    (args.first().copied(), args.get(1).copied())
                {
                    pseudo_set(vm, spec, P_TAB_LABEL, label);
                }
                Some(Some(args[0]))
            }
            "setContent" => {
                if let (Some(V::Ref(spec)), Some(content)) =
                    (args.first().copied(), args.get(1).copied())
                {
                    pseudo_set(vm, spec, P_TAB_CONTENT_ID, content);
                }
                Some(Some(args[0]))
            }
            "getTag" => Some(Some(
                args.first()
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, h, P_DATA),
                        _ => None,
                    })
                    .unwrap_or(V::Ref(0)),
            )),
            _ => None,
        }
    } else if class == "Landroid/widget/Toast;" {
        match name {
            "makeText" => Some(Some(view::toast_make(vm, args))),
            "show" => {
                if let Some(V::Ref(h)) = args.first().copied() {
                    view::toast_show(vm, h);
                }
                Some(None)
            }
            "setText" => {
                if let Some(V::Ref(h)) = args.first().copied() {
                    pseudo_set(
                        vm,
                        h,
                        view::P_TEXT,
                        args.get(1).copied().unwrap_or(V::Ref(0)),
                    );
                }
                Some(None)
            }
            "setDuration" | "setGravity" | "setMargin" | "cancel" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/os/SystemProperties;" {
        // Private platform API — Compose reads debug flags through it
        // and registers a change listener; defaults + no-op keep the
        // AOSP surface intact (the callback only fires on setprop).
        match name {
            "get" => match args.len() {
                1 => Some(Some(jstr(vm, ""))),
                _ => Some(Some(args[1])),
            },
            "getInt" => Some(Some(args.get(1).copied().unwrap_or(V::I32(0)))),
            "getLong" => Some(Some(args.get(1).copied().unwrap_or(V::I64(0)))),
            "getBoolean" => Some(Some(args.get(1).copied().unwrap_or(V::I32(0)))),
            "set" | "addChangeCallback" | "removeChangeCallback" | "reportSyspropChanged" => {
                Some(None)
            }
            _ => None,
        }
    } else if class == "Landroid/os/Bundle;" || class == "Landroid/os/BaseBundle;"
        || class == "Landroid/os/PersistableBundle;"
    {
        // Bundle is a plain string-keyed map — every typed put/get pair
        // is the same storage with a per-type default. Fragment/activity
        // state restoration depends on this end to end (Material Files'
        // FileListFragment iterated a null restored list and crashed
        // out of onStart before the fix).
        let this = args.first().copied().unwrap_or(V::Ref(0));
        let h = match this {
            V::Ref(h) => h,
            _ => 0,
        };
        if name == "<init>" {
            None
        } else if name.starts_with("put") {
            // putX(key, value) — except putAll(bundle) and
            // putX(key) is never a thing; two-arg minimum.
            if name == "putAll" {
                if let Some(&V::Ref(src)) = args.get(1) {
                    for (k, v) in map_pairs_of(vm, src) {
                        map_put(vm, h, k, v);
                    }
                }
                Some(None)
            } else {
                let (k, v) = (
                    args.get(1).copied().unwrap_or(V::Ref(0)),
                    args.get(2).copied().unwrap_or(V::Ref(0)),
                );
                map_put(vm, h, k, v);
                Some(None)
            }
        } else if name.starts_with("get") || name == "get" {
            let key = args.get(1).copied().unwrap_or(V::Ref(0));
            let found = map_get(vm, h, key);
            Some(Some(match found {
                Some(v) => v,
                None => {
                    // typed default — explicit default arg wins when the
                    // overload carries one (getInt(key, def)).
                    if args.len() >= 3 {
                        args[2]
                    } else {
                        match name {
                            n if n.contains("Int") || n.contains("Short") || n.contains("Byte") => {
                                V::I32(0)
                            }
                            n if n.contains("Long") => V::I64(0),
                            n if n.contains("Float") => V::F32(0.0),
                            n if n.contains("Double") => V::F64(0.0),
                            n if n.contains("Boolean") => V::I32(0),
                            n if n.contains("Char") => V::I32(0),
                            _ => V::Ref(0),
                        }
                    }
                }
            }))
        } else {
            match name {
                "containsKey" => Some(Some(V::I32(
                    map_get(vm, h, args.get(1).copied().unwrap_or(V::Ref(0))).is_some() as i32,
                ))),
                "remove" => {
                    // A null-put is not a removal: the pair stayed in the
                    // map, so containsKey/keySet/size kept reporting the
                    // deleted key and null entries leaked into putAll
                    // copies and state restoration.
                    map_remove(vm, h, args.get(1).copied().unwrap_or(V::Ref(0)));
                    Some(None)
                }
                "isEmpty" => Some(Some(V::I32(
                    map_pairs_of(vm, h).is_empty() as i32,
                ))),
                "size" => Some(Some(V::I32(
                    map_pairs_of(vm, h).len() as i32,
                ))),
                "keySet" => {
                    let keys: Vec<V> = map_pairs_of(vm, h)
                        .into_iter()
                        .map(|(k, _)| k)
                        .collect();
                    Some(Some(host(vm, "Ljava/util/Set;", HostState::List(keys))))
                }
                "clear" => {
                    // Same null-put bug as remove — empty the backing
                    // store outright.
                    if let Some(m) = map_mut(vm, h) {
                        m.clear();
                    }
                    Some(None)
                }
                "setClassLoader" | "getClassLoader" | "setAllowFds" | "setDefusable"
                | "writeToParcel" | "readFromParcel" => {
                    // Parcel round-trips inside one process are identity —
                    // the stream form never materializes.
                    if name == "getClassLoader" {
                        Some(Some(V::Ref(0)))
                    } else {
                        Some(None)
                    }
                }
                _ => None,
            }
        }
    } else if class == "Landroid/content/pm/PackageManager$PackageInfoFlags;" {
        // of(long) wraps the flag bits — the object is only ever fed back
        // into PackageManager calls, so the raw value is the whole model.
        match name {
            "of" => Some(Some(host(vm, class, HostState::Empty))),
            _ => None,
        }
    } else if class == "Lorg/conscrypt/Conscrypt;" {
        // Conscrypt is not bundled — isAvailable false is the truthful
        // answer and callers uniformly gate on it.
        match name {
            "isAvailable" => Some(Some(V::I32(0))),
            _ => None,
        }
    } else if class == "Landroid/database/sqlite/SQLiteQueryBuilder;" {
        // Query-string builder — the WHERE clause accumulates through
        // appendWhere/appendWhereEscapeString with AND joining, the way
        // AOSP appends. tasks.org builds task queries through it; the
        // placeholder-stub answers silently dropped every filter.
        let this = args.first().copied().unwrap_or(V::Ref(0));
        let cur_where = |vm: &Vm, h: u32| -> String {
            match pseudo_get(vm, h, P_DATA) {
                Some(v) => sv(vm, v).unwrap_or_default(),
                _ => String::new(),
            }
        };
        match name {
            "<init>" => Some(None),
            "setTables" => {
                if let V::Ref(h) = this {
                    pseudo_set(vm, h, P_META, args.get(1).copied().unwrap_or(V::Ref(0)));
                }
                Some(None)
            }
            "appendWhere" | "appendWhereEscapeString" => {
                if let V::Ref(h) = this {
                    let mut piece = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                        .unwrap_or_default();
                    if name == "appendWhereEscapeString" {
                        piece = piece.replace('\'', "\'\'");
                        piece = format!("'{piece}'");
                    }
                    let cur = cur_where(vm, h);
                    let next = if cur.is_empty() {
                        piece
                    } else {
                        format!("{cur} AND ({piece})")
                    };
                    let js = jstr(vm, &next);
                    pseudo_set(vm, h, P_DATA, js);
                }
                Some(None)
            }
            "getTables" => Some(Some(match pseudo_get(
                vm,
                match this {
                    V::Ref(h) => h,
                    _ => 0,
                },
                P_META,
            ) {
                Some(v) => v,
                _ => jstr(vm, ""),
            })),
            "buildQueryString" => {
                // buildQueryString(projection?, tables, where, …) — the
                // positional layout varies across overloads; scan for the
                // string args: first is tables when setTables wasn't used,
                // the accumulated WHERE always wins when present.
                let strs: Vec<String> = args[1..]
                    .iter()
                    .filter_map(|a| sv(vm, *a))
                    .collect();
                let tables = match pseudo_get(vm, match this {
                    V::Ref(h) => h,
                    _ => 0,
                }, P_META) {
                    Some(v) => sv(vm, v).unwrap_or_default(),
                    _ => String::new(),
                };
                let tables = if tables.is_empty() {
                    strs.first().cloned().unwrap_or_default()
                } else {
                    tables
                };
                let wh = cur_where(vm, match this {
                    V::Ref(h) => h,
                    _ => 0,
                });
                let cols = "*";
                let sql = if wh.is_empty() {
                    format!("SELECT {cols} FROM {tables}")
                } else {
                    format!("SELECT {cols} FROM {tables} WHERE {wh}")
                };
                Some(Some(jstr(vm, &sql)))
            }
            "query" => {
                // query(db, projection, selection, args, …): build the SQL
                // and forward to the database object's rawQuery — the
                // host sqlite layer executes it for real.
                let sql = {
                    let tables = match pseudo_get(vm, match this {
                        V::Ref(h) => h,
                        _ => 0,
                    }, P_META) {
                        Some(v) => sv(vm, v).unwrap_or_default(),
                        _ => String::new(),
                    };
                    let wh = cur_where(vm, match this {
                        V::Ref(h) => h,
                        _ => 0,
                    });
                    if wh.is_empty() {
                        format!("SELECT * FROM {tables}")
                    } else {
                        format!("SELECT * FROM {tables} WHERE {wh}")
                    }
                };
                match args.get(1).copied() {
                    Some(V::Ref(dbh)) if dbh != 0 => {
                        let sqlv = jstr(vm, &sql);
                        let r = vm
                            .call_virtual_rt(dbh, "rawQuery", &[sqlv, V::Ref(0)])
                            .ok()
                            .flatten()
                            .unwrap_or(V::Ref(0));
                        Some(Some(r))
                    }
                    _ => Some(Some(V::Ref(0))),
                }
            }
            _ => None,
        }
    } else if class == "Landroid/os/ext/SdkExtensions;" {
        // Extension-version probes gate optional platform APIs; reporting
        // zero keeps callers on the base path they already handle.
        match name {
            "getExtensionVersion" => Some(Some(V::I32(0))),
            _ => None,
        }
    } else if class == "Landroid/util/JsonReader;" {
        jsonreader_call(vm, name, args)?
    } else if class == "Landroid/os/StatFs;" {
        // Real host volume statistics keyed off the probed path — the
        // fixed constants made free == total == 4GiB everywhere (Material
        // Files volume subtitles) and broke size-dependent UI decisions.
        // The constructor captures the path into P_DATA; restat re-reads.
        let stat_path = |vm: &mut Vm, args: &[V]| -> Option<(u64, u64, u64)> {
            let V::Ref(this) = args.first().copied().unwrap_or(V::Ref(0)) else {
                return None;
            };
            let stored = pseudo_get(vm, this, P_DATA).and_then(|v| sv(vm, v));
            let p = stored.unwrap_or_else(|| "/".to_string());
            crate::jdk::io::host_volume_stats(std::path::Path::new(&p))
        };
        match name {
            "<init>" | "restat" => {
                if let Some(p) = args.get(1).copied().and_then(|v| sv(vm, v)) {
                    if !p.is_empty() {
                        if let V::Ref(this) = args.first().copied().unwrap_or(V::Ref(0)) {
                            let js = jstr(vm, &p);
                            pseudo_set(vm, this, P_DATA, js);
                        }
                    }
                }
                Some(None)
            }
            "getAvailableBytes" | "getAvailableBlocksLong" | "getFreeBytes" => {
                let v = stat_path(vm, args).map(|(_, _, a)| a).unwrap_or(1 << 30);
                Some(Some(V::I64(v as i64)))
            }
            "getFreeBlocksLong" => {
                let v = stat_path(vm, args).map(|(f, _, _)| f / 4096).unwrap_or(262_144);
                Some(Some(V::I64(v as i64)))
            }
            "getTotalBytes" | "getBlockCountLong" => {
                let v = stat_path(vm, args).map(|(_, t, _)| t).unwrap_or(16 << 30);
                Some(Some(V::I64(v as i64)))
            }
            "getAvailableBlocks" | "getFreeBlocks" => {
                let v = stat_path(vm, args).map(|(_, _, a)| a / 4096).unwrap_or(262_144);
                Some(Some(V::I32(v as i32)))
            }
            "getBlockCount" => {
                let v = stat_path(vm, args).map(|(_, t, _)| t / 4096).unwrap_or(4_194_304);
                Some(Some(V::I32(v as i32)))
            }
            "getBlockSizeLong" => Some(Some(V::I64(4_096))),
            "getBlockSize" => Some(Some(V::I32(4_096))),
            _ => None,
        }
    } else if class == "Landroid/util/Size;" {
        // Size's width/height are private final fields in the framework;
        // keep them as pseudo state because the constructor receiver can
        // be either a host object or a classless dex instance.
        const P_SIZE_WIDTH: u32 = u32::MAX - 5035;
        const P_SIZE_HEIGHT: u32 = u32::MAX - 5036;
        let this = match args.first().copied() {
            Some(V::Ref(h)) => h,
            _ => 0,
        };
        match name {
            "<init>" => {
                pseudo_set(
                    vm,
                    this,
                    P_SIZE_WIDTH,
                    args.get(1).copied().unwrap_or(V::I32(0)),
                );
                pseudo_set(
                    vm,
                    this,
                    P_SIZE_HEIGHT,
                    args.get(2).copied().unwrap_or(V::I32(0)),
                );
                Some(None)
            }
            "getWidth" => Some(Some(
                pseudo_get(vm, this, P_SIZE_WIDTH).unwrap_or(V::I32(0)),
            )),
            "getHeight" => Some(Some(
                pseudo_get(vm, this, P_SIZE_HEIGHT).unwrap_or(V::I32(0)),
            )),
            _ => None,
        }
    } else if class == "Landroid/text/method/LinkMovementMethod;"
        || class == "Landroid/text/method/ScrollingMovementMethod;"
        || class == "Landroid/text/method/ArrowKeyMovementMethod;"
    {
        match name {
            // The host selection/movement behavior is structural (click
            // dispatch does not consult the movement method object), so a
            // singleton instance is the whole implementation — but it must
            // be non-null: apps pass it straight to setMovementMethod and
            // a null dereferences downstream in androidx text helpers.
            "getInstance" => Some(Some(fw_singleton(vm, class))),
            _ => None,
        }
    } else if class == "Landroid/text/TextUtils;" {
        textutils_call(vm, name, args)?
    } else if class == "Landroid/text/Html;" {
        match name {
            "fromHtml" => {
                let text = html_text(&sv(vm, args[0]).unwrap_or_default());
                Some(Some(jstr(vm, &text)))
            }
            "toHtml" => Some(Some(jstr(vm, &sv(vm, args[0]).unwrap_or_default()))),
            "escapeHtml" => Some(Some(jstr(
                vm,
                &sv(vm, args[0])
                    .unwrap_or_default()
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;"),
            ))),
            _ => None,
        }
    } else if class == "Landroid/text/format/DateUtils;" {
        match name {
            "formatDateTime" => {
                // Context receiver is args[0]; flags are Android's bitmask.
                // Implement the common SHOW_TIME/SHOW_DATE combination used
                // by legacy list rows rather than leaving the detail line empty.
                let ms = args.get(1).copied().map(i64v).unwrap_or(0);
                let flags = args.get(2).copied().map(i64v).unwrap_or(0);
                // formatDateTime renders wall time in the default zone —
                // raw UTC fields put every timestamp off by the zone
                // offset (and onto the wrong date near midnight).
                let wall = ms + time::host_tz_offset_ms(ms);
                let (y, mo, d, hh, mi, _, _) = time::ms_fields(wall);
                let months = [
                    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov",
                    "Dec",
                ];
                let date = format!("{} {}, {}", months[(mo.clamp(1, 12) - 1) as usize], d, y);
                let hour12 = {
                    let h = hh % 12;
                    if h == 0 {
                        12
                    } else {
                        h
                    }
                };
                let time = format!("{}:{:02} {}", hour12, mi, if hh < 12 { "AM" } else { "PM" });
                let out = match (flags & 0x10 != 0, flags & 0x1 != 0) {
                    (true, true) => format!("{date}, {time}"),
                    (true, false) => date,
                    (false, true) => time,
                    _ => format!("{date}, {time}"),
                };
                Some(Some(jstr(vm, &out)))
            }
            "getRelativeTimeSpanString" => {
                let start = if matches!(args.first(), Some(V::Ref(h)) if *h != 0) {
                    1
                } else {
                    0
                };
                let time = args.get(start).copied().map(i64v).unwrap_or(0);
                let now = args
                    .get(start + 1)
                    .copied()
                    .filter(|v| !matches!(v, V::Ref(_)))
                    .map(i64v)
                    .unwrap_or_else(now_ms);
                let diff = now - time;
                let future = diff < 0;
                let mut rest = diff.unsigned_abs() / 1000;
                let (n, unit) = if rest < 60 {
                    (0, "minute")
                } else {
                    rest /= 60;
                    if rest < 60 {
                        (rest.max(1), "minute")
                    } else {
                        rest /= 60;
                        if rest < 24 {
                            (rest.max(1), "hour")
                        } else {
                            rest /= 24;
                            if rest < 7 {
                                (rest.max(1), "day")
                            } else {
                                ((rest / 7).max(1), "week")
                            }
                        }
                    }
                };
                let plural = if n == 1 { "" } else { "s" };
                let text = if future {
                    format!("in {n} {unit}{plural}")
                } else {
                    format!("{n} {unit}{plural} ago")
                };
                Some(Some(jstr(vm, &text)))
            }
            _ => None,
        }
    } else if class.starts_with("Landroid/view/accessibility/AccessibilityManager") {
        // No accessibility services exist in the guest: every query is
        // false/empty, and interaction listeners never fire.
        match name {
            "isEnabled"
            | "isTouchExplorationEnabled"
            | "isHighTextContrastEnabled"
            | "isAudioDescriptionEnabled" => Some(Some(V::I32(0))),
            "getEnabledAccessibilityServiceList" | "getInstalledAccessibilityServiceList"
            | "getAccessibilityServiceList" => {
                // Empty rather than null — callers iterate or size-check
                // unconditionally (flashlight volume-key service probe).
                Some(Some(host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]))))
            }
            "sendAccessibilityEvent" | "interrupt" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/net/ConnectivityManager;"
        || class == "Landroid/net/NetworkCapabilities;"
        || class == "Landroid/net/NetworkCapabilities$Builder;"
        || class == "Landroid/net/NetworkRequest;"
        || class == "Landroid/net/NetworkRequest$Builder;"
        || class == "Landroid/net/NetworkInfo;"
        || class == "Landroid/net/Network;"
    {
        network_call(vm, class, name, sig, args)
    } else if desc_is_a(class, "Landroid/net/Uri;") || class == "Landroid/net/Uri$Builder;" {
        uri_call(vm, name, args)?
    } else if class == "Landroid/content/UriMatcher;" {
        urimatcher_call(vm, name, args)?
    } else if desc_is_a(class, "Landroid/content/Intent;") {
        intent_call(vm, name, sig, args)?
    } else if class == "Landroid/content/ComponentName;" {
        component_call(vm, name, args)?
    } else if class.starts_with("Landroid/app/ActivityManager$TaskDescription") {
        task_description_call(vm, class, name, args)?
    } else if class.starts_with("Landroid/provider/Settings$") {
        settings_call(vm, class, name, args)?
    } else if class == "Landroid/media/RingtoneManager;" || class == "Landroid/media/Ringtone;" {
        ringtone_call(vm, class, name, args)?
    } else if class == "Landroid/media/MediaRecorder;"
        || class == "Landroid/media/MediaPlayer;"
        || class.starts_with("Landroid/media/Audio")
        || class.starts_with("Landroid/media/SoundPool")
        || class.starts_with("Landroid/media/session/PlaybackState")
        || class == "Landroid/media/MediaMetadataRetriever;"
    {
        audio_call(vm, class, name, args)?
    } else if class.starts_with("Landroid/media/MediaCodec")
        || class.starts_with("Landroid/media/MediaFormat")
    {
        media_codec_call(vm, class, name, sig, args)
    } else if class == "Landroid/media/session/MediaSession;"
        || class == "Landroid/media/session/MediaController;"
        || class == "Landroid/media/session/MediaController$TransportControls;"
    {
        match name {
            // Session wiring is host-rendered chrome; the configuration
            // surface absorbs so players keep their setup paths.
            "setPlaybackState" | "setPlaybackToLocal" | "sendCustomAction" | "setActive"
            | "setCallback" | "setFlags" | "setMediaButtonReceiver" | "setMetadata"
            | "setSessionActivity" | "setRatingType" | "release" => Some(None),
            "isActive" => Some(Some(V::I32(1))),
            "getTransportControls" => Some(Some(host(
                vm,
                "Landroid/media/session/MediaController$TransportControls;",
                HostState::Empty,
            ))),
            "getSessionToken" => Some(Some(host(
                vm,
                "Landroid/media/session/MediaSession$Token;",
                HostState::Empty,
            ))),
            _ => None,
        }
    } else if class == "Landroid/app/Notification;"
        || class == "Landroid/app/Notification$Builder;"
        || class == "Landroid/app/Notification$MediaStyle;"
        || class == "Landroid/app/Notification$Action;"
        || class == "Landroid/app/Notification$Action$Builder;"
        || class == "Landroid/app/Notification$BigTextStyle;"
    {
        notification_call(vm, class, name, args)
    } else if class == "Landroid/app/usage/UsageStatsManager;" {
        match name {
            // ovelo does not put installed packages into standby buckets;
            // every app is active, which is also the correct state before
            // the user grants usage access.
            "isAppInactive" => Some(Some(V::I32(0))),
            _ => None,
        }
    } else if class == "Landroid/app/LocaleManager;" {
        match name {
            "getApplicationLocales" => {
                let v = args
                    .first()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, *h, u32::MAX - 1303),
                        _ => None,
                    })
                    .unwrap_or_else(|| {
                        host(
                            vm,
                            "Landroid/os/LocaleList;",
                            HostState::StrBuf(String::new()),
                        )
                    });
                Some(Some(v))
            }
            "setApplicationLocales" => {
                if let Some(V::Ref(h)) = args.first() {
                    pseudo_set(
                        vm,
                        *h,
                        u32::MAX - 1303,
                        args.get(1).copied().unwrap_or(V::Ref(0)),
                    );
                }
                Some(None)
            }
            "getSystemLocales" => Some(Some(host(
                vm,
                "Landroid/os/LocaleList;",
                HostState::StrBuf("en-US".into()),
            ))),
            // LocaleConfig-based override API (Tiramisu+): same storage
            // contract as setApplicationLocales — the override object is
            // retained so getOverrideLocaleConfig round-trips it.
            "setOverrideLocaleConfig" => {
                if let Some(V::Ref(h)) = args.first() {
                    pseudo_set(
                        vm,
                        *h,
                        u32::MAX - 1304,
                        args.get(1).copied().unwrap_or(V::Ref(0)),
                    );
                }
                Some(None)
            }
            "getOverrideLocaleConfig" => {
                let v = args
                    .first()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, *h, u32::MAX - 1304),
                        _ => None,
                    })
                    .unwrap_or(V::Ref(0));
                Some(Some(v))
            }
            _ => None,
        }
    } else if class == "Landroid/icu/util/ULocale;" {
        match name {
            "forLocale" => {
                let tag = args
                    .first()
                    .and_then(|v| match v {
                        V::Ref(h) => Some(super::io::locale_tag(vm, *h)),
                        _ => None,
                    })
                    .unwrap_or_else(|| "en-US".into());
                Some(Some(host(vm, class, HostState::StrBuf(tag))))
            }
            "addLikelySubtags" => {
                let mut tag = args
                    .first()
                    .and_then(|v| {
                        s(
                            vm,
                            match v {
                                V::Ref(h) => *h,
                                _ => 0,
                            },
                        )
                    })
                    .unwrap_or_else(|| "en-US".into());
                let has_script = tag
                    .split(['-', '_'])
                    .skip(1)
                    .any(|p| p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()));
                if !has_script {
                    let lang = tag
                        .split(['-', '_'])
                        .next()
                        .unwrap_or("en")
                        .to_ascii_lowercase();
                    let script = match lang.as_str() {
                        "ja" => "Jpan",
                        "ko" => "Kore",
                        "zh" => "Hans",
                        "ru" | "uk" | "bg" | "sr" | "be" | "kk" | "ky" | "mk" | "mn" => "Cyrl",
                        "ar" | "fa" | "ur" => "Arab",
                        "he" | "iw" | "yi" => "Hebr",
                        "hi" | "mr" | "ne" | "sa" => "Deva",
                        "bn" | "as" => "Beng",
                        "pa" => "Guru",
                        "ta" => "Taml",
                        "te" => "Telu",
                        "kn" => "Knda",
                        "ml" => "Mlym",
                        "th" => "Thai",
                        "el" => "Grek",
                        _ => "Latn",
                    };
                    tag = format!("{lang}-{script}");
                }
                Some(Some(host(vm, class, HostState::StrBuf(tag))))
            }
            "getScript" => {
                let tag = args
                    .first()
                    .and_then(|v| {
                        s(
                            vm,
                            match v {
                                V::Ref(h) => *h,
                                _ => 0,
                            },
                        )
                    })
                    .unwrap_or_default();
                let script = tag
                    .split(['-', '_'])
                    .skip(1)
                    .find(|p| p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()))
                    .unwrap_or("");
                Some(Some(jstr(vm, script)))
            }
            "toLanguageTag" | "toString" | "getName" => {
                let tag = args
                    .first()
                    .and_then(|v| {
                        s(
                            vm,
                            match v {
                                V::Ref(h) => *h,
                                _ => 0,
                            },
                        )
                    })
                    .unwrap_or_default();
                Some(Some(jstr(vm, &tag)))
            }
            _ => None,
        }
    } else if class == "Landroid/app/ActivityManager;" {
        // Report a normal modern-device memory budget. Coil derives
        // its memory-cache byte capacity from these values; the
        // placeholder default of zero makes `LruCache` throw
        // `maxSize <= 0` before image fetching even starts.
        match name {
            "getMemoryClass" => Some(Some(V::I32(256))),
            // No monkey/exerciser drives the input — always false.
            "isUserAMonkey" => Some(Some(V::I32(0))),
            "getLargeMemoryClass" => Some(Some(V::I32(384))),
            "isLowRamDevice" => Some(Some(V::I32(0))),
            // Contract: a list of exit-reason records, possibly empty —
            // ovelo has no process death history.
            "getHistoricalProcessExitReasons" => Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::List(Vec::new()),
            ))),
            // Start-info completion listeners never fire: ovelo has no
            // process start records to report. Registration is a
            // correct-negative no-op.
            "addApplicationStartInfoCompletionListener"
            | "removeApplicationStartInfoCompletionListener" => Some(None),
            // Contract: a list, possibly empty — never null. F-Droid's
            // privileged-extension probe iterates it; a stub null NPEs.
            "getRunningAppProcesses" | "getRunningServices" | "getRunningTasks"
            | "getProcessesInErrorState" | "getProcessMemoryInfo" => {
                if name == "getProcessMemoryInfo" {
                    // int[] pids -> MemoryInfo[] of the same length
                    let n = match args.get(1).copied() {
                        Some(V::Ref(h)) if h != 0 => match vm.heap.get(h) {
                            Some(Obj::Array { data, .. }) => data.len(),
                            _ => 0,
                        },
                        _ => 0,
                    };
                    let vals: Vec<V> = (0..n)
                        .map(|_| host(vm, "Landroid/app/ActivityManager$MemoryInfo;", HostState::Empty))
                        .collect();
                    Some(Some(arr(vm, "Landroid/app/ActivityManager$MemoryInfo;", vals)))
                } else {
                    Some(Some(host(vm, "Ljava/util/ArrayList;", HostState::List(Vec::new()))))
                }
            }
            _ => None,
        }
    } else if class == "Landroid/os/PowerManager;" {
        match name {
            // Desktop ovelo has no battery optimization at all — every
            // package is effectively exempt, which is also what keeps
            // apps from nagging the user into a settings screen that
            // cannot exist here.
            "isIgnoringBatteryOptimizations" => Some(Some(V::I32(1))),
            // Screen is on while the host window is visible; there is no
            // device idle/doze.
            "isInteractive" => Some(Some(V::I32(1))),
            "isPowerSaveMode" | "isDeviceIdleMode" | "isDeviceLightIdleMode"
            | "isSustainedPerformanceModeSupported" => Some(Some(V::I32(0))),
            "isWakeLockLevelSupported" => Some(Some(V::I32(1))),
            "newWakeLock" => {
                let wl = host(vm, "Landroid/os/PowerManager$WakeLock;", HostState::Empty);
                Some(Some(wl))
            }
            "reboot" | "setPowerSaveModeEnabled" | "setDeviceIdleMode" => Some(None),
            "getLocationPowerSaveMode" | "getPowerSaveModeTrigger" => Some(Some(V::I32(0))),
            _ => None,
        }
    } else if class == "Landroid/os/PowerManager$WakeLock;" {
        match name {
            "acquire" | "release" | "setReferenceCounted" | "setWorkSource" => Some(None),
            "isHeld" => Some(Some(V::I32(0))),
            _ => None,
        }
    } else if class == "Landroid/util/CloseGuard;" {
        // CloseGuard is a strict-mode debugging aid — tracking open/close
        // is correct-negative on a host that does not report them.
        match name {
            "get" => Some(Some(host(vm, "Landroid/util/CloseGuard;", HostState::Empty))),
            "open" | "close" | "warnIfOpen" | "setReporter" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/telephony/TelephonyManager;" {
        match name {
            // No SIM/no telephony on the host: empty-string answers for
            // the country/operator strings, zero for state/type probes.
            "getSimCountryIso" | "getSimOperator" | "getSimOperatorName"
            | "getNetworkCountryIso" | "getNetworkOperator" | "getNetworkOperatorName"
            | "getDeviceId" | "getImei" | "getMeid" | "getSubscriberId" | "getLine1Number"
            | "getSimSerialNumber" | "getVoiceMailNumber" => {
                Some(Some(jstr(vm, "")))
            }
            "getSimState" => Some(Some(V::I32(1))), // SIM_STATE_ABSENT
            "getPhoneType" | "getNetworkType" | "getDataNetworkType"
            | "getVoiceNetworkType" | "getCallState" | "getDataActivity"
            | "getDataState" | "getSimCarrierId" | "getCarrierIdFromSimMccMnc" => {
                Some(Some(V::I32(0)))
            }
            "isNetworkRoaming" | "isSmsCapable" | "isVoiceCapable"
            | "isDataCapable" | "hasCarrierPrivileges" => Some(Some(V::I32(0))),
            "listen" | "registerTelephonyCallback" | "unregisterTelephonyCallback" => Some(None),
            _ => None,
        }
    } else if class == "Landroidx/window/extensions/WindowExtensionsProvider;" {
        match name {
            // The provider hands out the extensions object — minting a
            // real one is what makes the androidx.window probe chain
            // resolve instead of stubbing midway.
            "getWindowExtensions" => Some(Some(host(
                vm,
                "Landroidx/window/extensions/WindowExtensions;",
                HostState::Empty,
            ))),
            _ => None,
        }
    } else if class == "Landroidx/window/sidecar/SidecarProvider;" {
        match name {
            // Sidecar is the deprecated pre-release extension mechanism;
            // a null answer is the correct-negative — the stub's empty
            // string made androidx.window treat sidecar as present with
            // a bogus version and prefer it over the real extensions.
            "getApiVersion" | "getSidecar" => Some(Some(V::Ref(0))),
            _ => None,
        }
    } else if class == "Landroidx/window/extensions/WindowExtensions;" {
        match name {
            // Report base extension support — enough for apps to use the
            // baseline embedding surface without opting into features
            // the host does not implement.
            "getVendorApiLevel" => Some(Some(V::I32(1))),
            _ => None,
        }
    } else if class == "Landroid/os/UserManager;" {
        match name {
            // Ordinary interactive users are unlocked; WorkManager
            // distinguishes direct-boot from normal startup with this.
            "isUserUnlocked" => Some(Some(V::I32(1))),
            "isSystemUser" | "isPrimaryUser" => Some(Some(V::I32(1))),
            "isGuestUser" | "isRestrictedProfile" | "isUserAGoat" => Some(Some(V::I32(0))),
            // Never null per the platform contract — launchers enumerate
            // profiles to build their app list (KISS crashed its onResume
            // iterating the null stub).
            "getUserProfiles" => {
                // Contains at least the current user on real devices —
                // launchers enumerate apps per profile, so an empty list
                // would mean an empty app drawer.
                let me = host(vm, "Landroid/os/UserHandle;", HostState::Slot(V::I32(0)));
                Some(Some(host(
                    vm,
                    "Ljava/util/ArrayList;",
                    HostState::List(vec![me]),
                )))
            }
            _ => None,
        }
    } else if class.starts_with("Landroid/app/job/") || class.starts_with("Landroid/appwidget/") {
        // job_call's tuple match also carries the AppWidgetManager arms —
        // they sat unreachable behind the job-only prefix.
        job_call(vm, class, name, args)?
    } else if class == "Landroid/provider/DocumentsContract;" {
        // SAF URI builders only mint content:// strings — like Uri.parse.
        match name {
            "createDocument" => {
                let parent = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let mime = sv(vm, args.get(2).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let name = sv(vm, args.get(3).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let invalid = name.is_empty()
                    || name == "."
                    || name == ".."
                    || name.contains('/')
                    || name.contains('\\');
                if invalid {
                    return Ok(Some(Some(V::Ref(0))));
                }
                let (parent_id, rel) = db::saf_doc_rel(&parent);
                let guest_dir = if rel.is_empty() {
                    "/storage/emulated/0".to_string()
                } else {
                    format!("/storage/emulated/0/{rel}")
                };
                let host_dir = io::fspath(vm, &guest_dir);
                if !host_dir.is_dir() {
                    return Ok(Some(Some(V::Ref(0))));
                }
                // ExternalStorageProvider creates a sibling rather than
                // clobbering an existing document: `a.txt` becomes
                // `a (1).txt` (and likewise for directories).
                let mut actual_name = name.clone();
                if host_dir.join(&actual_name).exists() {
                    let is_dir = mime == "vnd.android.document/directory";
                    let (stem, ext) = if is_dir {
                        (name.clone(), None)
                    } else {
                        match name.rsplit_once('.') {
                            Some((stem, ext)) if !stem.is_empty() => {
                                (stem.to_string(), Some(ext.to_string()))
                            }
                            _ => (name.clone(), None),
                        }
                    };
                    let mut found = false;
                    for n in 1..1000 {
                        let candidate = match &ext {
                            Some(ext) => format!("{stem} ({n}).{ext}"),
                            None => format!("{stem} ({n})"),
                        };
                        if !host_dir.join(&candidate).exists() {
                            actual_name = candidate;
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        return Ok(Some(Some(V::Ref(0))));
                    }
                }
                let host_child = host_dir.join(&actual_name);
                let ok = if mime == "vnd.android.document/directory" {
                    std::fs::create_dir(&host_child).is_ok()
                } else {
                    std::fs::OpenOptions::new()
                        .create_new(true)
                        .write(true)
                        .open(&host_child)
                        .is_ok()
                };
                if !ok {
                    return Ok(Some(Some(V::Ref(0))));
                }
                let name = actual_name;
                let child_id = if parent_id.is_empty() || parent_id.ends_with(':') {
                    let vol = parent_id
                        .split_once(':')
                        .map(|(v, _)| v)
                        .unwrap_or("primary");
                    if rel.is_empty() {
                        format!("{vol}:{name}")
                    } else {
                        format!("{vol}:{rel}/{name}")
                    }
                } else {
                    format!("{parent_id}/{name}")
                };
                let base = parent
                    .find("/document/")
                    .map(|off| parent[..off].to_string())
                    .unwrap_or(parent);
                let uri = if base.contains("/tree/") {
                    format!("{base}/document/{}", db::pct_enc(&child_id))
                } else {
                    format!(
                        "content://com.android.externalstorage.documents/document/{}",
                        db::pct_enc(&child_id)
                    )
                };
                Some(Some(host(vm, "Landroid/net/Uri;", HostState::StrBuf(uri))))
            }
            "buildTreeDocumentUri"
            | "buildDocumentUri"
            | "buildDocumentUriUsingTree"
            | "buildChildDocumentsUri"
            | "buildChildDocumentsUriUsingTree" => {
                let a0 = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let id = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                // DocIds are percent-encoded into the URI segment
                // (`primary:Music/Recordings` → `primary%3AMusic%2FRecordings`)
                // so embedded `/` never forges a `/document/` or
                // `/children` boundary — `DocumentFile` calls
                // `getDocumentId` which decodes it back.
                let id = db::pct_enc(&id);
                let s = if name.contains("UsingTree") {
                    // a[0] is the tree Uri itself — AOSP appends
                    // `/document/{id}` (and `/children` for the
                    // children listing), preserving /tree/{treeId}.
                    if name.starts_with("buildChild") {
                        format!("{a0}/document/{id}/children")
                    } else {
                        format!("{a0}/document/{id}")
                    }
                } else if name.starts_with("buildChild") {
                    format!("content://{a0}/document/{id}/children")
                } else {
                    let seg = if name == "buildTreeDocumentUri" {
                        "tree"
                    } else {
                        "document"
                    };
                    format!("content://{a0}/{seg}/{id}")
                };
                Some(Some(host(vm, "Landroid/net/Uri;", HostState::StrBuf(s))))
            }
            "getDocumentId" | "getTreeDocumentId" => {
                // A docId embeds `/` (`primary:Music/Recordings`): the
                // document id is the whole remainder after the LAST
                // `/document/`; the tree id is the remainder after the
                // LAST `/tree/` up to the next `/document/` segment.
                let u = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let id = if name == "getTreeDocumentId" {
                    u.rfind("/tree/")
                        .map(|off| {
                            let rest = &u[off + "/tree/".len()..];
                            rest.find("/document/").map_or(rest, |e| &rest[..e])
                        })
                        .unwrap_or_default()
                } else {
                    ["/document/", "/tree/"]
                        .iter()
                        .find_map(|pat| u.rfind(pat).map(|off| &u[off + pat.len()..]))
                        .unwrap_or_default()
                };
                let id = db::pct_dec(id);
                Some(Some(if u.is_empty() {
                    V::Ref(0)
                } else {
                    jstr(vm, &id)
                }))
            }
            "isTreeUri" | "isDocumentUri" => {
                let u = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let yes = if name == "isTreeUri" {
                    u.contains("/tree/")
                } else {
                    u.contains("/document/")
                };
                Some(Some(V::I32(yes as i32)))
            }
            _ => None,
        }
    } else if class == "Landroid/view/accessibility/AccessibilityNodeInfo$AccessibilityAction;" {
        match name {
            // The framework ships no dex for this class, so the id/label
            // the constructor receives would vanish — but RecyclerView's
            // accessibility delegate reads the id back to match action
            // clicks. Persist it in a pseudo field.
            "<init>" => {
                if let V::Ref(this) = args[0] {
                    if let Some(V::I32(id)) = args.get(1).copied() {
                        pseudo_set(vm, this, P_A11Y_ACTION_ID, V::I32(id));
                    }
                }
                Some(None)
            }
            "getId" => {
                let id = match args.first().copied() {
                    Some(V::Ref(this)) => pseudo_get(vm, this, P_A11Y_ACTION_ID)
                        .map(|v| match v {
                            V::I32(i) => i,
                            _ => 0,
                        })
                        .unwrap_or(0),
                    _ => 0,
                };
                Some(Some(V::I32(id)))
            }
            _ => None,
        }
    } else if class == "Landroid/content/IntentFilter;" {
        match name {
            "<init>" => {
                if let (Some(V::Ref(h)), Some(action)) =
                    (args.first().copied(), args.get(1).copied())
                {
                    if sv(vm, action).is_some() {
                        pseudo_set(vm, h, P_DATA, action);
                        let list = filter_string_list(vm, h, P_FILTER_ACTIONS);
                        if let Some(Obj::Host {
                            state: HostState::List(items),
                            ..
                        }) = vm.heap.get_mut(list)
                        {
                            items.push(action);
                        }
                    }
                }
                Some(None)
            }
            "addAction" => {
                if let (Some(V::Ref(h)), Some(action)) =
                    (args.first().copied(), args.get(1).copied())
                {
                    if action != V::Ref(0) && action != V::I32(0) {
                        // First action keeps the legacy P_DATA slot for
                        // getAction; the full list lives in
                        // P_FILTER_ACTIONS so multi-action filters —
                        // the common receiver-registration idiom — no
                        // longer drop every action after the first.
                        if pseudo_get(vm, h, P_DATA).is_none() {
                            pseudo_set(vm, h, P_DATA, action);
                        }
                        let list = filter_string_list(vm, h, P_FILTER_ACTIONS);
                        let text = sv(vm, action).unwrap_or_default();
                        let dup = match vm.heap.get(list) {
                            Some(Obj::Host {
                                state: HostState::List(items),
                                ..
                            }) => items
                                .iter()
                                .any(|v| sv(vm, *v).as_deref() == Some(text.as_str())),
                            _ => false,
                        };
                        if !dup {
                            if let Some(Obj::Host {
                                state: HostState::List(items),
                                ..
                            }) = vm.heap.get_mut(list)
                            {
                                items.push(action);
                            }
                        }
                    }
                }
                Some(None)
            }
            "addCategory" => {
                if let (Some(V::Ref(h)), Some(cat)) =
                    (args.first().copied(), args.get(1).copied())
                {
                    if cat != V::Ref(0) && cat != V::I32(0) {
                        let list = filter_string_list(vm, h, P_FILTER_CATEGORIES);
                        let text = sv(vm, cat).unwrap_or_default();
                        let dup = match vm.heap.get(list) {
                            Some(Obj::Host {
                                state: HostState::List(items),
                                ..
                            }) => items
                                .iter()
                                .any(|v| sv(vm, *v).as_deref() == Some(text.as_str())),
                            _ => false,
                        };
                        if !dup {
                            if let Some(Obj::Host {
                                state: HostState::List(items),
                                ..
                            }) = vm.heap.get_mut(list)
                            {
                                items.push(cat);
                            }
                        }
                    }
                }
                Some(None)
            }
            "addDataScheme" | "addDataType" | "addDataAuthority"
            | "addDataPath" | "setPriority" => Some(None),
            "getAction" => Some(Some(
                args.first()
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, h, P_DATA),
                        _ => None,
                    })
                    .unwrap_or(V::Ref(0)),
            )),
            "matchAction" | "hasAction" => {
                // Membership test against the real action list instead
                // of constant true — constant true made every receiver
                // resolution and launcher query match every filter.
                let h = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let probe = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)));
                let hit = filter_list_contains(vm, h, P_FILTER_ACTIONS, probe.as_deref());
                Some(Some(V::I32(hit as i32)))
            }
            "hasCategory" => {
                let h = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let probe = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)));
                let hit = filter_list_contains(vm, h, P_FILTER_CATEGORIES, probe.as_deref());
                Some(Some(V::I32(hit as i32)))
            }
            "match" => Some(Some(V::I32(0))),
            "countActions" => {
                let h = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                Some(Some(V::I32(filter_list_len(vm, h, P_FILTER_ACTIONS) as i32)))
            }
            "countCategories" => {
                let h = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                Some(Some(V::I32(filter_list_len(vm, h, P_FILTER_CATEGORIES) as i32)))
            }
            "create" => Some(Some(host(vm, class, HostState::Empty))),
            "describeContents" | "writeToParcel" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/database/Observable;"
        || class == "Landroid/database/DataSetObservable;"
    {
        // androidx `AdapterDataObservable` et al. extend this framework
        // class that ships no dex — without the ctor `mObservers` stays
        // null and every notify NPEs inside `add`.
        match name {
            "<init>" => {
                let list = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
                if let V::Ref(this) = args[0] {
                    // R8 rebinds the dex refs to whichever subclass the
                    // read site typed the receiver as, and canon keys
                    // differ per owner — write the list under every
                    // canon key for (mObservers, ArrayList) so reads
                    // through any of them hit.
                    let keys = vm.field_keys_named("mObservers", "Ljava/util/ArrayList;");
                    if let Some(f) = fields_mut(vm, this) {
                        for (_, cg) in keys {
                            f.insert(cg, list);
                        }
                    }
                }
                Some(None)
            }
            "registerObserver" => {
                if let V::Ref(this) = args[0] {
                    let obs = args.get(1).copied().unwrap_or(V::Ref(0));
                    if let Some(V::Ref(lh)) = observable_list(vm, this) {
                        if let Some(Obj::Host {
                            state: HostState::List(l),
                            ..
                        }) = vm.heap.get_mut(lh)
                        {
                            l.push(obs);
                        }
                    }
                }
                Some(None)
            }
            "unregisterObserver" => {
                if let V::Ref(this) = args[0] {
                    let obs = args.get(1).copied().unwrap_or(V::Ref(0));
                    if let Some(V::Ref(lh)) = observable_list(vm, this) {
                        if let Some(Obj::Host {
                            state: HostState::List(l),
                            ..
                        }) = vm.heap.get_mut(lh)
                        {
                            l.retain(|o| *o != obs);
                        }
                    }
                }
                Some(None)
            }
            "unregisterAll" => {
                if let V::Ref(this) = args[0] {
                    if let Some(V::Ref(lh)) = observable_list(vm, this) {
                        if let Some(Obj::Host {
                            state: HostState::List(l),
                            ..
                        }) = vm.heap.get_mut(lh)
                        {
                            l.clear();
                        }
                    }
                }
                Some(None)
            }
            _ => None,
        }
    } else if class == "Landroid/preference/PreferenceManager;" {
        // Static factory — map-backed SharedPreferences, interned
        // per file so writes are visible to later readers.
        match name {
            "getDefaultSharedPreferences" => {
                let name = format!(
                    "{}_preferences",
                    vm.guest_package.as_deref().unwrap_or("app")
                );
                Some(Some(prefs_file(vm, &name)))
            }
            _ => None,
        }
    } else if class == "Landroid/content/SharedPreferences;"
        || class.ends_with("SharedPreferences;")
        || class == "Landroid/content/SharedPreferences$Editor;"
    {
        prefs_call(vm, name, args)?
    } else if class == "Landroid/app/AlertDialog$Builder;" {
        view::alert_builder_call(vm, name, args)
    } else if matches!(
        class,
        "Landroid/app/DatePickerDialog;" | "Landroid/app/TimePickerDialog;"
    ) {
        view::picker_dialog_call(vm, class, name, args)
            .or_else(|| dialog_call(vm, name, args).ok().flatten())
    } else if desc_is_a(class, "Landroid/app/Dialog;") {
        dialog_call(vm, name, args)?
    } else if desc_is_a(class, "Landroid/content/Context;")
        || class.ends_with("Context;")
        || class.ends_with("Activity;")
        || class.ends_with("Application;")
        || class.ends_with("Service;")
        || class == "Landroid/app/ActionBar;"
        || class == "Landroid/app/ActionBar$Tab;"
        // Dex-defined Context subclasses (custom Application/Service
        // classes like `PFSudoku extends MultiDexApplication`) — walk
        // the dex hierarchy to the framework Context.
        || vm.assignable_desc(class, "Landroid/content/Context;")
    {
        context_call(vm, class, name, sig, args)?
    } else if class == "Landroid/widget/PopupMenu;" {
        view::popup_menu_call(vm, name, args)
    } else if class == "Landroid/app/SearchManager;" {
        match name {
            // No searchable metadata is declared in the guest model —
            // null is the contract answer and callers branch on it.
            "getSearchableInfo" | "getSearchablesInGlobalSearch" => Some(Some(V::Ref(0))),
            _ => None,
        }
    } else if class == "Landroid/app/SearchableInfo;" {
        // Interrogated defensively even when null-valued upstream;
        // contract-default answers.
        match name {
            "getSuggestAuthority" | "getSuggestPackage" | "getSuggestPath"
            | "getSuggestSelection" => Some(Some(V::Ref(0))),
            "getHintId" | "getImeOptions" | "getInputType" | "getSuggestThreshold" => {
                Some(Some(V::I32(0)))
            }
            "getVoiceSearchEnabled" | "getVoiceResultsEnabled" | "autoUrlDetect" => {
                Some(Some(V::I32(0)))
            }
            _ => None,
        }
    } else if class == "Landroid/os/RemoteCallbackList;" {
        // Callback fan-out for session listeners: registration already
        // absorbs; the broadcast protocol is a no-op pair with the
        // registered count in between.
        match name {
            "<init>" => Some(None),
            "register" | "unregister" => Some(Some(V::I32(1))),
            "beginBroadcast" => Some(Some(V::I32(0))),
            "finishBroadcast" | "kill" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/media/audiofx/Equalizer;"
        || class == "Landroid/media/audiofx/AudioEffect;"
    {
        // Audio effects are no-ops in the host mix — SUCCESS (0) for
        // status-returning methods so players keep their audio paths.
        match name {
            "setEnabled" | "usePreset" | "setParameter" | "setBandLevel"
            | "setCenterFreq" | "setAuxEffectSendLevel" | "enableNoiseSuppression" => {
                Some(Some(V::I32(0)))
            }
            "getEnabled" => Some(Some(V::I32(0))),
            "getNumberOfPresets" | "getNumberOfBands" => Some(Some(V::I32(0))),
            "<init>" | "release" | "setControlStatusListener" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/view/Window$Callback;" {
        // Pure-notification window callbacks are contract no-ops in the
        // platform base implementations; anything with a return value or
        // a delegation contract falls through to the real dispatch.
        match name {
            "onContentChanged" | "onWindowFocusChanged" | "onAttachedToWindow"
            | "onDetachedFromWindow" | "onWindowAttributesChanged" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/view/PointerIcon;" {
        // System pointer icons are host-rendered chrome; the object only
        // carries which system type was requested.
        match name {
            "getSystemIcon" => {
                // (Context, int): the requested system type travels in
                // the object slot so getType round-trips.
                let ty = args.get(2).copied().unwrap_or(V::I32(1000));
                Some(Some(host(vm, class, HostState::Slot(ty))))
            }
            "create" | "load" => Some(Some(host(vm, class, HostState::Slot(V::I32(1000))))),
            "getType" => {
                let ty = match args.first() {
                    Some(V::Ref(h)) => crate::jdk::slot_of(vm, *h).unwrap_or(V::I32(1000)),
                    _ => V::I32(1000),
                };
                Some(Some(ty))
            }
            _ => None,
        }
    } else if class == "Landroid/widget/PopupWindow;" {
        view::popup_window_call(vm, name, args)
    } else if class == "Landroid/view/ScaleGestureDetector;" {
        // Host-driven gesture detection: configuration setters are
        // absorbed, scale factor reads answer neutral.
        match name {
            "setQuickScaleEnabled" | "setStylusScaleEnabled" | "<init>" => Some(None),
            "isInProgress" | "isQuickScaleEnabled" | "isStylusScaleEnabled" => {
                Some(Some(V::I32(0)))
            }
            "getScaleFactor" => Some(Some(V::F32(1.0))),
            "getFocusX" | "getFocusY" | "getCurrentSpan" | "getCurrentSpanX"
            | "getCurrentSpanY" | "getPreviousSpan" | "getPreviousSpanX"
            | "getPreviousSpanY" | "getTimeDelta" | "getEventTime" => {
                Some(Some(V::F32(0.0)))
            }
            "onTouchEvent" => Some(Some(V::I32(0))),
            _ => None,
        }
    } else if class == "Landroid/content/pm/PackageManager;" || class.ends_with("PackageManager;") {
        pm_call(vm, name, args)?
    } else if class == "Landroid/content/pm/LauncherApps;" {
        match name {
            // Never null per the platform contract. A single-guest runtime
            // has no other installed apps to enumerate, but launchers
            // iterate the result unconditionally (KISS onResume cascade).
            "getActivityList" | "getProfiles" => Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::List(vec![]),
            ))),
            _ => None,
        }
    } else if class == "Landroid/content/pm/PackageManager$ResolveInfoFlags;" {
        // API 33+ typed flag wrapper — a plain value carrier; guests
        // pass it straight back into queryIntentActivities-style calls.
        match name {
            "of" => Some(Some(host(
                vm,
                "Landroid/content/pm/PackageManager$ResolveInfoFlags;",
                HostState::Slot(args.get(1).copied().unwrap_or(V::I64(0))),
            ))),
            "getValue" => Some(Some(slot_of(vm, match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            }).unwrap_or(V::I64(0)))),
            _ => None,
        }
    } else if class == "Landroid/content/pm/ShortcutManager;" {
        match name {
            // Launcher integration is out of scope, but the boolean
            // contracts must succeed so apps keep their shortcut setup
            // paths alive (Fossify suite, tasks.org widgets).
            "setDynamicShortcuts" | "addDynamicShortcuts" | "updateShortcuts" => {
                Some(Some(V::I32(1)))
            }
            "isRequestPinShortcutSupported" | "isRateLimitingActive" => Some(Some(V::I32(0))),
            "getDynamicShortcuts" | "getPinnedShortcuts" | "getManifestShortcuts" => {
                Some(Some(host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]))))
            }
            "removeDynamicShortcuts" | "removeAllDynamicShortcuts" | "disableShortcuts"
            | "enableShortcuts" | "removeLongLivedShortcuts" => Some(None),
            "getMaxShortcutCountPerActivity" => Some(Some(V::I32(15))),
            _ => None,
        }
    } else if class == "Landroid/content/pm/ShortcutInfo$Builder;" {
        match name {
            // Fluent surface — the builder is a plain data holder whose
            // `build` mints the ShortcutInfo carrying what was set.
            "<init>" | "setIcon" | "setIntent" | "setIntents" | "setShortLabel" | "setLongLabel"
            | "setDisabledMessage" | "setCategories" | "setActivity" | "setPerson"
            | "setLongLived" | "setRank" | "setExtras" | "setLocusId"
            | "setExcludedFromSurfaces" | "setSliceUri" | "setIsConversation" => {
                if let Some(V::Ref(bh)) = args.first().copied() {
                    if name == "setIntent" || name == "setIntents" {
                        if let Some(intent) = args.get(1).copied() {
                            pseudo_set(vm, bh, crate::jdk::P_DATA, intent);
                        }
                    } else if name == "setShortLabel" || name == "setLongLabel" {
                        if let Some(label) = args.get(1).copied() {
                            pseudo_set(vm, bh, view::P_NOTIF_TITLE, label);
                        }
                    }
                }
                if name == "<init>" {
                    Some(None)
                } else {
                    Some(Some(args[0]))
                }
            }
            "build" => Some(Some(host(
                vm,
                "Landroid/content/pm/ShortcutInfo;",
                HostState::Empty,
            ))),
            _ => None,
        }
    } else if class == "Landroid/content/pm/SigningInfo;" {
        // Single-guest runtime: exactly one (synthetic) signer, never
        // multiple. ACRA enumerates signing state unconditionally and
        // treats null as fatal (NewPipe onCreate).
        match name {
            "hasMultipleSigners" => Some(Some(V::I32(0))),
            "getApkContentsSigners" | "getSigningCertificateHistory" => {
                let sig = host(vm, "Landroid/content/pm/Signature;", HostState::Empty);
                Some(Some(arr(vm, "Landroid/content/pm/Signature;", vec![sig])))
            }
            _ => Some(Some(V::Ref(0))),
        }
    } else if class == "Landroid/content/pm/Signature;" {
        match name {
            "toCharsString" | "toByteArray" | "getPublicKey" => {
                if name == "toByteArray" {
                    Some(Some(arr(vm, "B", vec![])))
                } else if name == "toCharsString" {
                    Some(Some(jstr(vm, "")))
                } else {
                    Some(Some(V::Ref(0)))
                }
            }
            _ => None,
        }
    } else if class == "Landroid/content/pm/PackageItemInfo;"
        || matches!(
            class,
            "Landroid/content/pm/ResolveInfo;"
                | "Landroid/content/pm/ActivityInfo;"
                | "Landroid/content/pm/ServiceInfo;"
                | "Landroid/content/pm/ProviderInfo;"
                | "Landroid/content/pm/ApplicationInfo;"
                | "Landroid/content/pm/PackageInfo;"
                | "Landroid/appwidget/AppWidgetProviderInfo;"
        )
    {
        item_info_call(vm, name, args)?
    } else if class == "Landroid/content/ContentResolver;" || class.ends_with("ContentResolver;") {
        match name {
            "query" | "rawQuery" => {
                let uri = args
                    .iter()
                    .skip(1)
                    .find_map(|a| sv(vm, *a))
                    .unwrap_or_default();
                // query(uri, projection, selection, selectionArgs,
                // sortOrder): honor the projection — positional reads
                // (getString(0)) must return the requested column.
                let projection: Vec<String> = match args.get(2) {
                    Some(V::Ref(ph)) => match vm.heap.get(*ph) {
                        Some(Obj::Array { data, .. }) => {
                            data.iter().filter_map(|v| sv(vm, *v)).collect()
                        }
                        _ => Vec::new(),
                    },
                    _ => Vec::new(),
                };
                let authority = uri
                    .strip_prefix("content://")
                    .and_then(|rest| rest.split('/').next())
                    .unwrap_or("");
                if let Some(ph) = vm.provider_authorities.get(authority).copied() {
                    let out = if sig.contains("Landroid/os/Bundle;") {
                        // query(uri, projection, Bundle, cancellationSignal)
                        let provider_args: Vec<V> = (1..=4)
                            .map(|i| args.get(i).copied().unwrap_or(V::Ref(0)))
                            .collect();
                        match vm.call_virtual_rt(ph, "query", &provider_args)? {
                            Some(v) => Some(v),
                            None => {
                                let bundle = args.get(3).copied().unwrap_or(V::Ref(0));
                                let pick = |key: &str| match bundle {
                                    V::Ref(bh) => match vm.heap.get(bh) {
                                        Some(Obj::Host {
                                            state: HostState::Map(m),
                                            ..
                                        }) => m.iter().find_map(|(k, v)| {
                                            (sv(vm, *k).as_deref() == Some(key)).then_some(*v)
                                        }),
                                        _ => None,
                                    },
                                    _ => None,
                                };
                                let selection =
                                    pick("android:query-arg-sql-selection").unwrap_or(V::Ref(0));
                                let selection_args = pick("android:query-arg-sql-selection-args")
                                    .unwrap_or(V::Ref(0));
                                let sort_order =
                                    pick("android:query-arg-sql-sort-order").unwrap_or(V::Ref(0));
                                vm.call_virtual_rt(
                                    ph,
                                    "query",
                                    &[
                                        args.get(1).copied().unwrap_or(V::Ref(0)),
                                        args.get(2).copied().unwrap_or(V::Ref(0)),
                                        selection,
                                        selection_args,
                                        sort_order,
                                    ],
                                )?
                            }
                        }
                    } else {
                        // query(uri, projection, selection, selectionArgs, sortOrder)
                        let provider_args: Vec<V> = (1..=5)
                            .map(|i| args.get(i).copied().unwrap_or(V::Ref(0)))
                            .collect();
                        vm.call_virtual_rt(ph, "query", &provider_args)?
                    };
                    Some(Some(out.unwrap_or(V::Ref(0))))
                } else if uri.starts_with("content://media/") || uri.contains("externalstorage.documents") {
                    let cursor = if uri.starts_with("content://media/") {
                        db::media_cursor(vm, &uri, &projection)
                    } else {
                        db::saf_cursor(vm, &uri, &projection)
                    };
                    // Stamp the original query so `requery` can refresh.
                    if let V::Ref(ch) = cursor {
                        if ch != 0 {
                            let uv = crate::jdk::jstr(vm, &uri);
                            crate::jdk::pseudo_set(vm, ch, db::P_CUR_QURI, uv);
                            let pv: Vec<V> = projection.iter().map(|c| crate::jdk::jstr(vm, c)).collect();
                            let pa = crate::jdk::arr(vm, "Ljava/lang/String;", pv);
                            crate::jdk::pseudo_set(vm, ch, db::P_CUR_QPROJ, pa);
                        }
                    }
                    Some(Some(cursor))
                } else {
                    Some(Some(host(
                        vm,
                        "Landroid/database/Cursor;",
                        HostState::Empty,
                    )))
                }
            }
            "openFileDescriptor" | "openAssetFileDescriptor" | "openTypedAssetFileDescriptor" => {
                // Glide's local-uri fetcher reads the pixels through a
                // parcelled descriptor — hand it the file's real bytes.
                let uri = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                // `android.resource://pkg/type/name` (or `…/pkg/<id>`) —
                // the canonical in-APK resource Uri that Glide/coil resolve
                // for `R.drawable` references. Real Android answers these
                // through the resources' asset table; serve the APK bytes
                // the same way `openRawResource` does.
                if let Some(rest) = uri.strip_prefix("android.resource://") {
                    let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
                    // The authority segment names the owning package —
                    // cross-package resource uris (package inspectors,
                    // share targets) must resolve against that package's
                    // table, not the running guest's.
                    let res = resources_for_package(vm, segs.first().copied().unwrap_or(""));
                    let res_id = if segs.len() >= 3 {
                        let (ty, name) = (segs[1], segs[2..].join("/"));
                        res.and_then(|r| {
                            r.typed_id_named(&name, ty)
                                .or_else(|| r.id_named(&name))
                        })
                    } else if segs.len() == 2 {
                        segs[1].parse::<u32>().ok().filter(|id| {
                            res.is_some_and(|r| r.file_path(*id).is_some())
                        })
                    } else {
                        None
                    };
                    let bytes = res_id.and_then(|id| {
                        res.and_then(|r| r.file_path(id).map(str::to_string))
                            .and_then(|p| res.and_then(|r| r.read(&p)))
                    });
                    if let Some(bytes) = bytes {
                        let d = if name == "openFileDescriptor" {
                            "Landroid/os/ParcelFileDescriptor;"
                        } else {
                            "Landroid/content/res/AssetFileDescriptor;"
                        };
                        return Ok(Some(Some(host(
                            vm,
                            d,
                            HostState::Bytes(std::rc::Rc::new(bytes), 0),
                        ))));
                    }
                    return Err(vm.throw_builtin("Ljava/io/FileNotFoundException;", &uri));
                }
                let authority = uri
                    .strip_prefix("content://")
                    .and_then(|rest| rest.split('/').next())
                    .unwrap_or("");
                if let Some(ph) = vm.provider_authorities.get(authority).copied() {
                    let mode = jstr(vm, "r");
                    let uri_v = args.get(1).copied().unwrap_or(V::Ref(0));
                    let mut out = if name == "openFileDescriptor" {
                        None
                    } else {
                        vm.call_virtual_rt(ph, "openAssetFile", &[uri_v, mode])?
                    };
                    if out.is_none() {
                        out = vm.call_virtual_rt(ph, "openFile", &[uri_v, mode])?;
                    }
                    if let Some(v) = out {
                        if name != "openFileDescriptor" {
                            if let V::Ref(fd) = v {
                                let asset_state = match vm.heap.get(fd) {
                                    Some(Obj::Host {
                                        desc,
                                        state: HostState::Bytes(b, p),
                                        ..
                                    }) if desc != "Landroid/content/res/AssetFileDescriptor;" => {
                                        Some(HostState::Bytes(b.clone(), *p))
                                    }
                                    Some(Obj::Host {
                                        desc,
                                        state: HostState::Empty,
                                        ..
                                    }) if desc != "Landroid/content/res/AssetFileDescriptor;" => {
                                        Some(HostState::Empty)
                                    }
                                    _ => None,
                                };
                                if let Some(state) = asset_state {
                                    return Ok(Some(Some(host(
                                        vm,
                                        "Landroid/content/res/AssetFileDescriptor;",
                                        state,
                                    ))));
                                }
                            }
                        }
                        return Ok(Some(Some(v)));
                    }
                }
                let path = media_uri_path(vm, &uri);
                let bytes = path
                    .as_deref()
                    .and_then(|p| std::fs::read(io::fspath(vm, p)).ok())
                    .unwrap_or_default();
                if crate::dbg_flag("OVELO_CONTENTDBG") {
                    eprintln!(
                        "[content] {name} uri={uri:?} path={path:?} bytes={}",
                        bytes.len()
                    );
                }
                let wants_image = name == "openTypedAssetFileDescriptor"
                    && sv(vm, args.get(2).copied().unwrap_or(V::Ref(0)))
                        .unwrap_or_default()
                        .starts_with("image/");
                if wants_image && image::load_from_memory(&bytes).is_err() {
                    // An audio/media URI is not an image asset. In particular
                    // Glide must fail this load rather than synthesize a
                    // video frame or placeholder bitmap from the audio bytes.
                    return Err(vm.throw_builtin("Ljava/io/FileNotFoundException;", &uri));
                }
                let fd_mode = sv(vm, args.get(2).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let write_mode = fd_mode.contains('w');
                if bytes.is_empty() && !write_mode {
                    Some(Some(V::Ref(0)))
                } else {
                    let d = if name == "openFileDescriptor" {
                        "Landroid/os/ParcelFileDescriptor;"
                    } else {
                        "Landroid/content/res/AssetFileDescriptor;"
                    };
                    // A write descriptor must stay connected to its host
                    // path. Bytes snapshots are immutable, so writes through
                    // FileOutputStream(fileDescriptor) otherwise vanish.
                    let state = if write_mode {
                        path.map(HostState::Path)
                            .unwrap_or_else(|| HostState::Bytes(std::rc::Rc::new(bytes), 0))
                    } else {
                        HostState::Bytes(std::rc::Rc::new(bytes), 0)
                    };
                    let out = host(vm, d, state);
                    if let V::Ref(fh) = out {
                        // Bit 0 append, bit 1 positional read/write (do not
                        // truncate). FileOutputStream(fd) replays these when
                        // it opens the host file.
                        let mut flags = 0;
                        if fd_mode == "wa" {
                            flags |= 1;
                        }
                        if fd_mode == "rw" {
                            flags |= 2;
                        }
                        pseudo_set(vm, fh, P_FLAGS, V::I32(flags));
                    }
                    Some(Some(out))
                }
            }
            "getPersistedUriPermissions" => {
                load_saf_permissions(vm);
                // macOS has no scoped-storage picker or system-enforced
                // SAF boundary. Treat the existing top-level shared-storage
                // directories as already granted so apps use their normal
                // Android 11+ DocumentFile paths instead of looping on a
                // permission prompt the desktop cannot present. Seeding is
                // idempotent: a grant taken before the first query must not
                // suppress the shared-storage defaults.
                if let Ok(entries) = std::fs::read_dir(&vm.external_root) {
                    for ent in entries.flatten() {
                        if ent.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                            let name = ent.file_name().to_string_lossy().into_owned();
                            if !name.starts_with('.') {
                                let uri = format!(
                                    "content://com.android.externalstorage.documents/tree/{}",
                                    db::pct_enc(&format!("primary:{name}"))
                                );
                                if !vm.saf_uri_permissions.contains(&uri) {
                                    vm.saf_uri_permissions.push(uri);
                                }
                            }
                        }
                    }
                }
                let grants = vm.saf_uri_permissions.clone();
                let mut items = vec![];
                for grant in grants {
                    let uri = host(vm, "Landroid/net/Uri;", HostState::StrBuf(grant));
                    let perm = host(vm, "Landroid/content/UriPermission;", HostState::Empty);
                    if let (V::Ref(ph), V::Ref(uh)) = (perm, uri) {
                        pseudo_set(vm, ph, P_DATA, V::Ref(uh));
                        items.push(V::Ref(ph));
                    }
                }
                Some(Some(host(vm, "Ljava/util/List;", HostState::List(items))))
            }
            "takePersistableUriPermission" => {
                load_saf_permissions(vm);
                if let Some(uri) = args.get(1).and_then(|v| sv(vm, *v)) {
                    if !vm.saf_uri_permissions.contains(&uri) {
                        persist_saf_permission(vm, &uri);
                        vm.saf_uri_permissions.push(uri);
                    }
                }
                Some(None)
            }
            "getType" => {
                let uri_v = args.get(1).copied().unwrap_or(V::Ref(0));
                let uri = sv(vm, uri_v).unwrap_or_default();
                let authority = uri
                    .strip_prefix("content://")
                    .and_then(|rest| rest.split('/').next())
                    .unwrap_or("");
                if let Some(ph) = vm.provider_authorities.get(authority).copied() {
                    let out = vm.call_virtual_rt(ph, "getType", &[uri_v])?;
                    Some(Some(out.unwrap_or(V::Ref(0))))
                } else {
                    Some(Some(V::Ref(0)))
                }
            }
            "insert" => {
                // Route mutations to the registered guest provider, the
                // same way query/getType already dispatch.
                let uri_v = args.get(1).copied().unwrap_or(V::Ref(0));
                let uri = sv(vm, uri_v).unwrap_or_default();
                let authority = uri
                    .strip_prefix("content://")
                    .and_then(|rest| rest.split('/').next())
                    .unwrap_or("");
                if let Some(ph) = vm.provider_authorities.get(authority).copied() {
                    let values = args.get(2).copied().unwrap_or(V::Ref(0));
                    let out = vm.call_virtual_rt(ph, "insert", &[uri_v, values])?;
                    Some(Some(out.unwrap_or(V::Ref(0))))
                } else {
                    Some(Some(V::Ref(0)))
                }
            }
            "delete" | "update" => {
                let uri_v = args.get(1).copied().unwrap_or(V::Ref(0));
                let uri = sv(vm, uri_v).unwrap_or_default();
                let authority = uri
                    .strip_prefix("content://")
                    .and_then(|rest| rest.split('/').next())
                    .unwrap_or("");
                if let Some(ph) = vm.provider_authorities.get(authority).copied() {
                    // delete/update both take (uri, selection, selectionArgs)
                    // — exactly the resolver args after the resolver handle.
                    let call_args: Vec<V> = (1..=3)
                        .map(|i| args.get(i).copied().unwrap_or(V::Ref(0)))
                        .collect();
                    let out = vm.call_virtual_rt(ph, name, &call_args)?;
                    Some(Some(out.unwrap_or(V::I32(0))))
                } else {
                    Some(Some(V::I32(0)))
                }
            }
            "bulkInsert" => {
                let uri_v = args.get(1).copied().unwrap_or(V::Ref(0));
                let uri = sv(vm, uri_v).unwrap_or_default();
                let authority = uri
                    .strip_prefix("content://")
                    .and_then(|rest| rest.split('/').next())
                    .unwrap_or("");
                if let Some(ph) = vm.provider_authorities.get(authority).copied() {
                    let values = args.get(2).copied().unwrap_or(V::Ref(0));
                    let out = vm.call_virtual_rt(ph, "bulkInsert", &[uri_v, values])?;
                    Some(Some(out.unwrap_or(V::I32(0))))
                } else {
                    Some(Some(V::I32(0)))
                }
            }
            "call" | "openFile" | "getStreamTypes" | "loadThumbnail" => {
                Some(Some(V::Ref(0)))
            }
            "getOutgoingPersistedUriPermissions"
            | "getSyncStatus"
            | "startSync"
            | "requestSync" => Some(Some(V::I32(0))),
            "getSyncAdapterTypes" => {
                Some(Some(arr(vm, "Landroid/content/SyncAdapterType;", vec![])))
            }
            "openInputStream" => {
                let uri_v = args.get(1).copied().unwrap_or(V::Ref(0));
                let uri = sv(vm, uri_v).unwrap_or_default();
                let authority = uri
                    .strip_prefix("content://")
                    .and_then(|rest| rest.split('/').next())
                    .unwrap_or("");
                if let Some(ph) = vm.provider_authorities.get(authority).copied() {
                    let mode = jstr(vm, "r");
                    if let Some(V::Ref(pfd)) = vm.call_virtual_rt(ph, "openFile", &[uri_v, mode])? {
                        if let Some(Obj::Host {
                            state: HostState::Bytes(b, _),
                            ..
                        }) = vm.heap.get(pfd)
                        {
                            let bytes = b.clone();
                            return Ok(Some(Some(host(
                                vm,
                                "Ljava/io/FileInputStream;",
                                HostState::Bytes(bytes, 0),
                            ))));
                        }
                    }
                }
                let Some(bytes) =
                    media_uri_path(vm, &uri).and_then(|p| std::fs::read(io::fspath(vm, &p)).ok())
                else {
                    return Err(vm.throw_builtin("Ljava/io/FileNotFoundException;", &uri));
                };
                Some(Some(host(
                    vm,
                    "Ljava/io/FileInputStream;",
                    HostState::Bytes(std::rc::Rc::new(bytes), 0),
                )))
            }
            "openOutputStream" => {
                let uri = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                // SAF documents resolve to real files under
                // external_root so `canWrite()` documents actually
                // persist bytes. mode: "w" truncate (default),
                // "wa" append, "rw"/"rwt" read+write.
                let mode = sv(vm, args.get(2).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                if uri.contains("externalstorage.documents") {
                    let (_id, rel) = db::saf_doc_rel(&uri);
                    let path = vm.external_root.join(&rel);
                    if let Some(parent) = path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    // Modes: "w" truncate, "wa" append, "rw" r/w no
                    // truncate, "rwt" r/w + truncate.
                    let f = std::fs::OpenOptions::new()
                        .write(true)
                        .read(mode.starts_with("rw"))
                        .create(true)
                        .truncate(mode != "wa" && mode != "rw")
                        .append(mode == "wa")
                        .open(&path)
                        .ok();
                    return Ok(Some(match f {
                        Some(f) => Some(host(vm, "Ljava/io/FileOutputStream;", HostState::File(f))),
                        None => Some(V::Ref(0)),
                    }));
                }
                if let Some(path) = uri.strip_prefix("file://") {
                    // file:// URIs (Uri.fromFile) — the tasks.org backup
                    // export writes through this path; an Empty-backed
                    // stream swallowed every write and the backup stayed
                    // zero bytes despite the worker reporting SUCCESS.
                    let hostpath = io::fspath(vm, path);
                    if let Some(parent) = hostpath.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let f = std::fs::OpenOptions::new()
                        .write(true)
                        .read(mode.starts_with("rw"))
                        .create(true)
                        .truncate(mode != "wa" && mode != "rw")
                        .append(mode == "wa")
                        .open(&hostpath)
                        .ok();
                    return Ok(Some(match f {
                        Some(f) => Some(host(vm, "Ljava/io/FileOutputStream;", HostState::File(f))),
                        None => Some(V::Ref(0)),
                    }));
                }
                Some(Some(host(
                    vm,
                    "Ljava/io/FileOutputStream;",
                    HostState::Empty,
                )))
            }
            "registerContentObserver" => {
                let uri = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let descendants = i32v(args.get(2).copied().unwrap_or(V::I32(0))) != 0;
                let obs = match args.get(3).copied() {
                    Some(V::Ref(h)) if h != 0 => h,
                    _ => 0,
                };
                if obs != 0 {
                    vm.content_observers.push((uri, obs, descendants));
                }
                Some(None)
            }
            "unregisterContentObserver" => {
                if let Some(&V::Ref(oh)) = args.get(1) {
                    vm.content_observers.retain(|(_, o, _)| *o != oh);
                }
                Some(None)
            }
            "notifyChange" => {
                let uri = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                // notifyChange(uri, observer) — a null observer means the
                // change is not self-initiated.
                let self_change = !matches!(args.get(2).copied(), Some(V::Ref(0)) | None);
                let targets: Vec<u32> = vm
                    .content_observers
                    .iter()
                    .filter(|(u, _, desc)| {
                        u.is_empty()
                            || uri == *u
                            || (*desc && uri.starts_with(u.as_str()))
                            || uri.starts_with(&format!("{u}/"))
                    })
                    .map(|(_, o, _)| *o)
                    .collect();
                for oh in targets {
                    let sc = V::I32(self_change as i32);
                    let _ = vm.call_virtual(oh, "onChange", &[sc]);
                }
                Some(None)
            }
            "isSyncActive"
            | "getSyncAutomatically"
            | "getMasterSyncAutomatically"
            | "getIsSyncable"
            | "validateSyncExtrasBundle"
            | "canPerformSync" => Some(Some(V::I32(0))),
            _ => {
                // applyBatch/notifyChange/register*/cancelSync/… — match
                // the return type rather than assuming void.
                Some(match sig.rsplit(')').next().unwrap_or("V") {
                    "V" => None,
                    "Z" | "B" | "S" | "C" | "I" | "F" => Some(V::I32(0)),
                    "J" | "D" => Some(V::I64(0)),
                    _ => Some(V::Ref(0)),
                })
            }
        }
    } else if desc_is_a(class, "Landroid/content/Loader;") {
        loader_call(vm, name, args)?
    } else if class == "Landroid/app/LoaderManager;" {
        loader_manager_call(vm, name, args)?
    } else if class == "Landroid/content/ContentProvider;"
        || vm.assignable_desc(class, "Landroid/content/ContentProvider;")
    {
        // Guest providers (androidx.startup.InitializationProvider & co.)
        // are dex classes; assignable_desc walks the dex chain to the
        // framework base. `attachInfo` stashes the Context for
        // `getContext` — the real ContentProvider path.
        match name {
            "attachInfo" => {
                if let V::Ref(this) = args[0] {
                    view::set_dialog_ctx(vm, this, args.get(1).copied().unwrap_or(V::Ref(0)));
                }
                Some(None)
            }
            "getContext" => {
                if let V::Ref(this) = args[0] {
                    Some(Some(view::dialog_ctx(vm, this)))
                } else {
                    Some(Some(V::Ref(0)))
                }
            }
            "getContentResolver" => Some(Some(host(
                vm,
                "Landroid/content/ContentResolver;",
                HostState::Empty,
            ))),
            _ => None,
        }
    } else if class == "Landroid/content/res/Resources;" || class.ends_with("Resources;") {
        resources_call(vm, name, args)?
    } else if class == "Landroid/util/Xml;" {
        match name {
            // The parser IS its own AttributeSet — hand back the same
            // handle so attribute reads follow the cursor.
            "asAttributeSet" => Some(Some(args.first().copied().unwrap_or(V::Ref(0)))),
            "newPullParser" => Some(Some(host(
                vm,
                "Landroid/content/res/XmlResourceParser;",
                HostState::Empty,
            ))),
            "newSerializer" => Some(Some(host(
                vm,
                "Lorg/xmlpull/v1/XmlSerializer;",
                HostState::Empty,
            ))),
            "parse" => {
                if let (Some(V::Ref(source)), Some(V::Ref(handler))) =
                    (args.first().copied(), args.get(2).copied())
                {
                    xml::sax_parse(vm, source, handler)?;
                }
                Some(None)
            }
            _ => None,
        }
    } else if class == "Lorg/xmlpull/v1/XmlPullParserFactory;" {
        xml::factory_call(vm, name, args)
    } else if class.starts_with("Ljavax/xml/parsers/")
        || class.starts_with("Ljavax/xml/transform/")
        || class.starts_with("Ljavax/xml/xpath/")
        || class.starts_with("Lorg/xml/sax/")
        || class.starts_with("Lorg/w3c/dom/")
    {
        xml::sax_call(vm, class, name, args)?
    } else if class == "Lorg/xmlpull/v1/XmlSerializer;" {
        xml::serializer_call(vm, name, args)?
    } else if class == "Landroid/content/res/XmlResourceParser;"
        || class == "Lorg/xmlpull/v1/XmlPullParser;"
        || class == "Lorg/xmlpull/v1/XmlPullParserException;"
    {
        xml::pull_call(vm, class, name, sig, args)?
    } else if class == "Landroid/util/DisplayMetrics;"
        || class == "Landroid/content/res/Configuration;"
        || class == "Landroid/content/res/TypedArray;"
        || class == "Landroid/util/TypedValue;"
        || class == "Landroid/content/res/ColorStateList;"
        || class == "Landroid/content/res/AssetManager;"
        || class == "Landroid/content/res/Resources$Theme;"
        || class == "Landroid/os/LocaleList;"
    {
        res_misc(vm, class, name, args)?
    } else if class == "Landroid/os/Handler;" || class.ends_with("Handler;") {
        handler_call(vm, name, args)?
    } else if class == "Landroid/os/HandlerThread;" {
        // One-looper runtime: the thread's looper is the main looper —
        // correct under the single-drain model and keeps Room's
        // background executor wiring live.
        match name {
            "getLooper" => Some(Some(main_looper(vm))),
            "start" | "run" | "quit" | "quitSafely" | "<init>" | "join" | "interrupt" => {
                Some(None)
            }
            "isAlive" => Some(Some(V::I32(1))),
            _ => None,
        }
    } else if class == "Landroid/os/Looper;" {
        looper_call(vm, name, args)?
    } else if class == "Landroid/os/Message;" || class == "Landroid/os/Messenger;" {
        match name {
            "obtain" | "obtainMessage" => {
                // obtain(Handler[, what|Runnable|obj ...]): first Ref is
                // the target handler; a second Ref is the callback
                // Runnable or the `obj` payload.
                let m = host(vm, "Landroid/os/Message;", HostState::Empty);
                if let V::Ref(mh) = m {
                    let refs: Vec<u32> = args
                        .iter()
                        .filter_map(|a| if let V::Ref(h) = a { Some(*h) } else { None })
                        .collect();
                    if let Some(&t) = refs.first() {
                        pseudo_set(vm, mh, P_MSG_TARGET, V::Ref(t));
                    }
                    if let Some(&o) = refs.get(1) {
                        if args.len() == 2 {
                            pseudo_set(vm, mh, P_MSG_CALLBACK, V::Ref(o));
                        } else {
                            pseudo_set(vm, mh, P_MSG_OBJ, V::Ref(o));
                        }
                    }
                    // Int args after the target are what/arg1/arg2.
                    let after_target = args
                        .iter()
                        .position(|a| matches!(a, V::Ref(_)))
                        .map(|i| &args[i + 1..])
                        .unwrap_or(&[]);
                    let mut ints = after_target
                        .iter()
                        .filter(|a| matches!(a, V::I32(_) | V::I64(_)));
                    if let Some(&w) = ints.next() {
                        pseudo_set(vm, mh, P_MSG_WHAT, w);
                    }
                    if let Some(&a1) = ints.next() {
                        pseudo_set(vm, mh, P_MSG_ARG1, a1);
                    }
                    if let Some(&a2) = ints.next() {
                        pseudo_set(vm, mh, P_MSG_ARG2, a2);
                    }
                }
                Some(Some(m))
            }
            "setAsynchronous" => {
                if let (Some(V::Ref(mh)), Some(v)) = (args.first().copied(), args.get(1).copied()) {
                    pseudo_set(vm, mh, P_MSG_ASYNC, v);
                }
                Some(None)
            }
            "isAsynchronous" => Some(Some(match args.first() {
                Some(V::Ref(mh)) => pseudo_get(vm, *mh, P_MSG_ASYNC).unwrap_or(V::I32(0)),
                _ => V::I32(0),
            })),
            "sendToTarget" => {
                if let Some(&V::Ref(mh)) = args.first() {
                    vm.enqueue_runnable(mh, true);
                }
                Some(Some(V::I32(1)))
            }
            "getTarget" => Some(Some(match args.first() {
                Some(&V::Ref(mh)) => pseudo_get(vm, mh, P_MSG_TARGET).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            "getCallback" => Some(Some(match args.first() {
                Some(&V::Ref(mh)) => pseudo_get(vm, mh, P_MSG_CALLBACK).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            "obj" | "getObj" => Some(Some(match args.first() {
                Some(&V::Ref(mh)) => pseudo_get(vm, mh, P_MSG_OBJ).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            "setTarget" => {
                if let (Some(&V::Ref(mh)), Some(&t)) = (args.first(), args.get(1)) {
                    pseudo_set(vm, mh, P_MSG_TARGET, t);
                }
                Some(None)
            }
            "recycle" | "send" | "sendMessage" | "sendMessageDelayed" | "sendEmptyMessage" => {
                Some(if name.starts_with("send") {
                    Some(V::I32(1))
                } else {
                    None
                })
            }
            "getData" | "peekData" | "getMessenger" => Some(Some(V::Ref(0))),
            "getWhen" | "getSendingUid" => Some(Some(V::I64(0))),
            "setData" | "copyFrom" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/widget/Scroller;" || class == "Landroid/widget/OverScroller;" {
        scroller_call(vm, name, sig, args)
    } else if class == "Landroid/widget/EdgeEffect;" {
        edge_effect_call(vm, name, args)
    } else if class == "Landroid/os/SystemClock;" {
        match name {
            "uptimeMillis" | "elapsedRealtime" | "currentThreadTimeMillis" => {
                Some(Some(V::I64(crate::jdk::now_mono_ms())))
            }
            "elapsedRealtimeNanos" | "nanoTime" => Some(Some(V::I64(crate::jdk::now_nanos()))),
            "sleep" => {
                if vm.cur_thread != 0 && vm.cur_thread != vm.main_thread_h {
                    let ms = match args.first().copied().unwrap_or(V::I64(0)) {
                        V::I64(m) => m,
                        V::I32(m) => m as i64,
                        V::F64(m) => m as i64,
                        _ => 0,
                    }
                    .max(0);
                    let deadline = now_ms().saturating_add(ms) as u64;
                    if ms > 0 && crate::jdk::suspend_worker_until(vm, deadline) {
                        return Ok(Some(None));
                    }
                    while (now_ms() as u64) < deadline {
                        // A sleeping worker must not run main-loop callbacks
                        // ahead of their turn (they would inherit the worker
                        // identity). Other workers can make progress while
                        // this Java stack stays blocked at the sleep call.
                        if vm.drain_worker_runnables(16) == 0 {
                            let remain = deadline.saturating_sub(now_ms() as u64);
                            std::thread::sleep(std::time::Duration::from_millis(remain.min(5)));
                        }
                    }
                    return Ok(Some(None));
                }
                Some(None)
            }
            "setCurrentTimeMillis" => Some(None),
            _ => None,
        }
    } else if matches!(
        class,
        "Landroid/view/animation/BaseInterpolator;"
            | "Landroid/view/animation/LinearInterpolator;"
            | "Landroid/view/animation/AccelerateInterpolator;"
            | "Landroid/view/animation/DecelerateInterpolator;"
            | "Landroid/view/animation/OvershootInterpolator;"
            | "Landroid/view/animation/PathInterpolator;"
    ) {
        fn fv(v: Option<&V>) -> f32 {
            v.map(|v| f64v(*v) as f32).unwrap_or(0.0)
        }
        if name == "<init>" {
            if let Some(&V::Ref(this)) = args.first() {
                let vals = match class {
                    "Landroid/view/animation/AccelerateInterpolator;"
                    | "Landroid/view/animation/DecelerateInterpolator;"
                    | "Landroid/view/animation/OvershootInterpolator;" => {
                        [fv(args.get(1)), 0.0, 0.0, 0.0]
                    }
                    "Landroid/view/animation/PathInterpolator;" => {
                        if args.len() == 3 {
                            let qx = fv(args.get(1));
                            let qy = fv(args.get(2));
                            [
                                2.0 * qx / 3.0,
                                2.0 * qy / 3.0,
                                (qx + 1.0) / 3.0,
                                (qy + 1.0) / 3.0,
                            ]
                        } else {
                            [
                                fv(args.get(1)),
                                fv(args.get(2)),
                                fv(args.get(3)),
                                fv(args.get(4)),
                            ]
                        }
                    }
                    _ => [0.0; 4],
                };
                for (key, v) in [
                    (P_INTERP_A, vals[0]),
                    (P_INTERP_B, vals[1]),
                    (P_INTERP_C, vals[2]),
                    (P_INTERP_D, vals[3]),
                ] {
                    pseudo_set(vm, this, key, V::F32(v));
                }
            }
            Some(None)
        } else if name == "getInterpolation" {
            let input = fv(args.get(1)).clamp(0.0, 1.0);
            let out = match class {
                "Landroid/view/animation/AccelerateInterpolator;" => {
                    let factor = match args.first() {
                        Some(&V::Ref(this)) => {
                            f64v(pseudo_get(vm, this, P_INTERP_A).unwrap_or(V::F32(1.0))) as f32
                        }
                        _ => 1.0,
                    };
                    input.powf(if factor == 0.0 { 2.0 } else { 2.0 * factor })
                }
                "Landroid/view/animation/DecelerateInterpolator;" => {
                    let factor = match args.first() {
                        Some(&V::Ref(this)) => {
                            f64v(pseudo_get(vm, this, P_INTERP_A).unwrap_or(V::F32(1.0))) as f32
                        }
                        _ => 1.0,
                    };
                    let factor = if factor == 0.0 { 1.0 } else { factor };
                    1.0 - (1.0 - input).powf(2.0 * factor)
                }
                "Landroid/view/animation/OvershootInterpolator;" => {
                    let tension = match args.first() {
                        Some(&V::Ref(this)) => {
                            let t = f64v(pseudo_get(vm, this, P_INTERP_A).unwrap_or(V::F32(2.0)))
                                as f32;
                            if t == 0.0 {
                                2.0
                            } else {
                                t
                            }
                        }
                        _ => 2.0,
                    };
                    let t = input - 1.0;
                    t * t * ((tension + 1.0) * t + tension) + 1.0
                }
                "Landroid/view/animation/PathInterpolator;" => {
                    let (x1, y1, x2, y2) = match args.first() {
                        Some(&V::Ref(this)) => (
                            f64v(pseudo_get(vm, this, P_INTERP_A).unwrap_or(V::F32(0.0))) as f32,
                            f64v(pseudo_get(vm, this, P_INTERP_B).unwrap_or(V::F32(0.0))) as f32,
                            f64v(pseudo_get(vm, this, P_INTERP_C).unwrap_or(V::F32(1.0))) as f32,
                            f64v(pseudo_get(vm, this, P_INTERP_D).unwrap_or(V::F32(1.0))) as f32,
                        ),
                        _ => (0.0, 0.0, 1.0, 1.0),
                    };
                    let bez = |t: f32, a: f32, b: f32| {
                        let u = 1.0 - t;
                        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
                    };
                    let mut lo = 0.0f32;
                    let mut hi = 1.0f32;
                    let mut t = input;
                    for _ in 0..24 {
                        t = (lo + hi) * 0.5;
                        if bez(t, x1, x2) < input {
                            lo = t;
                        } else {
                            hi = t;
                        }
                    }
                    bez(t, y1, y2)
                }
                _ => input,
            };
            Some(Some(V::F32(out)))
        } else {
            Some(None)
        }
    } else if class == "Landroid/view/animation/Animation;"
        || class.ends_with("animation/AlphaAnimation;")
        || class.ends_with("animation/RotateAnimation;")
        || class.ends_with("animation/ScaleAnimation;")
        || class.ends_with("animation/TranslateAnimation;")
        || class.ends_with("animation/AnimationSet;")
    {
        // Legacy view animations are cosmetic in the host model — the
        // fluent configuration surface is absorbed so callers keep their
        // setup paths, and reads answer contract defaults.
        match name {
            "<init>" | "setDuration" | "setStartOffset" | "setRepeatMode"
            | "setRepeatCount" | "setFillAfter" | "setFillBefore" | "setFillEnabled"
            | "setZAdjustment" | "setDetachWallpaper" | "setInterpolator"
            | "setAnimationListener" | "setStartTime" | "restrictDuration" => Some(None),
            "start" | "cancel" | "reset" | "startNow" => Some(None),
            "getDuration" | "getStartOffset" | "getStartTime" => Some(Some(V::I64(0))),
            "getRepeatCount" | "getRepeatMode" | "getZAdjustment" => Some(Some(V::I32(0))),
            "hasStarted" | "hasEnded" | "isFillEnabled" | "isInitialized" => {
                Some(Some(V::I32(0)))
            }
            "hasFillAfter" | "hasFillBefore" => Some(Some(V::I32(0))),
            "isCancelled" => Some(Some(V::I32(0))),
            "getInterpolator" | "getAnimationListener" => Some(Some(V::Ref(0))),
            "hasEndedToken" => Some(Some(V::I32(0))),
            _ => None,
        }
    } else if class == "Landroid/view/animation/AnimationUtils;" {
        match name {
            "currentAnimationTimeMillis" => Some(Some(V::I64(crate::jdk::now_mono_ms()))),
            // The resource id is usually a framework interpolator
            // (android.R.interpolator.*) with no XML in the apk to parse;
            // returning null breaks animation setup paths outright, so
            // hand out a linear curve — visually close for the short
            // menu/popup animations these calls drive.
            "loadInterpolator" => Some(Some(host(
                vm,
                "Landroid/view/animation/LinearInterpolator;",
                HostState::Empty,
            ))),
            _ => None,
        }
    } else if class == "Landroid/os/Process;" {
        match name {
            "myPid" | "myTid" | "myUid" | "myUserHandle" => {
                Some(Some(V::I32(if name.contains("Uid") { 1000 } else { 1 })))
            }
            "getThreadPriority" => Some(Some(V::I32(0))),
            "setThreadPriority" | "killProcess" | "sendSignal" => Some(None),
            "getElapsedCpuTime"
            | "getStartElapsedRealtime"
            | "getStartRequestedElapsedRealtime"
            | "getStartUptimeMillis"
            | "getFreeMemory"
            | "getTotalMemory" => Some(Some(V::I64(0))),
            "is64Bit" | "isApplicationUid" | "supportsProcesses" | "isSdkSandbox"
            | "isIsolated" => Some(Some(V::I32((name == "is64Bit") as i32))),
            _ => None,
        }
    } else if class.starts_with("Landroid/os/StrictMode$") {
        // ThreadPolicy/VmPolicy and their Builders: builder mutators
        // return the builder; build() mints the matching policy.
        match name {
            "build" => Some(Some(host(
                vm,
                if class.contains("VmPolicy") {
                    "Landroid/os/StrictMode$VmPolicy;"
                } else {
                    "Landroid/os/StrictMode$ThreadPolicy;"
                },
                HostState::Empty,
            ))),
            "toString" | "hashCode" => {
                if name == "hashCode" {
                    Some(Some(V::I32(0)))
                } else {
                    Some(Some(jstr(vm, class)))
                }
            }
            "<init>" => Some(None),
            _ => Some(Some(args[0])),
        }
    } else if class == "Landroid/os/Trace;"
        || class == "Landroid/os/StrictMode;"
        || class == "Landroid/os/Debug;"
    {
        match name {
            "beginSection" | "endSection" | "beginAsyncSection" | "endAsyncSection"
            | "setCounter" | "enableAppTracing" | "isEnabled" => {
                if name == "isEnabled" {
                    Some(Some(V::I32(0)))
                } else {
                    Some(None)
                }
            }
            "allowThreadDiskWrites" | "allowThreadDiskReads" | "getThreadPolicy" => Some(Some(
                host(vm, "Landroid/os/StrictMode$ThreadPolicy;", HostState::Empty),
            )),
            "getVmPolicy" | "build" => Some(Some(host(
                vm,
                "Landroid/os/StrictMode$VmPolicy;",
                HostState::Empty,
            ))),
            "detectAll"
            | "penaltyLog"
            | "penaltyDeath"
            | "setVmPolicy"
            | "setThreadPolicy"
            | "noteSlowCall"
            | "noteUntaggedSocket"
            | "noteDiskRead"
            | "noteDiskWrite"
            | "getInstanceCount"
            | "getGlobalAllocSize"
            | "getGlobalAllocCount"
            | "getNativeHeapAllocatedSize"
            | "getNativeHeapSize"
            | "getNativeHeapFreeSize"
            | "getPss"
            | "getMemoryInfo" => {
                if name.ends_with("Size")
                    || name.ends_with("Pss")
                    || name.ends_with("Count")
                    || name.ends_with("Info")
                {
                    Some(Some(V::I64(0)))
                } else {
                    Some(None)
                }
            }
            "dumpHeap" | "waitingForDebugger" | "isDebuggerConnected" => Some(Some(V::I32(0))),
            _ => Some(None),
        }
    } else if class == "Landroid/os/Environment;" {
        match name {
            // The guest sandbox's shared storage: real File I/O maps
            // absolute guest paths under vm.guest_root, so report the
            // canonical emulated path.
            "getExternalStorageDirectory" | "getStorageDirectory" => Some(Some(host(
                vm,
                "Ljava/io/File;",
                HostState::Path("/storage/emulated/0".into()),
            ))),
            "getExternalStoragePublicDirectory" => {
                // e.g. Environment.DIRECTORY_DCIM → /storage/emulated/0/DCIM.
                // Static method: the directory name is the first arg.
                let dir = sv(vm, *args.first().unwrap_or(&V::Ref(0))).unwrap_or_default();
                Some(Some(host(
                    vm,
                    "Ljava/io/File;",
                    HostState::Path(format!("/storage/emulated/0/{dir}")),
                )))
            }
            "getExternalStorageState" | "getStorageState" | "getExternalStorageStateLegacy" => {
                Some(Some(jstr(vm, "mounted")))
            }
            "getDataDirectory" => Some(Some(host(
                vm,
                "Ljava/io/File;",
                HostState::Path("/data".into()),
            ))),
            "getRootDirectory" => Some(Some(host(
                vm,
                "Ljava/io/File;",
                HostState::Path("/system".into()),
            ))),
            "getDownloadCacheDirectory" => Some(Some(host(
                vm,
                "Ljava/io/File;",
                HostState::Path("/cache".into()),
            ))),
            "isExternalStorageRemovable" | "isExternalStorageEmulated" => Some(Some(V::I32(1))),
            // Modern scoped-storage apps are not legacy external-storage
            // consumers. Glide probes this while sizing its disk cache;
            // leaving it unsupported makes every image load unwind.
            "isExternalStorageLegacy" => Some(Some(V::I32(0))),
            // Ovelo already exposes the emulated shared storage tree;
            // report the all-files capability so Fossify apps do not
            // route users to an unimplemented system permission screen.
            "isExternalStorageManager" => Some(Some(V::I32(1))),
            _ => Some(None),
        }
    } else if class == "Landroid/system/Os;" {
        // android.system Os — POSIX-ish surface; the runtime is
        // single-process, so ids are constants and most calls have
        // libcore fallbacks that never reach here.
        match name {
            // Environment lookups: no guest-visible variables are set on a
            // desktop host, so null is the contract-correct answer for every
            // name; setenv is absorbed — the process environment is not a
            // guest-observable surface here.
            "getenv" => Some(Some(V::Ref(0))),
            "setenv" => Some(None),
            "gettid" | "getpid" | "getuid" | "geteuid" | "getgid" | "getegid" => {
                Some(Some(V::I32(1)))
            }
            // read/poll on real host fds: pipes created by the guest's
            // native libraries are genuine host fds whose int the java
            // FileDescriptor carries verbatim. Material Files shovels
            // its enumeration results through such a pipe — with these
            // stubbed the reader spun forever (98k+ iterations) and the
            // listing never completed. poll-before-read keeps the shared
            // runtime thread from blocking on an empty pipe.
            // Real fd positioning — asset/file readers seek through
            // this; a stub zero corrupts offset-based reads.
            "lseek" => {
                let fd = os_fd_of(vm, args.first().copied());
                // Static method: args are (fd, offset, whence).
                let off = match args.get(1).copied() {
                    Some(V::I64(o)) => o,
                    Some(v) => i32v(v) as i64,
                    None => 0,
                };
                let whence = args.get(2).copied().map(i32v).unwrap_or(0);
                if fd < 0 {
                    return Ok(Some(Some(V::I64(-1))));
                }
                let pos = unsafe { libc_lseek(fd, off, whence) };
                Some(Some(V::I64(pos)))
            }
            "read" => {
                let fd = os_fd_of(vm, args.first().copied());
                let (bufh, off, len) = (
                    args.get(1).copied(),
                    args.get(2).copied().map(i32v).unwrap_or(0),
                    args.get(3).copied().map(i32v).unwrap_or(0),
                );
                if fd < 0 || len <= 0 {
                    return Ok(Some(Some(V::I32(0))));
                }
                // A blocking wait here blocks the cooperative main
                // thread itself — worker threads cannot truly block in
                // this scheduler — so probe with a zero timeout and fail
                // fast. Guest executors already retry or park on their
                // own; the pipe fds are non-blocking (sh_pipe2 honours
                // the Linux flags), so a ready probe means the real
                // read below cannot block either.
                let ready = unsafe {
                    let mut pfd = OsPollFd {
                        fd,
                        events: OS_POLLIN,
                        revents: 0,
                    };
                    // POLLHUP must count as readable: once the writer
                    // closes a pipe the drained read end reports HUP
                    // without IN, and gating on POLLIN alone turned EOF
                    // into an endless -1 retry — the reader never saw
                    // the terminating 0 (Material Files' enumeration
                    // pipe spun forever). The probe must not wait though:
                    // a blocking poll timeout burns the cooperative main
                    // thread itself, and the pipe fds are non-blocking
                    // (sh_pipe2 honours the Linux flags), so a ready
                    // probe means the read below cannot block either.
                    poll(&mut pfd as *mut OsPollFd as *mut c_void, 1, 0) > 0
                        && pfd.revents & (OS_POLLIN | OS_POLLHUP) != 0
                };
                if !ready {
                    if crate::dbg_flag("OVELO_OSDBG") {
                        eprintln!("[osdbg] read fd={fd} not-ready -> -1");
                    }
                    return Ok(Some(Some(V::I32(-1))));
                }
                if crate::dbg_flag("OVELO_OSDBG") {
                    eprintln!("[osdbg] read fd={fd} len={len}");
                }
                let mut tmp = vec![0u8; len as usize];
                let n = unsafe { read(fd, tmp.as_mut_ptr() as *mut c_void, len as usize) };
                if n <= 0 {
                    return Ok(Some(Some(V::I32(if n == 0 { 0 } else { -1 }))));
                }
                if let Some(V::Ref(ah)) = bufh {
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
                        for (i, b) in tmp[..n as usize].iter().enumerate() {
                            let idx = off as usize + i;
                            if idx < data.len() {
                                data[idx] = V::I32(*b as i32);
                            }
                        }
                    }
                }
                Some(Some(V::I32(n as i32)))
            }
            "poll" => {
                // poll(StructPollfd[] fds, nfds, timeoutMs): callers check
                // each fd's revents after the call — answering "ready"
                // without writing revents back makes every consumer retry
                // forever (Material Files burned the entire cooperative
                // scheduler in exactly that loop, starving even the vsync
                // cadence). Poll the real host fds and write revents into
                // the guest structs.
                // Static method: no receiver in args. The android.system
                // surface has two overloads — poll(fds, nfds, timeout) and
                // the StructPollfd convenience poll(fds, timeout) — so the
                // fd count falls back to the array length when only two
                // arguments arrive.
                let arrv = args.first().copied();
                let arr_len = match arrv {
                    Some(V::Ref(ah)) => match vm.heap.get(ah) {
                        Some(Obj::Array { data, .. }) => data.len(),
                        _ => 0,
                    },
                    _ => 0,
                };
                let (nfds, timeout) = if args.len() >= 3 {
                    (
                        args.get(1).copied().map(i32v).unwrap_or(0).max(0) as usize,
                        args.get(2).copied().map(i32v).unwrap_or(0),
                    )
                } else {
                    (arr_len, args.get(1).copied().map(i32v).unwrap_or(0))
                };
                let guest_timeout = timeout;
                let timeout = if timeout < 0 { 0 } else { timeout.min(250) };
                let mut pfds: Vec<OsPollFd> = Vec::new();
                let mut objs: Vec<u32> = Vec::new();
                if let Some(V::Ref(ah)) = arrv {
                    let items: Vec<V> = match vm.heap.get(ah) {
                        Some(Obj::Array { data, .. }) => data.clone(),
                        _ => Vec::new(),
                    };
                    for item in items.iter().take(nfds.min(64)) {
                        let oh = match item {
                            V::Ref(h) => *h,
                            _ => 0,
                        };
                        objs.push(oh);
                        // StructPollfd.fd is a FileDescriptor object —
                        // the raw int lives inside that, not on the struct.
                        let fdobj = guest_field_ref(vm, oh, "fd");
                        let fd = os_fd_of(vm, fdobj);
                        if crate::dbg_flag("OVELO_OSDBG") && fd <= 0 {
                            let cls = class_of(vm, V::Ref(oh));
                            let inner = fdobj.map(|v| match v {
                                V::Ref(x) if x != 0 => class_of(vm, V::Ref(x)),
                                _ => format!("{v:?}"),
                            });
                            let keys: Vec<String> = match vm.heap.get(oh) {
                                Some(Obj::Instance { fields, .. }) => fields
                                    .iter()
                                    .map(|(k, v)| format!("{k:#x}={v:?}"))
                                    .collect(),
                                _ => Vec::new(),
                            };
                            let resolved = guest_field_key(vm, &cls, "fd");
                            eprintln!(
                                "[osdbg] pollfd obj={oh} cls={cls} fdobj={inner:?} key={resolved:#x?} keys={keys:?}"
                            );
                        }
                        // events field: poll what the guest asked for when
                        // readable, defaulting to POLLIN.
                        let events = guest_ifield(vm, oh, "events")
                            .unwrap_or(OS_POLLIN as i32) as i16;
                        // A negative fd makes the host poll skip the
                        // entry with revents=0 — cleaner than clamping
                        // to stdin, which reports phantom readiness.
                        pfds.push(OsPollFd { fd, events, revents: 0 });
                    }
                }
                let n = if pfds.is_empty() {
                    0
                } else {
                    unsafe { poll(pfds.as_mut_ptr() as *mut c_void, pfds.len() as u32, timeout) }
                };
                let mut ready = 0i32;
                for (i, pfd) in pfds.iter().enumerate() {
                    if pfd.revents != 0 {
                        ready += 1;
                    }
                    if let Some(oh) = objs.get(i).copied() {
                        set_guest_ifield(vm, oh, "revents", V::I32(pfd.revents as i32));
                    }
                }
                let _ = n;
                if crate::dbg_flag("OVELO_OSDBG") {
                    let desc: Vec<String> = pfds
                        .iter()
                        .map(|p| format!("fd{}:r{:x}", p.fd, p.revents))
                        .collect();
                    eprintln!(
                        "[osdbg] poll nfds={nfds} timeout={timeout} ready={ready} {desc:?}"
                    );
                }
                // A blocking poll (negative or positive timeout) with
                // nothing ready must not answer instantly — the caller
                // re-polls in a hot loop and monopolises the cooperative
                // scheduler. On a real device the thread would block in
                // the kernel; here the worker parks for a slice of its
                // wait instead. Wakeup is deadline-driven rather than
                // fd-driven — a slice cap keeps latency bounded while
                // taking the parker off the run queue entirely.
                if ready == 0 && guest_timeout != 0 && vm.cur_runnable != 0 {
                    let wait_ms = if guest_timeout < 0 {
                        250
                    } else {
                        (guest_timeout as u64).min(250)
                    };
                    let due = (now_ms() as u64).saturating_add(wait_ms);
                    vm.sleep_until.insert(vm.cur_runnable, due);
                    vm.park_waiters.insert(vm.cur_runnable);
                    return Err(crate::E::Vm(crate::err("ovelo.park@android")));
                }
                Some(Some(V::I32(ready)))
            }
            "write" => {
                let fd = os_fd_of(vm, args.first().copied());
                let (bufh, off, len) = (
                    args.get(1).copied(),
                    args.get(2).copied().map(i32v).unwrap_or(0),
                    args.get(3).copied().map(i32v).unwrap_or(0),
                );
                if fd < 0 || len <= 0 {
                    return Ok(Some(Some(V::I32(0))));
                }
                let mut tmp = Vec::with_capacity(len as usize);
                if let Some(V::Ref(ah)) = bufh {
                    if let Some(Obj::Array { data, .. }) = vm.heap.get(ah) {
                        for i in 0..len as usize {
                            let idx = off as usize + i;
                            tmp.push(match data.get(idx) {
                                Some(v) => i32v(*v) as u8,
                                None => 0,
                            });
                        }
                    }
                }
                let n = unsafe { write(fd, tmp.as_ptr() as *const c_void, tmp.len()) };
                Some(Some(V::I32(if n < 0 { -1 } else { n as i32 })))
            }
            "close" => {
                let fd = os_fd_of(vm, args.first().copied());
                if fd >= 2 {
                    unsafe { close(fd) };
                }
                Some(None)
            }
            "socketpair" => {
                // socketpair(domain, type, protocol, fd1, fd2): genuine host
                // socketpair so read/write/poll operate on real kernel
                // objects — LocalSocket-based in-process IPC (Material
                // Files' root service probe) depends on it.
                let mut fds = [0i32; 2];
                let rc = unsafe { libc_socketpair(1, i32v(args.get(1).copied().unwrap_or(V::I32(1))), 0, fds.as_mut_ptr()) };
                if rc == 0 {
                    for (i, argidx) in [(0usize, 3usize), (1, 4)] {
                        if let Some(V::Ref(dh)) = args.get(argidx).copied() {
                            pseudo_set(vm, dh, P_META, V::I32(fds[i]));
                        }
                    }
                }
                Some(None)
            }
            "pipe" | "pipe2" => {
                // Real host pipe: the guest's syscall/executor machinery
                // moves requests and responses through it, and the fd ints
                // must be genuine so poll/read/write operate on the same
                // kernel objects. Stubbed, this silently broke the entire
                // pipe infrastructure — FileDescriptors carried no real fd
                // and poll loops waited on data that could never exist.
                let mut fds = [0i32; 2];
                let rc = unsafe { libc_pipe(fds.as_mut_ptr()) };
                if crate::dbg_flag("OVELO_OSDBG") {
                    eprintln!("[osdbg] pipe -> rc={rc} fds={fds:?}");
                }
                let elem = "Ljava/io/FileDescriptor;";
                let arrv = if rc == 0 {
                    let mut items = Vec::new();
                    for fd in fds {
                        let d = host(vm, "Ljava/io/FileDescriptor;", HostState::Empty);
                        if let V::Ref(dh) = d {
                            pseudo_set(vm, dh, P_META, V::I32(fd));
                        }
                        items.push(d);
                    }
                    arr(vm, elem, items)
                } else {
                    arr(vm, elem, vec![])
                };
                // pipe() returns the array; pipe2 writes into the caller's
                // output array argument and returns void-ish.
                if name == "pipe" {
                    Some(Some(arrv))
                } else {
                    if let (Some(V::Ref(out)), Some(V::Ref(src))) =
                        (args.first().copied(), Some(arrv))
                    {
                        let srcd: Vec<V> = match vm.heap.get(src) {
                            Some(Obj::Array { data, .. }) => data.clone(),
                            _ => Vec::new(),
                        };
                        if let Some(Obj::Array { data: dst, .. }) = vm.heap.get_mut(out) {
                            for (i, v) in srcd.into_iter().enumerate() {
                                if i < dst.len() {
                                    dst[i] = v;
                                }
                            }
                        }
                    }
                    Some(Some(V::I32(rc)))
                }
            }
            _ => None,
        }
    } else if class == "Landroid/system/OsConstants;" {
        // Mode-bit predicates — asm-generic values, no per-version drift.
        let bits = |m: i32| -> (i32, i32) { (m & 0o170000, m) };
        match name {
            "S_ISREG" | "S_ISDIR" | "S_ISLNK" | "S_ISCHR" | "S_ISBLK" | "S_ISFIFO" | "S_ISSOCK" => {
                let m = match args.first() {
                    Some(V::I32(m)) => *m,
                    _ => 0,
                };
                let (fmt, _) = bits(m);
                let want = match name {
                    "S_ISREG" => 0o100000,
                    "S_ISDIR" => 0o040000,
                    "S_ISLNK" => 0o120000,
                    "S_ISCHR" => 0o020000,
                    "S_ISBLK" => 0o060000,
                    "S_ISFIFO" => 0o010000,
                    _ => 0o140000,
                };
                Some(Some(V::I32((fmt == want) as i32)))
            }
            _ => Some(None),
        }
    } else if class == "Landroid/os/storage/StorageManager;" {
        match name {
            // The guest sandbox exposes exactly one volume: the primary
            // emulated shared storage tree. Apps enumerate it through
            // the (hidden on newer APIs) volume list — Material Files
            // crashes when no primary volume shows up.
            "getStorageVolumes" | "getVolumeList" => {
                let vol = host(vm, "Landroid/os/storage/StorageVolume;", HostState::Empty);
                Some(Some(host(
                    vm,
                    "Ljava/util/ArrayList;",
                    HostState::List(vec![vol]),
                )))
            }
            "getPrimaryStorageVolume" => Some(Some(host(
                vm,
                "Landroid/os/storage/StorageVolume;",
                HostState::Empty,
            ))),
            // Per-file lookup — the sandbox has exactly one volume and every
            // guest path lives inside it, so this is the primary volume for
            // any argument (null on real android only for unmounted paths).
            "getStorageVolume" => Some(Some(host(
                vm,
                "Landroid/os/storage/StorageVolume;",
                HostState::Empty,
            ))),
            _ => Some(None),
        }
    } else if class == "Landroid/os/storage/StorageVolume;" {
        match name {
            // Hidden pre-R accessors that Material Files reaches
            // reflectively — keep them exact so `Method.invoke` resolves.
            "getPath" => Some(Some(jstr(vm, "/storage/emulated/0"))),
            "getPathFile" | "getDirectory" => Some(Some(host(
                vm,
                "Ljava/io/File;",
                HostState::Path("/storage/emulated/0".into()),
            ))),
            "isPrimary" => Some(Some(V::I32(1))),
            "isRemovable" => Some(Some(V::I32(0))),
            "isEmulated" => Some(Some(V::I32(1))),
            "getState" => Some(Some(jstr(vm, "mounted"))),
            "getDescription" => Some(Some(jstr(vm, "Internal storage"))),
            // The primary volume has no UUID on Android (null).
            "getUuid" => Some(Some(V::Ref(0))),
            "getMediaStoreVolumeName" => Some(Some(jstr(vm, "external_primary"))),
            _ => Some(None),
        }
    } else if desc_is_a(class, "Landroid/os/AsyncTask;")
        || vm.assignable_desc(class, "Landroid/os/AsyncTask;")
    {
        match name {
            "execute" | "executeOnExecutor" => {
                if crate::dbg_flag("OVELO_ASYNCDDBG") {
                    eprintln!("[asyncdbg] execute class={class} args={}", args.len());
                }
                let this = match args.first() {
                    Some(V::Ref(h)) if *h != 0 => *h,
                    _ => return Ok(Some(Some(args[0]))),
                };
                let params = if name == "executeOnExecutor" {
                    args.get(2).copied()
                } else {
                    args.get(1).copied()
                }
                .unwrap_or(V::Ref(0));
                let _ = vm.call_virtual_rt(this, "onPreExecute", &[])?;
                if async_task_cancelled(vm, this) {
                    call_async_task_cancelled(vm, this, V::Ref(0))?;
                } else {
                    let task = vm.alloc_host("Ljava/lang/Runnable;", HostState::Empty);
                    pseudo_set(vm, task, P_ASYNC_TASK, V::Ref(this));
                    pseudo_set(vm, task, P_ASYNC_PARAMS, params);
                    vm.enqueue_runnable(task, false);
                }
                Some(Some(args[0]))
            }
            "cancel" => {
                if let Some(V::Ref(this)) = args.first().copied() {
                    pseudo_set(vm, this, P_TASK_CANCELLED, V::I32(1));
                }
                Some(Some(V::I32(1)))
            }
            "isCancelled" => {
                let cancelled = match args.first().copied() {
                    Some(V::Ref(this)) => async_task_cancelled(vm, this),
                    _ => false,
                };
                Some(Some(V::I32(cancelled as i32)))
            }
            "getStatus" => Some(Some(V::Ref(0))),
            "get" => Some(Some(V::Ref(0))),
            // AsyncTask's lifecycle callbacks are empty extension points in
            // the platform base class; direct super calls and un-overridden
            // virtual dispatch must be handled no-ops rather than stubs.
            "onPreExecute" | "onPostExecute" => Some(None),
            _ => None,
        }
    } else if class.ends_with("ParcelFileDescriptor;")
        || class == "Landroid/content/res/AssetFileDescriptor;"
    {
        match name {
            "<init>" if class == "Landroid/content/res/AssetFileDescriptor;" => {
                let (bytes, start, len) = match args.get(1).copied() {
                    Some(V::Ref(fd)) => match vm.heap.get(fd) {
                        Some(Obj::Host {
                            state: HostState::Bytes(b, _),
                            ..
                        }) => (
                            b.clone(),
                            i64v(args.get(2).copied().unwrap_or(V::I64(0))).max(0) as usize,
                            i64v(args.get(3).copied().unwrap_or(V::I64(-1))),
                        ),
                        _ => (std::rc::Rc::new(vec![]), 0, -1),
                    },
                    _ => (std::rc::Rc::new(vec![]), 0, -1),
                };
                let mut slice: Vec<u8> = bytes.iter().skip(start).copied().collect();
                if len >= 0 {
                    slice.truncate(len as usize);
                }
                if let Some(V::Ref(this)) = args.first().copied() {
                    if let Some(Obj::Host {
                        state: st @ HostState::Empty,
                        ..
                    }) = vm.heap.get_mut(this)
                    {
                        *st = HostState::Bytes(std::rc::Rc::new(slice), 0);
                    }
                }
                Some(None)
            }
            "createInputStream" if class == "Landroid/content/res/AssetFileDescriptor;" => {
                let bytes = match args.first().copied() {
                    Some(V::Ref(h)) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Bytes(b, _),
                            ..
                        }) => b.clone(),
                        Some(Obj::Host {
                            state: HostState::Path(p),
                            ..
                        }) => {
                            std::rc::Rc::new(std::fs::read(io::fspath(vm, p)).unwrap_or_default())
                        }
                        _ => std::rc::Rc::new(vec![]),
                    },
                    _ => std::rc::Rc::new(vec![]),
                };
                Some(Some(host(
                    vm,
                    "Ljava/io/FileInputStream;",
                    HostState::Bytes(bytes, 0),
                )))
            }
            "open" => {
                let path = match args.first().copied() {
                    Some(V::Ref(h)) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Path(p),
                            ..
                        }) => Some(p.clone()),
                        _ => None,
                    },
                    _ => None,
                };
                let bytes = path
                    .and_then(|p| std::fs::read(io::fspath(vm, &p)).ok())
                    .unwrap_or_default();
                Some(Some(host(
                    vm,
                    "Landroid/os/ParcelFileDescriptor;",
                    HostState::Bytes(std::rc::Rc::new(bytes), 0),
                )))
            }
            "getFileDescriptor" => {
                let state = match args.first().copied() {
                    Some(V::Ref(h)) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Bytes(b, p),
                            ..
                        }) => HostState::Bytes(b.clone(), *p),
                        Some(Obj::Host {
                            state: HostState::Path(p),
                            ..
                        }) => HostState::Path(p.clone()),
                        _ => HostState::Bytes(std::rc::Rc::new(vec![]), 0),
                    },
                    _ => HostState::Bytes(std::rc::Rc::new(vec![]), 0),
                };
                let out = host(vm, "Ljava/io/FileDescriptor;", state);
                if let (V::Ref(src), V::Ref(dst)) =
                    (args.first().copied().unwrap_or(V::Ref(0)), out)
                {
                    if let Some(flags) = pseudo_get(vm, src, P_FLAGS) {
                        pseudo_set(vm, dst, P_FLAGS, flags);
                    }
                }
                Some(Some(out))
            }
            "getStatSize" | "getLength" | "getDeclaredLength" => {
                let n = match args.first().copied() {
                    Some(V::Ref(h)) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Bytes(b, _),
                            ..
                        }) => b.len() as i64,
                        Some(Obj::Host {
                            state: HostState::Path(p),
                            ..
                        }) => std::fs::metadata(io::fspath(vm, p))
                            .map(|m| m.len() as i64)
                            .unwrap_or(0),
                        _ => 0,
                    },
                    _ => 0,
                };
                Some(Some(V::I64(n)))
            }
            "getParcelFileDescriptor" => {
                // AssetFileDescriptor carries an inner ParcelFileDescriptor
                // over the same bytes — minting a correctly-typed host keeps
                // later `check-cast ParcelFileDescriptor` honest.
                let st = match args.first().copied() {
                    Some(V::Ref(h)) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Bytes(b, p),
                            ..
                        }) => HostState::Bytes(b.clone(), *p),
                        Some(Obj::Host {
                            state: HostState::Path(p),
                            ..
                        }) => HostState::Path(p.clone()),
                        _ => HostState::Empty,
                    },
                    _ => HostState::Empty,
                };
                let out = host(vm, "Landroid/os/ParcelFileDescriptor;", st);
                if let (V::Ref(src), V::Ref(dst)) =
                    (args.first().copied().unwrap_or(V::Ref(0)), out)
                {
                    if let Some(flags) = pseudo_get(vm, src, P_FLAGS) {
                        pseudo_set(vm, dst, P_FLAGS, flags);
                    }
                }
                Some(Some(out))
            }
            "close" | "detachFd" | "dup" | "canDetectErrors" => match name {
                "canDetectErrors" => Some(Some(V::I32(0))),
                "dup" => Some(Some(args[0])),
                _ => Some(None),
            },
            _ => None,
        }
    } else if class == "Landroid/os/Binder;"
        || class == "Landroid/os/Parcel;"
        || class == "Landroid/os/IBinder;"
    {
        match name {
            "getCallingUid" | "getCallingPid" | "getCallingUserHandle" => Some(Some(V::I32(1000))),
            // Parcel is an in-process value tape: the runtime never
            // marshals across a real binder boundary, and fragment/args
            // round-trips are symmetric write/read sequences within one
            // process — a simple ordered tape reproduces them exactly.
            // Before this every write was dropped and every read answered
            // zero, so parcelled fragment arguments came back empty.
            "obtain" if class == "Landroid/os/Parcel;" => Some(Some(host(
                vm,
                "Landroid/os/Parcel;",
                HostState::List(vec![]),
            ))),
            "clearCallingIdentity" | "restoreCallingIdentity" | "obtain" => Some(Some(V::I64(0))),
            "flushPendingCommands" | "isBinderAlive" | "pingBinder" => Some(Some(V::I32(1))),
            "writeInt" | "writeLong" | "writeString" | "writeByte" | "writeFloat"
            | "writeDouble" | "writeByteArray" | "writeValue" | "writeStrongBinder"
            | "writeParcelable" | "writeBundle" | "writeStringArray" | "writeIntArray"
            | "writeBoolean" | "writeList" | "writeArray" | "writeSerializable"
            | "writeTypedObject" | "writeTypedList" | "writeStringList"
            | "writeParcelableList" | "writeMap" | "writeSparseArray" | "writeCharSequence"
            | "writeCharSequenceArray" | "writeString8" | "writeDoubleArray"
            | "writeLongArray" | "writeFloatArray" | "writeCharArray" | "writeBooleanArray"
                if class == "Landroid/os/Parcel;" =>
            {
                let h = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let v = args.get(1).copied().unwrap_or(V::Ref(0));
                if let Some(Obj::Host {
                    state: HostState::List(tape),
                    ..
                }) = vm.heap.get_mut(h)
                {
                    tape.push(v);
                }
                Some(None)
            }
            "readInt" | "readLong" | "readString" | "readByte" | "readFloat" | "readDouble"
            | "readByteArray" | "readValue" | "readStrongBinder" | "readParcelable"
            | "readBundle" | "readBoolean" | "readList" | "readArray" | "readSerializable"
            | "readTypedObject" | "readString8" | "readCharSequence"
                if class == "Landroid/os/Parcel;" =>
            {
                let h = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let pos = pseudo_get(vm, h, P_META).map(i32v).unwrap_or(0) as usize;
                let v = match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::List(tape),
                        ..
                    }) => tape.get(pos).copied().unwrap_or(V::Ref(0)),
                    _ => V::Ref(0),
                };
                pseudo_set(vm, h, P_META, V::I32((pos + 1) as i32));
                Some(Some(v))
            }
            "setDataPosition" if class == "Landroid/os/Parcel;" => {
                // Rewind/seek the tape cursor — the standard round-trip
                // pattern writes, setDataPosition(0), then reads.
                let h = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let pos = args.get(1).map(|v| i32v(*v)).unwrap_or(0);
                pseudo_set(vm, h, P_META, V::I32(pos));
                Some(None)
            }
            "dataSize" | "dataPosition" | "dataAvail" if class == "Landroid/os/Parcel;" => {
                let h = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let len = match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::List(tape),
                        ..
                    }) => tape.len() as i32,
                    _ => 0,
                };
                let pos = pseudo_get(vm, h, P_META).map(i32v).unwrap_or(0);
                let out = match name {
                    "dataSize" => len,
                    "dataPosition" => pos,
                    _ => (len - pos).max(0),
                };
                Some(Some(V::I32(out)))
            }
            "recycle" | "marshall" | "unmarshall" | "transact" | "linkToDeath" | "unlinkToDeath"
            | "createStringArray" | "createIntArray" | "createByteArray"
            | "readStringArray" | "readIntArray" | "createTypedArray" | "readTypedList"
            | "writeNoException" | "writeException" | "readException" => {
                if name == "readException" {
                    Some(Some(V::I32(0)))
                } else if name == "transact" || name == "unlinkToDeath" {
                    Some(Some(V::I32(1)))
                } else if name == "marshall" || name.contains("Array") || name == "readTypedList" {
                    Some(Some(V::Ref(0)))
                } else {
                    Some(None)
                }
            }
            "attachInterface" => {
                if let Some(V::Ref(bh)) = args.first().copied() {
                    if let Some(interface) = args.get(1).copied() {
                        pseudo_set(vm, bh, P_BINDER_INTERFACE, interface);
                    }
                    if let Some(descriptor) = args.get(2).copied() {
                        pseudo_set(vm, bh, P_BINDER_DESCRIPTOR, descriptor);
                    }
                }
                Some(None)
            }
            "queryLocalInterface" => {
                let this = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let wanted = args.get(1).copied().and_then(|v| sv(vm, v));
                let stored = pseudo_get(vm, this, P_BINDER_DESCRIPTOR).and_then(|v| sv(vm, v));
                let out = if wanted.is_some() && wanted == stored {
                    pseudo_get(vm, this, P_BINDER_INTERFACE).unwrap_or(V::Ref(0))
                } else {
                    V::Ref(0)
                };
                Some(Some(out))
            }
            "getInterfaceDescriptor" | "getInterfaceDescriptor0" => {
                let this = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                Some(Some(
                    pseudo_get(vm, this, P_BINDER_DESCRIPTOR).unwrap_or(V::Ref(0)),
                ))
            }
            _ => None,
        }
    } else if class == "Landroid/text/format/DateFormat;" {
        match name {
            // is24HourFormat — user-preference 12/24h clock. The runtime
            // models a single locale; US-style locales are 12-hour,
            // everything else 24-hour (matches the hardcoded HH:mm
            // localized-time pattern).
            "is24HourFormat" => {
                let tag = super::io::current_locale_tag();
                let twelve = tag.starts_with("en-US")
                    || tag.starts_with("en_US")
                    || tag.starts_with("en-PH");
                Some(Some(V::I32((!twelve) as i32)))
            }
            _ => Some(Some(stub_ret(vm, sig))),
        }
    } else if class == "Landroid/text/format/Formatter;" {
        // formatFileSize / formatShortFileSize — binary-ish units the way
        // AOSP presents them; file listings surface these strings.
        match name {
            "formatFileSize" | "formatShortFileSize" => {
                let bytes = args.get(2).copied().map(i64v).unwrap_or_else(|| {
                    args.get(1).copied().map(i64v).unwrap_or(0)
                });
                let units = ["B", "KB", "MB", "GB", "TB"];
                let mut v = bytes.max(0) as f64;
                let mut u = 0;
                while v >= 1024.0 && u < units.len() - 1 {
                    v /= 1024.0;
                    u += 1;
                }
                let text = if u == 0 {
                    format!("{} {}", v as i64, units[u])
                } else {
                    format!("{:.2} {}", v, units[u])
                };
                Some(Some(jstr(vm, &text)))
            }
            _ => None,
        }
    } else if class == "Landroid/content/IntentSender;" {
        match name {
            // Sending a broadcast PendingIntent delivers its stored Intent
            // to registered receivers; activity senders stay no-ops.
            "send" | "sendIntent" => {
                if let Some(V::Ref(h)) = args.first().copied() {
                    deliver_pending_broadcast(vm, h);
                }
                Some(None)
            }
            "getTargetPackage" | "getCreatorPackage" => Some(Some(V::Ref(0))),
            _ => None,
        }
    } else if class == "Landroid/content/pm/PackageInstaller$SessionParams;" {
        match name {
            "<init>" => Some(None),
            "setAppPackageName" => {
                if let Some(V::Ref(h)) = args.first().copied() {
                    pseudo_set(
                        vm,
                        h,
                        P_COMPONENT,
                        args.get(1).copied().unwrap_or(V::Ref(0)),
                    );
                }
                Some(None)
            }
            n if n.starts_with("set") => Some(None),
            _ => None,
        }
    } else if class == "Landroid/content/pm/PackageInstaller;" {
        match name {
            "createSession" => {
                static NEXT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(1);
                let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let pkg = args
                    .get(1)
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, h, P_COMPONENT).and_then(|p| sv(vm, p)),
                        _ => None,
                    })
                    .or_else(|| vm.guest_package.clone())
                    .unwrap_or_default();
                vm.install_sessions.insert(id, pkg);
                Some(Some(V::I32(id)))
            }
            "openSession" => {
                let id = args.get(1).map(|v| i32v(*v)).unwrap_or(0);
                let s = host(
                    vm,
                    "Landroid/content/pm/PackageInstaller$Session;",
                    HostState::Empty,
                );
                if let V::Ref(h) = s {
                    pseudo_set(vm, h, P_FLAGS, V::I32(id));
                    let path = jstr(vm, &format!("/cache/ovelo-install-{id}.apk"));
                    pseudo_set(vm, h, P_DATA, path);
                }
                Some(Some(s))
            }
            "getSessionInfo" => Some(Some(host(
                vm,
                "Landroid/content/pm/PackageInstaller$SessionInfo;",
                HostState::Empty,
            ))),
            // Real Android names this getMySessions — the mismatched casing
            // fell through to the stub path, and a null list broke F-Droid's
            // session reconciliation. Return one SessionInfo per live
            // session, matching the data createSession/openSession track.
            "getMySessions" => {
                let n = vm.install_sessions.len();
                let infos: Vec<V> = (0..n)
                    .map(|_| host(vm, "Landroid/content/pm/PackageInstaller$SessionInfo;", HostState::Empty))
                    .collect();
                Some(Some(host(vm, "Ljava/util/ArrayList;", HostState::List(infos))))
            }
            "abandonSession" => {
                let id = args.get(1).map(|v| i32v(*v)).unwrap_or(0);
                vm.install_sessions.remove(&id);
                Some(None)
            }
            _ => None,
        }
    } else if class == "Landroid/content/pm/PackageInstaller$Session;" {
        match name {
            "openWrite" => {
                let guest = args
                    .first()
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, h, P_DATA).and_then(|p| sv(vm, p)),
                        _ => None,
                    })
                    .unwrap_or_else(|| "/cache/ovelo-install.apk".into());
                let path = super::io::fspath(vm, &guest);
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let file = std::fs::File::create(path).ok();
                match file {
                    Some(f) => Some(Some(host(
                        vm,
                        "Ljava/io/FileOutputStream;",
                        HostState::File(f),
                    ))),
                    None => match vm.throw_builtin("Ljava/io/IOException;", "openWrite failed") {
                        E::Throw(t) => {
                            vm.host_throw = Some(t);
                            Some(None)
                        }
                        E::Vm(e) => return Err(E::Vm(e)),
                    },
                }
            }
            "fsync" | "close" => Some(None),
            "commit" => {
                let this = args.first().copied().and_then(|v| match v {
                    V::Ref(h) => Some(h),
                    _ => None,
                });
                let (id, guest) = this
                    .map(|h| {
                        (
                            pseudo_get(vm, h, P_FLAGS).map(i32v).unwrap_or(0),
                            pseudo_get(vm, h, P_DATA)
                                .and_then(|p| sv(vm, p))
                                .unwrap_or_default(),
                        )
                    })
                    .unwrap_or_default();
                let pkg = vm.install_sessions.get(&id).cloned().unwrap_or_default();
                let ok = install_guest_apk(vm, &guest).is_ok();
                let _ = std::fs::remove_file(super::io::fspath(vm, &guest));
                let status = if ok { 0 } else { 1 };
                send_install_result(vm, id, &pkg, status, if ok { "" } else { "install failed" });
                if ok {
                    send_package_added(vm, &pkg);
                }
                Some(None)
            }
            "requestUserPreapproval" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/app/PendingIntent;" {
        match name {
            "getActivity" | "getService" | "getForegroundService" | "getBroadcast" => {
                let pi = host(vm, "Landroid/app/PendingIntent;", HostState::Empty);
                if let V::Ref(ph) = pi {
                    let kind = match name {
                        "getActivity" => "activity",
                        "getBroadcast" => "broadcast",
                        "getService" => "service",
                        _ => "foregroundservice",
                    };
                    let kv = jstr(vm, kind);
                    pseudo_set(vm, ph, P_ACTION, kv);
                    if let Some(intent) = args.get(3).copied() {
                        pseudo_set(vm, ph, P_DATA, intent);
                    }
                }
                Some(Some(pi))
            }
            "isActivity" | "isBroadcast" | "isService" | "isForegroundService" => {
                let wanted = name.trim_start_matches("is").to_ascii_lowercase();
                let actual = args
                    .first()
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, h, P_ACTION).and_then(|k| sv(vm, k)),
                        _ => None,
                    })
                    .unwrap_or_default();
                Some(Some(V::I32((actual == wanted) as i32)))
            }
            "send" | "sendAndReturnResult" => {
                // The IntentSender path delivered broadcast PendingIntents,
                // but the direct `pi.send()` most app code actually calls
                // was a no-op — alarms, notifications and widgets fire
                // through this entrypoint. Deliver broadcast-kind pendings
                // through the same receiver machinery.
                if let Some(V::Ref(ph)) = args.first().copied() {
                    fire_pending_intent(vm, ph);
                }
                Some(None)
            }
            "cancel" => Some(None),
            "getIntentSender" => {
                let sender = host(vm, "Landroid/content/IntentSender;", HostState::Empty);
                if let (V::Ref(sh), Some(V::Ref(ph))) = (sender, args.first().copied()) {
                    pseudo_set(vm, sh, P_DATA, V::Ref(ph));
                }
                Some(Some(sender))
            }
            "getCreatorPackage" | "getCreatorUid" | "getCreatorUserHandle" | "getIntent" => {
                Some(Some(V::Ref(0)))
            }
            _ => None,
        }
    } else if class == "Landroid/content/UriPermission;" {
        match name {
            "getUri" => {
                let this = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                Some(Some(pseudo_get(vm, this, P_DATA).unwrap_or(V::Ref(0))))
            }
            "isReadPermission" | "isWritePermission" => Some(Some(V::I32(1))),
            _ => None,
        }
    } else if matches!(
        class,
        "Landroid/content/ClipData;"
            | "Landroid/content/ClipData$Item;"
            | "Landroid/content/ClipDescription;"
            | "Landroid/content/ClipboardManager;"
            | "Landroid/text/ClipboardManager;"
    ) {
        match name {
            "newPlainText" => {
                let item = new_clip_item(
                    vm,
                    args.get(1).copied().unwrap_or(V::Ref(0)),
                    V::Ref(0),
                    V::Ref(0),
                );
                Some(Some(new_clip_data(
                    vm,
                    args.first().copied().unwrap_or(V::Ref(0)),
                    item,
                )))
            }
            "newRawUri" => {
                let item = new_clip_item(
                    vm,
                    V::Ref(0),
                    args.get(1).copied().unwrap_or(V::Ref(0)),
                    V::Ref(0),
                );
                Some(Some(new_clip_data(
                    vm,
                    args.first().copied().unwrap_or(V::Ref(0)),
                    item,
                )))
            }
            "newUri" => {
                let item = new_clip_item(
                    vm,
                    V::Ref(0),
                    args.get(2).copied().unwrap_or(V::Ref(0)),
                    V::Ref(0),
                );
                Some(Some(new_clip_data(
                    vm,
                    args.get(1).copied().unwrap_or(V::Ref(0)),
                    item,
                )))
            }
            "newIntent" => {
                let item = new_clip_item(
                    vm,
                    V::Ref(0),
                    V::Ref(0),
                    args.get(1).copied().unwrap_or(V::Ref(0)),
                );
                Some(Some(new_clip_data(
                    vm,
                    args.first().copied().unwrap_or(V::Ref(0)),
                    item,
                )))
            }
            "setPrimaryClip" => {
                vm.clipboard_clip = match args.get(1).copied() {
                    Some(V::Ref(h)) if h != 0 => match copy_clip_data(vm, h) {
                        V::Ref(copy) => Some(copy),
                        _ => None,
                    },
                    _ => None,
                };
                Some(None)
            }
            "setText" => {
                let text = clip_text_snapshot(vm, args[1]);
                let item = new_clip_item(vm, text, V::Ref(0), V::Ref(0));
                let label = jstr(vm, "text");
                if let V::Ref(clip) = new_clip_data(vm, label, item) {
                    vm.clipboard_clip = Some(clip);
                }
                Some(None)
            }
            "clearPrimaryClip" => {
                vm.clipboard_clip = None;
                Some(None)
            }
            "getPrimaryClip" => Some(Some(V::Ref(vm.clipboard_clip.unwrap_or(0)))),
            "getText" => {
                if class == "Landroid/content/ClipData$Item;" {
                    let this = match args.first().copied() {
                        Some(V::Ref(h)) => h,
                        _ => 0,
                    };
                    Some(Some(pseudo_get(vm, this, P_CLIP_TEXT).unwrap_or(V::Ref(0))))
                } else {
                    let text = vm
                        .clipboard_clip
                        .and_then(|clip| clip_coerced_text_value(vm, clip))
                        .unwrap_or(V::Ref(0));
                    Some(Some(text))
                }
            }
            "getUri" => {
                let this = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                Some(Some(pseudo_get(vm, this, P_CLIP_URI).unwrap_or(V::Ref(0))))
            }
            "getIntent" => {
                let this = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                Some(Some(
                    pseudo_get(vm, this, P_CLIP_INTENT).unwrap_or(V::Ref(0)),
                ))
            }
            "getPrimaryClipDescription" => {
                let desc = vm.clipboard_clip.map(|clip| clip_description(vm, clip));
                Some(Some(desc.unwrap_or(V::Ref(0))))
            }
            "hasPrimaryClip" => Some(Some(V::I32(vm.clipboard_clip.is_some() as i32))),
            "hasText" => {
                let has = vm
                    .clipboard_clip
                    .and_then(|clip| clip_text_value(vm, clip))
                    .is_some_and(|v| v != V::Ref(0));
                Some(Some(V::I32(has as i32)))
            }
            "getItemCount" => {
                let count = match args.first().copied() {
                    Some(V::Ref(h)) => clip_items(vm, h).len() as i32,
                    _ => 0,
                };
                Some(Some(V::I32(count)))
            }
            "getItemAt" => {
                let item = match args.first().copied() {
                    Some(V::Ref(h)) => clip_items(vm, h)
                        .get(i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize)
                        .copied()
                        .unwrap_or(0),
                    _ => 0,
                };
                Some(Some(V::Ref(item)))
            }
            "hasMimeType" => {
                let wanted = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let this = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let has = match vm.heap.get(this) {
                    Some(Obj::Host {
                        state: HostState::List(types),
                        ..
                    }) => types.iter().any(|v| {
                        sv(vm, *v).is_some_and(|mime| {
                            mime == wanted
                                || (wanted.ends_with("/*")
                                    && mime.starts_with(wanted.trim_end_matches('*')))
                        })
                    }),
                    _ => false,
                };
                Some(Some(V::I32(has as i32)))
            }
            "getMimeTypeCount" => {
                let this = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let count = match vm.heap.get(this) {
                    Some(Obj::Host {
                        state: HostState::List(types),
                        ..
                    }) => types.len() as i32,
                    _ => 0,
                };
                Some(Some(V::I32(count)))
            }
            "getMimeType" => {
                let this = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let index = i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize;
                let value = match vm.heap.get(this) {
                    Some(Obj::Host {
                        state: HostState::List(types),
                        ..
                    }) => types.get(index).copied().unwrap_or(V::Ref(0)),
                    _ => V::Ref(0),
                };
                Some(Some(value))
            }
            "getLabel" => {
                let this = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                Some(Some(
                    pseudo_get(vm, this, P_CLIP_LABEL).unwrap_or(V::Ref(0)),
                ))
            }
            _ => None,
        }
    } else if class == "Landroid/content/ContentUris;" {
        match name {
            // withAppendedId(Uri, long) — players build per-track URIs
            // like content://media/external/audio/media/<id> with it.
            "withAppendedId" => {
                let base = sv(vm, *args.first().unwrap_or(&V::Ref(0))).unwrap_or_default();
                let id = i64v(*args.get(1).unwrap_or(&V::I64(0)));
                let sep = if base.ends_with('/') { "" } else { "/" };
                Some(Some(host(
                    vm,
                    "Landroid/net/Uri;",
                    HostState::StrBuf(format!("{base}{sep}{id}")),
                )))
            }
            // parseId(Uri) — AOSP reads the LAST path segment: -1 when
            // the URI has no segment, NumberFormatException when the
            // segment exists but isn't numeric.
            "parseId" => {
                let uri = sv(vm, *args.first().unwrap_or(&V::Ref(0))).unwrap_or_default();
                match uri.rsplit('/').next().filter(|t| !t.is_empty()) {
                    None => Some(Some(V::I64(-1))),
                    Some(tail) => match tail.parse::<i64>() {
                        Ok(id) => Some(Some(V::I64(id))),
                        Err(_) => {
                            return Err(vm.throw_builtin("Ljava/lang/NumberFormatException;", tail));
                        }
                    },
                }
            }
            _ => Some(Some(V::Ref(0))),
        }
    } else if class == "Landroid/hardware/camera2/CameraManager;"
        || class == "Landroid/hardware/camera2/CameraCharacteristics;"
    {
        match (class, name) {
            ("Landroid/hardware/camera2/CameraManager;", "getCameraIdList") => {
                let id = jstr(vm, "0");
                Some(Some(arr(vm, "Ljava/lang/String;", vec![id])))
            }
            ("Landroid/hardware/camera2/CameraManager;", "getCameraCharacteristics") => {
                Some(Some(host(
                    vm,
                    "Landroid/hardware/camera2/CameraCharacteristics;",
                    HostState::Empty,
                )))
            }
            ("Landroid/hardware/camera2/CameraCharacteristics;", "get") => {
                // The flashlight apps query FLASH_INFO_AVAILABLE and
                // FLASH_INFO_STRENGTH_MAXIMUM_LEVEL through Key objects;
                // expose one capable virtual torch instead of failing camera
                // acquisition on a desktop host without camera hardware.
                // Capability-list keys however carry int[] — phyphox reads
                // REQUEST_AVAILABLE_CAPABILITIES and check-casts to [I, so a
                // scalar Integer here crashed experiment loading. Branch on
                // the key's name when it is readable.
                let keyname = args
                    .get(1)
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(kh) if kh != 0 => Some(kh),
                        _ => None,
                    })
                    .and_then(|kh| match vm.heap.get(kh) {
                        Some(Obj::Host {
                            state: HostState::StrBuf(s),
                            ..
                        }) => Some(s.clone()),
                        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                            let keys = vm.field_keys_named("mName", "Ljava/lang/String;");
                            keys.iter()
                                .filter_map(|(_, k)| fields.get(k).copied())
                                .find_map(|v| super::sv(vm, v))
                        }
                        _ => None,
                    })
                    .unwrap_or_default();
                // Framework static names are SNAKE_UPPER — match case-insensitively.
                let kn = keyname.to_ascii_lowercase();
                if kn.contains("capabilities") || kn.contains("available_") && kn.ends_with("s") {
                    // Empty capability set: no depth output, no raw — the
                    // virtual torch exposes flash only.
                    Some(Some(arr(vm, "[I", vec![])))
                } else {
                    Some(Some(super::boxed_integer(vm, 10)))
                }
            }
            ("Landroid/hardware/camera2/CameraManager;", "setTorchMode")
            | ("Landroid/hardware/camera2/CameraManager;", "turnOnTorchWithStrengthLevel")
            | ("Landroid/hardware/camera2/CameraManager;", "registerTorchCallback")
            | ("Landroid/hardware/camera2/CameraManager;", "unregisterTorchCallback") => Some(None),
            _ => Some(Some(V::Ref(0))),
        }
    } else if class == "Landroid/app/AlarmManager;"
        || class == "Landroid/app/AlarmManager$AlarmClockInfo;"
    {
        match name {
            // Desktop timers are foreground-process timers; they do not
            // need Android's exact-alarm permission. Returning false makes
            // apps divert into a system-settings activity that cannot exist
            // here and abandons the otherwise valid timer setup.
            "canScheduleExactAlarms" => Some(Some(V::I32(1))),
            "<init>" => {
                // AlarmClockInfo(triggerMs, showIntent): keep the trigger so
                // setAlarmClock can schedule off it. AlarmManager itself is
                // never constructed by apps — the service is handed out.
                if class == "Landroid/app/AlarmManager$AlarmClockInfo;" {
                    if let (Some(V::Ref(this)), Some(&t)) = (args.first().copied(), args.get(1)) {
                        pseudo_set(vm, this, P_DATA, t);
                    }
                }
                Some(None)
            }
            "set" | "setExact" | "setAndAllowWhileIdle" | "setExactAndAllowWhileIdle"
            | "setWindow" | "setRepeating" | "setInexactRepeating" | "setAlarmClock" => {
                // Alarms were inert no-ops — every reminder, timer, exact
                // sync and snooze never fired. Schedule a tagged
                // pseudo-runnable on the delayed queue; the pump fires the
                // PendingIntent through the same delivery as pi.send().
                // Signature shapes: set*(type, triggerMs, pi) carry the pi
                // at index 3; setWindow/setRepeating add a slot so it sits
                // at index 4; setAlarmClock reads the trigger off the info.
                let pi_ix = if name == "setAlarmClock" {
                    2
                } else if matches!(name, "setWindow" | "setRepeating" | "setInexactRepeating") {
                    4
                } else {
                    3
                };
                let pi = args.get(pi_ix).copied().unwrap_or(V::Ref(0));
                let trigger = if name == "setAlarmClock" {
                    match args.get(1).copied() {
                        Some(V::Ref(info)) => pseudo_get(vm, info, P_DATA).map(i64v).unwrap_or(0),
                        _ => 0,
                    }
                } else {
                    i64v(args.get(2).copied().unwrap_or(V::I64(0)))
                };
                // Clock base: types 2/3 are ELAPSED_* (monotonic since
                // boot), 0/1 are RTC (wall). Anything already past fires
                // on the next drain — matching Android's behavior for
                // overdue alarms.
                let ty = i64v(args.get(1).copied().unwrap_or(V::I32(0)));
                let now = if ty == 2 || ty == 3 {
                    crate::jdk::now_mono_ms()
                } else {
                    crate::jdk::now_ms()
                };
                let delay = (trigger - now).max(0);
                if let V::Ref(pih) = pi {
                    if pih != 0 {
                        let task = host(vm, "Ljava/lang/Runnable;", HostState::Empty);
                        if let V::Ref(th) = task {
                            pseudo_set(vm, th, crate::jdk::P_ALARM_PI, V::Ref(pih));
                            if matches!(name, "setRepeating" | "setInexactRepeating") {
                                let interval = i64v(args.get(3).copied().unwrap_or(V::I64(0)));
                                if interval > 0 {
                                    pseudo_set(vm, th, crate::jdk::P_ALARM_INTERVAL, V::I64(interval));
                                }
                            }
                            vm.enqueue_runnable_delayed(th, true, delay);
                        }
                    }
                }
                Some(None)
            }
            "cancel" => {
                // cancel(pi): drop every queued alarm task tagged with this
                // pending intent. The delayed queue is scanned directly —
                // the pi identity match is what AOSP keys on.
                if let Some(V::Ref(pih)) = args.get(1).copied() {
                    let queued: Vec<u32> = vm.delayed_runnables.iter().map(|(rh, _, _)| *rh).collect();
                    let drop: Vec<u32> = queued
                        .into_iter()
                        .filter(|rh| pseudo_get(vm, *rh, crate::jdk::P_ALARM_PI) == Some(V::Ref(pih)))
                        .collect();
                    vm.delayed_runnables.retain(|(rh, _, _)| !drop.contains(rh));
                }
                Some(None)
            }
            "getTriggerTime" => Some(Some(V::I64(0))),
            _ => Some(Some(V::Ref(0))),
        }
    } else if class == "Landroid/app/NotificationChannel;"
        || class == "Landroid/app/NotificationChannelGroup;"
    {
        match name {
            "<init>" => {
                // (id, name, importance) — the constructor's importance is
                // the initial value getImportance must read back.
                if let (Some(v), V::Ref(this)) = (args.get(3).copied(), args[0]) {
                    pseudo_set(vm, this, P_NOTIF_IMPORTANCE, V::I32(i32v(v)));
                }
                Some(None)
            }
            "setImportance" => {
                let v = args.get(1).copied().map(i32v).unwrap_or(3);
                if let V::Ref(this) = args[0] {
                    pseudo_set(vm, this, P_NOTIF_IMPORTANCE, V::I32(v));
                }
                Some(None)
            }
            "setDescription"
            | "setVibrationPattern"
            | "enableVibration"
            | "setSound"
            | "setLightColor"
            | "enableLights"
            | "setLockscreenVisibility"
            | "setName"
            | "setBypassDnd"
            | "setShowBadge" => Some(None),
            "getId" | "getName" | "getDescription" => Some(Some(jstr(vm, ""))),
            "getImportance" => Some(Some(match args[0] {
                V::Ref(this) => pseudo_get(vm, this, P_NOTIF_IMPORTANCE).unwrap_or(V::I32(3)),
                _ => V::I32(3),
            })),
            _ => Some(Some(V::Ref(0))),
        }
    } else if class == "Landroid/app/NotificationManager;"
        || class == "Landroid/app/NotificationManagerCompat;"
    {
        match name {
            "notify" => {
                let id = args
                    .iter()
                    .skip(1)
                    .filter_map(|v| match v {
                        V::I32(i) => Some(*i),
                        _ => None,
                    })
                    .next()
                    .unwrap_or(0);
                if let Some(V::Ref(nh)) = args.last().copied() {
                    if nh != 0 {
                        view::notification_show(vm, nh, id);
                    }
                }
                Some(None)
            }
            "cancel" => {
                let id = args
                    .iter()
                    .skip(1)
                    .filter_map(|v| match v {
                        V::I32(i) => Some(*i),
                        _ => None,
                    })
                    .next()
                    .unwrap_or(0);
                view::notification_cancel(vm, id);
                Some(None)
            }
            "cancelAll" => {
                view::notification_cancel(vm, -1);
                Some(None)
            }
            "areNotificationsEnabled" => Some(Some(V::I32(1))),
            // Android never returns null here — an empty list when no
            // channels exist. Tusky iterates the result unconditionally
            // in Application.onCreate and NPEs on a null stub.
            "getNotificationChannels" | "getNotificationChannelGroups" => Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::List(vec![]),
            ))),
            _ => Some(Some(V::Ref(0))),
        }
    } else if class == "Landroid/database/Cursor;"
        || class.ends_with("Cursor;")
        || class.starts_with("Landroid/database/")
    {
        super::db::db_call(vm, name, args)?
    } else if class.starts_with("Landroid/provider/") {
        match name {
            // `MediaStore$Files.getContentUri("external")` →
            // content://media/external/file — same segment logic as
            // the *_CONTENT_URI fields (no extra suffix).
            "getContentUri" => {
                let media = if class == "Landroid/provider/MediaStore$Files;" {
                    "file".to_string()
                } else {
                    class
                        .trim_start_matches("Landroid/provider/MediaStore$")
                        .trim_end_matches(';')
                        .split('$')
                        .collect::<Vec<_>>()
                        .join("/")
                        .to_lowercase()
                };
                let vol = sv(vm, *args.first().unwrap_or(&V::Ref(0)))
                    .filter(|v| !v.is_empty())
                    .unwrap_or_else(|| "external".into());
                Some(Some(host(
                    vm,
                    "Landroid/net/Uri;",
                    HostState::StrBuf(format!("content://media/{vol}/{media}")),
                )))
            }
            "getString" | "getInt" | "getLong" | "getFloat" => {
                Some(Some(args.get(2).copied().unwrap_or(V::I32(0))))
            }
            "putString" | "putInt" | "putLong" | "putFloat" => Some(Some(V::I32(1))),
            // `Telephony$Sms.getDefaultSmsPackage` — report ourselves as
            // the default SMS app so SMS apps don't bail to a setup UI.
            "getDefaultSmsPackage" if class.contains("Telephony") => {
                let pkg = vm.guest_package.clone().unwrap_or_else(|| "app".into());
                Some(Some(jstr(vm, &pkg)))
            }
            _ => Some(Some(V::Ref(0))),
        }
    } else if class == "Landroid/util/LruCache;" {
        match name {
            "get" => Some(Some(
                map_get(
                    vm,
                    match args[0] {
                        V::Ref(h) => h,
                        _ => 0,
                    },
                    args[1],
                )
                .unwrap_or(V::Ref(0)),
            )),
            "put" => {
                if let V::Ref(h) = args[0] {
                    map_put(vm, h, args[1], args[2]);
                }
                Some(Some(V::Ref(0)))
            }
            "remove" => {
                if let V::Ref(h) = args[0] {
                    map_remove(vm, h, args[1]);
                }
                Some(Some(V::Ref(0)))
            }
            "size" | "maxSize" | "evictAll" | "trimToSize" => {
                if matches!(name, "size" | "maxSize") {
                    Some(Some(V::I32(0)))
                } else {
                    Some(None)
                }
            }
            "snapshot" => Some(Some(V::Ref(0))),
            _ => None,
        }
    } else if class == "Landroid/hardware/fingerprint/FingerprintManager;"
        || class == "Landroid/hardware/biometrics/BiometricManager;"
    {
        match name {
            // No biometric hardware in the host model — apps fall back
            // to PIN/password paths, which is the honest answer.
            "isHardwareDetected" | "hasEnrolledFingerprints" | "canAuthenticate" => {
                Some(Some(V::I32(0)))
            }
            _ => None,
        }
    } else if class == "Landroid/hardware/usb/UsbManager;" {
        match name {
            "getDeviceList" => {
                // No USB devices attached — an empty map, not null,
                // per the platform contract.
                Some(Some(host(vm, "Ljava/util/HashMap;", HostState::Map(Vec::new()))))
            }
            "getAccessoryList" => Some(Some(V::Ref(0))),
            "hasPermission" => Some(Some(V::I32(0))),
            _ => None,
        }
    } else if class.starts_with("Landroid/graphics/")
        || class.starts_with("Landroid/util/Patterns")
        || class == "Landroid/util/Size;"
        || class == "Landroid/util/SizeF;"
        || class == "Landroid/util/AttributeSet;"
    {
        graphics_call(vm, class, name, sig, args)?
    } else if class == "Landroid/animation/AnimatorInflater;" {
        match name {
            // Material checks `animator instanceof ObjectAnimator` and
            // throws otherwise — return an ObjectAnimator-typed stub.
            "loadAnimator" => Some(Some(host(
                vm,
                "Landroid/animation/ObjectAnimator;",
                HostState::Empty,
            ))),
            "loadStateListAnimator" => Some(Some(host(
                vm,
                "Landroid/animation/StateListAnimator;",
                HostState::Empty,
            ))),
            _ => Some(None),
        }
    } else if class == "Landroid/animation/AnimatorListenerAdapter;" {
        // Empty default implementations — the adapter exists precisely
        // so listeners can override a subset. The animation pump calls
        // through call_virtual; un-overridden methods land here.
        match name {
            "onAnimationEnd" | "onAnimationStart" | "onAnimationCancel"
            | "onAnimationRepeat" | "<init>" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/animation/Animator;"
        || class == "Landroid/animation/ValueAnimator;"
        || class == "Landroid/animation/ObjectAnimator;"
        || class == "Landroid/animation/AnimatorSet;"
        || class == "Landroid/animation/StateListAnimator;"
    {
        // Minimal animator lifecycle: factories must return a live object
        // (null crashes every material animation path), fluent setters
        // chain, start/end are host no-ops — frames are driven by the
        // property values guests apply directly, not wall-clock here.
        match name {
            "ofFloat" | "ofInt" | "ofArgb" | "ofObject" | "ofPropertyValuesHolder" => {
                let desc = if class == "Landroid/animation/AnimatorSet;" {
                    "Landroid/animation/AnimatorSet;"
                } else if name == "ofFloat"
                    || name == "ofInt"
                    || name == "ofArgb"
                    || name == "ofObject"
                {
                    if class == "Landroid/animation/ObjectAnimator;" {
                        "Landroid/animation/ObjectAnimator;"
                    } else {
                        "Landroid/animation/ValueAnimator;"
                    }
                } else {
                    "Landroid/animation/ValueAnimator;"
                };
                let h = match host(vm, desc, HostState::Empty) {
                    V::Ref(h) => h,
                    _ => 0,
                };
                // ObjectAnimator factories take (target, property, values);
                // ValueAnimator just the values. Extract loosely.
                let mut st = AnimState {
                    values: vec![],
                    target: 0,
                    property: String::new(),
                    update_listeners: vec![],
                    listeners: vec![],
                    started_at: 0,
                    duration: 300,
                };
                for a in args {
                    match a {
                        V::Ref(r) if *r != 0 => {
                            if let Some(f) = float_array_values(vm, *r) {
                                if !f.is_empty() {
                                    st.values = f;
                                    continue;
                                }
                            }
                            if st.property.is_empty() {
                                if let Some(s) = vm.heap.str_val(*r) {
                                    if !s.is_empty() && s.len() < 40 {
                                        st.property = s.to_string();
                                        continue;
                                    }
                                }
                            }
                            if st.target == 0 && class == "Landroid/animation/ObjectAnimator;" {
                                st.target = *r;
                            }
                        }
                        V::I32(_) | V::I64(_) | V::F32(_) | V::F64(_) => {
                            st.values.push(f64v(*a) as f32);
                        }
                        _ => {}
                    }
                }
                vm.animators.insert(h, st);
                Some(Some(V::Ref(h)))
            }
            "setDuration" | "setStartDelay" | "setRepeatCount" | "setRepeatMode"
            | "setFloatValues" | "setIntValues" | "setObjectValues" | "setValues"
            | "setPropertyName" | "setTarget" | "setEvaluator" => {
                if let Some(V::Ref(this)) = args.first() {
                    // Extract before taking the mutable entry borrow.
                    let target_v = if name == "setTarget" {
                        match args.get(1) {
                            Some(V::Ref(t)) => Some(*t),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    let prop_v = if name == "setPropertyName" {
                        match args.get(1) {
                            Some(V::Ref(p)) => vm.heap.str_val(*p).map(|s| s.to_string()),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    let vals_v = if matches!(name, "setFloatValues" | "setIntValues") {
                        match args.get(1) {
                            Some(V::Ref(a)) => float_array_values(vm, *a),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    let dur_v = if name == "setDuration" {
                        Some(i64v(args.get(1).copied().unwrap_or(V::I64(300))) as u64)
                    } else {
                        None
                    };
                    if target_v.is_some() || prop_v.is_some() || vals_v.is_some() || dur_v.is_some() {
                        let st = vm.animators.entry(*this).or_insert_with(|| AnimState {
                            values: vec![],
                            target: 0,
                            property: String::new(),
                            update_listeners: vec![],
                            listeners: vec![],
                            started_at: 0,
                            duration: 300,
                        });
                        if let Some(t) = target_v {
                            st.target = t;
                        }
                        if let Some(p) = prop_v {
                            st.property = p;
                        }
                        if let Some(f) = vals_v {
                            st.values = f;
                        }
                        if let Some(d) = dur_v {
                            st.duration = d;
                        }
                    }
                }
                if matches!(
                    name,
                    "setDuration" | "setTarget" | "setPropertyName" | "setEvaluator"
                ) {
                    Some(Some(args[0]))
                } else {
                    Some(None)
                }
            }
            "setInterpolator" => {
                if let (Some(v), V::Ref(this)) = (args.get(1).copied(), args[0]) {
                    pseudo_set(vm, this, u32::MAX - 976, v);
                }
                Some(None)
            }
            "getInterpolator" => Some(Some(match args[0] {
                V::Ref(this) => pseudo_get(vm, this, u32::MAX - 976).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            // StateListAnimator state pairs: animations are driven to
            // their end state regardless of the state trigger, so
            // recording the pair is a handled no-op here.
            "addState" => Some(None),
            "getTarget" => {
                // The configured ObjectAnimator target — hit-testing and
                // animation-cleanup paths read it back (stubbed null made
                // MF's item-animator cleanup bail out).
                let t = args
                    .first()
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => vm.animators.get(&h).map(|st| st.target),
                        _ => None,
                    })
                    .unwrap_or(0);
                Some(Some(V::Ref(t)))
            }
            "getAnimatedFraction" => {
                // Wall-clock fraction of the running animation; animators
                // driven to completion answer 1.
                let f = args
                    .first()
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => vm.animators.get(&h).map(|st| {
                            if st.started_at == 0 || st.duration == 0 {
                                if st.started_at == 0 { 0.0f32 } else { 1.0 }
                            } else {
                                let el = crate::jdk::now_ms() as u64 - st.started_at;
                                (el as f32 / st.duration as f32).min(1.0)
                            }
                        }),
                        _ => None,
                    })
                    .unwrap_or(1.0);
                Some(Some(V::F32(f)))
            }
            "getAnimatedValue" => {
                // Object-typed return — must be a BOXED Float: update
                // listeners read the fraction through virtual dispatch
                // (RecyclerView's item animator alpha application), and
                // an unboxed scalar cannot receive it. End-driven
                // animators answer their final configured value.
                let v = args
                    .first()
                    .copied()
                    .and_then(|vv| match vv {
                        V::Ref(h) => vm.animators.get(&h).and_then(|st| st.values.last().copied()),
                        _ => None,
                    })
                    .unwrap_or(1.0);
                Some(Some(host(
                    vm,
                    "Ljava/lang/Float;",
                    HostState::Slot(V::F32(v)),
                )))
            }
            "addUpdateListener" | "addListener" | "addPauseListener" => {
                if let (Some(V::Ref(this)), Some(V::Ref(l))) = (args.first(), args.get(1)) {
                    if *l != 0 {
                        let st = vm.animators.entry(*this).or_insert_with(|| AnimState {
                            values: vec![],
                            target: 0,
                            property: String::new(),
                            update_listeners: vec![],
                            listeners: vec![],
                            started_at: 0,
                            duration: 300,
                        });
                        if name == "addUpdateListener" {
                            st.update_listeners.push(*l);
                        } else {
                            st.listeners.push(*l);
                        }
                    }
                }
                Some(None)
            }
            "removeUpdateListener" | "removeListener" | "removeAllListeners" => Some(None),
            "start" => {
                if let Some(V::Ref(this)) = args.first() {
                    if let Some(st) = vm.animators.get_mut(this) {
                        st.started_at = crate::jdk::now_ms() as u64;
                    }
                }
                Some(None)
            }
            "end" => {
                // `end` is documented to apply the final state
                // immediately — synchronous completion is correct here.
                if let Some(V::Ref(this)) = args.first() {
                    run_animator_to_end(vm, *this);
                }
                Some(None)
            }
            "cancel" | "reverse" | "pause" | "resume" | "setupStartValues"
            | "setupEndValues" => Some(None),
            "isRunning" | "isStarted" | "isPaused" => Some(Some(V::I32(0))),
            // Read-back getters for the fluent configuration surface —
            // selector/state animation code inspects these to decide
            // whether to rebuild; defaults match a never-started animator.
            "getPropertyName" => Some(Some(V::Ref(0))),
            "getValues" => Some(Some(arr(
                vm,
                "Landroid/animation/PropertyValuesHolder;",
                vec![],
            ))),
            "getStartDelay" => Some(Some(V::I64(0))),
            "getRepeatMode" | "getRepeatCount" => Some(Some(V::I32(0))),
            // getInterpolator round-trips above.
            "jumpToCurrentState" => Some(None),
            "getDuration" => Some(Some(V::I64(300))),
            "play" | "playTogether" | "playSequentially" => Some(Some(args[0])),
            "clone" => Some(Some(args[0])),
            _ => None,
        }
    } else if class == "Landroid/app/role/RoleManager;" {
        // SMS-role gate: fossify messages finishes when ROLE_SMS is
        // unavailable or not held — report both so the app proceeds as
        // the default SMS handler.
        match name {
            "isRoleAvailable" | "isRoleHeld" => Some(Some(V::I32(1))),
            "createRequestRoleIntent" => {
                Some(Some(host(vm, "Landroid/content/Intent;", HostState::Empty)))
            }
            _ => None,
        }
    } else if class == "Landroid/view/View$MeasureSpec;" {
        measurespec_call(vm, name, args)
    } else if class == "Landroid/view/KeyCharacterMap;" {
        // Key event handling loads the device character map before
        // translating key codes. The virtual keyboard answers FULL;
        // deviceHasKey(s) is true so guests treat the soft-keyboard
        // host as a full keyboard — both were unimplemented stubs hit
        // in a scripted PF Sudoku game-screen drive.
        match name {
            "load" => Some(Some(host(vm, "Landroid/view/KeyCharacterMap;", HostState::Empty))),
            "getKeyboardType" => Some(Some(V::I32(4))), // KEYBOARD_TYPE_FULL
            "deviceHasKey" | "deviceHasKeys" => Some(Some(V::I32(1))),
            "isPrintingKey" => Some(Some(V::I32(1))),
            _ => None,
        }
    } else if class == "Landroid/view/ViewConfiguration;" || class == "Landroid/view/Gravity;" {
        viewconfig_call(vm, class, name, args)?
    } else if class.ends_with("LayoutParams;")
        || view::is_viewish(vm, class, args)
        || class == "Landroid/widget/Filter;"
        || matches!(args.first(), Some(V::Ref(h)) if *h != 0 && vm.assignable_desc(&class_of(vm, V::Ref(*h)), "Landroid/widget/Filter;"))
    {
        view::call(vm, class, name, sig, args)?
    } else {
        return Ok(None);
    })
}

/// `(receiver, styleable index)` for TypedArray accessors — args[0] is
/// `this`, args[1] the int index.
fn ta_index(vm: &Vm, args: &[V]) -> Option<(u32, usize)> {
    let _ = vm;
    let h = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => return None,
    };
    Some((h, i64v(args.get(1).copied().unwrap_or(V::I32(0))) as usize))
}

// ---------------------------------------------------------------------
// ViewConfiguration / Gravity

fn viewconfig_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match (class, name) {
        // int getAbsoluteGravity(int gravity, int layoutDirection):
        // resolves START/END bits against the direction (AOSP semantics).
        ("Landroid/view/Gravity;", "getAbsoluteGravity") => {
            let result = i64v(args.first().copied().unwrap_or(V::I32(0))) as i32;
            let dir = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as i32;
            Some(Some(V::I32(absolute_gravity(result, dir))))
        }
        // apply(int gravity, int w, int h, Rect container, Rect out)
        // apply(int gravity, int w, int h, Rect container, Rect out, int layoutDirection)
        // apply(int gravity, int w, int h, Rect container, int xAdj, int yAdj, Rect out)
        // apply(int gravity, int w, int h, Rect container, int xAdj, int yAdj, Rect out, int layoutDirection)
        ("Landroid/view/Gravity;", "apply") => {
            let g = i64v(args.first().copied().unwrap_or(V::I32(0))) as i32;
            let w = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as i32;
            let h = i64v(args.get(2).copied().unwrap_or(V::I32(0))) as i32;
            let container = args.get(3).copied().unwrap_or(V::Ref(0));
            let (x_adj, y_adj, out, dir) = match args.len() {
                5 => (0, 0, args.get(4).copied().unwrap_or(V::Ref(0)), 0),
                // (g, w, h, container, out, layoutDirection) — the
                // form androidx GravityCompat delegates to.
                6 => (
                    0,
                    0,
                    args.get(4).copied().unwrap_or(V::Ref(0)),
                    i64v(args.get(5).copied().unwrap_or(V::I32(0))) as i32,
                ),
                7 => (
                    i64v(args.get(4).copied().unwrap_or(V::I32(0))) as i32,
                    i64v(args.get(5).copied().unwrap_or(V::I32(0))) as i32,
                    args.get(6).copied().unwrap_or(V::Ref(0)),
                    0,
                ),
                _ => (
                    i64v(args.get(4).copied().unwrap_or(V::I32(0))) as i32,
                    i64v(args.get(5).copied().unwrap_or(V::I32(0))) as i32,
                    args.get(6).copied().unwrap_or(V::Ref(0)),
                    i64v(args.get(7).copied().unwrap_or(V::I32(0))) as i32,
                ),
            };
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg] gravity apply g={g:#x} {w}x{h}");
            }
            gravity_apply(vm, g, w, h, container, x_adj, y_adj, out, dir);
            Some(None)
        }
        // applyDisplay(int gravity, Rect display, Rect inoutObj)
        // applyDisplay(int gravity, Rect display, Rect inoutObj, int layoutDirection)
        ("Landroid/view/Gravity;", "applyDisplay") => {
            let g = i64v(args.first().copied().unwrap_or(V::I32(0))) as i32;
            let display = args.get(1).copied().unwrap_or(V::Ref(0));
            let inout = args.get(2).copied().unwrap_or(V::Ref(0));
            let (V::Ref(dh), V::Ref(ih)) = (display, inout) else {
                return Ok(Some(None));
            };
            // AOSP keeps an in-bounds rect untouched — it only shifts
            // the edge that overflows `display` (or clips it when the
            // DISPLAY_CLIP_* bits are set), never re-lays it out.
            const DISPLAY_CLIP_VERTICAL: i32 = 0x80;
            const DISPLAY_CLIP_HORIZONTAL: i32 = 0x100;
            let (dl, dt, dr, db) = rect_edges(vm, dh);
            let (mut l, mut t, mut r, mut b) = rect_edges(vm, ih);
            if g & DISPLAY_CLIP_VERTICAL != 0 {
                t = t.max(dt);
                b = b.min(db);
            } else if b - t > db - dt {
                t = dt;
                b = db;
            } else if t < dt {
                b += dt - t;
                t = dt;
            } else if b > db {
                t -= b - db;
                b = db;
            }
            if g & DISPLAY_CLIP_HORIZONTAL != 0 {
                l = l.max(dl);
                r = r.min(dr);
            } else if r - l > dr - dl {
                l = dl;
                r = dr;
            } else if l < dl {
                r += dl - l;
                l = dl;
            } else if r > dr {
                l -= r - dr;
                r = dr;
            }
            rect_write(vm, ih, l, t, r, b);
            Some(None)
        }
        ("Landroid/view/Gravity;", "isVertical" | "isHorizontal") => Some(Some(V::I32(0))),
        ("Landroid/view/Gravity;", _) => Some(None),
        ("Landroid/view/ViewConfiguration;", "get") => Some(Some(host(
            vm,
            "Landroid/view/ViewConfiguration;",
            HostState::Empty,
        ))),
        ("Landroid/view/ViewConfiguration;", _) => {
            let n: i32 = match name {
                "getScaledTouchSlop" | "getScaledPagingTouchSlop" => 16,
                "getScaledMinimumFlingVelocity" => 50,
                "getScaledMaximumFlingVelocity" => 8000,
                "getScaledEdgeSlop" | "getFadingEdgeLength" => 12,
                "getScaledOverscrollDistance" => 0,
                "getScaledOverflingDistance" => 6,
                "getScaledMinScalingSpan" => 27,
                "getLongPressTimeout" | "getKeyRepeatTimeout" => 500,
                "getTapTimeout" => 180,
                "getDoubleTapTimeout" => 300,
                "getKeyRepeatDelay" => 50,
                "getPressedStateDuration" => 125,
                "getScrollBarFadeDuration" | "getScrollDefaultDelay" => 300,
                _ => 0,
            };
            if name == "getScaledScrollFactor" {
                Some(Some(V::F32(0.0)))
            } else {
                Some(Some(V::I32(n)))
            }
        }
        _ => None,
    })
}

// ---------------------------------------------------------------------
// View.MeasureSpec — a 32-bit int packing a 2-bit mode in the top two
// bits: UNSPECIFIED=0, EXACTLY=1<<30, AT_MOST=2<<30 (negative i32).
// androidx containers check the mode in onMeasure (e.g. PagerTabStrip
// throws "Must measure with an exact width" when the width mode isn't
// EXACTLY), so the generic 0-returning stub breaks real layouts.

fn measurespec_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    const MODE_MASK: i32 = 0x3 << 30;
    const EXACTLY: i32 = 1 << 30;
    // All methods are static; args[0] is the spec int (or the size for
    // makeMeasureSpec) — there is no receiver.
    let spec = i32v(args.first().copied().unwrap_or(V::I32(0)));
    Some(Some(match name {
        "getMode" => V::I32(spec & MODE_MASK),
        "getSize" => V::I32(spec & !MODE_MASK),
        "makeMeasureSpec" | "makeMeasureSpecStatic" => {
            let mode = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            V::I32((spec & !MODE_MASK) | (mode & MODE_MASK))
        }
        "toString" => {
            let label = match spec & MODE_MASK {
                0 => "UNSPECIFIED",
                m if m == EXACTLY => "EXACTLY",
                _ => "AT_MOST",
            };
            jstr(vm, &format!("MeasureSpec: {} {}", label, spec & !MODE_MASK))
        }
        _ => return None,
    }))
}

// ---------------------------------------------------------------------
// Log

/// EdgeEffect — over-scroll glow state machine. The glow visual itself is
/// cosmetic and not painted; the behavioral contract that matters to apps
/// (compose overscroll in particular) is the pull distance accumulation,
/// release-to-rest decay and the isFinished/draw predicates.
fn edge_effect_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let h = match args.first() {
        Some(V::Ref(h)) if *h != 0 => *h,
        _ => return Some(None),
    };
    let getf = |vm: &Vm, key: u32| -> f32 {
        match pseudo_get(vm, h, key) {
            Some(v) => f64v(v) as f32,
            None => 0.0,
        }
    };
    match name {
        "<init>" => {
            // state: 0=idle, 1=pulling, 2=receding (post-release)
            pseudo_set(vm, h, P_EE_STATE, V::I32(0));
            pseudo_set(vm, h, P_EE_DISTANCE, V::F32(0.0));
            Some(None)
        }
        "setSize" | "setColor" | "finish" => Some(None),
        "onPull" | "onPullDistance" => {
            let delta = match args.get(1).copied() {
                Some(v) => f64v(v) as f32,
                None => 0.0,
            };
            let cur = getf(vm, P_EE_DISTANCE);
            let next = (cur + delta).clamp(0.0, 1.0);
            pseudo_set(vm, h, P_EE_DISTANCE, V::F32(next));
            pseudo_set(vm, h, P_EE_STATE, V::I32(1));
            // AOSP onPullDistance returns the consumed fraction.
            Some(Some(V::F32(delta)))
        }
        "onRelease" => {
            // Without the glow animation the recede is instantaneous.
            pseudo_set(vm, h, P_EE_DISTANCE, V::F32(0.0));
            pseudo_set(vm, h, P_EE_STATE, V::I32(0));
            Some(None)
        }
        "onAbsorb" => {
            pseudo_set(vm, h, P_EE_STATE, V::I32(2));
            Some(None)
        }
        "isFinished" => {
            let finished = i32v(pseudo_get(vm, h, P_EE_STATE).unwrap_or(V::I32(0))) == 0;
            Some(Some(V::I32(if finished { 1 } else { 0 })))
        }
        "getDistance" => Some(Some(V::F32(getf(vm, P_EE_DISTANCE)))),
        "getMaxHeight" => Some(Some(V::I32(0))),
        "draw" => {
            // No glow painted — report nothing drawn, like a finished effect.
            Some(Some(V::I32(0)))
        }
        _ => Some(None),
    }
}

fn scroller_call(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Option<Option<V>> {
    let h = match args.first() {
        Some(V::Ref(h)) if *h != 0 => *h,
        _ => return Some(None),
    };
    fn pi(vm: &Vm, h: u32, key: u32) -> i32 {
        match pseudo_get(vm, h, key) {
            Some(v) => i32v(v),
            None => 0,
        }
    }
    fn spi(vm: &mut Vm, h: u32, key: u32, v: i32) {
        pseudo_set(vm, h, key, V::I32(v));
    }
    match name {
        "<init>" => {
            spi(vm, h, P_SCR_STATE, 2);
            Some(None)
        }
        "startScroll" => {
            let sx = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let sy = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
            let dx = i32v(args.get(3).copied().unwrap_or(V::I32(0)));
            let dy = i32v(args.get(4).copied().unwrap_or(V::I32(0)));
            let duration = if sig == "(IIIII)V" {
                i32v(args.get(5).copied().unwrap_or(V::I32(250))).max(1)
            } else {
                250
            };
            spi(vm, h, P_SCR_START_X, sx);
            spi(vm, h, P_SCR_START_Y, sy);
            spi(vm, h, P_SCR_FINAL_X, sx + dx);
            spi(vm, h, P_SCR_FINAL_Y, sy + dy);
            spi(vm, h, P_SCR_CURR_X, sx);
            spi(vm, h, P_SCR_CURR_Y, sy);
            pseudo_set(vm, h, P_SCR_START_T, V::I64(crate::jdk::now_mono_ms()));
            spi(vm, h, P_SCR_DURATION, duration);
            spi(vm, h, P_SCR_STATE, 0);
            vm.scroll_anim_until_ms = vm
                .scroll_anim_until_ms
                .max(crate::jdk::now_mono_ms() + duration as i64 + 100);
            Some(None)
        }
        "fling" => {
            let sx = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let sy = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
            let vx = i32v(args.get(3).copied().unwrap_or(V::I32(0))) as f32;
            let vy = i32v(args.get(4).copied().unwrap_or(V::I32(0))) as f32;
            let min_x = i32v(args.get(5).copied().unwrap_or(V::I32(i32::MIN)));
            let max_x = i32v(args.get(6).copied().unwrap_or(V::I32(i32::MAX)));
            let min_y = i32v(args.get(7).copied().unwrap_or(V::I32(i32::MIN)));
            let max_y = i32v(args.get(8).copied().unwrap_or(V::I32(i32::MAX)));
            // AOSP uses a physical friction model. A bounded half-second
            // approximation preserves the important contract for View
            // flingers: curr positions advance over time and finish at a
            // clamped edge.
            let duration = 500;
            let fx = (sx + (vx * duration as f32 / 2000.0) as i32).clamp(min_x, max_x);
            let fy = (sy + (vy * duration as f32 / 2000.0) as i32).clamp(min_y, max_y);
            spi(vm, h, P_SCR_START_X, sx);
            spi(vm, h, P_SCR_START_Y, sy);
            spi(vm, h, P_SCR_FINAL_X, fx);
            spi(vm, h, P_SCR_FINAL_Y, fy);
            spi(vm, h, P_SCR_CURR_X, sx);
            spi(vm, h, P_SCR_CURR_Y, sy);
            pseudo_set(vm, h, P_SCR_START_T, V::I64(crate::jdk::now_mono_ms()));
            spi(vm, h, P_SCR_DURATION, duration);
            spi(vm, h, P_SCR_STATE, 0);
            vm.scroll_anim_until_ms = vm
                .scroll_anim_until_ms
                .max(crate::jdk::now_mono_ms() + duration as i64 + 100);
            Some(None)
        }
        "computeScrollOffset" => {
            let state = pi(vm, h, P_SCR_STATE);
            if state >= 2 {
                return Some(Some(V::I32(0)));
            }
            let start_t = match pseudo_get(vm, h, P_SCR_START_T) {
                Some(V::I64(t)) => t,
                _ => crate::jdk::now_mono_ms(),
            };
            let dur = pi(vm, h, P_SCR_DURATION).max(1) as i64;
            let elapsed = (crate::jdk::now_mono_ms() - start_t).max(0);
            let done = elapsed >= dur;
            let t = (elapsed as f32 / dur as f32).min(1.0);
            // Ease-out interpolation approximates Scroller's deceleration
            // closely enough for page snapping while remaining monotonic.
            let eased = 1.0 - (1.0 - t) * (1.0 - t);
            let sx = pi(vm, h, P_SCR_START_X);
            let sy = pi(vm, h, P_SCR_START_Y);
            let fx = pi(vm, h, P_SCR_FINAL_X);
            let fy = pi(vm, h, P_SCR_FINAL_Y);
            let cx = if done {
                fx
            } else {
                sx + ((fx - sx) as f32 * eased) as i32
            };
            let cy = if done {
                fy
            } else {
                sy + ((fy - sy) as f32 * eased) as i32
            };
            spi(vm, h, P_SCR_CURR_X, cx);
            spi(vm, h, P_SCR_CURR_Y, cy);
            if done {
                // Emit the final position once, then report completion on
                // the next compute pass just like a finished animation.
                let next = if state == 0 { 1 } else { 2 };
                spi(vm, h, P_SCR_STATE, next);
            }
            Some(Some(V::I32(1)))
        }
        "getCurrX" => Some(Some(V::I32(pi(vm, h, P_SCR_CURR_X)))),
        "getCurrY" => Some(Some(V::I32(pi(vm, h, P_SCR_CURR_Y)))),
        "getFinalX" => Some(Some(V::I32(pi(vm, h, P_SCR_FINAL_X)))),
        "getFinalY" => Some(Some(V::I32(pi(vm, h, P_SCR_FINAL_Y)))),
        "getStartX" => Some(Some(V::I32(pi(vm, h, P_SCR_START_X)))),
        "getStartY" => Some(Some(V::I32(pi(vm, h, P_SCR_START_Y)))),
        "isFinished" => Some(Some(V::I32((pi(vm, h, P_SCR_STATE) != 0) as i32))),
        "abortAnimation" => {
            spi(vm, h, P_SCR_CURR_X, pi(vm, h, P_SCR_FINAL_X));
            spi(vm, h, P_SCR_CURR_Y, pi(vm, h, P_SCR_FINAL_Y));
            spi(vm, h, P_SCR_STATE, 2);
            Some(None)
        }
        "forceFinished" => {
            let finished = i32v(args.get(1).copied().unwrap_or(V::I32(0))) != 0;
            spi(vm, h, P_SCR_STATE, if finished { 2 } else { 0 });
            Some(None)
        }
        "getCurrVelocity" => {
            let dx = pi(vm, h, P_SCR_FINAL_X) - pi(vm, h, P_SCR_START_X);
            let dy = pi(vm, h, P_SCR_FINAL_Y) - pi(vm, h, P_SCR_START_Y);
            let dur = pi(vm, h, P_SCR_DURATION).max(1) as f32 / 1000.0;
            Some(Some(V::F32((((dx * dx + dy * dy) as f32).sqrt()) / dur)))
        }
        "getDuration" => Some(Some(V::I32(pi(vm, h, P_SCR_DURATION)))),
        "timePassed" => {
            let start_t = match pseudo_get(vm, h, P_SCR_START_T) {
                Some(V::I64(t)) => t,
                _ => crate::jdk::now_mono_ms(),
            };
            Some(Some(V::I32((crate::jdk::now_mono_ms() - start_t) as i32)))
        }
        "springBack" => Some(Some(V::I32(0))),
        "notifyHorizontalEdgeReached"
        | "notifyVerticalEdgeReached"
        | "setFriction"
        | "setFinalX"
        | "setFinalY"
        | "extendDuration" => {
            if name == "setFinalX" {
                spi(
                    vm,
                    h,
                    P_SCR_FINAL_X,
                    i32v(args.get(1).copied().unwrap_or(V::I32(0))),
                );
            } else if name == "setFinalY" {
                spi(
                    vm,
                    h,
                    P_SCR_FINAL_Y,
                    i32v(args.get(1).copied().unwrap_or(V::I32(0))),
                );
            } else if name == "extendDuration" {
                let cur = pi(vm, h, P_SCR_DURATION);
                spi(
                    vm,
                    h,
                    P_SCR_DURATION,
                    cur + i32v(args.get(1).copied().unwrap_or(V::I32(0))),
                );
            }
            Some(None)
        }
        _ => None,
    }
}

fn pseudo_i64(vm: &Vm, h: u32, key: u32) -> i64 {
    pseudo_get(vm, h, key).map(i64v).unwrap_or(0)
}

fn copy_audio_fields(vm: &mut Vm, from: u32, to: u32) {
    for key in [
        P_AUDIO_SAMPLE_RATE,
        P_AUDIO_CHANNEL_MASK,
        P_AUDIO_ENCODING,
        P_AUDIO_BUFFER_SIZE,
        P_AUDIO_SESSION,
        P_AUDIO_TRANSFER,
    ] {
        if let Some(v) = pseudo_get(vm, from, key) {
            pseudo_set(vm, to, key, v);
        }
    }
}

fn audio_frame_size(vm: &Vm, h: u32) -> i64 {
    let encoding = pseudo_i64(vm, h, P_AUDIO_ENCODING);
    let bytes_per_sample = match encoding {
        2 | 3 => 2, // PCM_16BIT / PCM_8BIT approximation for 3 below
        4 => 4,     // PCM_FLOAT
        _ => 2,
    };
    if encoding == 3 {
        // PCM_8BIT really is one byte per sample.
        let channels = pseudo_i64(vm, h, P_AUDIO_CHANNEL_MASK).count_ones().max(1) as i64;
        return channels;
    }
    let channels = pseudo_i64(vm, h, P_AUDIO_CHANNEL_MASK).count_ones().max(1) as i64;
    channels * bytes_per_sample
}

fn audio_bytes_per_ms(vm: &Vm, h: u32) -> i64 {
    (pseudo_i64(vm, h, P_AUDIO_SAMPLE_RATE).max(1) * audio_frame_size(vm, h).max(1) / 1000).max(1)
}

fn audio_track_state(vm: &Vm, h: u32) -> i64 {
    pseudo_get(vm, h, P_AUDIO_PLAY_STATE).map(i64v).unwrap_or(1)
}

fn audio_update_consumed(vm: &mut Vm, h: u32) {
    let has_track_state = pseudo_get(vm, h, P_AUDIO_PLAY_STATE).is_some();
    let state = audio_track_state(vm, h);
    let active = if has_track_state {
        matches!(state, 3 | 4) // PLAYING, or STOPPING while the tail drains
    } else {
        pseudo_i64(vm, h, P_AUDIO_PLAYING) != 0
    };
    if active {
        let elapsed = (now_ms() - pseudo_i64(vm, h, P_AUDIO_START_MS)).max(0);
        let written = pseudo_i64(vm, h, P_AUDIO_WRITTEN);
        let consumed = (pseudo_i64(vm, h, P_AUDIO_CONSUMED_BASE)
            + elapsed * audio_bytes_per_ms(vm, h))
        .min(written);
        pseudo_set(vm, h, P_AUDIO_CONSUMED_BASE, V::I64(consumed));
        pseudo_set(vm, h, P_AUDIO_START_MS, V::I64(now_ms()));
        if state == 4 && consumed >= written {
            // MODE_STREAM stop drains the queued tail, then rewinds the raw
            // playback head; a later stream write starts the track again.
            pseudo_set(vm, h, P_AUDIO_CONSUMED_BASE, V::I64(0));
            pseudo_set(vm, h, P_AUDIO_WRITTEN, V::I64(0));
            pseudo_set(vm, h, P_AUDIO_PLAY_STATE, V::I32(1));
            pseudo_set(vm, h, P_AUDIO_PLAYING, V::I32(0));
        }
    }
}

fn mint_audio_track(vm: &mut Vm, builder: u32) -> V {
    let v = host(vm, "Landroid/media/AudioTrack;", HostState::Empty);
    if let V::Ref(th) = v {
        copy_audio_fields(vm, builder, th);
        if let Some(format) = pseudo_get(vm, builder, P_TARGET) {
            if let V::Ref(fh) = format {
                copy_audio_fields(vm, fh, th);
                pseudo_set(vm, th, P_TARGET, format);
            }
        }
        if pseudo_i64(vm, th, P_AUDIO_BUFFER_SIZE) == 0 {
            let rate = pseudo_i64(vm, th, P_AUDIO_SAMPLE_RATE).max(8000);
            let frame = audio_frame_size(vm, th).max(1);
            pseudo_set(vm, th, P_AUDIO_BUFFER_SIZE, V::I64(rate * frame / 2));
        }
    }
    v
}

fn playback_state_copy(vm: &mut Vm, from: u32, desc: &str) -> V {
    let v = host(vm, desc, HostState::Empty);
    if let V::Ref(to) = v {
        for key in [
            P_PLAY_STATE,
            P_PLAY_POSITION,
            P_PLAY_SPEED,
            P_PLAY_ACTIONS,
            P_DATA,
        ] {
            if let Some(x) = pseudo_get(vm, from, key) {
                pseudo_set(vm, to, key, x);
            }
        }
    }
    v
}

const P_CODEC_CALLBACK: u64 = 0xFFFD_FD10;
const P_CODEC_FORMAT: u64 = 0xFFFD_FD11;
const P_CODEC_INPUT_ARRAY: u64 = 0xFFFD_FD12;
const P_CODEC_OUTPUT_ARRAY: u64 = 0xFFFD_FD13;
const P_CODEC_INPUT_AVAIL: u64 = 0xFFFD_FD14;
const P_CODEC_INPUT_CLIENT: u64 = 0xFFFD_FD15;
const P_CODEC_OUTPUT_READY: u64 = 0xFFFD_FD16;
const P_CODEC_OUTPUT_CLIENT: u64 = 0xFFFD_FD17;
const P_CODEC_STARTED: u64 = 0xFFFD_FD18;
const P_CODEC_SIZE: u64 = 0xFFFD_FD19;
const CODEC_SLOTS: i64 = 4;

fn codec_bits(vm: &Vm, h: u32, key: u64) -> i64 {
    pseudo_get(vm, h, key).map(i64v).unwrap_or(0)
}

fn set_codec_bits(vm: &mut Vm, h: u32, key: u64, bits: i64) {
    pseudo_set(vm, h, key, V::I64(bits));
}

fn named_field_write(vm: &mut Vm, h: u32, owner: &str, name: &str, v: V) {
    if let Some(g) = vm.field_index_of(owner, name).map(|g| vm.canon_field(g)) {
        if let Some(Obj::Instance { fields, .. } | Obj::Host { fields, .. }) = vm.heap.get_mut(h) {
            fields.insert(g, v);
        }
    }
}

fn buffer_info_set(vm: &mut Vm, h: u32, offset: i32, size: i32, pts: i64, flags: i32) {
    for (name, v) in [
        ("offset", V::I32(offset)),
        ("size", V::I32(size)),
        ("presentationTimeUs", V::I64(pts)),
        ("flags", V::I32(flags)),
    ] {
        named_field_write(vm, h, "Landroid/media/MediaCodec$BufferInfo;", name, v);
    }
    pseudo_set(vm, h, P_DATA, V::I64(size as i64));
    pseudo_set(vm, h, P_FLAGS, V::I32(flags));
}

fn alloc_byte_buffer(vm: &mut Vm, capacity: usize) -> V {
    let backing = vm.heap.alloc(Obj::Array {
        elem: "B".into(),
        data: vec![V::I32(0); capacity],
    });
    host(
        vm,
        "Ljava/nio/ByteBuffer;",
        HostState::Slot(V::Ref(backing)),
    )
}

fn bb_backing(vm: &Vm, h: u32) -> Option<u32> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Slot(V::Ref(b)),
            ..
        }) if matches!(vm.heap.get(*b), Some(Obj::Array { .. })) => Some(*b),
        _ => None,
    }
}

fn bb_copy_from(vm: &Vm, h: u32, offset: usize, size: usize) -> Vec<u8> {
    let Some(b) = bb_backing(vm, h) else {
        return Vec::new();
    };
    let base = i32v(pseudo_get(vm, h, P_BBUF_BASE).unwrap_or(V::I32(0))).max(0) as usize;
    match vm.heap.get(b) {
        Some(Obj::Array { data, .. }) => {
            let start = base.saturating_add(offset).min(data.len());
            let end = start.saturating_add(size).min(data.len());
            data[start..end].iter().map(|v| i32v(*v) as u8).collect()
        }
        _ => Vec::new(),
    }
}

fn bb_replace(vm: &mut Vm, h: u32, bytes: &[u8]) {
    if let Some(b) = bb_backing(vm, h) {
        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(b) {
            for (i, byte) in bytes.iter().copied().enumerate().take(data.len()) {
                data[i] = V::I32(byte as i8 as i32);
            }
        }
    }
    pseudo_set(vm, h, P_BBUF_POS, V::I32(0));
    pseudo_set(vm, h, P_BBUF_LIM, V::I32(bytes.len() as i32));
}

fn codec_array(vm: &mut Vm, h: u32, key: u64) -> Option<u32> {
    match pseudo_get(vm, h, key) {
        Some(V::Ref(a)) if matches!(vm.heap.get(a), Some(Obj::Array { .. })) => Some(a),
        _ => None,
    }
}

fn codec_buffer_at(vm: &Vm, arrh: u32, index: i32) -> Option<u32> {
    match vm.heap.get(arrh) {
        Some(Obj::Array { data, .. }) => match data.get(index.max(0) as usize) {
            Some(V::Ref(h)) => Some(*h),
            _ => None,
        },
        _ => None,
    }
}

fn ensure_codec_buffers(vm: &mut Vm, h: u32) {
    if codec_array(vm, h, P_CODEC_INPUT_ARRAY).is_some() {
        return;
    }
    let capacity = pseudo_get(vm, h, P_CODEC_SIZE)
        .map(i64v)
        .unwrap_or(131072)
        .clamp(4096, 1024 * 1024) as usize;
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    for _ in 0..CODEC_SLOTS {
        inputs.push(alloc_byte_buffer(vm, capacity));
        outputs.push(alloc_byte_buffer(vm, capacity));
    }
    let ia = arr(vm, "Ljava/nio/ByteBuffer;", inputs);
    let oa = arr(vm, "Ljava/nio/ByteBuffer;", outputs);
    pseudo_set(vm, h, P_CODEC_INPUT_ARRAY, ia);
    pseudo_set(vm, h, P_CODEC_OUTPUT_ARRAY, oa);
}

fn codec_input_available(vm: &mut Vm, codec: u32, index: i32) {
    if let Some(V::Ref(cb)) = pseudo_get(vm, codec, P_CODEC_CALLBACK) {
        let _ = vm.call_virtual(
            cb,
            "onInputBufferAvailable",
            &[V::Ref(codec), V::I32(index)],
        );
    }
}

fn codec_format_changed(vm: &mut Vm, codec: u32) {
    if let (Some(V::Ref(cb)), Some(fmt)) = (
        pseudo_get(vm, codec, P_CODEC_CALLBACK),
        pseudo_get(vm, codec, P_CODEC_FORMAT),
    ) {
        let _ = vm.call_virtual(cb, "onOutputFormatChanged", &[V::Ref(codec), fmt]);
    }
}

fn format_entries(vm: &Vm, h: u32) -> Vec<(V, V)> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Map(entries),
            ..
        }) => entries.clone(),
        _ => Vec::new(),
    }
}

fn format_get(vm: &Vm, h: u32, key: &str) -> Option<V> {
    format_entries(vm, h)
        .into_iter()
        .find(|(k, _)| sv(vm, *k).as_deref() == Some(key))
        .map(|(_, v)| v)
}

fn format_put(vm: &mut Vm, h: u32, key: V, value: V) {
    let key_string = sv(vm, key).unwrap_or_default();
    let existing = format_entries(vm, h)
        .iter()
        .position(|(k, _)| sv(vm, *k).as_deref() == Some(key_string.as_str()));
    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
        if !matches!(state, HostState::Map(_)) {
            *state = HostState::Map(Vec::new());
        }
        if let HostState::Map(entries) = state {
            if let Some(index) = existing {
                entries[index].1 = value;
            } else {
                entries.push((key, value));
            }
        }
    }
}

fn mint_codec_info(vm: &mut Vm) -> V {
    host(
        vm,
        "Landroid/media/MediaCodecInfo;",
        HostState::StrBuf("ovelo.raw.decoder".into()),
    )
}

fn media_codec_call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    _sig: &str,
    args: &[V],
) -> Option<Option<V>> {
    let this = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    match name {
        "<init>" => Some(None),
        "getCodecInfos" if class == "Landroid/media/MediaCodecList;" => {
            let info = mint_codec_info(vm);
            Some(Some(arr(vm, "Landroid/media/MediaCodecInfo;", vec![info])))
        }
        "getName" if class == "Landroid/media/MediaCodecInfo;" => {
            Some(Some(jstr(vm, "ovelo.raw.decoder")))
        }
        "getSupportedTypes" if class == "Landroid/media/MediaCodecInfo;" => {
            let raw = jstr(vm, "audio/raw");
            Some(Some(arr(vm, "Ljava/lang/String;", vec![raw])))
        }
        "isAlias" | "isEncoder" | "isHardwareAccelerated" | "isVendor"
            if class == "Landroid/media/MediaCodecInfo;" =>
        {
            Some(Some(V::I32(0)))
        }
        "isSoftwareOnly" if class == "Landroid/media/MediaCodecInfo;" => Some(Some(V::I32(1))),
        "getCapabilitiesForType" if class == "Landroid/media/MediaCodecInfo;" => {
            let caps = host(
                vm,
                "Landroid/media/MediaCodecInfo$CodecCapabilities;",
                HostState::Empty,
            );
            if let V::Ref(ch) = caps {
                let level = host(
                    vm,
                    "Landroid/media/MediaCodecInfo$CodecProfileLevel;",
                    HostState::Empty,
                );
                let levels = arr(
                    vm,
                    "Landroid/media/MediaCodecInfo$CodecProfileLevel;",
                    vec![level],
                );
                named_field_write(
                    vm,
                    ch,
                    "Landroid/media/MediaCodecInfo$CodecCapabilities;",
                    "profileLevels",
                    levels,
                );
            }
            Some(Some(caps))
        }
        "getAudioCapabilities" if class == "Landroid/media/MediaCodecInfo$CodecCapabilities;" => {
            Some(Some(host(
                vm,
                "Landroid/media/MediaCodecInfo$AudioCapabilities;",
                HostState::Empty,
            )))
        }
        "getVideoCapabilities" if class == "Landroid/media/MediaCodecInfo$CodecCapabilities;" => {
            Some(Some(host(
                vm,
                "Landroid/media/MediaCodecInfo$VideoCapabilities;",
                HostState::Empty,
            )))
        }
        "isFeatureSupported" | "isFeatureRequired"
            if class == "Landroid/media/MediaCodecInfo$CodecCapabilities;" =>
        {
            Some(Some(V::I32(0)))
        }
        "getMaxInputChannelCount"
            if class == "Landroid/media/MediaCodecInfo$AudioCapabilities;" =>
        {
            Some(Some(V::I32(8)))
        }
        "isSampleRateSupported" if class == "Landroid/media/MediaCodecInfo$AudioCapabilities;" => {
            Some(Some(V::I32(1)))
        }
        "createByCodecName" | "createDecoderByType" | "createEncoderByType" => {
            let v = host(vm, "Landroid/media/MediaCodec;", HostState::Empty);
            Some(Some(v))
        }
        "setCallback" if class == "Landroid/media/MediaCodec;" => {
            pseudo_set(
                vm,
                this,
                P_CODEC_CALLBACK,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            Some(None)
        }
        "configure" if class == "Landroid/media/MediaCodec;" => {
            pseudo_set(
                vm,
                this,
                P_CODEC_FORMAT,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            if let Some(V::Ref(fh)) = args.get(1).copied() {
                if let Some(v) = format_get(vm, fh, "max-input-size") {
                    pseudo_set(vm, this, P_CODEC_SIZE, v);
                }
            }
            ensure_codec_buffers(vm, this);
            Some(None)
        }
        "start" if class == "Landroid/media/MediaCodec;" => {
            ensure_codec_buffers(vm, this);
            pseudo_set(vm, this, P_CODEC_STARTED, V::I32(1));
            let all = (1i64 << CODEC_SLOTS) - 1;
            set_codec_bits(vm, this, P_CODEC_INPUT_AVAIL, all);
            set_codec_bits(vm, this, P_CODEC_INPUT_CLIENT, 0);
            set_codec_bits(vm, this, P_CODEC_OUTPUT_READY, 0);
            set_codec_bits(vm, this, P_CODEC_OUTPUT_CLIENT, 0);
            codec_format_changed(vm, this);
            for i in 0..CODEC_SLOTS as i32 {
                codec_input_available(vm, this, i);
            }
            Some(None)
        }
        "dequeueInputBuffer" if class == "Landroid/media/MediaCodec;" => {
            let avail = codec_bits(vm, this, P_CODEC_INPUT_AVAIL);
            let mut out = -1;
            for i in 0..CODEC_SLOTS {
                if avail & (1i64 << i) != 0 {
                    set_codec_bits(vm, this, P_CODEC_INPUT_AVAIL, avail & !(1i64 << i));
                    set_codec_bits(
                        vm,
                        this,
                        P_CODEC_INPUT_CLIENT,
                        codec_bits(vm, this, P_CODEC_INPUT_CLIENT) | (1i64 << i),
                    );
                    out = i as i32;
                    break;
                }
            }
            Some(Some(V::I32(out)))
        }
        "getInputBuffer" | "getOutputBuffer" if class == "Landroid/media/MediaCodec;" => {
            ensure_codec_buffers(vm, this);
            let key = if name == "getInputBuffer" {
                P_CODEC_INPUT_ARRAY
            } else {
                P_CODEC_OUTPUT_ARRAY
            };
            let index = args.get(1).map(|v| i32v(*v)).unwrap_or(-1);
            let h = codec_array(vm, this, key).and_then(|a| codec_buffer_at(vm, a, index));
            Some(Some(h.map(V::Ref).unwrap_or(V::Ref(0))))
        }
        "queueInputBuffer" if class == "Landroid/media/MediaCodec;" => {
            let index = args.get(1).map(|v| i32v(*v)).unwrap_or(-1);
            let offset = args.get(2).map(|v| i32v(*v)).unwrap_or(0).max(0) as usize;
            let size = args.get(3).map(|v| i32v(*v)).unwrap_or(0).max(0) as usize;
            let pts = args.get(4).map(|v| i64v(*v)).unwrap_or(0);
            let flags = args.get(5).map(|v| i32v(*v)).unwrap_or(0);
            if index >= 0 && index < CODEC_SLOTS as i32 {
                let bit = 1i64 << index;
                if let (Some(ia), Some(oa)) = (
                    codec_array(vm, this, P_CODEC_INPUT_ARRAY),
                    codec_array(vm, this, P_CODEC_OUTPUT_ARRAY),
                ) {
                    if let (Some(input), Some(output)) = (
                        codec_buffer_at(vm, ia, index),
                        codec_buffer_at(vm, oa, index),
                    ) {
                        let bytes = bb_copy_from(vm, input, offset, size);
                        bb_replace(vm, output, &bytes);
                        let entry = host(
                            vm,
                            "Landroid/media/MediaCodec$BufferInfo;",
                            HostState::Empty,
                        );
                        if let V::Ref(eh) = entry {
                            buffer_info_set(vm, eh, 0, bytes.len() as i32, pts, flags);
                        }
                        pseudo_set(vm, output, P_DATA, V::I64(pts));
                        pseudo_set(vm, output, P_FLAGS, V::I32(flags));
                        pseudo_set(vm, output, P_TARGET, V::I32(bytes.len() as i32));
                    }
                }
                set_codec_bits(
                    vm,
                    this,
                    P_CODEC_INPUT_CLIENT,
                    codec_bits(vm, this, P_CODEC_INPUT_CLIENT) & !bit,
                );
                set_codec_bits(
                    vm,
                    this,
                    P_CODEC_OUTPUT_READY,
                    codec_bits(vm, this, P_CODEC_OUTPUT_READY) | bit,
                );
                if let Some(V::Ref(cb)) = pseudo_get(vm, this, P_CODEC_CALLBACK) {
                    let info = host(
                        vm,
                        "Landroid/media/MediaCodec$BufferInfo;",
                        HostState::Empty,
                    );
                    if let V::Ref(ih) = info {
                        buffer_info_set(vm, ih, 0, size as i32, pts, flags);
                        let _ = vm.call_virtual(
                            cb,
                            "onOutputBufferAvailable",
                            &[V::Ref(this), V::I32(index), V::Ref(ih)],
                        );
                    }
                }
            }
            Some(None)
        }
        "dequeueOutputBuffer" if class == "Landroid/media/MediaCodec;" => {
            let ready = codec_bits(vm, this, P_CODEC_OUTPUT_READY);
            let mut out = -1;
            for i in 0..CODEC_SLOTS {
                if ready & (1i64 << i) != 0 {
                    let bit = 1i64 << i;
                    set_codec_bits(vm, this, P_CODEC_OUTPUT_READY, ready & !bit);
                    set_codec_bits(
                        vm,
                        this,
                        P_CODEC_OUTPUT_CLIENT,
                        codec_bits(vm, this, P_CODEC_OUTPUT_CLIENT) | bit,
                    );
                    if let Some(oa) = codec_array(vm, this, P_CODEC_OUTPUT_ARRAY) {
                        if let Some(buf) = codec_buffer_at(vm, oa, i as i32) {
                            if let Some(V::Ref(info)) = args.get(1).copied() {
                                let size =
                                    pseudo_get(vm, buf, P_TARGET).map(i64v).unwrap_or(0) as i32;
                                let pts = pseudo_get(vm, buf, P_DATA).map(i64v).unwrap_or(0);
                                let flags = pseudo_get(vm, buf, P_FLAGS).map(i32v).unwrap_or(0);
                                buffer_info_set(vm, info, 0, size, pts, flags);
                            }
                        }
                    }
                    out = i as i32;
                    break;
                }
            }
            Some(Some(V::I32(out)))
        }
        "releaseOutputBuffer" if class == "Landroid/media/MediaCodec;" => {
            let index = args.get(1).map(|v| i32v(*v)).unwrap_or(-1);
            if index >= 0 && index < CODEC_SLOTS as i32 {
                let bit = 1i64 << index;
                set_codec_bits(
                    vm,
                    this,
                    P_CODEC_OUTPUT_CLIENT,
                    codec_bits(vm, this, P_CODEC_OUTPUT_CLIENT) & !bit,
                );
                set_codec_bits(
                    vm,
                    this,
                    P_CODEC_INPUT_AVAIL,
                    codec_bits(vm, this, P_CODEC_INPUT_AVAIL) | bit,
                );
                codec_input_available(vm, this, index);
            }
            Some(None)
        }
        "flush" if class == "Landroid/media/MediaCodec;" => {
            let all = (1i64 << CODEC_SLOTS) - 1;
            set_codec_bits(vm, this, P_CODEC_INPUT_AVAIL, all);
            set_codec_bits(vm, this, P_CODEC_INPUT_CLIENT, 0);
            set_codec_bits(vm, this, P_CODEC_OUTPUT_READY, 0);
            set_codec_bits(vm, this, P_CODEC_OUTPUT_CLIENT, 0);
            for i in 0..CODEC_SLOTS as i32 {
                codec_input_available(vm, this, i);
            }
            Some(None)
        }
        "getOutputFormat" if class == "Landroid/media/MediaCodec;" => Some(Some(
            pseudo_get(vm, this, P_CODEC_FORMAT)
                .unwrap_or_else(|| host(vm, "Landroid/media/MediaFormat;", HostState::Map(vec![]))),
        )),
        "stop" | "release" | "reset" if class == "Landroid/media/MediaCodec;" => {
            pseudo_set(vm, this, P_CODEC_STARTED, V::I32(0));
            Some(None)
        }
        "setParameters" | "subscribeToVendorParameters" | "unsubscribeFromVendorParameters"
            if class == "Landroid/media/MediaCodec;" =>
        {
            Some(None)
        }
        "set" if class == "Landroid/media/MediaCodec$BufferInfo;" => {
            buffer_info_set(
                vm,
                this,
                args.get(1).map(|v| i32v(*v)).unwrap_or(0),
                args.get(2).map(|v| i32v(*v)).unwrap_or(0),
                args.get(3).map(|v| i64v(*v)).unwrap_or(0),
                args.get(4).map(|v| i32v(*v)).unwrap_or(0),
            );
            Some(None)
        }
        "setString" | "setInteger" | "setLong" | "setFloat" | "setByteBuffer"
            if class == "Landroid/media/MediaFormat;" =>
        {
            if let Some(&key) = args.get(1) {
                format_put(vm, this, key, args.get(2).copied().unwrap_or(V::I32(0)));
            }
            Some(None)
        }
        "containsKey" if class == "Landroid/media/MediaFormat;" => {
            let key = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            Some(Some(V::I32(format_get(vm, this, &key).is_some() as i32)))
        }
        "getString" | "getInteger" | "getLong" | "getFloat" | "getByteBuffer"
            if class == "Landroid/media/MediaFormat;" =>
        {
            let key = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let v = format_get(vm, this, &key).unwrap_or(match name {
                "getString" => jstr(vm, ""),
                "getByteBuffer" => V::Ref(0),
                "getLong" => V::I64(0),
                "getFloat" => V::F32(0.0),
                _ => V::I32(0),
            });
            Some(Some(v))
        }
        "getValueTypeForKey" if class == "Landroid/media/MediaFormat;" => {
            let key = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let ty = match format_get(vm, this, &key) {
                Some(V::I32(_)) => 1,
                Some(V::I64(_)) => 2,
                Some(V::F32(_)) | Some(V::F64(_)) => 3,
                Some(V::Ref(h)) if matches!(vm.heap.get(h), Some(Obj::Str { .. })) => 4,
                Some(V::Ref(_)) => 5,
                _ => 0,
            };
            Some(Some(V::I32(ty)))
        }
        _ => None,
    }
}

fn ringtone_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        // AOSP: getDefaultUri never returns null for a valid type —
        // content://settings/system/{ringtone,notification_sound,alarm_alert}.
        "getDefaultUri" => {
            let kind = match args.first().copied() {
                Some(V::I32(2)) => "notification_sound",
                Some(V::I32(4)) => "alarm_alert",
                _ => "ringtone",
            };
            Some(Some(host(
                vm,
                "Landroid/net/Uri;",
                HostState::StrBuf(format!("content://settings/system/{kind}")),
            )))
        }
        "getRingtone" => Some(Some(host(vm, "Landroid/media/Ringtone;", HostState::Empty))),
        "play" | "stop" if class == "Landroid/media/Ringtone;" => Some(None),
        "isPlaying" if class == "Landroid/media/Ringtone;" => Some(Some(V::I32(0))),
        "getTitle" if class == "Landroid/media/Ringtone;" => Some(Some(jstr(vm, ""))),
        _ => None,
    })
}

fn audio_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    // AudioAttributes$Builder — usage/content-type/flags accumulate on
    // the builder; build() materializes an immutable AudioAttributes
    // carrying them. The attributes only feed playback policy hints on
    // Android, so storing is the whole behavioral contract here.
    if class == "Landroid/media/AudioAttributes$Builder;" {
        return Ok(match name {
            "setUsage" | "setContentType" | "setFlags" | "setLegacyStreamType"
            | "setCapturePreset" | "setAllowedCapturePolicy" | "setSpatializationBehavior"
            | "setHapticChannelsMuted" | "setIsContentSpatialized" => Some(Some(V::Ref(this))),
            "build" => {
                let a = host(vm, "Landroid/media/AudioAttributes;", HostState::Empty);
                Some(Some(a))
            }
            "<init>" => Some(None),
            _ => None,
        });
    }
    if class == "Landroid/media/AudioAttributes;" {
        return Ok(match name {
            "getUsage" => Some(Some(V::I32(0))),
            "getContentType" => Some(Some(V::I32(0))),
            "getFlags" => Some(Some(V::I32(0))),
            _ => Some(None),
        });
    }
    // SoundPool$Builder / SoundPool — the pool is a small integer-id
    // state machine: load() hands out increasing sound ids, play()
    // hands out increasing stream ids, unload/stop release them.
    // There is no host audio backend for short effects today, so
    // playback itself is a no-op — but the id contract is what apps
    // gate on (a 0/negative sound id reads as "load failed" and
    // disables UI feedback paths or, worse, error branches).
    if class == "Landroid/media/SoundPool$Builder;" {
        return Ok(match name {
            "setMaxStreams" | "setAudioAttributes" => Some(Some(V::Ref(this))),
            "build" => {
                let p = host(vm, "Landroid/media/SoundPool;", HostState::Empty);
                if let V::Ref(h) = p {
                    pseudo_set(vm, h, P_SOUNDPOOL_NEXT_SOUND, V::I32(1));
                    pseudo_set(vm, h, P_SOUNDPOOL_NEXT_STREAM, V::I32(1));
                }
                Some(Some(p))
            }
            "<init>" => Some(None),
            _ => None,
        });
    }
    if class == "Landroid/media/SoundPool;" {
        return Ok(match name {
            "<init>" => {
                pseudo_set(vm, this, P_SOUNDPOOL_NEXT_SOUND, V::I32(1));
                pseudo_set(vm, this, P_SOUNDPOOL_NEXT_STREAM, V::I32(1));
                Some(None)
            }
            "load" => {
                let next = match pseudo_get(vm, this, P_SOUNDPOOL_NEXT_SOUND) {
                    Some(V::I32(n)) => n,
                    _ => 1,
                };
                pseudo_set(vm, this, P_SOUNDPOOL_NEXT_SOUND, V::I32(next + 1));
                Some(Some(V::I32(next)))
            }
            "play" => {
                let next = match pseudo_get(vm, this, P_SOUNDPOOL_NEXT_STREAM) {
                    Some(V::I32(n)) => n,
                    _ => 1,
                };
                pseudo_set(vm, this, P_SOUNDPOOL_NEXT_STREAM, V::I32(next + 1));
                Some(Some(V::I32(next)))
            }
            "unload" => Some(Some(V::I32(1))),
            "pause" | "resume" | "stop" | "setVolume" | "setRate" | "setPriority"
            | "setLoop" | "pauseAll" | "resumeAll" | "release" | "autoPause"
            | "autoResume" => Some(None),
            _ => Some(None),
        });
    }
    Ok(match name {
        "<init>" => {
            if class == "Landroid/media/AudioTrack;" && args.len() >= 7 {
                // Legacy streamType/sampleRate/channelConfig/encoding/size/mode ctor.
                pseudo_set(vm, this, P_AUDIO_SAMPLE_RATE, args[2]);
                pseudo_set(vm, this, P_AUDIO_CHANNEL_MASK, args[3]);
                pseudo_set(vm, this, P_AUDIO_ENCODING, args[4]);
                pseudo_set(vm, this, P_AUDIO_BUFFER_SIZE, args[5]);
            }
            Some(None)
        }
        "setSampleRate" => {
            pseudo_set(
                vm,
                this,
                P_AUDIO_SAMPLE_RATE,
                args.get(1).copied().unwrap_or(V::I32(0)),
            );
            Some(Some(args[0]))
        }
        "setChannelMask" | "setChannelConfig" => {
            pseudo_set(
                vm,
                this,
                P_AUDIO_CHANNEL_MASK,
                args.get(1).copied().unwrap_or(V::I32(0)),
            );
            Some(Some(args[0]))
        }
        "setEncoding" => {
            pseudo_set(
                vm,
                this,
                P_AUDIO_ENCODING,
                args.get(1).copied().unwrap_or(V::I32(0)),
            );
            Some(Some(args[0]))
        }
        "setAudioFormat" => {
            pseudo_set(
                vm,
                this,
                P_TARGET,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            if let Some(&V::Ref(fh)) = args.get(1) {
                copy_audio_fields(vm, fh, this);
            }
            Some(Some(args[0]))
        }
        "setBufferSizeInBytes" => {
            pseudo_set(
                vm,
                this,
                P_AUDIO_BUFFER_SIZE,
                args.get(1).copied().unwrap_or(V::I32(0)),
            );
            Some(Some(args[0]))
        }
        "setSessionId" => {
            pseudo_set(
                vm,
                this,
                P_AUDIO_SESSION,
                args.get(1).copied().unwrap_or(V::I32(0)),
            );
            Some(Some(args[0]))
        }
        "setTransferMode" => {
            pseudo_set(
                vm,
                this,
                P_AUDIO_TRANSFER,
                args.get(1).copied().unwrap_or(V::I32(0)),
            );
            Some(Some(args[0]))
        }
        "setOffloadedPlayback" | "setPerformanceMode" => Some(Some(args[0])),
        "setWillPauseWhenDucked" | "setAcceptsDelayedFocusGain" => Some(Some(args[0])),
        "setOnAudioFocusChangeListener" => Some(Some(args[0])),
        "build" if class == "Landroid/media/AudioFocusRequest$Builder;" => Some(Some(host(
            vm,
            "Landroid/media/AudioFocusRequest;",
            HostState::Empty,
        ))),
        "requestAudioFocus" | "abandonAudioFocusRequest" | "abandonAudioFocus" => {
            Some(Some(V::I32(1)))
        }
        "generateAudioSessionId" => Some(Some(V::I32(1))),
        // There is no video decoder in the runtime. In particular an
        // audio-only file must not produce a typed placeholder Bitmap:
        // Glide treats that as a successful video frame and displays
        // whatever bytes the placeholder pipeline later accumulates.
        "getFrameAtTime" | "getScaledFrameAtTime" | "getFrameAtIndex"
            if class == "Landroid/media/MediaMetadataRetriever;" =>
        {
            Some(Some(V::Ref(0)))
        }
        "getEmbeddedPicture" if class == "Landroid/media/MediaMetadataRetriever;" => {
            Some(Some(V::Ref(0)))
        }
        "setDataSource" if class == "Landroid/media/MediaMetadataRetriever;" => {
            let path = if args.len() >= 3 {
                sv(vm, args.get(2).copied().unwrap_or(V::Ref(0)))
                    .and_then(|uri| media_uri_path(vm, &uri))
            } else {
                sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                    .and_then(|uri| media_uri_path(vm, &uri))
            };
            if let Some(path) = path {
                let pv = jstr(vm, &path);
                pseudo_set(vm, this, P_DATA, pv);
            }
            Some(None)
        }
        "extractMetadata" | "extractMetadataAtTime"
            if class == "Landroid/media/MediaMetadataRetriever;" =>
        {
            let key = args.get(1).map(|v| i32v(*v)).unwrap_or(-1);
            if key != 9 {
                return Ok(Some(Some(V::Ref(0))));
            }
            let guest = pseudo_get(vm, this, P_DATA)
                .and_then(|v| sv(vm, v))
                .unwrap_or_default();
            let Some(ms) = audio_file_duration_ms(vm, &guest) else {
                return Ok(Some(Some(V::Ref(0))));
            };
            Some(Some(jstr(vm, &ms.to_string())))
        }
        "setAudioSource" if class == "Landroid/media/AudioRecord$Builder;" => Some(Some(args[0])),
        "build" if class == "Landroid/media/AudioRecord$Builder;" => {
            let v = host(vm, "Landroid/media/AudioRecord;", HostState::Empty);
            if let V::Ref(h) = v {
                // The builder overload used by simple recorders does not
                // expose the sample rate unless a format supplied one. Use
                // Android's common 44.1kHz default so x-scale calculations
                // do not divide by zero.
                pseudo_set(vm, h, P_AUDIO_SAMPLE_RATE, V::I32(44100));
            }
            Some(Some(v))
        }
        "build" if class == "Landroid/media/AudioFormat$Builder;" => {
            let v = host(vm, "Landroid/media/AudioFormat;", HostState::Empty);
            if let V::Ref(fh) = v {
                copy_audio_fields(vm, this, fh);
            }
            Some(Some(v))
        }
        "build" if class == "Landroid/media/AudioTrack$Builder;" => {
            Some(Some(mint_audio_track(vm, this)))
        }
        "build" if class == "Landroid/media/session/PlaybackState$Builder;" => Some(Some(
            playback_state_copy(vm, this, "Landroid/media/session/PlaybackState;"),
        )),
        "build" if class == "Landroid/media/session/PlaybackState$CustomAction$Builder;" => {
            Some(Some(playback_state_copy(
                vm,
                this,
                "Landroid/media/session/PlaybackState$CustomAction;",
            )))
        }
        "setState" if class == "Landroid/media/session/PlaybackState$Builder;" => {
            pseudo_set(
                vm,
                this,
                P_PLAY_STATE,
                args.get(1).copied().unwrap_or(V::I32(0)),
            );
            pseudo_set(
                vm,
                this,
                P_PLAY_POSITION,
                args.get(2).copied().unwrap_or(V::I64(0)),
            );
            pseudo_set(
                vm,
                this,
                P_PLAY_SPEED,
                args.get(3).copied().unwrap_or(V::F32(1.0)),
            );
            Some(Some(args[0]))
        }
        "setActions" => {
            pseudo_set(
                vm,
                this,
                P_PLAY_ACTIONS,
                args.get(1).copied().unwrap_or(V::I64(0)),
            );
            Some(Some(args[0]))
        }
        "setBufferedPosition"
        | "setActiveQueueItemId"
        | "setErrorMessage"
        | "setExtras"
        | "addCustomAction" => Some(Some(args[0])),
        "getMinBufferSize" => {
            // Static overload: (sampleRate, channelMask, encoding).
            let rate = args.first().map(|v| i64v(*v)).unwrap_or(8000).max(1);
            let mask = args.get(1).map(|v| i64v(*v)).unwrap_or(4);
            let channels = mask.count_ones().max(1) as i64;
            Some(Some(V::I32((rate * channels).max(2048) as i32)))
        }
        "getState" if class == "Landroid/media/AudioTrack;" => Some(Some(V::I32(1))),
        "getState" if class == "Landroid/media/AudioRecord;" => Some(Some(V::I32(1))),
        "getRecordingState" if class == "Landroid/media/AudioRecord;" => Some(Some(V::I32(3))),
        "startRecording" | "stop" | "release" if class == "Landroid/media/AudioRecord;" => {
            Some(None)
        }
        "read" if class == "Landroid/media/AudioRecord;" => {
            // Without a host microphone, expose a valid silent input rather
            // than failing construction. This keeps oscilloscope/tuner style
            // apps interactive while reporting no signal.
            let array_form = args.len() >= 4;
            let (off, count) = if array_form {
                (
                    args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0),
                    args.get(3).map(|v| i64v(*v).max(0) as usize).unwrap_or(0),
                )
            } else {
                (
                    0,
                    args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0),
                )
            };
            if let Some(V::Ref(h)) = args.get(1).copied() {
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(h) {
                    for v in data.iter_mut().skip(off).take(count) {
                        *v = V::I32(0);
                    }
                }
            }
            Some(Some(V::I32(count as i32)))
        }

        "play" => {
            if crate::dbg_flag("AUDIODBG") {
                eprintln!(
                    "[audio] play rate={} enc={} ch={:#x} frame={} cap={} written={}",
                    pseudo_i64(vm, this, P_AUDIO_SAMPLE_RATE),
                    pseudo_i64(vm, this, P_AUDIO_ENCODING),
                    pseudo_i64(vm, this, P_AUDIO_CHANNEL_MASK),
                    audio_frame_size(vm, this),
                    pseudo_i64(vm, this, P_AUDIO_BUFFER_SIZE),
                    pseudo_i64(vm, this, P_AUDIO_WRITTEN)
                );
            }
            audio_update_consumed(vm, this);
            pseudo_set(vm, this, P_AUDIO_PLAY_STATE, V::I32(3));
            pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(1));
            pseudo_set(vm, this, P_AUDIO_START_MS, V::I64(now_ms()));
            pseudo_set(vm, this, P_AUDIO_RESUME_ON_WRITE, V::I32(0));
            Some(None)
        }
        "setAudioSource" | "setOutputFormat" | "setAudioEncoder"
            if class == "Landroid/media/MediaRecorder;" =>
        {
            Some(None)
        }
        "setAudioSamplingRate" if class == "Landroid/media/MediaRecorder;" => {
            pseudo_set(
                vm,
                this,
                P_AUDIO_SAMPLE_RATE,
                args.get(1).copied().unwrap_or(V::I32(0)),
            );
            Some(None)
        }
        "setAudioEncodingBitRate" | "setAudioChannels" | "setMaxDuration" | "setMaxFileSize"
            if class == "Landroid/media/MediaRecorder;" =>
        {
            Some(None)
        }
        "setOutputFile" if class == "Landroid/media/MediaRecorder;" => {
            if let Some(path) = io::stream_arg_path(vm, args.get(1).copied().unwrap_or(V::Ref(0))) {
                let pv = jstr(vm, &path);
                pseudo_set(vm, this, P_DATA, pv);
            }
            Some(None)
        }
        "prepare" if class == "Landroid/media/MediaRecorder;" => Some(None),
        "start" if class == "Landroid/media/MediaRecorder;" => {
            pseudo_set(vm, this, P_AUDIO_START_MS, V::I64(now_ms()));
            pseudo_set(vm, this, P_PLAY_POSITION, V::I64(0));
            pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(1));
            Some(None)
        }
        "pause" if class == "Landroid/media/MediaRecorder;" => {
            if pseudo_i64(vm, this, P_AUDIO_PLAYING) != 0 {
                let elapsed = recorder_elapsed_ms(vm, this);
                pseudo_set(vm, this, P_PLAY_POSITION, V::I64(elapsed));
                pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(0));
            }
            Some(None)
        }
        "resume" if class == "Landroid/media/MediaRecorder;" => {
            if pseudo_i64(vm, this, P_AUDIO_PLAYING) == 0 {
                pseudo_set(vm, this, P_AUDIO_START_MS, V::I64(now_ms()));
                pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(1));
            }
            Some(None)
        }
        "stop" if class == "Landroid/media/MediaRecorder;" => {
            finish_media_recording(vm, this);
            Some(None)
        }
        "reset" if class == "Landroid/media/MediaRecorder;" => {
            pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(0));
            pseudo_set(vm, this, P_PLAY_POSITION, V::I64(0));
            pseudo_set(vm, this, P_DATA, V::Ref(0));
            Some(None)
        }
        "release" if class == "Landroid/media/MediaRecorder;" => {
            if pseudo_i64(vm, this, P_AUDIO_PLAYING) != 0 {
                finish_media_recording(vm, this);
            }
            Some(None)
        }
        "getMaxAmplitude" if class == "Landroid/media/MediaRecorder;" => Some(Some(V::I32(
            if pseudo_i64(vm, this, P_AUDIO_PLAYING) != 0 {
                // No microphone device is exposed in the desktop sandbox;
                // report a low ambient level rather than a dead zero so
                // recorder visualizations keep animating.
                1200
            } else {
                0
            },
        ))),
        "setDataSource" if class == "Landroid/media/MediaPlayer;" => {
            let path = if args.len() >= 3 {
                sv(vm, args.get(2).copied().unwrap_or(V::Ref(0)))
                    .and_then(|uri| media_uri_path(vm, &uri))
            } else {
                sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                    .and_then(|uri| media_uri_path(vm, &uri))
            };
            if let Some(path) = path {
                let duration = audio_file_duration_ms(vm, &path).unwrap_or(0) as i64;
                pseudo_set(vm, this, P_AUDIO_BUFFER_SIZE, V::I64(duration));
                let pv = jstr(vm, &path);
                pseudo_set(vm, this, P_DATA, pv);
            }
            Some(None)
        }
        "setWakeMode"
        | "setAudioAttributes"
        | "setAudioStreamType"
        | "setVolume"
        | "setLooping"
        | "setScreenOnWhilePlaying"
            if class == "Landroid/media/MediaPlayer;" =>
        {
            Some(None)
        }
        "setOnPreparedListener" if class == "Landroid/media/MediaPlayer;" => {
            pseudo_set(
                vm,
                this,
                P_MEDIA_PREPARED,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            Some(None)
        }
        "setOnErrorListener" | "setOnInfoListener" | "setOnBufferingUpdateListener"
            if class == "Landroid/media/MediaPlayer;" =>
        {
            // Playback never errors/buffers in the local-file model; the
            // listener registration itself is absorbed.
            Some(None)
        }
        "setOnCompletionListener" if class == "Landroid/media/MediaPlayer;" => {
            pseudo_set(
                vm,
                this,
                P_MEDIA_COMPLETION,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            Some(None)
        }
        "prepare" if class == "Landroid/media/MediaPlayer;" => Some(None),
        "prepareAsync" if class == "Landroid/media/MediaPlayer;" => {
            if let Some(V::Ref(listener)) = pseudo_get(vm, this, P_MEDIA_PREPARED) {
                if listener != 0 {
                    let _ = vm.call_virtual(listener, "onPrepared", &[V::Ref(this)]);
                }
            }
            Some(None)
        }
        "start" if class == "Landroid/media/MediaPlayer;" => {
            if pseudo_i64(vm, this, P_AUDIO_PLAYING) == 0 {
                let duration = pseudo_i64(vm, this, P_AUDIO_BUFFER_SIZE).max(0);
                if duration > 0 && pseudo_i64(vm, this, P_PLAY_POSITION) >= duration {
                    pseudo_set(vm, this, P_PLAY_POSITION, V::I64(0));
                }
                pseudo_set(vm, this, P_AUDIO_START_MS, V::I64(now_ms()));
                pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(1));
            }
            Some(None)
        }
        "pause" if class == "Landroid/media/MediaPlayer;" => {
            let pos = media_player_position_ms(vm, this);
            pseudo_set(vm, this, P_PLAY_POSITION, V::I64(pos));
            pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(0));
            Some(None)
        }
        "stop" if class == "Landroid/media/MediaPlayer;" => {
            pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(0));
            pseudo_set(vm, this, P_PLAY_POSITION, V::I64(0));
            Some(None)
        }
        "reset" if class == "Landroid/media/MediaPlayer;" => {
            pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(0));
            pseudo_set(vm, this, P_PLAY_POSITION, V::I64(0));
            pseudo_set(vm, this, P_AUDIO_BUFFER_SIZE, V::I64(0));
            pseudo_set(vm, this, P_DATA, V::Ref(0));
            Some(None)
        }
        "release" if class == "Landroid/media/MediaPlayer;" => {
            pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(0));
            Some(None)
        }
        "seekTo" if class == "Landroid/media/MediaPlayer;" => {
            let pos = i64v(args.get(1).copied().unwrap_or(V::I64(0))).max(0);
            pseudo_set(vm, this, P_PLAY_POSITION, V::I64(pos));
            if pseudo_i64(vm, this, P_AUDIO_PLAYING) != 0 {
                pseudo_set(vm, this, P_AUDIO_START_MS, V::I64(now_ms()));
            }
            Some(None)
        }
        "getCurrentPosition" if class == "Landroid/media/MediaPlayer;" => Some(Some(V::I32(
            media_player_position_ms(vm, this).min(i32::MAX as i64) as i32,
        ))),
        "getDuration" if class == "Landroid/media/MediaPlayer;" => Some(Some(V::I32(
            pseudo_i64(vm, this, P_AUDIO_BUFFER_SIZE).min(i32::MAX as i64) as i32,
        ))),
        "isPlaying" if class == "Landroid/media/MediaPlayer;" => {
            let _ = media_player_position_ms(vm, this);
            Some(Some(V::I32(pseudo_i64(vm, this, P_AUDIO_PLAYING) as i32)))
        }
        "setAudioAttributes" => Some(Some(args[0])),
        "pause" | "stop" | "flush" => {
            if name == "flush" {
                pseudo_set(vm, this, P_AUDIO_CONSUMED_BASE, V::I64(0));
                pseudo_set(vm, this, P_AUDIO_WRITTEN, V::I64(0));
            } else {
                audio_update_consumed(vm, this);
                if name == "pause" {
                    pseudo_set(vm, this, P_AUDIO_PLAY_STATE, V::I32(2));
                    pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(0));
                    pseudo_set(vm, this, P_AUDIO_RESUME_ON_WRITE, V::I32(0));
                } else {
                    let written = pseudo_i64(vm, this, P_AUDIO_WRITTEN);
                    let consumed = pseudo_i64(vm, this, P_AUDIO_CONSUMED_BASE);
                    pseudo_set(vm, this, P_AUDIO_RESUME_ON_WRITE, V::I32(1));
                    if written > consumed {
                        pseudo_set(vm, this, P_AUDIO_PLAY_STATE, V::I32(4));
                        pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(1));
                    } else {
                        pseudo_set(vm, this, P_AUDIO_CONSUMED_BASE, V::I64(0));
                        pseudo_set(vm, this, P_AUDIO_WRITTEN, V::I64(0));
                        pseudo_set(vm, this, P_AUDIO_PLAY_STATE, V::I32(1));
                        pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(0));
                    }
                }
            }
            if crate::dbg_flag("AUDIODBG") {
                eprintln!(
                    "[audio] {name} h{this} state={}",
                    audio_track_state(vm, this)
                );
            }
            Some(None)
        }
        "release" => {
            audio_update_consumed(vm, this);
            pseudo_set(vm, this, P_AUDIO_PLAY_STATE, V::I32(1));
            pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(0));
            Some(None)
        }
        "write" => {
            let requested = if matches!(args.get(1), Some(V::Ref(h)) if matches!(vm.heap.get(*h), Some(Obj::Array { .. }))) {
                args.get(3).map(|v| i64v(*v)).unwrap_or(0)
            } else {
                args.get(2).map(|v| i64v(*v)).unwrap_or(0)
            }
            .max(0);
            let byte_buffer = matches!(args.get(1), Some(V::Ref(h)) if matches!(vm.heap.get(*h), Some(Obj::Host { .. })));
            let nonblocking = byte_buffer && args.get(3).map(|v| i32v(*v)) == Some(1);
            let mut written = pseudo_i64(vm, this, P_AUDIO_WRITTEN);
            let capacity = pseudo_i64(vm, this, P_AUDIO_BUFFER_SIZE).max(0);
            let worker = vm.cur_thread != 0 && vm.cur_thread != vm.main_thread_h;
            let mut accepted = 0i64;
            while accepted < requested {
                audio_update_consumed(vm, this);
                written = pseudo_i64(vm, this, P_AUDIO_WRITTEN);
                let consumed = pseudo_i64(vm, this, P_AUDIO_CONSUMED_BASE);
                let available = (capacity - (written - consumed).max(0)).max(0);
                let n = (requested - accepted).min(available);
                if n > 0 {
                    written += n;
                    accepted += n;
                    pseudo_set(vm, this, P_AUDIO_WRITTEN, V::I64(written));
                    if pseudo_i64(vm, this, P_AUDIO_RESUME_ON_WRITE) != 0
                        && matches!(audio_track_state(vm, this), 1 | 4)
                    {
                        pseudo_set(vm, this, P_AUDIO_PLAY_STATE, V::I32(3));
                        pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(1));
                        pseudo_set(vm, this, P_AUDIO_START_MS, V::I64(now_ms()));
                        pseudo_set(vm, this, P_AUDIO_RESUME_ON_WRITE, V::I32(0));
                    }
                    if let Some(&V::Ref(bh)) = args.get(1) {
                        if matches!(vm.heap.get(bh), Some(Obj::Host { .. })) {
                            let pos =
                                i32v(pseudo_get(vm, bh, P_BBUF_POS).unwrap_or(V::I32(0))).max(0);
                            let lim = pseudo_get(vm, bh, P_BBUF_LIM)
                                .map(|v| i32v(v).max(0))
                                .unwrap_or(i32::MAX);
                            pseudo_set(vm, bh, P_BBUF_POS, V::I32((pos + n as i32).min(lim)));
                        }
                    }
                    continue;
                }
                if !worker || nonblocking {
                    break;
                }
                // A stream-mode AudioTrack write blocks until playback
                // consumes enough buffered bytes. Keep the dex stack intact
                // and interleave queued work in small slices; unwinding here
                // re-runs the renderer from its top and multiplies every
                // allocation in the media pipeline.
                let wait_started = super::now_ms() as u64;
                loop {
                    let playing = pseudo_i64(vm, this, P_AUDIO_PLAYING) != 0;
                    let paused_out = !playing && super::now_ms() as u64 - wait_started >= 10;
                    if paused_out {
                        break;
                    }
                    match vm.park_drain_within(10) {
                        Ok(()) => {}
                        Err(crate::E::Vm(e)) if e.cause().starts_with("ovelo.park") => {
                            std::thread::sleep(std::time::Duration::from_millis(1));
                        }
                        Err(e) => return Err(e),
                    }
                    audio_update_consumed(vm, this);
                    written = pseudo_i64(vm, this, P_AUDIO_WRITTEN);
                    let consumed = pseudo_i64(vm, this, P_AUDIO_CONSUMED_BASE);
                    if capacity - (written - consumed).max(0) > 0 {
                        break;
                    }
                }
                audio_update_consumed(vm, this);
                written = pseudo_i64(vm, this, P_AUDIO_WRITTEN);
                let consumed = pseudo_i64(vm, this, P_AUDIO_CONSUMED_BASE);
                if capacity - (written - consumed).max(0) <= 0 {
                    break;
                }
            }
            if crate::dbg_flag("AUDIODBG") {
                eprintln!(
                    "[audio] write requested={} accepted={} total={} capacity={} consumed={} playing={}",
                    requested,
                    accepted,
                    written,
                    capacity,
                    pseudo_i64(vm, this, P_AUDIO_CONSUMED_BASE),
                    pseudo_i64(vm, this, P_AUDIO_PLAYING)
                );
            }
            Some(Some(V::I32(accepted as i32)))
        }
        "getPlaybackHeadPosition" => {
            let frame = audio_frame_size(vm, this).max(1);
            audio_update_consumed(vm, this);
            let consumed_frames = pseudo_i64(vm, this, P_AUDIO_CONSUMED_BASE) / frame;
            let out = (consumed_frames & 0xffff_ffff) as i32;
            if crate::dbg_flag("AUDIODBG") {
                eprintln!(
                    "[audio] head={} consumed_frames={} playing={}",
                    out,
                    consumed_frames,
                    pseudo_i64(vm, this, P_AUDIO_PLAYING)
                );
            }
            Some(Some(V::I32(out)))
        }
        "getSampleRate" => Some(Some(V::I32(
            pseudo_i64(vm, this, P_AUDIO_SAMPLE_RATE).max(0) as i32,
        ))),
        "getChannelConfiguration" | "getChannelMask" => Some(Some(V::I32(
            pseudo_i64(vm, this, P_AUDIO_CHANNEL_MASK).max(0) as i32,
        ))),
        "getEncoding" => Some(Some(V::I32(
            pseudo_i64(vm, this, P_AUDIO_ENCODING).max(0) as i32
        ))),
        "getBufferSizeInFrames" => {
            let frame = audio_frame_size(vm, this).max(1);
            Some(Some(V::I32(
                (pseudo_i64(vm, this, P_AUDIO_BUFFER_SIZE) / frame).max(0) as i32,
            )))
        }
        "getBufferSizeInBytes" => Some(Some(V::I32(
            pseudo_i64(vm, this, P_AUDIO_BUFFER_SIZE).max(0) as i32,
        ))),
        "getAudioSessionId" => Some(Some(V::I32(
            pseudo_i64(vm, this, P_AUDIO_SESSION).max(0) as i32
        ))),
        "getState" if class == "Landroid/media/session/PlaybackState;" => {
            Some(Some(V::I32(pseudo_i64(vm, this, P_PLAY_STATE) as i32)))
        }
        "getPosition" => Some(Some(V::I64(pseudo_i64(vm, this, P_PLAY_POSITION)))),
        "getPlaybackSpeed" => Some(Some(V::F32(
            pseudo_get(vm, this, P_PLAY_SPEED).map(f64v).unwrap_or(1.0) as f32,
        ))),
        "getActions" => Some(Some(V::I64(pseudo_i64(vm, this, P_PLAY_ACTIONS)))),
        "setVolume"
        | "setStereoVolume"
        | "setPlaybackParams"
        | "setPlaybackPositionUpdateListener"
        | "setPositionNotificationPeriod"
        | "setNotificationMarkerPosition"
        | "registerStreamEventCallback"
        | "unregisterStreamEventCallback"
        | "addOnCodecConfigChangedListener"
        | "removeOnCodecConfigChangedListener" => {
            if name == "setVolume" || name == "setStereoVolume" {
                Some(Some(V::I32(0)))
            } else {
                Some(None)
            }
        }
        "getUnderrunCount" | "getPositionNotificationPeriod" | "getNotificationMarkerPosition" => {
            Some(Some(V::I32(0)))
        }
        "getTimestamp" => Some(Some(V::I32(0))),
        "getAudioFormat" => Some(Some(pseudo_get(vm, this, P_TARGET).unwrap_or(V::Ref(0)))),
        _ => None,
    })
}

fn audio_file_duration_ms(vm: &Vm, guest_path: &str) -> Option<u64> {
    if guest_path.is_empty() {
        return None;
    }
    let data = std::fs::read(io::fspath(vm, guest_path)).ok()?;
    wav_duration_ms(&data).or_else(|| mp4_duration_ms(&data))
}

fn wav_duration_ms(data: &[u8]) -> Option<u64> {
    if data.len() < 12 || &data[..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return None;
    }
    let mut off = 12usize;
    let mut byte_rate = 0u64;
    let mut data_len = 0u64;
    while off + 8 <= data.len() {
        let tag = &data[off..off + 4];
        let len = u32::from_le_bytes(data[off + 4..off + 8].try_into().ok()?) as usize;
        let body = off + 8;
        if body + len > data.len() {
            break;
        }
        if tag == b"fmt " && len >= 12 {
            byte_rate = u32::from_le_bytes(data[body + 8..body + 12].try_into().ok()?) as u64;
        } else if tag == b"data" {
            data_len = len as u64;
        }
        off = body + len + (len & 1);
    }
    if byte_rate > 0 && data_len > 0 {
        Some(data_len * 1000 / byte_rate)
    } else {
        None
    }
}

fn mp4_duration_ms(data: &[u8]) -> Option<u64> {
    mp4_box_duration(data, 0, data.len(), 0)
}

fn mp4_box_duration(data: &[u8], mut off: usize, end: usize, depth: u8) -> Option<u64> {
    if depth > 6 {
        return None;
    }
    while off + 8 <= end.min(data.len()) {
        let mut len = u32::from_be_bytes(data[off..off + 4].try_into().ok()?) as u64;
        let tag = &data[off + 4..off + 8];
        let mut header = 8usize;
        if len == 1 {
            if off + 16 > data.len() {
                return None;
            }
            len = u64::from_be_bytes(data[off + 8..off + 16].try_into().ok()?);
            header = 16;
        } else if len == 0 {
            len = (end - off) as u64;
        }
        if len < header as u64 || off + len as usize > data.len() {
            return None;
        }
        let body = off + header;
        let box_end = off + len as usize;
        if tag == b"mvhd" && body + 20 <= box_end {
            let version = data[body];
            let (timescale, duration) = if version == 1 {
                if body + 32 > box_end {
                    return None;
                }
                (
                    u32::from_be_bytes(data[body + 20..body + 24].try_into().ok()?) as u64,
                    u64::from_be_bytes(data[body + 24..body + 32].try_into().ok()?),
                )
            } else {
                (
                    u32::from_be_bytes(data[body + 12..body + 16].try_into().ok()?) as u64,
                    u32::from_be_bytes(data[body + 16..body + 20].try_into().ok()?) as u64,
                )
            };
            return duration.checked_mul(1000)?.checked_div(timescale);
        }
        if matches!(
            tag,
            b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"edts"
        ) {
            if let Some(found) = mp4_box_duration(data, body, box_end, depth + 1) {
                return Some(found);
            }
        }
        off = box_end;
    }
    None
}

fn media_player_position_ms(vm: &mut Vm, this: u32) -> i64 {
    let duration = pseudo_i64(vm, this, P_AUDIO_BUFFER_SIZE).max(0);
    let base = pseudo_i64(vm, this, P_PLAY_POSITION).max(0);
    let mut pos = base;
    if pseudo_i64(vm, this, P_AUDIO_PLAYING) != 0 {
        pos += (now_ms() - pseudo_i64(vm, this, P_AUDIO_START_MS)).max(0);
    }
    if duration > 0 && pos >= duration && pseudo_i64(vm, this, P_AUDIO_PLAYING) != 0 {
        pos = duration;
        pseudo_set(vm, this, P_PLAY_POSITION, V::I64(duration));
        pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(0));
        if let Some(V::Ref(listener)) = pseudo_get(vm, this, P_MEDIA_COMPLETION) {
            if listener != 0 {
                let _ = vm.call_virtual(listener, "onCompletion", &[V::Ref(this)]);
            }
        }
    }
    if duration > 0 {
        pos.min(duration)
    } else {
        pos
    }
}

fn recorder_elapsed_ms(vm: &Vm, this: u32) -> i64 {
    let elapsed = pseudo_i64(vm, this, P_PLAY_POSITION).max(0);
    if pseudo_i64(vm, this, P_AUDIO_PLAYING) == 0 {
        return elapsed;
    }
    elapsed + (now_ms() - pseudo_i64(vm, this, P_AUDIO_START_MS)).max(0)
}

fn finish_media_recording(vm: &mut Vm, this: u32) {
    let elapsed = recorder_elapsed_ms(vm, this).max(250);
    pseudo_set(vm, this, P_AUDIO_PLAYING, V::I32(0));
    pseudo_set(vm, this, P_PLAY_POSITION, V::I64(elapsed));
    let guest = pseudo_get(vm, this, P_DATA)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default();
    if guest.is_empty() {
        return;
    }
    let path = io::fspath(vm, &guest);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let rate = pseudo_i64(vm, this, P_AUDIO_SAMPLE_RATE).clamp(8_000, 48_000) as u32;
    write_silent_recording(&path, elapsed as u64, rate);
}

fn silent_wav(duration_ms: u64, sample_rate: u32) -> Vec<u8> {
    let frames = (sample_rate as u64 * duration_ms / 1000).max(1);
    let data_len = u32::try_from(frames.saturating_mul(2)).unwrap_or(u32::MAX - 44);
    let mut out = Vec::with_capacity(data_len as usize + 44);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32.saturating_add(data_len)).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate.saturating_mul(2)).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.resize(out.len() + data_len as usize, 0);
    out
}

fn write_silent_recording(path: &std::path::Path, duration_ms: u64, sample_rate: u32) {
    let wav = silent_wav(duration_ms, sample_rate);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "m4a" | "mp4" | "aac" | "3gp") {
        let stamp = format!("ovelo-rec-{}-{}", std::process::id(), now_ms());
        let dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));
        let input = dir.join(format!("{stamp}.wav"));
        let encoded = dir.join(format!("{stamp}.out"));
        if std::fs::write(&input, &wav).is_ok() {
            let ok = std::process::Command::new("afconvert")
                .arg("-f")
                .arg("m4af")
                .arg("-d")
                .arg("aac")
                .arg("-b")
                .arg("128000")
                .arg(&input)
                .arg(&encoded)
                .output()
                .is_ok_and(|out| out.status.success() && encoded.is_file());
            if ok && std::fs::rename(&encoded, path).is_ok() {
                let _ = std::fs::remove_file(&input);
                return;
            }
        }
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&encoded);
    }
    let _ = std::fs::write(path, wav);
}

fn mint_notification(vm: &mut Vm) -> V {
    let notification = host(vm, "Landroid/app/Notification;", HostState::Empty);
    if let V::Ref(nh) = notification {
        let extras = vm.alloc_host("Landroid/os/Bundle;", HostState::Map(Vec::new()));
        pseudo_set(vm, nh, P_DATA, V::Ref(extras));
    }
    notification
}

fn notification_target(vm: &mut Vm, builder: V) -> V {
    if let V::Ref(bh) = builder {
        if let Some(v) = pseudo_get(vm, bh, P_TARGET) {
            if !matches!(v, V::Ref(0) | V::I32(0)) {
                return v;
            }
        }
        let notification = mint_notification(vm);
        pseudo_set(vm, bh, P_TARGET, notification);
        notification
    } else {
        V::Ref(0)
    }
}

fn notification_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "<init>" => {
            if class == "Landroid/app/Notification;" {
                if let Some(V::Ref(nh)) = args.first() {
                    let extras = vm.alloc_host("Landroid/os/Bundle;", HostState::Map(Vec::new()));
                    pseudo_set(vm, *nh, P_DATA, V::Ref(extras));
                }
            } else if class == "Landroid/app/Notification$Builder;" {
                let notification = mint_notification(vm);
                if let Some(V::Ref(bh)) = args.first() {
                    pseudo_set(vm, *bh, P_TARGET, notification);
                }
            } else if class == "Landroid/app/Notification$Action$Builder;" {
                // Both constructors end (…, CharSequence title,
                // PendingIntent): loose-scan the trailing args for the
                // first string ref; the pending intent sits at index 3.
                if let Some(V::Ref(bh)) = args.first().copied() {
                    for a in &args[1..] {
                        if let V::Ref(h) = a {
                            if vm.heap.str_val(*h).is_some() {
                                pseudo_set(vm, bh, view::P_NOTIF_TITLE, *a);
                                break;
                            }
                        }
                    }
                    if let Some(pi) = args
                        .get(3)
                        .copied()
                        .filter(|v| matches!(v, V::Ref(h) if *h != 0))
                    {
                        pseudo_set(vm, bh, view::P_NOTIF_CONTENT_INTENT, pi);
                    }
                }
            }
            // BigTextStyle init needs nothing — the style object is live.
            Some(None)
        }
        // Notification$Action$Builder: media notification buttons are
        // built through it; init carries the title/PI in pseudo slots.
        "build" if class == "Landroid/app/Notification$Action$Builder;" => {
            let action = host(vm, "Landroid/app/Notification$Action;", HostState::Empty);
            if let (V::Ref(bh), V::Ref(ah)) = (args[0], action) {
                for key in [view::P_NOTIF_TITLE, view::P_NOTIF_CONTENT_INTENT] {
                    if let Some(v) = pseudo_get(vm, bh, key) {
                        pseudo_set(vm, ah, key, v);
                    }
                }
            }
            Some(Some(action))
        }
        n if class == "Landroid/app/Notification$Action$Builder;" && n.starts_with("set") => {
            Some(Some(args[0]))
        }
        "addExtras" | "addRemoteInput" | "setAllowGeneratedReplies"
        | "setAuthenticationRequired" | "setContextual" | "setSemanticAction"
            if class == "Landroid/app/Notification$Action$Builder;" =>
        {
            Some(Some(args[0]))
        }
        // BigTextStyle: the expanded-body style media players use. The
        // big text replaces the notification body when the style is
        // applied through Builder.setStyle.
        "bigText" | "setBigContentTitle" | "setSummaryText"
            if class == "Landroid/app/Notification$BigTextStyle;" =>
        {
            if let (Some(V::Ref(sh)), Some(v)) = (args.first().copied(), args.get(1).copied()) {
                let key = if name == "bigText" {
                    view::P_NOTIF_TEXT
                } else {
                    view::P_NOTIF_TITLE
                };
                pseudo_set(vm, sh, key, v);
            }
            Some(Some(args[0]))
        }
        // getNotification is the deprecated pre-API-16 spelling of
        // build() — legacy apps (GPS Locker) still call it.
        "build" | "getNotification" => {
            let notification = notification_target(vm, args[0]);
            Some(Some(notification))
        }
        "getExtras" => {
            let extras = match args.first().copied() {
                Some(V::Ref(h)) => pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            };
            Some(Some(extras))
        }
        "setExtras" | "addExtras" => {
            if class == "Landroid/app/Notification$Builder;" {
                let notification = notification_target(vm, args[0]);
                if let (V::Ref(nh), Some(&V::Ref(sh))) = (notification, args.get(1)) {
                    if let Some(V::Ref(extras)) = pseudo_get(vm, nh, P_DATA) {
                        let pairs = match vm.heap.get(sh) {
                            Some(Obj::Host {
                                state: HostState::Map(m),
                                ..
                            }) => m.clone(),
                            _ => vec![],
                        };
                        for (k, v) in pairs {
                            map_put(vm, extras, k, v);
                        }
                    }
                }
            }
            Some(Some(args[0]))
        }
        "setStyle" => {
            // BigTextStyle stores its expanded text/title in pseudo
            // slots — applying the style promotes them onto the
            // notification so the posted panel renders the media
            // player's expanded body.
            if let V::Ref(nh) = notification_target(vm, args[0]) {
                if let Some(V::Ref(sh)) = args.get(1).copied() {
                    for key in [view::P_NOTIF_TEXT, view::P_NOTIF_TITLE] {
                        if let Some(v) = pseudo_get(vm, sh, key) {
                            pseudo_set(vm, nh, key, v);
                        }
                    }
                }
            }
            Some(Some(args[0]))
        }
        "setContentIntent" => {
            // The tap contract of a posted notification: the content
            // intent's PendingIntent fires when the panel is tapped.
            // Store it on the notification target so notification_show
            // can wire it onto the panel view.
            let notification = notification_target(vm, args[0]);
            if let V::Ref(nh) = notification {
                if let Some(v) = args.get(1).copied() {
                    pseudo_set(vm, nh, view::P_NOTIF_CONTENT_INTENT, v);
                }
            }
            Some(Some(args[0]))
        }
        "setContentTitle" | "setContentText" | "setSubText" => {
            let notification = notification_target(vm, args[0]);
            if let V::Ref(nh) = notification {
                let key = match name {
                    "setContentTitle" => view::P_NOTIF_TITLE,
                    "setContentText" => view::P_NOTIF_TEXT,
                    _ => view::P_NOTIF_TITLE,
                };
                if let Some(v) = args.get(1).copied() {
                    pseudo_set(vm, nh, key, v);
                }
            }
            Some(Some(args[0]))
        }
        "addAction" => {
            let notification = notification_target(vm, args[0]);
            if let V::Ref(nh) = notification {
                let list = match pseudo_get(vm, nh, view::P_NOTIF_ACTIONS) {
                    Some(V::Ref(h)) if h != 0 => V::Ref(h),
                    _ => {
                        let h = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
                        pseudo_set(vm, nh, view::P_NOTIF_ACTIONS, h);
                        h
                    }
                };
                let title = args.get(2).copied().or_else(|| {
                    // addAction(Action) overload — the built action
                    // carries its title in the pseudo slot.
                    match args.get(1).copied() {
                        Some(V::Ref(ah)) if ah != 0 => pseudo_get(vm, ah, view::P_NOTIF_TITLE),
                        _ => None,
                    }
                });
                if let (V::Ref(lh), Some(title)) = (list, title) {
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap.get_mut(lh)
                    {
                        items.push(title);
                    }
                }
            }
            Some(Some(args[0]))
        }
        "setMediaSession"
        | "setShowActionsInCompactView"
        | "setContentInfo"
        | "setTicker"
        | "setSmallIcon"
        | "setLargeIcon"
        | "setDeleteIntent"
        | "setFullScreenIntent"
        | "setWhen"
        | "setShowWhen"
        | "setUsesChronometer"
        | "setOngoing"
        | "setOnlyAlertOnce"
        | "setAutoCancel"
        | "setLocalOnly"
        | "setCategory"
        | "setPriority"
        | "setVisibility"
        | "setColor"
        | "setColorized"
        | "setChannelId"
        | "setShortcutId"
        | "setTimeoutAfter"
        | "setGroup"
        | "setGroupSummary"
        | "setGroupAlertBehavior"
        | "setSound"
        | "setDefaults"
        | "setLights"
        | "setVibrate"
        | "setAllowSystemGeneratedContextualActions"
        | "setBubbleMetadata"
        | "setForegroundServiceBehavior"
        | "setNumber"
        | "setBadgeIconType"
        | "setProgress"
        // Cosmetic/metadata setters surfaced by the cleaned stub census
        // (Sudoku's generation notification): chainable pass-throughs —
        // the data has no host consumer yet, but dropping the call must
        // not stub the whole chain.
        | "setContent"
        | "setSortKey"
        | "setPublicVersion"
        | "setRemoteInputHistory"
        | "setSettingsText"
        | "extend" => Some(Some(args[0])),
        _ => None,
    }
}

fn log_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "v" | "d" | "i" | "w" | "e" | "wtf" => {
            let tag = sv(vm, args[0]).unwrap_or_default();
            let msg = sv(vm, args[1]).unwrap_or_default();
            eprintln!("[{}/{}] {}", name.to_uppercase(), tag, msg);
            // Log.e(tag, msg, Throwable) — the throwable is where the
            // real failure lives; render its toString so captures like
            // Compose's "Error was captured in composition" aren't opaque.
            if matches!(name, "w" | "e" | "wtf") {
                if let Some(V::Ref(th)) = args.get(2).copied() {
                    if th != 0 {
                        let mut s = vm
                            .call_virtual(th, "getMessage", &[])
                            .ok()
                            .flatten()
                            .and_then(|v| sv(vm, v))
                            .unwrap_or_default();
                        if s.is_empty() {
                            if let Some(Obj::Throwable { detail, .. }) = vm.heap.get(th) {
                                s = detail.clone();
                            }
                        }
                        let site = vm
                            .throw_sites
                            .get(&th)
                            .map(|t| format!(" at {t}"))
                            .unwrap_or_default();
                        eprintln!(
                            "[{}/{}]   {}: {s}{site}",
                            name.to_uppercase(),
                            tag,
                            class_of(vm, V::Ref(th))
                        );
                    }
                }
            }
            Some(Some(V::I32(msg.len() as i32)))
        }
        "println" => Some(Some(V::I32(0))),
        "isLoggable" => Some(Some(V::I32(0))),
        "getStackTraceString" => {
            let out = match args.first().copied() {
                Some(V::Ref(th)) if th != 0 => {
                    let mut msg = vm
                        .call_virtual(th, "getMessage", &[])
                        .ok()
                        .flatten()
                        .and_then(|v| sv(vm, v))
                        .unwrap_or_default();
                    if msg.is_empty() {
                        if let Some(Obj::Throwable { detail, .. }) = vm.heap.get(th) {
                            msg = detail.clone();
                        }
                    }
                    let mut out = format!("{}: {msg}", class_of(vm, V::Ref(th)));
                    if let Ok(Some(V::Ref(frames))) = vm.call_virtual(th, "getStackTrace", &[]) {
                        if let Some(Obj::Array { data, .. }) = vm.heap.get(frames) {
                            for frame in data.iter().take(12) {
                                if let V::Ref(fh) = frame {
                                    if let Some(Obj::Host {
                                        state: HostState::StrBuf(cn),
                                        ..
                                    }) = vm.heap.get(*fh)
                                    {
                                        let mn = pseudo_get(vm, *fh, P_COMPONENT)
                                            .and_then(|v| sv(vm, v))
                                            .unwrap_or_default();
                                        out.push_str(&format!("\n\tat {cn}.{mn}"));
                                    }
                                }
                            }
                        }
                    }
                    if let Some(site) = vm.throw_sites.get(&th) {
                        out.push_str(&format!("\n\tthrown at {site}"));
                    }
                    out
                }
                _ => String::new(),
            };
            Some(Some(jstr(vm, &out)))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------
// TextUtils

fn textutils_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "isEmpty" => {
            let e = sv(vm, args[0]).map(|t| t.is_empty()).unwrap_or(true);
            Some(Some(V::I32(e as i32)))
        }
        "isDigitsOnly" => {
            let e = sv(vm, args[0])
                .is_some_and(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()));
            Some(Some(V::I32(e as i32)))
        }
        "equals" => {
            let eq = match (args[0], args[1]) {
                (V::Ref(0), V::Ref(0)) => true,
                _ => sv(vm, args[0]).unwrap_or_default() == sv(vm, args[1]).unwrap_or_default(),
            };
            Some(Some(V::I32(eq as i32)))
        }
        "join" => {
            let d = sv(vm, args[0]).unwrap_or_default();
            let items: Vec<V> = match args[1] {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::List(l),
                        ..
                    }) => l.clone(),
                    Some(Obj::Array { data, .. }) => data.clone(),
                    _ => args[1..].to_vec(),
                },
                _ => vec![],
            };
            let parts: Vec<String> = items.iter().map(|v| v_to_s(vm, *v)).collect();
            Some(Some(jstr(vm, &parts.join(&d))))
        }
        "split" => {
            let t = sv(vm, args[0]).unwrap_or_default();
            let pat = sv(vm, args[1]).unwrap_or_default();
            let vs: Vec<V> = t.split(&pat).map(|x| jstr(vm, x)).collect();
            Some(Some(arr(vm, STRING, vs)))
        }
        "concat" => {
            let t: String = args.iter().map(|v| v_to_s(vm, *v)).collect();
            Some(Some(jstr(vm, &t)))
        }
        "substring" => {
            let t = sv(vm, args[0]).unwrap_or_default();
            let (a, b) = (i32v(args[1]) as usize, i32v(args[2]) as usize);
            let sub: String = t.chars().skip(a).take(b.saturating_sub(a)).collect();
            Some(Some(jstr(vm, &sub)))
        }
        "indexOf" => {
            let t = sv(vm, args[0]).unwrap_or_default();
            let n = sv(vm, args[1]).unwrap_or_default();
            Some(Some(V::I32(t.find(&n).map(|i| i as i32).unwrap_or(-1))))
        }
        "ellipsize" | "commaEllipsize" | "stringOrSpannedString" => Some(args.first().copied()),
        "copy" | "getChars" => {
            if name == "copy" {
                let (src, dst) = (sv(vm, args[0]).unwrap_or_default(), args[3]);
                if let V::Ref(dh) = dst {
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(dh) {
                        for (i, c) in src.chars().enumerate() {
                            if i < data.len() {
                                data[i] = V::I32(c as i32);
                            }
                        }
                    }
                }
            }
            Some(None)
        }
        "htmlEncode" => {
            let t = sv(vm, args[0]).unwrap_or_default();
            Some(Some(jstr(
                vm,
                &t.replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;"),
            )))
        }
        "regionMatches" => {
            // Same UTF-16 region semantics as java.lang.String: compare
            // `len` units at the given offsets, not the whole strings —
            // template engines scan with this and a full-string compare
            // silently never matches.
            let a = sv(vm, args[0]).unwrap_or_default();
            let b = sv(vm, args[3]).unwrap_or_default();
            let (to, oo, len) = (
                i32v(args[1]) as usize,
                i32v(args[4]) as usize,
                i32v(args[5]) as usize,
            );
            let au: Vec<u16> = a.encode_utf16().collect();
            let bu: Vec<u16> = b.encode_utf16().collect();
            let in_range = to.checked_add(len).is_some_and(|e| e <= au.len())
                && oo.checked_add(len).is_some_and(|e| e <= bu.len());
            let eq = in_range && au[to..to + len] == bu[oo..oo + len];
            Some(Some(V::I32(eq as i32)))
        }
        "replace" | "expandTemplate" => {
            // AOSP TextUtils.replace/expandTemplate: the template carries
            // ^1..^9 anchors (^^ is an escape) substituted positionally
            // from the values array — a no-op pass-through leaves raw
            // anchors visible in app text.
            let tmpl = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let vals: Vec<String> = match args.get(1).copied() {
                Some(V::Ref(h)) if h != 0 => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => data
                        .iter()
                        .map(|v| sv(vm, *v).unwrap_or_default())
                        .collect(),
                    _ => vec![],
                },
                _ => vec![],
            };
            let mut out = String::with_capacity(tmpl.len());
            let mut chars = tmpl.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '^' {
                    match chars.next() {
                        Some('^') => out.push('^'),
                        Some(d) if d.is_ascii_digit() => {
                            let idx = d.to_digit(10).unwrap() as usize;
                            if idx >= 1 && idx <= vals.len() {
                                out.push_str(&vals[idx - 1]);
                            } else {
                                out.push('^');
                                out.push(d);
                            }
                        }
                        Some(other) => {
                            out.push('^');
                            out.push(other);
                        }
                        None => out.push('^'),
                    }
                } else {
                    out.push(c);
                }
            }
            Some(Some(jstr(vm, &out)))
        }
        "formatSimple" => Some(args.first().copied()),
        "writeToParcel" => Some(None),
        "getTrimmedLength" => {
            let len = sv(vm, args.first().copied().unwrap_or(V::Ref(0)))
                .map(|t| t.trim().chars().count() as i32)
                .unwrap_or(0);
            Some(Some(V::I32(len)))
        }
        "getLayoutDirectionFromLocale" => {
            // Bidi RTL languages; everything else is LTR. Matches
            // ICU's root-locale lookup closely enough for layout mirroring.
            let tag = match args.first() {
                Some(V::Ref(h)) if *h != 0 => crate::jdk::io::locale_tag(vm, *h),
                _ => String::new(),
            };
            let rtl = matches!(
                tag.split(['-', '_']).next().unwrap_or(""),
                "ar" | "he" | "iw" | "fa" | "ur" | "ps" | "sd" | "ug" | "yi" | "ckb"
            );
            Some(Some(V::I32(rtl as i32)))
        }
        "getReverse" => Some(Some(V::Ref(0))),
        "isGraphic" | "isPrintableAscii" | "isPrintableAsciiOnly" => Some(Some(V::I32(1))),
        _ => None,
    })
}

// ---------------------------------------------------------------------
// Uri — stored as StrBuf text

fn uri_builder_read(vm: &Vm, h: u32) -> String {
    if let Some(Obj::Host {
        state: HostState::StrBuf(t),
        ..
    }) = vm.heap.get(h)
    {
        return t.clone();
    }
    pseudo_get(vm, h, P_DATA)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default()
}

fn uri_builder_write(vm: &mut Vm, h: u32, text: String) {
    let is_host = matches!(vm.heap.get(h), Some(Obj::Host { .. }));
    if is_host {
        if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
            *state = HostState::StrBuf(text);
        }
    } else {
        let v = jstr(vm, &text);
        pseudo_set(vm, h, P_DATA, v);
    }
}

fn uri_query_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[derive(Default, Clone)]
struct UriBuilderParts {
    scheme: String,
    authority: String,
    path: String,
    query: String,
    fragment: String,
}

fn uri_builder_parts(t: &str) -> UriBuilderParts {
    let (no_frag, fragment) = t.split_once('#').unwrap_or((t, ""));
    let (no_query, query) = no_frag.split_once('?').unwrap_or((no_frag, ""));
    let colon = no_query.find(':');
    let first_sep = no_query.find(['/', '?', '#']).unwrap_or(no_query.len());
    let (scheme, rest) = match colon {
        Some(pos) if pos <= first_sep => (&no_query[..pos], &no_query[pos + 1..]),
        _ => ("", no_query),
    };
    let (authority, path) = if let Some(rest) = rest.strip_prefix("//") {
        let end = rest.find('/').unwrap_or(rest.len());
        (&rest[..end], &rest[end..])
    } else {
        ("", rest)
    };
    UriBuilderParts {
        scheme: scheme.to_string(),
        authority: authority.to_string(),
        path: path.to_string(),
        query: query.to_string(),
        fragment: fragment.to_string(),
    }
}

fn uri_builder_compose(parts: &UriBuilderParts) -> String {
    let mut out = String::new();
    if !parts.scheme.is_empty() {
        out.push_str(&parts.scheme);
        out.push(':');
    }
    if !parts.authority.is_empty() {
        out.push_str("//");
        out.push_str(&parts.authority);
    }
    out.push_str(&parts.path);
    if !parts.query.is_empty() {
        out.push('?');
        out.push_str(&parts.query);
    }
    if !parts.fragment.is_empty() {
        out.push('#');
        out.push_str(&parts.fragment);
    }
    out
}

/// `android.net.UriMatcher` — a registration-ordered list of
/// (authority, pattern) → code entries kept in a `HostState::Map` keyed
/// by `authority\0pattern`. `#` matches a numeric segment, `*` any
/// single segment; first registration order wins on ambiguity.
fn urimatcher_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    match name {
        "<init>" => {
            if let Some(V::Ref(h)) = args.first().copied() {
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                    *state = HostState::Map(Vec::new());
                }
            }
            Ok(Some(None))
        }
        "addURI" => {
            let (Some(V::Ref(h)), Some(auth), Some(path), Some(code)) = (
                args.first().copied(),
                args.get(1).copied(),
                args.get(2).copied(),
                args.get(3).copied(),
            ) else {
                return Ok(Some(None));
            };
            let sval = |vm: &Vm, v: V| -> String {
                match v {
                    V::Ref(hh) => vm.heap.str_val(hh).unwrap_or_default().to_string(),
                    _ => String::new(),
                }
            };
            let key = format!("{}\0{}", sval(vm, auth), sval(vm, path));
            let kv = jstr(vm, &key);
            if let Some(Obj::Host {
                state: HostState::Map(entries),
                ..
            }) = vm.heap.get_mut(h)
            {
                entries.push((kv, code));
            }
            Ok(Some(None))
        }
        "match" => {
            let (Some(V::Ref(h)), Some(V::Ref(uri))) =
                (args.first().copied(), args.get(1).copied())
            else {
                return Ok(Some(Some(V::I32(-1))));
            };
            let uri_str = match vm.heap.get(uri) {
                Some(Obj::Host {
                    state: HostState::StrBuf(s),
                    ..
                }) => s.clone(),
                _ => match vm.heap.get(uri) {
                    Some(Obj::Str(s)) => s.clone(),
                    _ => return Ok(Some(Some(V::I32(-1)))),
                },
            };
            // Split scheme://authority/path into parts without a real
            // URL parser — provider URIs are always absolute hierarchical.
            let after_scheme = uri_str
                .split_once("://")
                .map(|(_, r)| r)
                .unwrap_or(uri_str.as_str());
            let (authority, path) = match after_scheme.split_once('/') {
                Some((a, p)) => (
                    a.to_string(),
                    p.split(['?', '#']).next().unwrap_or("").to_string(),
                ),
                None => (after_scheme.to_string(), String::new()),
            };
            let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
            let entries = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Map(entries),
                    ..
                }) => entries.clone(),
                _ => Vec::new(),
            };
            for (k, code) in entries {
                let V::Ref(kh) = k else { continue };
                let Some(key) = vm.heap.str_val(kh) else {
                    continue;
                };
                let Some((auth_pat, path_pat)) = key.split_once('\0') else {
                    continue;
                };
                if auth_pat != authority {
                    continue;
                }
                let pat_segs: Vec<&str> = path_pat.split('/').filter(|s| !s.is_empty()).collect();
                if pat_segs.len() != segs.len() {
                    continue;
                }
                let mut ok = true;
                for (p, s) in pat_segs.iter().zip(segs.iter()) {
                    let hit = match *p {
                        "*" => true,
                        "#" => !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()),
                        lit => lit == *s,
                    };
                    if !hit {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    return Ok(Some(Some(code)));
                }
            }
            Ok(Some(Some(V::I32(-1))))
        }
        _ => Ok(None),
    }
}

fn uri_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let text = s(
        vm,
        match args[0] {
            V::Ref(h) => h,
            _ => 0,
        },
    )
    .unwrap_or_default();
    Ok(match name {
        // Content equality — Uri is a value type in every contract that
        // matters (SAF persisted-permission comparisons, intent matching,
        // map keys). Identity equality made two parses of the same string
        // unequal, which keepassdx surfaces as "access revoked" when the
        // grant list can never contain the database URI it was granted
        // for.
        "equals" => {
            let other = args.get(1).copied().unwrap_or(V::Ref(0));
            let other_text = match other {
                V::Ref(h) if h != 0 => s(vm, h),
                _ => None,
            };
            if crate::dbg_flag("OVELO_URIDBG") {
                eprintln!(
                    "[uridbg] equals a={text:?} b={other_text:?} -> {}",
                    Some(&text) == other_text.as_ref()
                );
            }
            Some(Some(V::I32(
                (!text.is_empty() && Some(&text) == other_text.as_ref()) as i32,
            )))
        }
        "hashCode" => {
            let mut h: i32 = 0;
            for c in text.chars() {
                h = h.wrapping_mul(31).wrapping_add(c as i32);
            }
            Some(Some(V::I32(h)))
        }
        "parse" => Some(Some(host(
            vm,
            "Landroid/net/Uri;",
            HostState::StrBuf(sv(vm, args[0]).unwrap_or_default()),
        ))),
        "encode" | "decode" => {
            let t = sv(vm, args[0]).unwrap_or_default();
            let allow = args
                .get(1)
                .copied()
                .and_then(|v| sv(vm, v))
                .unwrap_or_default();
            let out = if name == "encode" {
                t.chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || "-_.~".contains(c) || allow.contains(c) {
                            c.to_string()
                        } else {
                            let mut b = [0u8; 4];
                            let encoded = c.encode_utf8(&mut b);
                            encoded
                                .as_bytes()
                                .iter()
                                .map(|x| format!("%{x:02X}"))
                                .collect()
                        }
                    })
                    .collect::<String>()
            } else {
                let mut out = String::new();
                let mut it = t.chars().peekable();
                while let Some(c) = it.next() {
                    if c == '%' {
                        let h: String = it.by_ref().take(2).collect();
                        if let Ok(n) = u8::from_str_radix(&h, 16) {
                            out.push(n as char);
                        }
                    } else {
                        out.push(c);
                    }
                }
                out
            };
            Some(Some(jstr(vm, &out)))
        }
        "withAppendedPath" => {
            let a = sv(vm, args[0])
                .or_else(|| {
                    s(
                        vm,
                        match args[0] {
                            V::Ref(h) => h,
                            _ => 0,
                        },
                    )
                })
                .unwrap_or_default();
            let b = sv(vm, args[1]).unwrap_or_default();
            Some(Some(host(
                vm,
                "Landroid/net/Uri;",
                HostState::StrBuf(format!("{a}/{b}")),
            )))
        }
        "toString" | "getPath" | "getEncodedPath" | "getLastPathSegment" => {
            let t = match name {
                "getLastPathSegment" => text.rsplit('/').next().unwrap_or("").to_string(),
                "getPath" | "getEncodedPath" => {
                    let after_scheme = text.split("://").nth(1).unwrap_or(&text);
                    after_scheme
                        .split(['?', '#'])
                        .next()
                        .and_then(|x| x.split_once('/'))
                        .map(|(_, p)| format!("/{p}"))
                        .unwrap_or_default()
                }
                _ => text.clone(),
            };
            Some(Some(jstr(vm, &t)))
        }
        "getScheme" => {
            // Opaque uris ("scheme:ssp") have no "//" after the scheme; a
            // bare path has no scheme at all.
            let sc = match text.split_once(':') {
                Some((s, _)) if !s.is_empty() && !s.contains('/') => s.to_string(),
                _ => String::new(),
            };
            Some(Some(jstr(vm, &sc)))
        }
        "getSchemeSpecificPart" => {
            let part = text
                .split_once(':')
                .map(|(_, rest)| {
                    rest.trim_start_matches('/')
                        .split(['?', '#'])
                        .next()
                        .unwrap_or("")
                })
                .unwrap_or("")
                .to_string();
            Some(Some(jstr(vm, &part)))
        }
        "getHost" | "getAuthority" | "getEncodedAuthority" => {
            let h = text
                .split("://")
                .nth(1)
                .and_then(|x| x.split('/').next())
                .unwrap_or("")
                .to_string();
            Some(Some(jstr(vm, &h)))
        }
        "getQuery"
        | "getEncodedQuery"
        | "getFragment"
        | "getEncodedFragment"
        | "getQueryParameter"
        | "getQueryParameterNames"
        | "getQueryParameters"
        | "getPathSegments"
        | "getUserInfo" => {
            if name == "getQueryParameter" {
                // AOSP decodes keys and values through UriCodec with
                // convertPlus=true, the query ends at the fragment, and a
                // missing key answers null — the old arm compared the raw
                // encoded key, returned the percent-encoded value, let
                // "#fragment" bleed into the last value, and answered ""
                // for absent keys, breaking absent-vs-empty checks and
                // mangling every non-ASCII or escaped query value.
                let key = sv(vm, args[1]).unwrap_or_default();
                let decode = |enc: &str| -> String {
                    let tb = enc.as_bytes();
                    let mut bytes: Vec<u8> = Vec::with_capacity(tb.len());
                    let mut i = 0;
                    while i < tb.len() {
                        match tb[i] {
                            b'%' if i + 2 < tb.len() => {
                                let hex = |b: u8| -> Option<u8> {
                                    match b {
                                        b'0'..=b'9' => Some(b - b'0'),
                                        b'a'..=b'f' => Some(b - b'a' + 10),
                                        b'A'..=b'F' => Some(b - b'A' + 10),
                                        _ => None,
                                    }
                                };
                                match (hex(tb[i + 1]), hex(tb[i + 2])) {
                                    (Some(h), Some(l)) => {
                                        bytes.push(h * 16 + l);
                                        i += 3;
                                    }
                                    // Lenient decode — malformed sequences
                                    // pass through as-is (UriCodec with
                                    // throwOnFailure=false).
                                    _ => {
                                        bytes.push(b'%');
                                        i += 1;
                                    }
                                }
                            }
                            b'+' => {
                                bytes.push(b' ');
                                i += 1;
                            }
                            c => {
                                bytes.push(c);
                                i += 1;
                            }
                        }
                    }
                    String::from_utf8_lossy(&bytes).into_owned()
                };
                let after_scheme = text.split('?').nth(1).unwrap_or("");
                let q = after_scheme.split('#').next().unwrap_or("");
                let mut found: Option<Option<String>> = None;
                for kv in q.split('&') {
                    if kv.is_empty() {
                        continue;
                    }
                    let (k, v) = match kv.split_once('=') {
                        Some((k, v)) => (k, Some(v)),
                        None => (kv, None),
                    };
                    if decode(k) == key {
                        found = Some(v.map(decode));
                        break;
                    }
                }
                match found {
                    Some(Some(v)) => Some(Some(jstr(vm, &v))),
                    // Key present without '=' or key absent: null either
                    // way per AOSP (bare keys yield a null value).
                    _ => Some(Some(V::Ref(0))),
                }
            } else if name == "getPathSegments" {
                // AOSP returns the path segments only — scheme and
                // authority excluded. Glide's ResourceUriParser (and
                // androidx generally) counts on `[type, name]` for
                // android.resource:// URIs; including the authority in
                // the list shifted the count and failed image loads with
                // "Unrecognized Uri format".
                let after_scheme = text.split_once("://").map(|(_, x)| x).unwrap_or(&text);
                let path = after_scheme
                    .split(['?', '#'])
                    .next()
                    .and_then(|x| x.split_once('/'))
                    .map(|(_, p)| p)
                    .unwrap_or("");
                let segs: Vec<V> = path
                    .split('/')
                    .filter(|s| !s.is_empty())
                    .map(|x| jstr(vm, x))
                    .collect();
                Some(Some(host(vm, "Ljava/util/List;", HostState::List(segs))))
            } else if name.contains("QueryParameterNames") {
                Some(Some(host(vm, "Ljava/util/Set;", HostState::List(vec![]))))
            } else {
                let part = text.split(['?', '#']).nth(1).unwrap_or("");
                Some(Some(jstr(vm, part)))
            }
        }
        "getPort" => Some(Some(V::I32(-1))),
        "isRelative" | "isAbsolute" | "isHierarchical" | "isOpaque" => {
            let r = match name {
                "isAbsolute" => text.contains(':'),
                "isRelative" => !text.contains("://"),
                "isHierarchical" => true,
                _ => false,
            };
            Some(Some(V::I32(r as i32)))
        }
        "buildUpon" => {
            let h = vm.alloc_host("Landroid/net/Uri$Builder;", HostState::StrBuf(text));
            Some(Some(V::Ref(h)))
        }
        "scheme"
        | "authority"
        | "path"
        | "encodedPath"
        | "query"
        | "encodedQuery"
        | "fragment"
        | "encodedFragment"
        | "appendQueryParameter"
        | "appendPath"
        | "appendEncodedPath"
        | "appendBooleanQueryParameter"
        | "clearQuery"
        | "encodedAuthority"
        | "opaquePart"
        | "encodedOpaquePart" => {
            if let V::Ref(bh) = args[0] {
                let mut t = uri_builder_read(vm, bh);
                let val = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let mut parts = uri_builder_parts(&t);
                match name {
                    "scheme" => parts.scheme = val,
                    "authority" | "encodedAuthority" => parts.authority = val,
                    "path" | "encodedPath" => {
                        parts.path = if !parts.authority.is_empty()
                            && !val.is_empty()
                            && !val.starts_with('/')
                        {
                            format!("/{val}")
                        } else {
                            val
                        };
                    }
                    "appendPath" | "appendEncodedPath" => {
                        if !parts.path.is_empty() && !parts.path.ends_with('/') {
                            parts.path.push('/');
                        }
                        if parts.path.is_empty() && !parts.authority.is_empty() {
                            parts.path.push('/');
                        }
                        parts.path.push_str(val.trim_start_matches('/'));
                    }
                    "query" | "encodedQuery" => parts.query = val,
                    "appendQueryParameter" | "appendBooleanQueryParameter" => {
                        let value = if name == "appendBooleanQueryParameter" {
                            (i32v(args.get(2).copied().unwrap_or(V::I32(0))) != 0).to_string()
                        } else {
                            sv(vm, args.get(2).copied().unwrap_or(V::Ref(0))).unwrap_or_default()
                        };
                        if !parts.query.is_empty() {
                            parts.query.push('&');
                        }
                        parts.query.push_str(&uri_query_encode(&val));
                        parts.query.push('=');
                        parts.query.push_str(&uri_query_encode(&value));
                    }
                    "clearQuery" => parts.query.clear(),
                    "fragment" | "encodedFragment" => parts.fragment = val,
                    "opaquePart" | "encodedOpaquePart" => {
                        parts.authority.clear();
                        parts.path = val;
                    }
                    _ => {}
                }
                t = uri_builder_compose(&parts);
                uri_builder_write(vm, bh, t);
            }
            Some(Some(args[0]))
        }
        "build" => {
            let t = match args[0] {
                V::Ref(h) => uri_builder_read(vm, h),
                _ => String::new(),
            };
            Some(Some(host(vm, "Landroid/net/Uri;", HostState::StrBuf(t))))
        }
        "fromFile" => {
            // File arg -> "file://<absolute path>" Uri text; an empty
            // buffer makes every later getScheme()/getPath() lie.
            let p = s(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let p = if p.is_empty() {
                p
            } else {
                // Escape characters that would cut the path short when the
                // Uri is parsed back ('#'/'?' end the path component).
                let mut enc = String::with_capacity(p.len());
                for c in p.chars() {
                    match c {
                        '#' => enc.push_str("%23"),
                        '?' => enc.push_str("%3F"),
                        '%' => enc.push_str("%25"),
                        _ => enc.push(c),
                    }
                }
                format!("file://{enc}")
            };
            Some(Some(host(vm, "Landroid/net/Uri;", HostState::StrBuf(p))))
        }
        "fromParts" => {
            // (scheme, ssp, fragment) -> scheme:ssp[#fragment]; the ssp keeps
            // authority+path verbatim in an opaque URI.
            let sc = sv(vm, args.first().copied().unwrap_or(V::I32(0))).unwrap_or_default();
            let ssp = sv(vm, args.get(1).copied().unwrap_or(V::I32(0))).unwrap_or_default();
            let frag = sv(vm, args.get(2).copied().unwrap_or(V::I32(0)));
            let mut u = format!("{sc}:{ssp}");
            if let Some(f) = frag.filter(|f| !f.is_empty()) {
                u.push('#');
                u.push_str(&f);
            }
            Some(Some(host(vm, "Landroid/net/Uri;", HostState::StrBuf(u))))
        }
        "fromBundle" => Some(Some(host(
            vm,
            "Landroid/net/Uri;",
            HostState::StrBuf("".into()),
        ))),
        "writeToParcel" | "describeContents" => Some(None),
        // equals/hashCode are handled with the content-equality arms
        // above; only compareTo is unique here.
        "compareTo" => {
            let other = match args.get(1).copied() {
                Some(V::Ref(h)) if h != 0 => s(vm, h).unwrap_or_default(),
                _ => String::new(),
            };
            Some(Some(V::I32(match text.cmp(&other) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            })))
        }
        "normalizeScheme" => Some(Some(args[0])),
        _ => None,
    })
}

// ---------------------------------------------------------------------
// Intent — map + pseudo fields for action/data/component

fn intent_map_handle(vm: &mut Vm, h: u32) -> Option<u32> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Map(_),
            ..
        }) => Some(h),
        // Framework Intent objects are host materializations. Their extras
        // bundle is logically part of the object even when construction
        // started as HostState::Empty; upgrade it in place or every
        // putExtra silently evaporates before startActivity cloning.
        Some(Obj::Host {
            state: HostState::Empty,
            ..
        }) => {
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                *state = HostState::Map(Vec::new());
            }
            Some(h)
        }
        Some(Obj::Instance { .. }) => {
            if let Some(V::Ref(bh)) = pseudo_get(vm, h, P_MAP_BACKING) {
                if matches!(
                    vm.heap.get(bh),
                    Some(Obj::Host {
                        state: HostState::Map(_),
                        ..
                    })
                ) {
                    return Some(bh);
                }
            }
            let bh = vm.alloc_host("Landroid/os/Bundle;", HostState::Map(Vec::new()));
            pseudo_set(vm, h, P_MAP_BACKING, V::Ref(bh));
            Some(bh)
        }
        _ => None,
    }
}

fn intent_map_pairs(vm: &mut Vm, h: u32) -> Vec<(V, V)> {
    match intent_map_handle(vm, h).and_then(|mh| vm.heap.get(mh)) {
        Some(Obj::Host {
            state: HostState::Map(m),
            ..
        }) => m.clone(),
        _ => Vec::new(),
    }
}

fn intent_map_put(vm: &mut Vm, h: u32, k: V, v: V) {
    if let Some(mh) = intent_map_handle(vm, h) {
        map_put(vm, mh, k, v);
    }
}

fn intent_map_get(vm: &mut Vm, h: u32, k: V) -> Option<V> {
    intent_map_handle(vm, h).and_then(|mh| map_get(vm, mh, k))
}

fn intent_map_remove(vm: &mut Vm, h: u32, k: V) {
    if let Some(mh) = intent_map_handle(vm, h) {
        map_remove(vm, mh, k);
    }
}

fn launcher_intent(vm: &mut Vm) -> V {
    let out = host(vm, "Landroid/content/Intent;", HostState::Map(vec![]));
    if let V::Ref(h) = out {
        let action = jstr(vm, "android.intent.action.MAIN");
        pseudo_set(vm, h, P_ACTION, action);
    }
    out
}

fn clone_intent(vm: &mut Vm, h: u32) -> V {
    let m = intent_map_pairs(vm, h);
    let nh = vm.alloc_host("Landroid/content/Intent;", HostState::Map(m));
    for k in [P_ACTION, P_DATA, P_TYPE, P_PACKAGE, P_FLAGS, P_COMPONENT] {
        if let Some(v) = pseudo_get(vm, h, k) {
            pseudo_set(vm, nh, k, v);
        }
    }
    V::Ref(nh)
}

fn intent_field_eq(vm: &Vm, a: V, b: V) -> bool {
    if a == b {
        return true;
    }
    match (a, b) {
        (V::Ref(x), V::Ref(y)) if x != 0 && y != 0 => {
            match (sv(vm, V::Ref(x)), sv(vm, V::Ref(y))) {
                (Some(xs), Some(ys)) => xs == ys,
                _ => false,
            }
        }
        _ => false,
    }
}

fn component_class_key(vm: &Vm, v: V) -> Option<String> {
    let V::Ref(h) = v else { return None };
    if h == 0 {
        return None;
    }
    let d = pseudo_get(vm, h, P_DATA)
        .and_then(|v| sv(vm, v))
        .or_else(|| vm.class_descriptor_of(h))
        .or_else(|| sv(vm, V::Ref(h)))?;
    Some(if d.starts_with('L') && d.ends_with(';') {
        d
    } else {
        format!("L{};", d.replace('.', "/"))
    })
}

/// The intent identity Android uses for bind/rebind matching: action,
/// data, type, package and component — not flags or extras.
fn intents_match(vm: &Vm, a: u32, b: u32) -> bool {
    [P_ACTION, P_DATA, P_TYPE, P_PACKAGE].iter().all(|&k| {
        intent_field_eq(
            vm,
            pseudo_get(vm, a, k).unwrap_or(V::Ref(0)),
            pseudo_get(vm, b, k).unwrap_or(V::Ref(0)),
        )
    }) && component_class_key(vm, pseudo_get(vm, a, P_COMPONENT).unwrap_or(V::Ref(0)))
        == component_class_key(vm, pseudo_get(vm, b, P_COMPONENT).unwrap_or(V::Ref(0)))
}

fn mime_matches(pattern: &str, actual: &str) -> bool {
    if pattern == "*" || actual == "*/*" || pattern == "*/*" {
        return true;
    }
    let Some((pt, ps)) = pattern.split_once('/') else {
        return false;
    };
    let Some((at, asub)) = actual.split_once('/') else {
        return false;
    };
    pt.eq_ignore_ascii_case(at) && (ps == "*" || asub == "*" || ps.eq_ignore_ascii_case(asub))
}

fn uri_scheme(uri: &str) -> &str {
    let Some(colon) = uri.find(':') else {
        return "";
    };
    if uri[..colon].contains(['/', '?', '#']) {
        ""
    } else {
        &uri[..colon]
    }
}

/// Resolve an implicit activity Intent against the manifest filters the
/// launcher installed on the VM. This intentionally implements the
/// small Android data test most apps rely on: action + DEFAULT category
/// plus MIME wildcards and an optional scheme constraint.
fn resolve_implicit_activity(vm: &mut Vm, ih: u32) -> Option<String> {
    let action = pseudo_get(vm, ih, P_ACTION).and_then(|v| sv(vm, v))?;
    if action.is_empty() {
        return None;
    }
    let mime = pseudo_get(vm, ih, P_TYPE)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default();
    let data = pseudo_get(vm, ih, P_DATA)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default();
    let scheme = uri_scheme(&data).to_string();
    if let Some(package) = pseudo_get(vm, ih, P_PACKAGE).and_then(|v| sv(vm, v)) {
        if !package.is_empty() && vm.guest_package.as_deref() != Some(package.as_str()) {
            return None;
        }
    }
    vm.activity_intent_filters.iter().find_map(|filter| {
        if !filter.actions.iter().any(|a| a == &action) {
            return None;
        }
        if !filter
            .categories
            .iter()
            .any(|c| c == "android.intent.category.DEFAULT")
        {
            return None;
        }
        if filter.schemes.is_empty() {
            if filter.mime_types.is_empty() {
                if !data.is_empty() || !mime.is_empty() {
                    return None;
                }
            } else if !matches!(scheme.as_str(), "" | "content" | "file") {
                return None;
            }
        } else if scheme.is_empty() || !filter.schemes.iter().any(|s| s == &scheme) {
            return None;
        }
        let mime_ok = if mime.is_empty() {
            filter.mime_types.is_empty()
        } else {
            filter.mime_types.iter().any(|m| mime_matches(m, &mime))
        };
        if !mime_ok {
            return None;
        }
        let activity = filter.activity.replace('.', "/");
        Some(format!("L{activity};"))
    })
}

fn resolve_implicit_service(vm: &mut Vm, ih: u32) -> Option<String> {
    let action = pseudo_get(vm, ih, P_ACTION).and_then(|v| sv(vm, v))?;
    if action.is_empty() {
        return None;
    }
    if let Some(package) = pseudo_get(vm, ih, P_PACKAGE).and_then(|v| sv(vm, v)) {
        if !package.is_empty() && vm.guest_package.as_deref() != Some(package.as_str()) {
            return None;
        }
    }
    let data = pseudo_get(vm, ih, P_DATA)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default();
    let scheme = uri_scheme(&data).to_string();
    let mime = pseudo_get(vm, ih, P_TYPE)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default();
    vm.service_intent_filters.iter().find_map(|filter| {
        if !filter.actions.iter().any(|a| a == &action) {
            return None;
        }
        if !filter.schemes.is_empty()
            && (scheme.is_empty() || !filter.schemes.iter().any(|s| s == &scheme))
        {
            return None;
        }
        if !mime.is_empty() && !filter.mime_types.iter().any(|m| mime_matches(m, &mime)) {
            return None;
        }
        Some(format!("L{};", filter.activity.replace('.', "/")))
    })
}

fn content_authority(uri: &str) -> &str {
    uri.strip_prefix("content://")
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("")
}

fn provider_uri_data_path(vm: &mut Vm, uri_v: V, uri: &str) -> Option<String> {
    if crate::dbg_flag("OVELO_CONTENTDBG") {
        eprintln!(
            "[content] provider-query authority={:?} registered={}",
            content_authority(uri),
            vm.provider_authorities.contains_key(content_authority(uri))
        );
    }
    let ph = vm
        .provider_authorities
        .get(content_authority(uri))
        .copied()?;
    let cursor = vm
        .call_virtual(
            ph,
            "query",
            &[uri_v, V::Ref(0), V::Ref(0), V::Ref(0), V::Ref(0)],
        )
        .ok()??;
    let V::Ref(cur) = cursor else { return None };
    if cur == 0 {
        return None;
    }
    let moved = vm.call_virtual(cur, "moveToFirst", &[]).ok()??;
    if crate::dbg_flag("OVELO_CONTENTDBG") {
        eprintln!("[content] provider-query cursor=h{cur} moved={moved:?}");
    }
    if !matches!(moved, V::I32(1)) {
        return None;
    }
    let col_name = jstr(vm, "_data");
    let col = match vm.call_virtual(cur, "getColumnIndex", &[col_name]).ok()?? {
        V::I32(n) if n >= 0 => n,
        _ => return None,
    };
    let value = vm.call_virtual(cur, "getString", &[V::I32(col)]).ok()??;
    sv(vm, value)
}

fn provider_uri_bytes(vm: &mut Vm, uri_v: V, uri: &str) -> Option<Vec<u8>> {
    let ph = vm
        .provider_authorities
        .get(content_authority(uri))
        .copied()?;
    let mode = jstr(vm, "r");
    let fd = vm.call_virtual(ph, "openFile", &[uri_v, mode]).ok()??;
    let V::Ref(fd) = fd else { return None };
    match vm.heap.get(fd) {
        Some(Obj::Host {
            state: HostState::Bytes(b, _),
            ..
        }) => Some(b.as_ref().clone()),
        _ => None,
    }
}

fn host_open_ext_allowed(ext: &str) -> bool {
    matches!(
        ext,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "txt" | "md" | "csv" | "log" | "pdf"
    )
}

/// Present the host document picker and return the chosen file as a
/// `content://com.android.externalstorage.documents` URI backed by a
/// copy inside the emulated shared-storage tree, or `None` when the user
/// cancels. macOS has no system SAF picker, so the choice comes from the
/// automation override (`Vm::picker_file_override`, then the
/// `OVELO_PICKER_FILE` environment variable) or a native open panel
/// driven through `osascript` — an out-of-process panel needs no
/// runloop integration, and blocking the caller matches the Android
/// contract where the picking app is backgrounded while the user
/// chooses.
/// Map a MIME type pattern from `Intent.setType` to a macOS uniform type
/// identifier for the open panel's `of type` filter. Covers the patterns
/// Android apps actually pass; anything unknown or `*/*` leaves the panel
/// unfiltered rather than hiding every file.
fn mime_to_uti(mime: &str) -> Option<&'static str> {
    match mime {
        "*/*" | "" => None,
        "image/*" => Some("public.image"),
        "image/png" => Some("public.png"),
        "image/jpeg" => Some("public.jpeg"),
        "image/gif" => Some("com.compuserve.gif"),
        "audio/*" => Some("public.audio"),
        "video/*" => Some("public.movie"),
        "application/pdf" => Some("com.adobe.pdf"),
        m if m.starts_with("text/") => Some("public.text"),
        _ => None,
    }
}

/// Wait for a spawned child with a hard bound; on timeout the child is
/// killed and reaped so it cannot outlive the runtime as an orphan.
/// Returns `None` both for spawn-exit failure and timeout — callers
/// already treat `None` as the cancelled/failure path.
fn wait_bounded(
    mut child: std::process::Child,
    limit: std::time::Duration,
) -> Option<std::process::Output> {
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut stdout = Vec::new();
                if let Some(mut pipe) = child.stdout.take() {
                    use std::io::Read;
                    let _ = pipe.read_to_end(&mut stdout);
                }
                return Some(std::process::Output {
                    status,
                    stdout,
                    stderr: Vec::new(),
                });
            }
            Ok(None) => {
                if start.elapsed() >= limit {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(_) => return None,
        }
    }
}

fn host_pick_document(vm: &mut Vm, mime: Option<String>) -> Option<String> {
    // Probe affordance: deterministic user-cancel semantics without
    // touching the window server (osascript hangs forever in GUI-less
    // sessions, and interactive probes can never answer the panel).
    if std::env::var_os("OVELO_PICKER_CANCEL").is_some() {
        return None;
    }
    let path = if let Some(p) = vm.picker_file_override.clone() {
        Some(p)
    } else if let Ok(p) = std::env::var("OVELO_PICKER_FILE") {
        let p = p.trim();
        (!p.is_empty()).then(|| std::path::PathBuf::from(p))
    } else {
        // `with timeout` bounds the panel inside AppleScript itself, so
        // even an osascript orphaned by the runtime's death terminates on
        // its own instead of hanging forever (GUI-less sessions never
        // answer the panel).
        let script = match mime.as_deref().and_then(mime_to_uti) {
            Some(uti) => format!(
                "with timeout of 120 seconds\nPOSIX path of (choose file with prompt \"Choose a file\" of type {{\"{uti}\"}})\nend timeout"
            ),
            None => "with timeout of 120 seconds\nPOSIX path of (choose file with prompt \"Choose a file\")\nend timeout".to_string(),
        };
        // osascript's `choose file` hangs forever in sessions without
        // window-server access instead of erroring, and `.output()` would
        // block the caller for just as long — worse, the child survives
        // as an orphan when the runtime is killed, leaking one process
        // per picker invocation. Spawn + poll with a bound, and kill the
        // child on timeout so nothing outlives the runtime.
        let spawned = std::process::Command::new("osascript")
            .arg("-e")
            .arg(&script)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .ok()?;
        let out = wait_bounded(spawned, std::time::Duration::from_secs(120))?;
        if !out.status.success() {
            // Non-zero exit is the user cancelling the panel.
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout);
        let p = s.trim();
        (!p.is_empty()).then(|| std::path::PathBuf::from(p))
    }?;
    if !path.is_file() {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    let leaf = path
        .file_name()
        .map(|n| n.to_string_lossy().replace('/', "_"))
        .unwrap_or_else(|| "picked".into());
    let mut digest = 0xcbf29ce484222325u64;
    for b in bytes.iter().chain(bytes.len().to_le_bytes().iter()) {
        digest = (digest ^ u64::from(*b)).wrapping_mul(0x100000001b3);
    }
    let name = format!("{digest:016x}-{leaf}");
    let dir = vm.external_root.join(".ovelo-picked");
    if std::fs::create_dir_all(&dir).is_err() {
        return None;
    }
    if std::fs::write(dir.join(&name), bytes).is_err() {
        return None;
    }
    let doc_id = format!("primary:.ovelo-picked/{name}");
    Some(format!(
        "content://com.android.externalstorage.documents/document/{}",
        db::pct_enc(&doc_id)
    ))
}

fn host_open_file_intent(vm: &mut Vm, intent: u32) -> bool {
    let Some(uri_v) = pseudo_get(vm, intent, P_DATA) else {
        return false;
    };
    let Some(uri) = sv(vm, uri_v) else {
        return false;
    };
    let logical = media_uri_path(vm, &uri).or_else(|| provider_uri_data_path(vm, uri_v, &uri));
    if crate::dbg_flag("OVELO_CONTENTDBG") {
        eprintln!("[content] view-open uri={uri:?} logical={logical:?}");
    }
    let path = if let Some(logical) = logical {
        io::fspath(vm, &logical)
    } else {
        let Some(bytes) = provider_uri_bytes(vm, uri_v, &uri) else {
            return false;
        };
        let leaf = uri.rsplit('/').next().unwrap_or("");
        let leaf = leaf.split(['?', '#']).next().unwrap_or("");
        let ext = db::pct_dec(leaf)
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        if !host_open_ext_allowed(&ext) {
            return false;
        }
        let mut digest = 0xcbf29ce484222325u64;
        for b in uri
            .as_bytes()
            .iter()
            .chain(bytes.len().to_le_bytes().iter())
        {
            digest = (digest ^ u64::from(*b)).wrapping_mul(0x100000001b3);
        }
        let digest = format!("{digest:016x}");
        let dir = vm.external_root.join(".ovelo-open-cache");
        if std::fs::create_dir_all(&dir).is_err() {
            return false;
        }
        let name = if ext.is_empty() {
            digest
        } else {
            format!("{digest}.{ext}")
        };
        let cache = dir.join(name);
        if std::fs::write(&cache, bytes).is_err() {
            return false;
        }
        cache
    };
    if !path.is_file() {
        return false;
    }
    // VIEW integration is limited to the emulated shared-storage tree:
    // guests may hand a file to the desktop, but must not use this
    // implicit-intent fallback as an arbitrary host-file opener.
    let Ok(root) = vm.external_root.canonicalize() else {
        return false;
    };
    let Ok(real) = path.canonicalize() else {
        return false;
    };
    if !real.starts_with(root) {
        if crate::dbg_flag("OVELO_CONTENTDBG") {
            eprintln!("[content] view-open outside-root real={real:?}");
        }
        return false;
    }
    // Desktop opening is limited to passive document/media types. In
    // particular HTML/SVG, scripts, executables, app bundles and macOS
    // web-location files must never become host-code execution through an
    // implicit Android intent.
    let ext = real
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if !host_open_ext_allowed(&ext) {
        return false;
    }
    std::process::Command::new("open")
        .arg(&real)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

fn component_name_for(vm: &mut Vm, pkg: Option<String>, cls: Option<String>) -> V {
    let cn = host(vm, "Landroid/content/ComponentName;", HostState::Empty);
    if let V::Ref(ch) = cn {
        if let Some(pkg) = pkg.filter(|p| !p.is_empty()) {
            let pv = jstr(vm, &pkg);
            pseudo_set(vm, ch, P_COMPONENT, pv);
        }
        if let Some(cls) = cls.filter(|c| !c.is_empty()) {
            let cv = jstr(vm, &cls);
            pseudo_set(vm, ch, P_DATA, cv);
        }
    }
    cn
}

fn intent_call(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return Ok(None);
    };
    Ok(match name {
        "<init>" => {
            // Intent(action) / Intent(action,uri): the leading string
            // is the action. Intent(context, Target.class): args[1] is
            // the *Context* — the component is the Class arg.
            if let Some(a) = args.get(1) {
                match sv(vm, *a) {
                    Some(_) => {
                        pseudo_set(vm, h, P_ACTION, *a);
                        if let Some(uri) = args.get(2).copied().filter(|v| *v != V::Ref(0)) {
                            pseudo_set(vm, h, P_DATA, uri);
                        }
                        if args.len() > 4 {
                            pseudo_set(vm, h, P_COMPONENT, args[4]);
                        }
                    }
                    None => {
                        let target = args.get(2).copied().unwrap_or(*a);
                        pseudo_set(vm, h, P_COMPONENT, target);
                    }
                }
            }
            Some(None)
        }
        "setAction" => {
            pseudo_set(vm, h, P_ACTION, args[1]);
            Some(Some(args[0]))
        }
        "getAction" => Some(Some(pseudo_get(vm, h, P_ACTION).unwrap_or(V::Ref(0)))),
        "setData" | "setDataAndNormalize" => {
            pseudo_set(vm, h, P_DATA, args[1]);
            pseudo_set(vm, h, P_TYPE, V::Ref(0));
            Some(Some(args[0]))
        }
        "setDataAndType" | "setDataAndTypeAndNormalize" => {
            pseudo_set(vm, h, P_DATA, args[1]);
            pseudo_set(vm, h, P_TYPE, args.get(2).copied().unwrap_or(V::Ref(0)));
            Some(Some(args[0]))
        }
        "getData" => Some(Some(pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0)))),
        "getDataString" => Some(Some(
            pseudo_get(vm, h, P_DATA)
                .and_then(|v| sv(vm, v))
                .map(|s| jdynstr(vm, &s))
                .unwrap_or(V::Ref(0)),
        )),
        // Scheme/type probes delegate to the data URI — null data means
        // null scheme/type, matching AOSP exactly.
        "getScheme" => Some(Some(
            pseudo_get(vm, h, P_DATA)
                .and_then(|v| sv(vm, v))
                .and_then(|t| match t.split_once(':') {
                    Some((sc, _)) if !sc.is_empty() && !sc.contains('/') => {
                        Some(jstr(vm, sc))
                    }
                    _ => None,
                })
                .unwrap_or(V::Ref(0)),
        )),
        "resolveTypeIfNeeded" | "resolveType" => Some(Some(
            pseudo_get(vm, h, P_TYPE).unwrap_or(V::Ref(0)),
        )),
        "setType" => {
            pseudo_set(vm, h, P_TYPE, args[1]);
            pseudo_set(vm, h, P_DATA, V::Ref(0));
            Some(Some(args[0]))
        }
        "getType" => Some(Some(pseudo_get(vm, h, P_TYPE).unwrap_or(V::Ref(0)))),
        "setComponent" => {
            pseudo_set(vm, h, P_COMPONENT, args[1]);
            Some(Some(args[0]))
        }
        // Extras classloader hint — the runtime never unmarshals across
        // a binder boundary, so there is nothing to apply; the call is
        // configuration noise, not a missing feature.
        "setExtrasClassLoader" => Some(None),
        "setClass" | "setClassName" => {
            // Both overloads identify a ComponentName: the first argument
            // supplies the package (directly as a String, or indirectly as
            // a Context) and the second supplies the class/name. Keeping
            // only the bare class string loses the package, which makes
            // cross-package exported-activity launches unresolvable.
            let pkg = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                .or_else(|| vm.guest_package.clone());
            let cls = match args.get(2).copied().unwrap_or(V::Ref(0)) {
                V::Ref(ch) if ch != 0 => sv(vm, V::Ref(ch)).or_else(|| {
                    class_desc_of(vm, ch).map(|d| dotted(&d))
                }),
                _ => None,
            };
            if crate::dbg_flag("OVELO_INTENTDBG") {
                eprintln!("[intentdbg] {name} h{h} pkg={pkg:?} cls={cls:?}");
            }
            let component = component_name_for(vm, pkg, cls);
            pseudo_set(vm, h, P_COMPONENT, component);
            Some(Some(args[0]))
        }
        "getComponent" => Some(Some(pseudo_get(vm, h, P_COMPONENT).unwrap_or(V::Ref(0)))),
        "addFlags" => {
            let cur = pseudo_get(vm, h, P_FLAGS).map(i32v).unwrap_or(0);
            pseudo_set(vm, h, P_FLAGS, V::I32(cur | i32v(args[1])));
            Some(Some(args[0]))
        }
        "setFlags" => {
            pseudo_set(vm, h, P_FLAGS, V::I32(i32v(args[1])));
            Some(Some(args[0]))
        }
        "setPackage" => {
            pseudo_set(vm, h, P_PACKAGE, args[1]);
            Some(Some(args[0]))
        }
        "addCategory" | "removeCategory" | "setSelector" | "setClipData" | "setSourceBounds"
        | "setIdentifier" => Some(Some(args[0])),
        "getPackage" | "getCategories" | "getFlags" | "getSelector" | "getClipData"
        | "getSourceBounds" | "getIdentifier" => Some(Some(match name {
            "getPackage" => pseudo_get(vm, h, P_PACKAGE).unwrap_or(V::Ref(0)),
            "getFlags" => pseudo_get(vm, h, P_FLAGS).unwrap_or(V::I32(0)),
            "getCategories" => {
                return Ok(Some(Some(host(
                    vm,
                    "Ljava/util/Set;",
                    HostState::List(vec![]),
                ))))
            }
            _ => V::Ref(0),
        })),
        "putExtra"
        | "putCharSequenceArrayListExtra"
        | "putStringArrayListExtra"
        | "putIntegerArrayListExtra"
        | "putParcelableArrayListExtra" => {
            if crate::dbg_flag("OVELO_INTENTDBG") {
                eprintln!("[intentdbg] putExtra h{h} key={:?}", sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))));
            }
            intent_map_put(vm, h, args[1], args[2]);
            Some(Some(args[0]))
        }
        "getStringExtra"
        | "getCharSequenceExtra"
        | "getSerializableExtra"
        | "getParcelableExtra"
        | "getBundleExtra" => {
            let out = intent_map_get(vm, h, args[1]).unwrap_or(V::Ref(0));
            if crate::dbg_flag("OVELO_INTENTDBG") && name == "getStringExtra" {
                eprintln!(
                    "[intentdbg] getStringExtra key={:?} -> {:?}",
                    sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))),
                    sv(vm, out)
                );
            }
            Some(Some(out))
        }
        n if n.starts_with("get") && n.ends_with("Extra") => {
            // getIntExtra/getBooleanExtra/…: map get with default arg
            let v = intent_map_get(vm, h, args[1])
                .or_else(|| args.get(2).copied())
                .unwrap_or(V::I32(0));
            Some(Some(match v {
                V::I32(_) | V::I64(_) | V::F32(_) | V::F64(_) => v,
                V::Ref(_) if n.contains("Array") || n.contains("List") => v,
                _ => v,
            }))
        }
        "hasExtra" => {
            let c = intent_map_get(vm, h, args[1]).is_some();
            Some(Some(V::I32(c as i32)))
        }
        "removeExtra" => {
            intent_map_remove(vm, h, args[1]);
            Some(None)
        }
        "replaceExtras" => {
            // AOSP replaces the entire extras map with a copy of the
            // argument (null clears everything) — the bare chaining
            // return silently discarded the replacement.
            let existing: Vec<V> = intent_map_pairs(vm, h)
                .into_iter()
                .map(|(k, _)| k)
                .collect();
            for k in existing {
                intent_map_remove(vm, h, k);
            }
            if let V::Ref(bh) = args.get(1).copied().unwrap_or(V::Ref(0)) {
                if bh != 0 {
                    let pairs: Vec<(V, V)> = match vm.heap.get(bh) {
                        Some(Obj::Host {
                            state: HostState::Map(m),
                            ..
                        }) => m.clone(),
                        _ => vec![],
                    };
                    for (k, v) in pairs {
                        intent_map_put(vm, h, k, v);
                    }
                }
            }
            Some(Some(args[0]))
        }
        "getExtras" => {
            // AOSP returns the Bundle (or null), never the Intent —
            // `createSavedStateHandle` check-casts the result to
            // Bundle, so an Intent here throws ClassCastException.
            let m = intent_map_pairs(vm, h);
            if m.is_empty() {
                Some(Some(V::Ref(0)))
            } else {
                let b = vm.alloc_host("Landroid/os/Bundle;", HostState::Map(m));
                Some(Some(V::Ref(b)))
            }
        }
        "putExtras" => {
            if let V::Ref(bh) = args[1] {
                let pairs: Vec<(V, V)> = match vm.heap.get(bh) {
                    Some(Obj::Host {
                        state: HostState::Map(m),
                        ..
                    }) => m.clone(),
                    _ => vec![],
                };
                for (k, v) in pairs {
                    intent_map_put(vm, h, k, v);
                }
            }
            Some(Some(args[0]))
        }
        "clone" => Some(Some(clone_intent(vm, h))),
        "fillIn" | "filterEquals" | "filterHashCode" => Some(Some(V::I32(0))),
        "toUri" | "toInsecureString" | "toShortString" => Some(Some(jstr(vm, ""))),
        "getIntExtra" => Some(Some(
            intent_map_get(vm, h, args[1])
                .map(|v| V::I32(i32v(v)))
                .or_else(|| args.get(2).copied())
                .unwrap_or(V::I32(0)),
        )),
        "getLongExtra" => Some(Some(
            intent_map_get(vm, h, args[1])
                .map(|v| V::I64(i64v(v)))
                .or_else(|| args.get(2).copied())
                .unwrap_or(V::I64(0)),
        )),
        "getBooleanExtra" => Some(Some(
            intent_map_get(vm, h, args[1])
                .map(|v| V::I32((i32v(v) != 0) as i32))
                .or_else(|| args.get(2).copied())
                .unwrap_or(V::I32(0)),
        )),
        "getFloatExtra" => Some(Some(V::F32(f64v(
            intent_map_get(vm, h, args[1])
                .or_else(|| args.get(2).copied())
                .unwrap_or(V::F32(0.0)),
        ) as f32))),
        "getDoubleExtra" => Some(Some(V::F64(f64v(
            intent_map_get(vm, h, args[1])
                .or_else(|| args.get(2).copied())
                .unwrap_or(V::F64(0.0)),
        )))),
        "makeMainActivity"
        | "makeRestartActivityForTask"
        | "getIntent"
        | "getIntentOld"
        | "parseIntent"
        | "getIntentInternal" => Some(Some(args[0])),
        "createChooser" => Some(Some(args[0])),
        "resolveActivity" | "resolveActivityInfo" => Some(Some(V::Ref(0))),
        "describeContents" | "writeToParcel" | "readFromParcel" => Some(None),
        _ => {
            let _ = sig;
            None
        }
    })
}

/// `android.app.Dialog` (and `AlertDialog`) — a real Dialog ctor mints
/// its own `Window` and installs itself as `Window.Callback`; without
/// that androidx dialogs throw "Window callback may not be null" and
/// `getWindow()` returns nothing usable.
fn dialog_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(Some(match name {
        "<init>" => {
            if let Some(V::Ref(this)) = args.first().copied() {
                view::dialog_window(vm, this);
                // Dialog(Context[, int themeResId]) — remember the ctx.
                let ctx = args.get(1).copied().unwrap_or(V::Ref(0));
                view::set_dialog_ctx(vm, this, ctx);
            }
            None
        }
        "getWindow" => {
            let w = args
                .first()
                .and_then(|a| match a {
                    V::Ref(h) => view::dialog_window(vm, *h),
                    _ => None,
                })
                .unwrap_or(0);
            Some(V::Ref(w))
        }
        "getContext" => Some(
            args.first()
                .map(|a| match a {
                    V::Ref(h) => view::dialog_ctx(vm, *h),
                    _ => V::Ref(0),
                })
                .unwrap_or(V::Ref(0)),
        ),
        "setContentView" => {
            if let Some(V::Ref(this)) = args.first().copied() {
                view::set_content_view(vm, this, args.get(1).copied().unwrap_or(V::Ref(0)));
            }
            None
        }
        "findViewById" => {
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let id = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let hit = view::content_root(vm, this)
                .and_then(|root| view::find_in_tree(vm, root, id))
                .unwrap_or(0);
            Some(V::Ref(hit))
        }
        "isShowing" | "isCancelable" => Some(V::I32(1)),
        "getButton" => {
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let which = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            Some(V::Ref(view::dialog_button_ref(vm, this, which)))
        }
        "show" => {
            if let Some(V::Ref(this)) = args.first().copied() {
                view::dialog_show(vm, this);
            }
            None
        }
        "dismiss" | "cancel" | "hide" => {
            if let Some(V::Ref(this)) = args.first().copied() {
                if crate::dbg_flag("OVELO_TOUCHDBG") {
                    eprintln!("[touchdbg] dialog dismiss arm fires h{this} name={name}");
                }
                view::dialog_dismiss(vm, this);
            }
            None
        }
        "setOnShowListener" => {
            if crate::dbg_flag("OVELO_FRAGDBG") {
                eprintln!("[fragdbg] setOnShowListener arm hit");
            }
            if let Some(V::Ref(this)) = args.first().copied() {
                crate::jdk::pseudo_set(
                    vm,
                    this,
                    view::P_DIALOG_SHOW_LISTENER,
                    args.get(1).copied().unwrap_or(V::Ref(0)),
                );
            }
            None
        }
        "setCancelable" => {
            if let Some(V::Ref(this)) = args.first().copied() {
                view::set_dialog_cancelable(vm, this, args.get(1).copied().unwrap_or(V::I32(1)));
            }
            None
        }
        "setTitle" => {
            if let Some(V::Ref(this)) = args.first().copied() {
                view::dialog_set_title(vm, this, args.get(1).copied().unwrap_or(V::Ref(0)));
            }
            None
        }
        "create"
        | "onCreate"
        | "onStart"
        | "onStop"
        | "onAttachedToWindow"
        | "onDetachedFromWindow"
        | "setCanceledOnTouchOutside"
        | "setOnCancelListener"
        | "setOnDismissListener"
        | "setOnKeyListener"
        | "setOwnerActivity"
        | "setFeatureDrawableResource"
        | "setFeatureDrawable"
        | "requestWindowFeature"
        | "addContentView"
        | "dismissWithBehaviour"
        | "takeKeyEvents"
        | "onWindowAttributesChanged"
        | "onWindowFocusChanged"
        | "onRestoreInstanceState"
        | "setActionBar"
        | "setOnActionModeStarted"
        | "setOnActionModeFinished" => None,
        _ => return Ok(None),
    }))
}

/// JobInfo uses content-triggered scheduling. Unlike latency/expedited
/// jobs, these must not fire merely because they were scheduled.
const P_JOB_CONTENT_TRIGGER: u32 = u32::MAX - 602;

fn copy_job_fields(vm: &mut Vm, from: u32, to: u32) {
    for k in [
        P_COMPONENT,
        P_DATA,
        P_FLAGS,
        P_META as u32,
        P_JOB_CONTENT_TRIGGER,
    ] {
        if let Some(v) = pseudo_get(vm, from, k) {
            pseudo_set(vm, to, k, v);
        }
    }
}

fn job_service_desc(vm: &Vm, component: u32) -> Option<String> {
    let cls = pseudo_get(vm, component, P_DATA).and_then(|v| sv(vm, v))?;
    if cls.is_empty() {
        return None;
    }
    Some(if cls.starts_with('L') {
        cls
    } else {
        format!("L{};", cls.replace('.', "/"))
    })
}

fn job_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    Ok(match (class, name) {
        // forNamespace is the same service scoped to a namespace — one
        // scheduler host serves all namespaces here.
        ("Landroid/app/job/JobScheduler;", "forNamespace") => Some(Some(args[0])),
        ("Landroid/app/job/JobInfo$Builder;", "<init>") => {
            pseudo_set(vm, this, P_FLAGS, args.get(1).copied().unwrap_or(V::I32(0)));
            pseudo_set(
                vm,
                this,
                P_COMPONENT,
                args.get(2).copied().unwrap_or(V::Ref(0)),
            );
            Some(None)
        }
        ("Landroid/app/job/JobInfo$Builder;", "setExtras") => {
            pseudo_set(vm, this, P_DATA, args.get(1).copied().unwrap_or(V::Ref(0)));
            Some(Some(args[0]))
        }
        ("Landroid/app/job/JobInfo$Builder;", "setMinimumLatency") => {
            if crate::dbg_flag("OVELO_JOBDBG") {
                eprintln!("[job] setMinimumLatency {:?}", args.get(1));
            }
            pseudo_set(vm, this, P_META, args.get(1).copied().unwrap_or(V::I64(0)));
            Some(Some(args[0]))
        }
        ("Landroid/app/job/JobInfo$Builder;", "build") => {
            let jh = vm.alloc_host("Landroid/app/job/JobInfo;", HostState::Map(Vec::new()));
            copy_job_fields(vm, this, jh);
            Some(Some(V::Ref(jh)))
        }
        ("Landroid/app/job/JobInfo$Builder;", "addTriggerContentUri") => {
            pseudo_set(vm, this, P_JOB_CONTENT_TRIGGER, V::I32(1));
            Some(Some(args[0]))
        }
        ("Landroid/app/job/JobInfo$Builder;", n) if n.starts_with("set") => {
            // Constraint details decide *when* AOSP runs the job; the
            // runtime's scheduler is best-effort and currently only needs
            // extras/component/identity preserved. Every builder setter
            // is chainable.
            Some(Some(args[0]))
        }
        ("Landroid/app/job/JobInfo;", "getExtras") => {
            Some(Some(pseudo_get(vm, this, P_DATA).unwrap_or(V::Ref(0))))
        }
        ("Landroid/app/job/JobInfo;", "getId") => {
            Some(Some(pseudo_get(vm, this, P_FLAGS).unwrap_or(V::I32(0))))
        }
        ("Landroid/app/job/JobInfo;", "getService") => {
            Some(Some(pseudo_get(vm, this, P_COMPONENT).unwrap_or(V::Ref(0))))
        }
        ("Landroid/app/job/JobParameters;", "getExtras") => {
            Some(Some(pseudo_get(vm, this, P_DATA).unwrap_or(V::Ref(0))))
        }
        ("Landroid/app/job/JobParameters;", "getJobId") => {
            Some(Some(pseudo_get(vm, this, P_FLAGS).unwrap_or(V::I32(0))))
        }
        ("Landroid/app/job/JobParameters;", "getTriggeredContentUris")
        | ("Landroid/app/job/JobParameters;", "getTriggeredContentAuthorities")
        | ("Landroid/app/job/JobParameters;", "getNetwork") => Some(Some(V::Ref(0))),
        // No widgets are ever installed in the runtime — an empty array
        // is the correct answer, where the stub's null NPEd callers
        // iterating the result.
        ("Landroid/appwidget/AppWidgetManager;", "notifyAppWidgetViewDataChanged")
        | ("Landroid/appwidget/AppWidgetManager;", "updateAppWidget")
        | ("Landroid/appwidget/AppWidgetManager;", "partiallyUpdateAppWidget") => Some(None),
        ("Landroid/appwidget/AppWidgetManager;", "getAppWidgetIds") => {
            Some(Some(vm.alloc_array("I", vec![])))
        }
        ("Landroid/appwidget/AppWidgetManager;", "getInstance") => {
            // Widget host is out of scope, but callers only null-check the
            // manager and chain no-op updates — hand back a live object.
            Some(Some(host(
                vm,
                "Landroid/appwidget/AppWidgetManager;",
                HostState::Empty,
            )))
        }
        ("Landroid/app/job/JobScheduler;", "schedule") => {
            if let (V::Ref(jh), Some(V::Ref(ch))) = (
                args.get(1).copied().unwrap_or(V::Ref(0)),
                pseudo_get_optional_job_component(vm, args),
            ) {
                if jh != 0 && ch != 0 {
                    // JobScheduler.replace semantics: another schedule for
                    // the same job id supersedes the still-pending request.
                    let id = pseudo_get(vm, jh, P_FLAGS).unwrap_or(V::I32(0));
                    let keep: Vec<_> = vm
                        .pending_jobs
                        .iter()
                        .filter(|(pj, _, _)| {
                            pseudo_get(vm, *pj, P_FLAGS).unwrap_or(V::I32(0)) != id
                        })
                        .copied()
                        .collect();
                    vm.pending_jobs = keep;
                    let latency = pseudo_get(vm, jh, P_META).map(i64v).unwrap_or(0);
                    if crate::dbg_flag("OVELO_JOBDBG") {
                        eprintln!("[job] schedule id={id:?} latency={latency}");
                    }
                    vm.pending_jobs.push((jh, ch, now_ms() + latency.max(0)));
                }
            }
            Some(Some(V::I32(1)))
        }
        ("Landroid/app/job/JobScheduler;", "enqueue") => {
            // enqueue(jobInfo, workItem) — schedule with initial work,
            // the androidx JobIntentService path on API 26+. Missing
            // entirely, every enqueueWork-ed service (sync engines,
            // media scanners, puzzle generators) silently never ran.
            // Semantics: schedule the job exactly like schedule() and
            // FIFO-queue the work item's intent under the service key
            // so onStartJob -> dequeueWork hands it back.
            if let (V::Ref(jh), Some(V::Ref(ch))) = (
                args.get(1).copied().unwrap_or(V::Ref(0)),
                pseudo_get_optional_job_component(vm, args),
            ) {
                if jh != 0 && ch != 0 {
                    let id = pseudo_get(vm, jh, P_FLAGS).unwrap_or(V::I32(0));
                    let keep: Vec<_> = vm
                        .pending_jobs
                        .iter()
                        .filter(|(pj, _, _)| {
                            pseudo_get(vm, *pj, P_FLAGS).unwrap_or(V::I32(0)) != id
                        })
                        .copied()
                        .collect();
                    vm.pending_jobs = keep;
                    let latency = pseudo_get(vm, jh, P_META).map(i64v).unwrap_or(0);
                    if crate::dbg_flag("OVELO_JOBDBG") {
                        eprintln!("[job] enqueue id={id:?} latency={latency}");
                    }
                    vm.pending_jobs.push((jh, ch, now_ms() + latency.max(0)));
                    if let Some(desc) = job_service_desc(vm, ch) {
                        let work = args.get(2).copied().unwrap_or(V::Ref(0));
                        let intent = match work {
                            V::Ref(wh) if wh != 0 => {
                                pseudo_get(vm, wh, P_DATA).unwrap_or(V::Ref(0))
                            }
                            _ => V::Ref(0),
                        };
                        if let V::Ref(ih) = intent {
                            if ih != 0 {
                                vm.job_work.entry(desc).or_default().push_back(ih);
                            }
                        }
                    }
                }
            }
            Some(Some(V::I32(1)))
        }
        ("Landroid/app/job/JobScheduler;", "cancel") => {
            let id = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let jobs = std::mem::take(&mut vm.pending_jobs);
            vm.pending_jobs = jobs
                .into_iter()
                .filter(|(jh, _, _)| {
                    pseudo_get(vm, *jh, P_FLAGS).unwrap_or(V::I32(0)) != V::I32(id)
                })
                .collect();
            Some(None)
        }
        ("Landroid/app/job/JobScheduler;", "cancelAll") => {
            vm.pending_jobs.clear();
            Some(None)
        }
        ("Landroid/app/job/JobScheduler;", "getAllPendingJobs") => {
            // Never null per the platform contract — WorkManager
            // reconciles against this list on startup.
            let items: Vec<V> = vm
                .pending_jobs
                .iter()
                .map(|(jh, _, _)| V::Ref(*jh))
                .collect();
            Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::List(items),
            )))
        }
        ("Landroid/app/job/JobService;", "jobFinished") => Some(None),
        ("Landroid/app/job/JobService;", "enqueueWork") => {
            // enqueueWork(service, intent) — static helper; queue the
            // intent under the service's class so dequeueWork during
            // onStartJob hands items back in FIFO order.
            let svc = args.first().copied().unwrap_or(V::Ref(0));
            let intent = args.get(1).copied().unwrap_or(V::Ref(0));
            let key = match svc {
                V::Ref(h) if h != 0 => component_class_key(vm, svc)
                    .or_else(|| vm.class_descriptor_of(h))
                    .or_else(|| match vm.heap.get(h) {
                        Some(Obj::Host { desc, .. }) => Some(desc.clone()),
                        _ => None,
                    })
                    .unwrap_or_default(),
                _ => String::new(),
            };
            if let V::Ref(ih) = intent {
                if ih != 0 {
                    vm.job_work.entry(key).or_default().push_back(ih);
                }
            }
            Some(None)
        }
        ("Landroid/app/job/JobParameters;", "dequeueWork") => {
            // Pop the next queued intent for the owning service and wrap
            // it in a JobWorkItem. The parameters object carries the
            // service key in P_TARGET (stamped by the job dispatch).
            let key = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) if h != 0 => pseudo_get(vm, h, P_TARGET)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default(),
                _ => String::new(),
            };
            let next = vm
                .job_work
                .get_mut(&key)
                .and_then(|q| q.pop_front());
            match next {
                Some(intent) => {
                    let item = host(vm, "Landroid/app/job/JobWorkItem;", HostState::Empty);
                    if let V::Ref(ih) = item {
                        pseudo_set(vm, ih, P_DATA, V::Ref(intent));
                    }
                    Some(Some(item))
                }
                None => Some(Some(V::Ref(0))),
            }
        }
        ("Landroid/app/job/JobParameters;", "completeWork") => Some(None),
        ("Landroid/app/job/JobWorkItem;", "<init>") => {
            // new JobWorkItem(intent) — the intent must survive into
            // getIntent; framework construction otherwise dropped it.
            if let Some(V::Ref(h)) = args.first().copied() {
                if h != 0 {
                    pseudo_set(vm, h, P_DATA, args.get(1).copied().unwrap_or(V::Ref(0)));
                }
            }
            Some(None)
        }
        ("Landroid/app/job/JobWorkItem;", "getIntent") => Some(Some(match args.first().copied() {
            Some(V::Ref(h)) if h != 0 => pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0)),
            _ => V::Ref(0),
        })),
        _ => None,
    })
}

fn pseudo_get_optional_job_component(vm: &Vm, args: &[V]) -> Option<V> {
    match args.get(1).copied() {
        Some(V::Ref(jh)) if jh != 0 => pseudo_get(vm, jh, P_COMPONENT),
        _ => None,
    }
}

/// Dispatch accepted JobScheduler jobs between guest activations. This
/// is deliberately best-effort rather than a constraint scheduler: an
/// Android runtime without system job infrastructure still must run
/// WorkManager expedited/immediate work, or repository syncs never start.
pub(crate) fn drain_jobs(vm: &mut Vm) {
    let now = now_ms();
    let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut vm.pending_jobs)
        .into_iter()
        .partition(|(_, _, t)| *t <= now);
    vm.pending_jobs = later;
    for (jh, ch, _) in due {
        // A content-triggered job is armed for future media changes; it
        // is not runnable just because its latency (usually zero) is due.
        if pseudo_get(vm, jh, P_JOB_CONTENT_TRIGGER).is_some() {
            continue;
        }
        let Some(desc) = job_service_desc(vm, ch) else {
            if crate::dbg_flag("OVELO_JOBDBG") {
                eprintln!("[job] drain: no service desc for component");
            }
            continue;
        };
        if crate::dbg_flag("OVELO_JOBDBG") {
            eprintln!("[job] drain: dispatching {desc}");
        }
        // A job may reschedule itself with zero latency (Tasks.org's
        // RepeatingWorker does this when its next-refresh computation
        // goes wrong). AOSP JobScheduler batches such work through the
        // system rather than executing a tight synchronous chain. Keep
        // the first immediate dispatch prompt, but rate-limit repeats
        // of the same service so a bad chain cannot monopolize the VM.
        if let Some(last) = vm.last_job_runs.get(&desc).copied() {
            if now - last < 1000 {
                // `now_ms` is a wall clock. If the host clock moves
                // backwards, `last + 1000` can be far in the future;
                // rate-limit from the current reading in that case.
                let due = if now < last { now + 1000 } else { last + 1000 };
                vm.pending_jobs.push((jh, ch, due));
                continue;
            }
        }
        let sh = match vm.services.get(&desc) {
            Some(&h) => h,
            None => {
                let Ok(h) = vm.instantiate(&desc) else {
                    if crate::dbg_flag("OVELO_JOBDBG") {
                        eprintln!("[job] drain: instantiate failed for {desc}");
                    }
                    continue;
                };
                let _ = vm.call_virtual(h, "onCreate", &[]);
                vm.services.insert(desc.clone(), h);
                h
            }
        };
        let ph = vm.alloc_host(
            "Landroid/app/job/JobParameters;",
            HostState::Map(Vec::new()),
        );
        copy_job_fields(vm, jh, ph);
        // Stamp the service key so dequeueWork finds its FIFO queue.
        let key = jstr(vm, &desc);
        pseudo_set(vm, ph, P_TARGET, key);
        vm.last_job_runs.insert(desc.clone(), now_ms());
        // androidx JobIntentService is a plain Service: `onStartJob`
        // lives on the JobServiceEngineImpl it constructs in onCreate
        // (delivered through the binder on-device), so virtual dispatch
        // on the service itself resolves nothing. When the service
        // carries androidx's `mJobImpl` field, dispatch on the engine
        // instead; direct JobService subclasses take the normal path.
        let engine = match vm.heap.get(sh) {
            Some(Obj::Instance { class_idx, fields, .. }) => vm
                .find_field_by_name(*class_idx, "mJobImpl", false, None)
                .and_then(|fid| fields.get(&fid).copied())
                .and_then(|v| match v {
                    V::Ref(eh) if eh != 0 => Some(eh),
                    _ => None,
                }),
            _ => None,
        };
        if crate::dbg_flag("OVELO_JOBDBG") {
            eprintln!("[job] drain: onStartJob service={sh} engine={engine:?}");
        }
        if let Some(eh) = engine {
            let _ = vm.call_virtual(eh, "onStartJob", &[V::Ref(ph)]);
        } else {
            let _ = vm.call_virtual(sh, "onStartJob", &[V::Ref(ph)]);
        }
    }
}

/// `Settings.System/Secure/Global` — static key/value accessors. Real
/// Android returns null for keys that were never written; ovelo seeds a few
/// well-known keys with plausible defaults (apps commonly dereference them
/// unchecked — e.g. `default_input_method` for keyboard-capability probing)
/// and falls through to null for the rest, matching the documented contract.
fn settings_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    fn default_for(key: &str) -> Option<&'static str> {
        match key {
            "default_input_method" => Some("com.android.inputmethod.latin/.LatinIME"),
            "android_id" => Some("0123456789abcdef0"),
            "enabled_input_methods" => Some("com.android.inputmethod.latin/.LatinIME"),
            "time_12_24" => Some("24"),
            _ => None,
        }
    }
    let out: Option<V> = match name {
        "getString" | "getStringForUser" => {
            let key = args
                .iter()
                .skip(1)
                .find_map(|a| match a {
                    V::Ref(h) => vm.heap.str_val(*h).map(|s| s.to_string()),
                    _ => None,
                })
                .unwrap_or_default();
            match default_for(&key) {
                Some(val) => Some(jstr(vm, val)),
                None => Some(V::Ref(0)),
            }
        }
        "getInt" | "getIntForUser" => {
            let def = args
                .iter()
                .rev()
                .find_map(|a| match a {
                    V::I32(i) => Some(*i),
                    _ => None,
                })
                .unwrap_or(0);
            Some(V::I32(def))
        }
        "getLong" | "getLongForUser" => {
            let def = args
                .iter()
                .rev()
                .find_map(|a| match a {
                    V::I64(i) => Some(*i),
                    V::I32(i) => Some(*i as i64),
                    _ => None,
                })
                .unwrap_or(0);
            Some(V::I64(def))
        }
        "getFloat" | "getFloatForUser" => {
            let def = args
                .iter()
                .rev()
                .find_map(|a| match a {
                    V::F32(f) => Some(*f),
                    _ => None,
                })
                .unwrap_or(0.0);
            Some(V::F32(def))
        }
        "putString" | "putInt" | "putLong" | "putFloat" | "putStringForUser" | "putIntForUser"
        | "putLongForUser" | "putFloatForUser" => Some(V::I32(1)),
        "getUriFor" => {
            let base = if class.contains("Secure") {
                "content://settings/secure"
            } else if class.contains("Global") {
                "content://settings/global"
            } else {
                "content://settings/system"
            };
            let key = args
                .first()
                .and_then(|a| match a {
                    V::Ref(h) => vm.heap.str_val(*h).map(|s| s.to_string()),
                    _ => None,
                })
                .unwrap_or_default();
            let uri_s = format!("{base}/{key}");
            Some(host(vm, "Landroid/net/Uri;", HostState::StrBuf(uri_s)))
        }
        _ => return Ok(None),
    };
    let _ = class;
    Ok(Some(out))
}

/// `ActivityManager.TaskDescription` (+ Builder) — the recents-screen
/// metadata carrier. Builder mutates a small prop map on itself; build()
/// copies it onto the TaskDescription host. Values live as V in the map.
fn task_description_call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    let is_builder = class.ends_with("$Builder;");
    let get_prop = |vm: &Vm, h: u32, key: &str| -> Option<V> {
        match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::Map(entries),
                ..
            }) => entries
                .iter()
                .find(|(k, _)| matches!(k, V::Ref(kh) if vm.heap.str_val(*kh) == Some(key)))
                .map(|(_, v)| *v),
            _ => None,
        }
    };
    match name {
        "<init>" => {
            if let Some(V::Ref(h)) = args.first().copied() {
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                    *state = HostState::Map(Vec::new());
                }
            }
            Ok(Some(None))
        }
        "setLabel" | "setIcon" | "setPrimaryColor" | "setIconResource" | "setBackgroundColor" => {
            if let (Some(V::Ref(h)), Some(val)) = (args.first().copied(), args.get(1).copied()) {
                let key = jstr(vm, name);
                if let Some(Obj::Host {
                    state: HostState::Map(entries),
                    ..
                }) = vm.heap.get_mut(h)
                {
                    // Keys are interned strings — the same name mints the
                    // same handle, so a value compare dedupes.
                    entries.retain(|(k, _)| *k != key);
                    entries.push((key, val));
                }
            }
            // Builder setters return `this` for chaining.
            Ok(Some(Some(args[0])))
        }
        "build" => {
            let entries = match args.first().copied() {
                Some(V::Ref(h)) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Map(entries),
                        ..
                    }) => entries.clone(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            let td = host(
                vm,
                "Landroid/app/ActivityManager$TaskDescription;",
                HostState::Map(entries),
            );
            Ok(Some(Some(td)))
        }
        "getLabel" | "getIcon" | "getPrimaryColor" | "getBackgroundColor" | "getIconResource" => {
            let _ = is_builder;
            let out = match args.first().copied() {
                Some(V::Ref(h)) => {
                    let key = match name {
                        "getLabel" => "setLabel",
                        "getPrimaryColor" => "setPrimaryColor",
                        "getBackgroundColor" => "setBackgroundColor",
                        "getIconResource" => "setIconResource",
                        _ => "setIcon",
                    };
                    get_prop(vm, h, key).unwrap_or(if name == "getLabel" {
                        V::Ref(0)
                    } else {
                        V::I32(0)
                    })
                }
                _ => V::I32(0),
            };
            Ok(Some(Some(out)))
        }
        _ => Ok(None),
    }
}

fn component_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    // Stored separately by <init>/unflattenFromString so the
    // accessors answer real pieces: P_COMPONENT = package,
    // P_DATA = class.
    let part = |key: u32| -> Option<String> { pseudo_get(vm, this, key).and_then(|v| sv(vm, v)) };
    Ok(match name {
        "<init>" => {
            let rest = &args[1.min(args.len())..];
            // (Context, Class) | (Context, String) | (String, String)
            let (pkg, cls): (Option<String>, Option<String>) = match rest {
                [_, V::Ref(ch)] if matches!(vm.heap.get(*ch), Some(Obj::Class { .. })) => (
                    Some(vm.guest_package.clone().unwrap_or_default()),
                    class_desc_of(vm, *ch).map(|d| dotted(&d)),
                ),
                [V::Ref(p), V::Ref(c)] => {
                    (s(vm, *p).or_else(|| vm.guest_package.clone()), s(vm, *c))
                }
                [V::Ref(p), V::Ref(c), ..] => (s(vm, *p), s(vm, *c)),
                _ => (None, None),
            };
            if let Some(p) = pkg.filter(|p| !p.is_empty()) {
                let v = jstr(vm, &p);
                pseudo_set(vm, this, P_COMPONENT, v);
            }
            if let Some(c) = cls.filter(|c| !c.is_empty()) {
                let v = jstr(vm, &c);
                pseudo_set(vm, this, P_DATA, v);
            }
            Some(None)
        }
        "getPackageName" => Some(Some(jstr(vm, &part(P_COMPONENT).unwrap_or_default()))),
        "getClassName" => Some(Some(jstr(vm, &part(P_DATA).unwrap_or_default()))),
        "getShortClassName" => {
            let c = part(P_DATA).unwrap_or_default();
            let short = c.rsplit('.').next().unwrap_or(&c).to_string();
            Some(Some(jstr(vm, &short)))
        }
        "toString" | "flatten" | "flattenToShortString" | "flattenToString" => {
            let t = match (part(P_COMPONENT), part(P_DATA)) {
                (Some(p), Some(c)) => format!("{p}/{c}"),
                _ => s(vm, this).unwrap_or_default(),
            };
            Some(Some(jstr(vm, &t)))
        }
        "unflattenFromString" => {
            let cn = host(vm, "Landroid/content/ComponentName;", HostState::Empty);
            if let (V::Ref(ch), V::Ref(fh)) = (cn, args.first().copied().unwrap_or(V::Ref(0))) {
                if let Some(f) = s(vm, fh) {
                    if let Some((p, c)) = f.split_once('/') {
                        let pv = jstr(vm, p);
                        let cv = jstr(vm, c);
                        pseudo_set(vm, ch, P_COMPONENT, pv);
                        pseudo_set(vm, ch, P_DATA, cv);
                    }
                }
            }
            Some(Some(cn))
        }
        "equals" => {
            let other = match args.get(1) {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let eq = this != 0
                && other != 0
                && pseudo_get(vm, this, P_COMPONENT) == pseudo_get(vm, other, P_COMPONENT)
                && pseudo_get(vm, this, P_DATA) == pseudo_get(vm, other, P_DATA);
            Some(Some(V::I32(i32::from(eq))))
        }
        "hashCode" | "compareTo" => {
            let flat = match (part(P_COMPONENT), part(P_DATA)) {
                (Some(p), Some(c)) => format!("{p}/{c}"),
                _ => s(vm, this).unwrap_or_default(),
            };
            let h = flat
                .bytes()
                .fold(0i32, |a, b| a.wrapping_mul(31).wrapping_add(b as i32));
            Some(Some(V::I32(h)))
        }
        "describeContents" | "writeToParcel" | "clone" => {
            if name == "clone" {
                Some(Some(args[0]))
            } else {
                Some(None)
            }
        }
        _ => None,
    })
}

// ---------------------------------------------------------------------
// SharedPreferences / Editor — map-backed; Editor writes through

/// Resolve a color res-id to its ARGB int: chases `@color` reference
/// hops and `?attr` indirection through the bound theme, then through
/// `android.R.color` ids (`0x0106xxxx`) via the framework table.
/// Unresolvable attrs fall back to opaque black so text stays visible.
fn resource_or_attr_color(vm: &mut Vm, id: u32) -> i32 {
    let is_attr = vm
        .apk_res
        .as_ref()
        .and_then(|r| r.type_name(id).map(|t| t == "attr"))
        .unwrap_or(false);
    if is_attr {
        crate::theme_color(vm, id).unwrap_or(0xff00_0000) as i32
    } else {
        resolve_color_id(vm, id) as i32
    }
}

fn typed_entry_color(vm: &mut Vm, ev: &ovelo_apk::arsc::EntryValue) -> Option<i32> {
    match ev.data_type {
        0x01 => Some(resolve_color_id(vm, ev.data) as i32),
        0x10 | 0x11 | 0x1c..=0x1f => Some(ev.data as i32),
        0x03 => ev
            .string
            .as_deref()
            .and_then(vector::parse_color)
            .map(|c| c as i32),
        _ => None,
    }
}

/// Resolve a color while it still carries typed-value provenance. Once a
/// TypedArray stores a bare i32, a literal such as #01060000 is
/// indistinguishable from `@android:color/darker_gray`; inspect the XML
/// value or arsc entry before that conversion instead.
fn typed_array_color(vm: &mut Vm, h: u32, index: i32) -> Option<i32> {
    let attr_id = match pseudo_get(vm, h, view::P_TA_ATTRS) {
        Some(V::Ref(ah)) => match vm.heap.get(ah) {
            Some(Obj::Array { data, .. }) => {
                data.get(index.max(0) as usize).map(|v| i32v(*v) as u32)
            }
            _ => None,
        },
        _ => None,
    }?;
    let name = vm
        .apk_res
        .as_ref()?
        .attr_name(attr_id)
        .map(|s| s.to_string());

    if let Some(name) = name {
        if let Some(V::Ref(set_h)) = pseudo_get(vm, h, view::P_TA_SET) {
            use ovelo_apk::manifest::Value;
            if let Some(raw) = xml::cur_attr_raw(vm, set_h, &name) {
                return match raw {
                    Value::Reference(r) => Some(resolve_color_id(vm, r) as i32),
                    Value::Other {
                        data_type: 0x02,
                        data,
                    } => crate::theme_color(vm, data).map(|c| c as i32),
                    Value::Other {
                        data_type: 0x10 | 0x11 | 0x1c..=0x1f,
                        data,
                    } => Some(data as i32),
                    Value::Int(v) => Some(v as i32),
                    Value::Str(s) => vector::parse_color(&s).map(|c| c as i32),
                    _ => None,
                };
            }
            // Layout inflation stores the same AttributeSet as a host Map.
            // That explicit value still outranks style/theme defaults even
            // though its original binary type was erased during conversion.
            if let Some(Obj::Host {
                state: HostState::Map(m),
                ..
            }) = vm.heap.get(set_h)
            {
                if let Some(v) = m.iter().find_map(|(k, v)| {
                    if sv(vm, *k).as_deref() == Some(name.as_str()) {
                        Some(*v)
                    } else {
                        None
                    }
                }) {
                    return match v {
                        V::I32(raw) => {
                            let u = raw as u32;
                            if raw >= 0 && (0x0101_0000..0x0102_0000).contains(&u) {
                                Some(
                                    crate::theme_color(vm, u)
                                        .unwrap_or_else(|| resolve_color_id(vm, u))
                                        as i32,
                                )
                            } else if raw >= 0
                                && (u >= 0x7f00_0000 || (0x0106_0000..0x0107_0000).contains(&u))
                            {
                                Some(resource_or_attr_color(vm, u))
                            } else {
                                Some(raw)
                            }
                        }
                        V::Ref(s) => sv(vm, V::Ref(s))
                            .and_then(|s| vector::parse_color(&s))
                            .map(|c| c as i32),
                        _ => None,
                    };
                }
            }
        }
    }

    let theme = vm.theme_id;
    let res = vm.apk_res.as_ref()?;
    macro_rules! chase {
        ($ev:expr) => {{
            let mut ev = $ev.clone();
            for _ in 0..8 {
                if ev.data_type != 0x02 {
                    break;
                }
                match res.style_item(theme, ev.data) {
                    Some(next) => ev = next.clone(),
                    None => break,
                }
            }
            if ev.data_type != 0x02 {
                return typed_entry_color(vm, &ev);
            }
        }};
    }
    if let Some(V::I32(style)) = pseudo_get(vm, h, view::P_TA_STYLE) {
        if let Some(ev) = res.style_item(style as u32, attr_id) {
            chase!(ev);
        }
    }
    if let Some(V::I32(attr)) = pseudo_get(vm, h, view::P_TA_DEF_ATTR) {
        if let Some(style_ref) = res.style_item(theme, attr as u32).map(|ev| ev.data) {
            if let Some(ev) = res.style_item(style_ref, attr_id) {
                chase!(ev);
            }
        }
    }
    if let Some(V::I32(style)) = pseudo_get(vm, h, view::P_TA_DEF_RES) {
        if let Some(ev) = res.style_item(style as u32, attr_id) {
            chase!(ev);
        }
    }
    if let Some(ev) = res.style_item(theme, attr_id) {
        chase!(ev);
    }
    None
}

/// Resolve a color resource through the receiver package's table when
/// the entry chain stays simple: `@ref` links, flat color ints, and
/// `#rgb` strings. Anything theme- or drawable-encoded returns None so
/// the caller can fall back to the full guest-aware machinery — for the
/// guest's own table the two paths produce identical results.
fn resolve_pkg_color(vm: &mut Vm, args: &[V], res_id: u32) -> Option<u32> {
    let mut cur = res_id;
    for _ in 0..8 {
        let ev = resources_for_args(vm, args)
            .and_then(|r| r.entry_value(cur))
            .cloned()?;
        match ev.data_type {
            0x01 => cur = ev.data,
            0x03 => return vector::parse_color(ev.string.as_deref()?),
            0x02 => return None,
            _ => return Some(ev.data),
        }
    }
    None
}

/// `<selector>` color XML (res/color/*.xml) → the resting-state item's
/// color as either a literal or a resource reference for the caller's
/// resolution loop to chase. Items match in document order; the resting
/// state selects the first item carrying no `state_*` attributes,
/// falling back to the first item overall. Pure `res` extraction so it
/// composes inside `resolve_color_id`'s borrow of the resource table.
enum SelColor {
    Lit(u32),
    Ref(u32),
}
fn selector_xml_color_pick(res: &crate::res::ApkResources, res_id: u32) -> Option<SelColor> {
    use ovelo_apk::manifest::Value as MV;
    let doc = res.document(res_id)?;
    let mut first: Option<SelColor> = None;
    let mut resting: Option<SelColor> = None;
    for e in doc.iter().filter(|e| e.depth == 1 && e.name == "item") {
        let pick = match e.android("color") {
            Some(MV::Reference(r)) => Some(SelColor::Ref(*r)),
            Some(MV::Int(i)) => Some(SelColor::Lit(*i as u32)),
            Some(MV::Str(s)) => vector::parse_color(s).map(SelColor::Lit),
            _ => None,
        };
        let Some(pick) = pick else { continue };
        if first.is_none() {
            first = Some(match pick {
                SelColor::Lit(c) => SelColor::Lit(c),
                SelColor::Ref(r) => SelColor::Ref(r),
            });
        }
        if !e.attrs.iter().any(|a| a.name.starts_with("state_")) {
            resting = Some(pick);
            break;
        }
    }
    resting.or(first)
}

fn resolve_color_id(vm: &mut Vm, res_id: u32) -> u32 {
    let mut id = res_id;
    let mut data = 0xFF00_0000u32;
    for _ in 0..8 {
        let Some(res) = vm.apk_res.as_ref() else {
            break;
        };
        let Some(ev) = res.entry_value(id) else {
            if let Some(c) = crate::res::framework_color(id) {
                data = c;
            }
            break;
        };
        match ev.data_type {
            0x01 => {
                id = ev.data;
            }
            0x02 => match view::theme_attr_entry(vm, ev.data) {
                Some(next) if next.data_type == 0x01 => {
                    id = next.data;
                }
                Some(next) => {
                    data = next.data;
                    break;
                }
                None => break,
            },
            0x03 => {
                if let Some(c) = ev.string.as_deref().and_then(vector::parse_color) {
                    data = c;
                    break;
                }
                match selector_xml_color_pick(res, id) {
                    Some(SelColor::Ref(r)) => {
                        id = r;
                        continue;
                    }
                    Some(SelColor::Lit(c)) => {
                        data = c;
                        break;
                    }
                    None => {}
                }
                data = vector::drawable_flat_color(
                    vector::RCtx {
                        res,
                        theme: vm.theme_id,
                        depth: 0,
                    },
                    id,
                )
                .unwrap_or(0xFF00_0000);
                break;
            }
            _ => {
                data = ev.data;
                break;
            }
        }
    }
    data
}

fn csl_state_has(vm: &Vm, state_set: Option<u32>, attr: u32) -> bool {
    match state_set {
        Some(h) => {
            let n = list_len(vm, h).unwrap_or(0);
            (0..n).any(|i| matches!(list_get(vm, h, i), Some(V::I32(x)) if x as u32 == attr))
        }
        // The common resting state used by text rendering: enabled,
        // unchecked, unpressed, unselected.
        None => attr == 0x0101009e,
    }
}

fn csl_spec_matches(vm: &Vm, spec: u32, state_set: Option<u32>) -> bool {
    let n = list_len(vm, spec).unwrap_or(0);
    (0..n).all(|i| match list_get(vm, spec, i) {
        Some(V::I32(x)) if x >= 0 => csl_state_has(vm, state_set, x as u32),
        Some(V::I32(x)) => !csl_state_has(vm, state_set, x.unsigned_abs()),
        _ => false,
    })
}

fn color_state_list_match(vm: &Vm, h: u32, state_set: Option<u32>) -> Option<V> {
    let (Some(V::Ref(states)), Some(V::Ref(colors))) = (
        pseudo_get(vm, h, P_CSL_STATES),
        pseudo_get(vm, h, P_CSL_COLORS),
    ) else {
        // valueOf()/flat resource colors carry no state rows: they are
        // the same color in every state, not an unmatched stateful list.
        return slot_of(vm, h);
    };
    let n = list_len(vm, states).unwrap_or(0);
    for row in 0..n {
        let matches = match list_get(vm, states, row) {
            Some(V::Ref(spec)) => csl_spec_matches(vm, spec, state_set),
            _ => false,
        };
        if matches {
            return list_get(vm, colors, row);
        }
    }
    None
}

/// Resolve a ColorStateList in the normal enabled/unchecked state,
/// falling back to its constructor default when no state row matches.
pub(crate) fn color_state_list_resting_color(vm: &Vm, h: u32) -> Option<V> {
    color_state_list_match(vm, h, None).or_else(|| slot_of(vm, h))
}

fn active_network(vm: &mut Vm, connectivity: V) -> V {
    let h = match connectivity {
        V::Ref(h) => h,
        _ => return host(vm, "Landroid/net/Network;", HostState::Empty),
    };
    if let Some(network @ V::Ref(_)) = pseudo_get(vm, h, P_DATA) {
        return network;
    }
    let network = host(vm, "Landroid/net/Network;", HostState::Empty);
    pseudo_set(vm, h, P_DATA, network);
    network
}

fn network_call(vm: &mut Vm, class: &str, name: &str, sig: &str, args: &[V]) -> Option<Option<V>> {
    match (class, name) {
        ("Landroid/net/ConnectivityManager;", "getActiveNetwork") => {
            Some(Some(active_network(vm, args[0])))
        }
        ("Landroid/net/ConnectivityManager;", "getNetworkCapabilities") => match args.get(1) {
            Some(V::Ref(0)) => Some(Some(V::Ref(0))),
            Some(_) => Some(Some(host(
                vm,
                "Landroid/net/NetworkCapabilities;",
                HostState::Empty,
            ))),
            None => Some(Some(V::Ref(0))),
        },
        ("Landroid/net/ConnectivityManager;", "getActiveNetworkInfo") => Some(Some(host(
            vm,
            "Landroid/net/NetworkInfo;",
            HostState::Empty,
        ))),
        ("Landroid/net/ConnectivityManager;", "getAllNetworks") => {
            let network = active_network(vm, args[0]);
            Some(Some(arr(vm, "Landroid/net/Network;", vec![network])))
        }
        ("Landroid/net/ConnectivityManager;", "getAllNetworkInfo") => {
            let info = host(vm, "Landroid/net/NetworkInfo;", HostState::Empty);
            Some(Some(arr(vm, "Landroid/net/NetworkInfo;", vec![info])))
        }
        ("Landroid/net/ConnectivityManager;", "isActiveNetworkMetered") => Some(Some(V::I32(0))),
        ("Landroid/net/ConnectivityManager;", "registerDefaultNetworkCallback")
        | ("Landroid/net/ConnectivityManager;", "registerNetworkCallback") => {
            let wants_transport = name != "registerNetworkCallback"
                || match args.get(1).copied() {
                    Some(V::Ref(req)) => {
                        pseudo_get(vm, req, P_NET_TRANSPORTS).map(|v| (i32v(v) & (1 << 1)) != 0)
                    }
                    _ => None,
                }
                .unwrap_or(true);
            let handler_form = sig.contains("Landroid/os/Handler;");
            let cb_ix = args.len().saturating_sub(if handler_form { 2 } else { 1 });
            if wants_transport {
                if let Some(V::Ref(cb)) = args.get(cb_ix).copied() {
                    if cb != 0 {
                        let network = active_network(vm, args[0]);
                        let caps = host(vm, "Landroid/net/NetworkCapabilities;", HostState::Empty);
                        // Real connectivity callbacks are always posted
                        // to a handler — never delivered inline inside
                        // registerNetworkCallback. androidx.work's
                        // NetworkRequestConstraintController arms its
                        // listener state machine AFTER register returns;
                        // inline delivery hit the callback before that
                        // state existed, the initial capabilities event
                        // was swallowed, and the 1000ms fallback declared
                        // ConstraintsNotMet — cancelling every
                        // network-constrained work item in a reschedule
                        // loop (tasks.org BackupWork/RefreshWork).
                        let task = host(vm, "Ljava/lang/Runnable;", HostState::Empty);
                        if let V::Ref(task_h) = task {
                            pseudo_set(vm, task_h, crate::jdk::P_NETCB_CALLBACK, V::Ref(cb));
                            pseudo_set(vm, task_h, crate::jdk::P_NETCB_NETWORK, network);
                            pseudo_set(vm, task_h, crate::jdk::P_NETCB_CAPS, caps);
                            vm.enqueue_runnable(task_h, true);
                        }
                    }
                }
            }
            Some(None)
        }
        ("Landroid/net/ConnectivityManager;", "unregisterNetworkCallback") => {
            if let Some(V::Ref(cb)) = args.get(1).copied() {
                let pending: Vec<bool> = vm
                    .pending_runnables
                    .iter()
                    .map(|(r, _)| {
                        pseudo_get(vm, *r, crate::jdk::P_NETCB_CALLBACK) == Some(V::Ref(cb))
                    })
                    .collect();
                let mut i = 0;
                vm.pending_runnables.retain(|_| {
                    let hit = pending[i];
                    i += 1;
                    !hit
                });
                let delayed: Vec<bool> = vm
                    .delayed_runnables
                    .iter()
                    .map(|(r, _, _)| {
                        pseudo_get(vm, *r, crate::jdk::P_NETCB_CALLBACK) == Some(V::Ref(cb))
                    })
                    .collect();
                let mut i = 0;
                vm.delayed_runnables.retain(|_| {
                    let hit = delayed[i];
                    i += 1;
                    !hit
                });
            }
            Some(None)
        }
        ("Landroid/net/NetworkCapabilities;", "getCapabilities")
        | ("Landroid/net/NetworkCapabilities;", "getTransportTypes")
        | ("Landroid/net/NetworkRequest;", "getCapabilities")
        | ("Landroid/net/NetworkRequest;", "getTransportTypes") => {
            let transport = name == "getTransportTypes";
            let key = if transport {
                P_NET_TRANSPORTS
            } else {
                P_NET_CAPS
            };
            let bits = match args.first().copied() {
                Some(V::Ref(this)) => pseudo_get(vm, this, key).map(i32v).unwrap_or(
                    if class == "Landroid/net/NetworkRequest;" {
                        0
                    } else if transport {
                        1 << 1
                    } else {
                        (1 << 11) | (1 << 12) | (1 << 16)
                    },
                ),
                _ => 0,
            };
            let vals: Vec<V> = (0..31)
                .filter(|bit| bits & (1 << bit) != 0)
                .map(V::I32)
                .collect();
            Some(Some(arr(vm, "I", vals)))
        }
        ("Landroid/net/NetworkRequest;", "canBeSatisfiedBy") => {
            // AOSP: the offered capabilities satisfy the request when
            // every required capability bit is present and, where the
            // request constrains transports, at least one transport
            // overlaps. androidx.work's SharedNetworkCallback gates ALL
            // network-constrained work on this — unimplemented, it
            // answered false for everything and ConstraintsNotMet
            // cancelled tasks.org's BackupWork/RefreshWork into an
            // endless reschedule loop.
            let bits_of = |vm: &crate::Vm, v: V, key: u32, fallback: i32| match v {
                V::Ref(h) if h != 0 => pseudo_get(vm, h, key).map(i32v).unwrap_or(fallback),
                _ => fallback,
            };
            let req = args.first().copied().unwrap_or(V::Ref(0));
            let caps = args.get(1).copied().unwrap_or(V::Ref(0));
            let req_caps = bits_of(vm, req, P_NET_CAPS, 0);
            let req_transports = bits_of(vm, req, P_NET_TRANSPORTS, 0);
            let off_caps = bits_of(vm, caps, P_NET_CAPS, (1 << 11) | (1 << 12) | (1 << 16));
            let off_transports = bits_of(vm, caps, P_NET_TRANSPORTS, 1 << 1);
            let satisfied = (req_caps & !off_caps) == 0
                && (req_transports == 0 || (req_transports & off_transports) != 0);
            Some(Some(V::I32(satisfied as i32)))
        }
        ("Landroid/net/NetworkRequest;", "getNetworkCapabilities") => {
            let caps = host(vm, "Landroid/net/NetworkCapabilities;", HostState::Empty);
            if let (Some(&V::Ref(req)), V::Ref(caps_h)) = (args.first(), caps) {
                for key in [P_NET_CAPS, P_NET_TRANSPORTS] {
                    if let Some(v) = pseudo_get(vm, req, key) {
                        pseudo_set(vm, caps_h, key, v);
                    }
                }
            }
            Some(Some(caps))
        }
        (
            "Landroid/net/NetworkCapabilities$Builder;" | "Landroid/net/NetworkRequest$Builder;",
            "<init>",
        ) => Some(None),
        (
            "Landroid/net/NetworkCapabilities$Builder;" | "Landroid/net/NetworkRequest$Builder;",
            "addCapability" | "addTransportType" | "removeCapability",
        ) => {
            if let Some(&V::Ref(this)) = args.first() {
                let key = if name == "addTransportType" {
                    P_NET_TRANSPORTS
                } else {
                    P_NET_CAPS
                };
                let bit = 1i32 << i32v(args.get(1).copied().unwrap_or(V::I32(0))).clamp(0, 30);
                let cur = pseudo_get(vm, this, key).map(i32v).unwrap_or(0);
                let next = if name == "removeCapability" {
                    cur & !bit
                } else {
                    cur | bit
                };
                pseudo_set(vm, this, key, V::I32(next));
            }
            Some(Some(args.first().copied().unwrap_or(V::Ref(0))))
        }
        (
            "Landroid/net/NetworkCapabilities$Builder;" | "Landroid/net/NetworkRequest$Builder;",
            "build",
        ) => {
            let desc = if class.contains("NetworkRequest") {
                "Landroid/net/NetworkRequest;"
            } else {
                "Landroid/net/NetworkCapabilities;"
            };
            let out = host(vm, desc, HostState::Empty);
            if let (Some(&V::Ref(this)), V::Ref(out)) = (args.first(), out) {
                for key in [P_NET_CAPS, P_NET_TRANSPORTS] {
                    if let Some(v) = pseudo_get(vm, this, key) {
                        pseudo_set(vm, out, key, v);
                    }
                }
            }
            Some(Some(out))
        }
        ("Landroid/net/NetworkCapabilities;", "hasCapability") => {
            let cap = i32v(args.get(1).copied().unwrap_or(V::I32(-1)));
            let present = match args.first().copied() {
                Some(V::Ref(this)) => match pseudo_get(vm, this, P_NET_CAPS) {
                    Some(v) => (i32v(v) & (1i32 << cap.clamp(0, 30))) != 0,
                    // INTERNET=12, NOT_METERED=11, VALIDATED=16. The host is a
                    // desktop with a direct connection, so expose it as unmetered.
                    None => matches!(cap, 11 | 12 | 16),
                },
                _ => false,
            };
            Some(Some(V::I32(present as i32)))
        }
        ("Landroid/net/NetworkCapabilities;", "hasTransport") => {
            let transport = i32v(args.get(1).copied().unwrap_or(V::I32(-1)));
            let present = match args.first().copied() {
                Some(V::Ref(this)) => match pseudo_get(vm, this, P_NET_TRANSPORTS) {
                    Some(v) => (i32v(v) & (1i32 << transport.clamp(0, 30))) != 0,
                    // TRANSPORT_WIFI=1; the host connection is presented as Wi-Fi,
                    // not cellular, so metered-mobile logic does not trigger.
                    None => transport == 1,
                },
                _ => false,
            };
            Some(Some(V::I32(present as i32)))
        }
        ("Landroid/net/NetworkInfo;", "isConnected")
        | ("Landroid/net/NetworkInfo;", "isAvailable")
        | ("Landroid/net/NetworkInfo;", "isConnectedOrConnecting") => Some(Some(V::I32(1))),
        ("Landroid/net/NetworkInfo;", "getType") => Some(Some(V::I32(1))),
        ("Landroid/net/NetworkInfo;", "getTypeName") => Some(Some(jstr(vm, "WIFI"))),
        ("Landroid/net/Network;", "toString") => Some(Some(jstr(vm, "host-network"))),
        _ => Some(Some(stub_ret(vm, ""))),
    }
}

fn prefs_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return Ok(None);
    };
    let class = class_of(vm, args[0]);
    Ok(if class.ends_with("$Editor;") {
        match name {
            "putString" | "putInt" | "putLong" | "putFloat" | "putBoolean" | "putStringSet" => {
                // Android editors stage writes; only commit/apply publishes
                // them to the shared backing map and disk.
                // Values are boxed: Android stores boxed objects in the
                // preference map, and migration code iterating getAll()
                // calls getClass() on values to type-check them (counter's
                // u20.b) — a raw primitive can't receive a virtual
                // dispatch, surfacing as a null receiver that NPEs the
                // whole Application onCreate. Unboxed again on read.
                let value = match (name, args.get(2).copied()) {
                    ("putInt", Some(V::I32(i))) => boxed_integer(vm, i),
                    ("putBoolean", Some(V::I32(i))) => boxed_boolean(vm, i != 0),
                    ("putLong", Some(V::I64(l))) => super::boxed_long(vm, l),
                    ("putLong", Some(V::I32(i))) => super::boxed_long(vm, i as i64),
                    ("putFloat", Some(V::F32(f))) => {
                        host(vm, "Ljava/lang/Float;", HostState::Slot(V::F32(f)))
                    }
                    (_, v) => v.unwrap_or(V::Ref(0)),
                };
                map_put(vm, h, args[1], value);
                Some(Some(args[0]))
            }
            "remove" | "clear" => {
                if name == "clear" {
                    if let Some(m) = map_mut(vm, h) {
                        m.clear();
                    }
                    pseudo_set(vm, h, P_DATA, V::I32(1));
                } else {
                    let marker = host(
                        vm,
                        "Landroid/content/SharedPreferences$Editor$Remove;",
                        HostState::Empty,
                    );
                    map_put(vm, h, args[1], marker);
                }
                Some(Some(args[0]))
            }
            "commit" | "apply" => {
                let pending = match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Map(m),
                        ..
                    }) => m.clone(),
                    _ => vec![],
                };
                let clear = matches!(pseudo_get(vm, h, P_DATA), Some(V::I32(1)));
                let parent = pseudo_get(vm, h, P_EDIT_PARENT).unwrap_or(V::Ref(h));
                if let V::Ref(ph) = parent {
                    if clear {
                        if let Some(m) = map_mut(vm, ph) {
                            m.clear();
                        }
                    }
                    let mut fired_keys: Vec<V> = Vec::new();
                    for (key, value) in pending {
                        if class_of(vm, value)
                            == "Landroid/content/SharedPreferences$Editor$Remove;"
                        {
                            map_remove(vm, ph, key);
                        } else {
                            map_put(vm, ph, key, value);
                        }
                        fired_keys.push(key);
                    }
                    if clear {
                        // AOSP reports a clear as a single null-key
                        // notification rather than per removed key.
                        fired_keys.push(V::Ref(0));
                    }
                    if !fired_keys.is_empty() {
                        let listeners = vm.pref_listeners.get(&ph).cloned().unwrap_or_default();
                        for l in listeners {
                            for key in &fired_keys {
                                let _ = vm.call_virtual(
                                    l,
                                    "onSharedPreferenceChanged",
                                    &[V::Ref(ph), *key],
                                );
                            }
                        }
                    }
                    if let Some((file, _)) = vm
                        .prefs_files
                        .iter()
                        .find(|(_, phh)| **phh == ph)
                        .map(|(f, phh)| (f.clone(), *phh))
                    {
                        save_prefs(vm, &file, ph);
                    }
                }
                if let Some(m) = map_mut(vm, h) {
                    m.clear();
                }
                pseudo_set(vm, h, P_DATA, V::I32(0));
                if name == "commit" {
                    Some(Some(V::I32(1)))
                } else {
                    Some(None)
                }
            }
            _ => None,
        }
    } else {
        match name {
            "getString" => {
                let r = map_get(vm, h, args[1])
                    .or_else(|| args.get(2).copied())
                    .unwrap_or(V::Ref(0));
                if std::env::var("OVELO_PREFDBG").is_ok() {
                    eprintln!(
                        "prefdbg getString key={:?} -> {:?}",
                        sv(vm, args[1]),
                        sv(vm, r)
                    );
                }
                Some(Some(r))
            }
            "getInt" | "getLong" | "getFloat" | "getBoolean" => {
                let v = map_get(vm, h, args[1])
                    .or_else(|| args.get(2).copied())
                    .unwrap_or(V::I32(0));
                let v = match v {
                    V::Ref(rh) if rh != 0 => slot_of(vm, rh).unwrap_or(v),
                    _ => v,
                };
                let out = match name {
                    "getLong" => V::I64(i64v(v)),
                    "getFloat" => V::F32(f64v(v) as f32),
                    "getBoolean" => V::I32((i32v(v) != 0) as i32),
                    _ => V::I32(i32v(v)),
                };
                if std::env::var("OVELO_PREFDBG").is_ok() {
                    eprintln!(
                        "prefdbg {name} key={:?} -> {:?}",
                        sv(vm, args[1]),
                        out
                    );
                }
                Some(Some(out))
            }
            "getStringSet" => Some(Some(
                map_get(vm, h, args[1])
                    .or_else(|| args.get(2).copied())
                    .unwrap_or(V::Ref(0)),
            )),
            "getAll" => {
                let m: Vec<(V, V)> = match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Map(m),
                        ..
                    }) => m.clone(),
                    _ => vec![],
                };
                Some(Some(host(vm, "Ljava/util/Map;", HostState::Map(m))))
            }
            "contains" => {
                let c = map_get(vm, h, args[1]).is_some();
                Some(Some(V::I32(c as i32)))
            }
            "edit" => {
                let eh = vm.alloc_host(
                    "Landroid/content/SharedPreferences$Editor;",
                    HostState::Map(vec![]),
                );
                pseudo_set(vm, eh, P_EDIT_PARENT, args[0]);
                Some(Some(V::Ref(eh)))
            }
            "registerOnSharedPreferenceChangeListener" => {
                // Settings observers are how preference writes propagate
                // (a settings screen writes, the main screen reloads) —
                // the registration used to vanish, so no listener ever
                // fired. Listeners key off the per-file interned prefs
                // object, so registrations and writes meet regardless of
                // which getSharedPreferences handle either side holds.
                if let (V::Ref(ph), Some(V::Ref(l))) = (args[0], args.get(1).copied()) {
                    if ph != 0 && l != 0 {
                        let list = vm.pref_listeners.entry(ph).or_default();
                        if !list.contains(&l) {
                            list.push(l);
                        }
                    }
                }
                Some(None)
            }
            "unregisterOnSharedPreferenceChangeListener" => {
                if let (V::Ref(ph), Some(V::Ref(l))) = (args[0], args.get(1).copied()) {
                    if let Some(list) = vm.pref_listeners.get_mut(&ph) {
                        list.retain(|x| *x != l);
                    }
                }
                Some(None)
            }
            _ => None,
        }
    })
}

// ---------------------------------------------------------------------
// Context family

fn list_activity_list_view(vm: &mut Vm, activity: u32) -> V {
    const ANDROID_ID_LIST: i32 = 0x0102_000a;
    let hit = view::window_of(vm, activity)
        .and_then(|w| view::decor_of(vm, w))
        .and_then(|root| view::find_in_tree(vm, root, ANDROID_ID_LIST))
        .or_else(|| {
            view::content_root(vm, activity)
                .and_then(|root| view::find_in_tree(vm, root, ANDROID_ID_LIST))
        })
        .unwrap_or(0);
    if hit != 0 {
        return V::Ref(hit);
    }
    let list = host(vm, "Landroid/widget/ListView;", HostState::Empty);
    if let V::Ref(h) = list {
        pseudo_set(vm, h, view::P_IS_VIEW, V::I32(1));
        pseudo_set(vm, h, view::P_IS_GROUP, V::I32(1));
        pseudo_set(vm, h, view::P_VIEW_ID, V::I32(ANDROID_ID_LIST));
        view::set_content_view(vm, activity, list);
    }
    list
}

fn context_call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "getPackageName" | "getOpPackageName" => {
            let cx = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let p = context_package(vm, cx)
                .or_else(|| vm.guest_package.clone())
                .unwrap_or_else(|| "app".into());
            Some(Some(jstr(vm, &p)))
        }
        "getAttributionTag" => {
            let cx = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(context_attribution_tag(vm, cx).unwrap_or(V::Ref(0))))
        }
        "getProcessName" => {
            let p = vm.guest_package.clone().unwrap_or_else(|| "app".into());
            Some(Some(jstr(vm, &p)))
        }
        // API 34 multi-device contexts: the runtime presents exactly one
        // device — DEVICE_ID_DEFAULT is 0.
        "getDeviceId" => Some(Some(V::I32(0))),
        "getPackageManager" => Some(Some(host(
            vm,
            "Landroid/content/pm/PackageManager;",
            HostState::Empty,
        ))),
        "getPackageCodePath" | "getPackageResourcePath" => {
            let cx = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let pkg = context_package(vm, cx)
                .or_else(|| vm.guest_package.clone())
                .unwrap_or_else(|| "app".into());
            Some(Some(jstr(vm, &format!("/data/app/{pkg}/base.apk"))))
        }
        "<init>" => {
            // ContextWrapper(Context base): the framework class itself is
            // absent from app dexes, so its field never initializes unless
            // the builtin constructor records it. Hilt's
            // FragmentContextWrapper depends on getBaseContext delegating
            // to the fragment host context rather than to itself.
            if class == "Landroid/content/ContextWrapper;" {
                if let (Some(V::Ref(this)), Some(base)) =
                    (args.first().copied(), args.get(1).copied())
                {
                    pseudo_set(vm, this, view::P_CONTEXT, base);
                }
            }
            Some(None)
        }
        "attachBaseContext" => {
            if let (Some(V::Ref(this)), Some(base)) = (args.first().copied(), args.get(1).copied())
            {
                pseudo_set(vm, this, view::P_CONTEXT, base);
            }
            Some(None)
        }
        "getApplicationContext" | "getApplication" => Some(Some(app_object(vm))),
        "getBaseContext" => Some(Some(
            args.first()
                .and_then(|a| match a {
                    V::Ref(h) => pseudo_get(vm, *h, view::P_CONTEXT),
                    _ => None,
                })
                .unwrap_or(args[0]),
        )),
        "getApplicationInfo" => Some(Some(app_info(vm))),
        "getActivityInfo" => {
            // Per-component ActivityInfo: name/packageName plus the
            // activity-scoped manifest <meta-data> bundle.
            let h = match host(vm, "Landroid/content/pm/ActivityInfo;", HostState::Empty) {
                V::Ref(h) => h,
                _ => unreachable!(),
            };
            let pkg = vm.guest_package.clone().unwrap_or_else(|| "app".into());
            let pkg_v = jstr(vm, &pkg);
            pseudo_set(vm, h, P_COMPONENT, pkg_v);
            let dotted = component_class_key(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                .map(|d| {
                    d.trim_start_matches('L')
                        .trim_end_matches(';')
                        .replace('/', ".")
                })
                .unwrap_or_default();
            let name_v = jstr(vm, &dotted);
            pseudo_set(vm, h, P_DATA, name_v);
            let bundle = meta_bundle(vm, &dotted);
            pseudo_set(vm, h, P_METABUNDLE, bundle);
            Some(Some(V::Ref(h)))
        }
        "getContentResolver" => Some(Some(host(
            vm,
            "Landroid/content/ContentResolver;",
            HostState::Empty,
        ))),
        "getMainLooper" | "getLooper" => Some(Some(main_looper(vm))),
        "getMainExecutor" | "getMainHandler" => {
            Some(Some(host(vm, "Landroid/os/Handler;", HostState::Empty)))
        }
        "getResources" => {
            // Resources is a per-context cached singleton in Android —
            // re-minting on every call both churns the heap and breaks
            // the identity comparisons resource caches key on.
            let cx = match args.first() {
                Some(V::Ref(h)) if *h != 0 => *h,
                _ => 0,
            };
            Some(Some(context_resources(vm, cx)))
        }
        "obtainStyledAttributes" | "obtainAttributes" => Some(Some(view::typed_array(vm, args))),
        "getTheme" => {
            // AOSP hands out the same Theme object per context — attribute
            // resolution caches and identity comparisons rely on it.
            let cx = match args.first() {
                Some(V::Ref(h)) if *h != 0 => *h,
                _ => 0,
            };
            const P_THEME_OBJ: u32 = u32::MAX - 941;
            if let Some(V::Ref(cached)) = crate::jdk::pseudo_get(vm, cx, P_THEME_OBJ) {
                if cached != 0 {
                    return Ok(Some(Some(V::Ref(cached))));
                }
            }
            let t = host(
                vm,
                "Landroid/content/res/Resources$Theme;",
                HostState::Empty,
            );
            if let V::Ref(th) = t {
                crate::jdk::pseudo_set(vm, cx, P_THEME_OBJ, V::Ref(th));
            }
            Some(Some(t))
        }
        "setTheme" => {
            // Android themes are per-context: record the override on the
            // receiver object instead of the global fallback, so a
            // ContextThemeWrapper's ThemeOverlay never clobbers the
            // activity theme for arrays created elsewhere. TypedArray
            // creation prefers this receiver-keyed value.
            if let (Some(V::Ref(cx)), Some(v)) = (args.first().copied(), args.get(1).copied()) {
                if std::env::var("OVELO_THEMEDBG").is_ok() {
                    eprintln!("[themedbg] setTheme cx=h{cx} val={:#x}", i32v(v));
                }
                // setTheme(0) carries no theme — package id 0x00 does not
                // exist — and overwriting the launch theme with it blanks
                // every downstream attr resolution (files-app leaf,
                // cont.318). Ignore it; nonzero values propagate as before.
                if i32v(v) != 0 {
                    pseudo_set(vm, cx, view::P_THEME_ID, V::I32(i32v(v)));
                }
                // Apps with no manifest theme (orgzly — runtime theme
                // switching) call setTheme on the activity before
                // super.onCreate; resolution reads the global theme_id,
                // so an activity-scoped override must land there too.
                // ContextThemeWrapper receivers keep their override
                // object-local as before.
                let desc = class_of(vm, V::Ref(cx));
                if i32v(v) != 0
                    && (vm.extends_named(&desc, "Activity") || desc.contains("Activity"))
                {
                    vm.theme_id = i32v(v) as u32;
                }
            }
            Some(None)
        }
        "getThemeResId" => {
            // Hidden API reachable only via reflection (Material Files
            // reads it reflectively to re-resolve its theme) — boxing the
            // int is what the reflective caller expects.
            Some(Some(boxed_integer(vm, vm.theme_id as i32)))
        }
        "getAssets" => {
            let cx = match args.first() {
                Some(V::Ref(h)) if *h != 0 => *h,
                _ => 0,
            };
            let assets = match context_resources(vm, cx) {
                V::Ref(rh) => resources_assets(vm, rh),
                _ => host(vm, "Landroid/content/res/AssetManager;", HostState::Empty),
            };
            Some(Some(assets))
        }
        "getSharedPreferences" => {
            let file = sv(vm, args[1]).unwrap_or_default();
            Some(Some(prefs_file(vm, &file)))
        }
        "getText" if class == "Landroid/app/ActionBar$Tab;" => {
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(pseudo_get(vm, this, P_TAB_TEXT).unwrap_or(V::Ref(0))))
        }
        "getString" | "getText" => {
            // Context.getString resolves through the context's own
            // Resources object: package contexts must read the target
            // package's string table, which the Resources dispatch
            // already handles (including format args).
            let cx = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let res_obj = context_resources(vm, cx);
            let mut rargs = vec![res_obj];
            rargs.extend_from_slice(&args[1..]);
            return resources_call(vm, name, &rargs);
        }
        "getColor" => {
            let cx = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let res_obj = context_resources(vm, cx);
            let mut rargs = vec![res_obj];
            rargs.extend_from_slice(&args[1..]);
            return resources_call(vm, name, &rargs);
        }
        "getDrawable" => {
            let res_id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
            // Cross-package contexts (createPackageContext targets) must
            // rasterize through their own package's table — the 0x7f app
            // namespace means different entries per APK.
            let cx = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let pkg = context_package(vm, cx);
            let r = if res_id > 0
                && super::vector::rctx_pkg(vm, pkg.as_deref())
                    .and_then(|r| super::vector::drawable_bitmap(r, res_id))
                    .is_some()
            {
                super::vector::framework_drawable_for_res_pkg(vm, res_id, pkg.as_deref())
            } else {
                // Same typing contract as Resources.getDrawable — a
                // blanket VectorDrawableCompat here made typed casts
                // like `(RippleDrawable) context.getDrawable(id)` throw
                // even though the Resources path typed them correctly.
                // drawable_for_res_pkg keeps the compat identity for
                // vectors internally and types other XML roots.
                super::vector::drawable_for_res_pkg(vm, res_id, pkg.as_deref())
            };
            if crate::dbg_flag("OVELO_TRACE_DRAW") {
                eprintln!(
                    "[ctx.getDrawable] class={class} args={:?} -> {r:?}",
                    args.get(1)
                );
            }
            Some(Some(r))
        }
        "getColorStateList" => {
            // A color resource is often a selector XML. Until stateful
            // resolution exists, carry its default/flat color in the
            // slot so getDefaultColor does not collapse text to black.
            let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
            let cx = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let res_obj = context_resources(vm, cx);
            let color = resolve_pkg_color(vm, &[res_obj], id)
                .unwrap_or_else(|| resolve_color_id(vm, id)) as i32;
            Some(Some(host(
                vm,
                "Landroid/content/res/ColorStateList;",
                HostState::Slot(V::I32(color)),
            )))
        }
        "getSystemService" => {
            // Hand out a typed placeholder per service name so calls on
            // it resolve (void stubs) and instanceof/cast work; real
            // service behavior is still surface-limited.
            let service = sv(vm, args[1])
                .or_else(|| match args[1] {
                    V::Ref(ch) => class_desc_of(vm, ch),
                    _ => None,
                })
                .map(|s| {
                    system_service_name_for_class(&s)
                        .map(str::to_string)
                        .unwrap_or(s)
                });
            if service.as_deref() == Some("media_metrics") {
                // Media metrics are optional Android platform telemetry.
                // Reporting the service as absent lets media3 skip its
                // metrics listener instead of driving a half-backed
                // PlaybackSession through unsupported runtime calls.
                return Ok(Some(Some(V::Ref(0))));
            }
            let desc = match service.as_deref() {
                Some("activity") => "Landroid/app/ActivityManager;",
                Some("alarm") => "Landroid/app/AlarmManager;",
                Some("appops") => "Landroid/app/AppOpsManager;",
                Some("audio") => "Landroid/media/AudioManager;",
                Some("camera") => "Landroid/hardware/camera2/CameraManager;",
                Some("clipboard") => "Landroid/content/ClipboardManager;",
                Some("connectivity") | Some("Landroid/net/ConnectivityManager;") => {
                    "Landroid/net/ConnectivityManager;"
                }
                Some("device_policy") => "Landroid/app/admin/DevicePolicyManager;",
                Some("display") => "Landroid/hardware/display/DisplayManager;",
                Some("download") => "Landroid/app/DownloadManager;",
                Some("input_method") => "Landroid/view/inputmethod/InputMethodManager;",
                Some("jobscheduler") => "Landroid/app/job/JobScheduler;",
                Some("keyguard") => "Landroid/app/KeyguardManager;",
                Some("layout_inflater") => "Landroid/view/LayoutInflater;",
                Some("locale") | Some("Landroid/app/LocaleManager;") => {
                    "Landroid/app/LocaleManager;"
                }
                Some("location") => "Landroid/location/LocationManager;",
                Some("media_session") => "Landroid/media/session/MediaSessionManager;",
                Some("notification") => "Landroid/app/NotificationManager;",
                Some("package") => "Landroid/content/pm/PackageManager;",
                Some("power") => "Landroid/os/PowerManager;",
                Some("search") => "Landroid/app/SearchManager;",
                Some("sensor") => "Landroid/hardware/SensorManager;",
                Some("storage") => "Landroid/os/storage/StorageManager;",
                Some("telephony") => "Landroid/telephony/TelephonyManager;",
                Some("uimode") => "Landroid/app/UiModeManager;",
                Some("usagestats") | Some("Landroid/app/usage/UsageStatsManager;") => {
                    "Landroid/app/usage/UsageStatsManager;"
                }
                Some("vibrator") | Some("vibrator_manager") => "Landroid/os/Vibrator;",
                Some("wifi") => "Landroid/net/wifi/WifiManager;",
                Some("window") => "Landroid/view/WindowManager;",
                Some("user") => "Landroid/os/UserManager;",
                Some("accessibility") => "Landroid/view/accessibility/AccessibilityManager;",
                Some("account") => "Landroid/accounts/AccountManager;",
                Some("nfc") => "Landroid/nfc/NfcManager;",
                Some("bluetooth") => "Landroid/bluetooth/BluetoothManager;",
                Some("role") => "Landroid/app/role/RoleManager;",
                Some("shortcut") => "Landroid/content/pm/ShortcutManager;",
                Some("textservices") => "Landroid/view/textservice/TextServicesManager;",
                Some("wallpaper") => "Landroid/app/WallpaperManager;",
                _ => "Ljava/lang/Object;",
            };
            if desc == "Landroid/view/LayoutInflater;" {
                Some(Some(view::inflater(vm, args.first().copied())))
            } else {
                Some(Some(host(vm, desc, HostState::Empty)))
            }
        }
        "getSystemServiceName" => {
            let desc = match args.get(1).copied() {
                Some(V::Ref(ch)) => class_desc_of(vm, ch),
                _ => None,
            };
            let out = desc
                .as_deref()
                .and_then(system_service_name_for_class)
                .map(|name| jstr(vm, name))
                .unwrap_or(V::Ref(0));
            Some(Some(out))
        }
        "getFilesDir" | "getCacheDir" => {
            let logical = if name == "getFilesDir" {
                "/data/local/ovelo/files"
            } else {
                "/data/local/ovelo/cache"
            };
            let _ = std::fs::create_dir_all(io::fspath(vm, logical));
            Some(Some(host(
                vm,
                "Ljava/io/File;",
                HostState::Path(logical.into()),
            )))
        }
        "getDatabasePath" => {
            let name = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                .unwrap_or_else(|| "db".to_string());
            let logical = format!("/data/local/ovelo/databases/{name}");
            if let Some(parent) = io::fspath(vm, &logical).parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            Some(Some(host(vm, "Ljava/io/File;", HostState::Path(logical))))
        }
        "getExternalFilesDir"
        | "getExternalCacheDir"
        | "getObbDir"
        | "getCodeCacheDir"
        | "getDataDir"
        | "getNoBackupFilesDir"
        | "getExternalMediaDir" => {
            if name == "getExternalMediaDir" {
                Some(Some(V::Ref(0)))
            } else {
                let pkg = vm.guest_package.clone().unwrap_or_else(|| "app".into());
                let logical = match name {
                    "getExternalFilesDir" => {
                        format!("/storage/emulated/0/Android/data/{pkg}/files")
                    }
                    "getExternalCacheDir" => {
                        format!("/storage/emulated/0/Android/data/{pkg}/cache")
                    }
                    "getObbDir" => format!("/storage/emulated/0/Android/obb/{pkg}"),
                    "getCodeCacheDir" => "/data/local/ovelo/code_cache".into(),
                    "getDataDir" => "/data/local/ovelo/data".into(),
                    "getNoBackupFilesDir" => "/data/local/ovelo/no_backup".into(),
                    _ => format!("/data/local/ovelo/{name}"),
                };
                let _ = std::fs::create_dir_all(io::fspath(vm, &logical));
                Some(Some(host(vm, "Ljava/io/File;", HostState::Path(logical))))
            }
        }
        "getExternalFilesDirs" | "getExternalCacheDirs" | "getExternalMediaDirs" | "getObbDirs" => {
            let pkg = vm.guest_package.clone().unwrap_or_else(|| "app".into());
            let logical = match name {
                "getExternalFilesDirs" => format!("/storage/emulated/0/Android/data/{pkg}/files"),
                "getExternalCacheDirs" => format!("/storage/emulated/0/Android/data/{pkg}/cache"),
                "getObbDirs" => format!("/storage/emulated/0/Android/obb/{pkg}"),
                _ => return Ok(Some(Some(arr(vm, "Ljava/io/File;", vec![])))),
            };
            let _ = std::fs::create_dir_all(io::fspath(vm, &logical));
            let file = host(vm, "Ljava/io/File;", HostState::Path(logical));
            Some(Some(arr(vm, "Ljava/io/File;", vec![file])))
        }
        "getDir" => {
            // AOSP: getDir(name, mode) -> <files>/app_<name>, created
            // eagerly. The hardcoded "/data/local/ovelo/dir" ignored the
            // name (every caller collided on one path) and never created
            // the directory — children writes failed outright, which is
            // why PF Sudoku's generated level files never landed.
            let dname = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let logical = format!("/data/local/ovelo/app_{dname}");
            let _ = std::fs::create_dir_all(io::fspath(vm, &logical));
            Some(Some(host(vm, "Ljava/io/File;", HostState::Path(logical))))
        }
        "fileList" | "databaseList" => Some(Some(arr(vm, STRING, vec![]))),
        "openFileInput" => Some(Some(host(
            vm,
            "Ljava/io/FileInputStream;",
            HostState::Empty,
        ))),
        "openFileOutput" => Some(Some(host(
            vm,
            "Ljava/io/FileOutputStream;",
            HostState::Empty,
        ))),
        "openOrCreateDatabase" => {
            let n = args
                .iter()
                .skip(1)
                .find_map(|a| sv(vm, *a))
                .unwrap_or_default();
            Some(Some(super::db::open_or_create(vm, &n)?))
        }
        "deleteFile" | "deleteDatabase" | "deleteSharedPreferences" => Some(Some(V::I32(0))),
        "moveDatabaseFrom" | "moveSharedPreferencesFrom" => Some(Some(V::I32(0))),
        "startActivity"
        | "startActivities"
        | "startActivityForResult"
        | "startActivityFromChild"
        | "startActivityFromFragment"
        | "startActivityIfNeeded"
        | "startNextMatchingActivity" => {
            // Component-targeted intents become a pending launch the
            // runner drains into a real second-Activity dispatch. The
            // Intent travels with the launch so the target's getIntent
            // sees the caller's extras/URI.
            if crate::dbg_flag("OVELO_ACTDBG") {
                let act = args
                    .get(1)
                    .copied()
                    .and_then(|a| match a {
                        V::Ref(ih2) if ih2 != 0 => pseudo_get(vm, ih2, P_ACTION),
                        _ => None,
                    })
                    .and_then(|v| sv(vm, v));
                let comp = args
                    .get(1)
                    .copied()
                    .and_then(|a| match a {
                        V::Ref(ih2) if ih2 != 0 => pseudo_get(vm, ih2, P_COMPONENT),
                        _ => None,
                    });
                eprintln!("[actdbg] {name} fired action={act:?} comp={comp:?}");
            }
            if let Some(V::Ref(ih)) = args.get(1).copied() {
                let action = pseudo_get(vm, ih, P_ACTION).and_then(|v| sv(vm, v));
                if name == "startActivityForResult"
                    && action.as_deref() == Some("android.intent.action.CREATE_DOCUMENT")
                {
                    // macOS has no system SAF picker. Complete the contract
                    // against the runtime's external-storage root so apps can
                    // exercise their real create/openOutputStream/write path.
                    let key = jstr(vm, "android.intent.extra.TITLE");
                    let title = intent_map_get(vm, ih, key)
                        .and_then(|v| sv(vm, v))
                        .filter(|t| !t.is_empty())
                        .unwrap_or_else(|| "document".into());
                    let base_title = title.replace('/', "_");
                    let mut title = base_title.clone();
                    for n in 1..1000 {
                        let rel = format!("Documents/{title}");
                        if !vm.external_root.join(&rel).exists() {
                            break;
                        }
                        title = match base_title.rsplit_once('.') {
                            Some((stem, ext)) => format!("{stem} ({n}).{ext}"),
                            None => format!("{base_title} ({n})"),
                        };
                    }
                    let doc_id = format!("primary:Documents/{title}");
                    let uri = format!(
                        "content://com.android.externalstorage.documents/document/{}",
                        db::pct_enc(&doc_id)
                    );
                    let uh = host(vm, "Landroid/net/Uri;", HostState::StrBuf(uri));
                    let data = host(vm, "Landroid/content/Intent;", HostState::Map(vec![]));
                    if let V::Ref(dh) = data {
                        pseudo_set(vm, dh, P_DATA, uh);
                    }
                    let request = args.get(2).map(|v| i32v(*v)).unwrap_or(-1);
                    if let (V::Ref(caller), true) = (args[0], request >= 0) {
                        let _ = vm.call_virtual(
                            caller,
                            "onActivityResult",
                            &[V::I32(request), V::I32(-1), data],
                        );
                    }
                    return Ok(Some(Some(V::I32(0))));
                }
                if name == "startActivityForResult"
                    && action.as_deref() == Some("android.intent.action.OPEN_DOCUMENT_TREE")
                {
                    // No system DocumentsUI exists on macOS. Complete the
                    // tree-picker contract against the runtime's external
                    // storage provider using the initial URI the caller
                    // requested; fossify then takes a persisted grant.
                    let key = jstr(vm, "android.provider.extra.INITIAL_URI");
                    let initial = intent_map_get(vm, ih, key).and_then(|v| sv(vm, v));
                    let doc_id = initial
                        .as_deref()
                        .map(|u| db::saf_doc_rel(u).0)
                        .filter(|id| !id.is_empty())
                        .unwrap_or_else(|| "primary:".into());
                    let tree = format!(
                        "content://com.android.externalstorage.documents/tree/{}",
                        db::pct_enc(&doc_id)
                    );
                    let uh = host(vm, "Landroid/net/Uri;", HostState::StrBuf(tree));
                    let data = host(vm, "Landroid/content/Intent;", HostState::Map(vec![]));
                    if let V::Ref(dh) = data {
                        pseudo_set(vm, dh, P_DATA, uh);
                    }
                    let request = args.get(2).map(|v| i32v(*v)).unwrap_or(-1);
                    if let (V::Ref(caller), true) = (args[0], request >= 0) {
                        let _ = vm.call_virtual(
                            caller,
                            "onActivityResult",
                            &[V::I32(request), V::I32(-1), data],
                        );
                    }
                    return Ok(Some(Some(V::I32(0))));
                }
                if name == "startActivityForResult"
                    && matches!(
                        action.as_deref(),
                        Some(
                            "android.intent.action.OPEN_DOCUMENT"
                                | "android.intent.action.GET_CONTENT"
                                | "android.intent.action.PICK"
                        )
                    )
                {
                    // SAF document pick. The chosen file is copied into
                    // the emulated shared-storage tree and delivered as a
                    // DocumentsProvider URI — the same backing the rest of
                    // the runtime's SAF surface serves. A cancelled panel
                    // still delivers RESULT_CANCELED: apps wait on the
                    // callback to continue their flow, and silence leaves
                    // them stuck exactly like a dropped listener.
                    let request = args.get(2).map(|v| i32v(*v)).unwrap_or(-1);
                    let mime = args
                        .get(1)
                        .copied()
                        .and_then(|v| match v {
                            V::Ref(ih) if ih != 0 => pseudo_get(vm, ih, P_TYPE),
                            _ => None,
                        })
                        .and_then(|v| sv(vm, v));
                    let (code, data) = match host_pick_document(vm, mime) {
                        Some(uri) => {
                            let uh = host(vm, "Landroid/net/Uri;", HostState::StrBuf(uri));
                            let data =
                                host(vm, "Landroid/content/Intent;", HostState::Map(vec![]));
                            if let V::Ref(dh) = data {
                                pseudo_set(vm, dh, P_DATA, uh);
                            }
                            (-1, data)
                        }
                        None => (0, V::Ref(0)),
                    };
                    if let (V::Ref(caller), true) = (args[0], request >= 0) {
                        let _ = vm.call_virtual(
                            caller,
                            "onActivityResult",
                            &[V::I32(request), V::I32(code), data],
                        );
                    }
                    return Ok(Some(Some(V::I32(0))));
                }
                let mut desc = None;
                let mut target_package = None;
                if let Some(c) = pseudo_get(vm, ih, P_COMPONENT) {
                    if let V::Ref(ch) = c {
                        if ch != 0 {
                            target_package =
                                pseudo_get(vm, ch, P_COMPONENT).and_then(|v| sv(vm, v));
                        }
                    }
                    desc = match c {
                        // A ComponentName carries the target class
                        // dotted in P_DATA; Class mirrors and bare
                        // class-name strings resolve through their
                        // own descriptors.
                        V::Ref(ch) if ch != 0 => pseudo_get(vm, ch, P_DATA)
                            .and_then(|v| sv(vm, v))
                            .or_else(|| vm.class_descriptor_of(ch))
                            .or_else(|| sv(vm, V::Ref(ch)))
                            .map(|d| {
                                if d.starts_with('L') && d.ends_with(';') {
                                    d
                                } else {
                                    format!("L{};", d.replace('.', "/"))
                                }
                            }),
                        _ => None,
                    };
                }
                if desc.is_none() {
                    desc = resolve_implicit_activity(vm, ih);
                }
                if crate::dbg_flag("OVELO_INTENTDBG") {
                    eprintln!(
                        "[intentdbg] {name} intent=h{ih} desc={desc:?} target_package={target_package:?} component={:?}",
                        pseudo_get(vm, ih, P_COMPONENT)
                    );
                }
                if let Some(d) = desc {
                    if let Some(pkg) = target_package.as_deref() {
                        let foreign = vm.guest_package.as_deref() != Some(pkg);
                        let target_class = d
                            .trim_start_matches('L')
                            .trim_end_matches(';')
                            .replace('/', ".");
                        let missing_foreign_target = foreign
                            && installed_apk_info(vm, pkg)
                                .map(|info| {
                                    !info.manifest.activities.iter().any(|a| a == &target_class)
                                })
                                .unwrap_or(true);
                        if missing_foreign_target {
                            // Android resolves explicit cross-package
                            // components synchronously. A missing package or
                            // missing activity must reach the caller's catch
                            // block immediately; deferring the failure to the
                            // activity drain makes error paths (and their
                            // Toast feedback) unreachable.
                            return Err(vm.throw_builtin(
                                "Landroid/content/ActivityNotFoundException;",
                                "No Activity found to handle Intent",
                            ));
                        }
                    }
                    let request = match name {
                        "startActivityForResult" => args.get(2).map(|v| i32v(*v)),
                        "startActivityFromChild" | "startActivityFromFragment" => {
                            args.get(3).map(|v| i32v(*v))
                        }
                        _ => None,
                    };
                    vm.pending_activity_caller = request.and_then(|request_code| {
                        (request_code >= 0).then(|| match args[0] {
                            V::Ref(caller) => (caller, request_code),
                            _ => (0, request_code),
                        })
                    });
                    if crate::dbg_flag("OVELO_ACTDBG") {
                        eprintln!("[actdbg]   pending launch -> {d}");
                    }
                    vm.pending_activity = Some((d, clone_intent(vm, ih), target_package));
                } else if action.as_deref() == Some("android.intent.action.VIEW")
                    && host_open_file_intent(vm, ih)
                {
                    // Desktop integration: when no guest activity can view
                    // shared-storage content, hand the resolved file to the
                    // host OS rather than reporting a spurious missing app.
                } else if action.as_deref() == Some("android.intent.action.UNINSTALL_PACKAGE")
                    || (action.as_deref() == Some("android.intent.action.DELETE")
                        && pseudo_get(vm, ih, P_DATA)
                            .and_then(|v| sv(vm, v))
                            .as_deref()
                            .is_some_and(|u| uri_scheme(u) == "package"))
                {
                    // The platform package installer owns uninstall
                    // confirmation on Android. ovelo cannot present that
                    // system UI inside the guest process; treating it as a
                    // cancelled uninstall is the non-destructive faithful
                    // outcome and prevents callers from dying with
                    // ActivityNotFoundException.
                    if crate::dbg_flag("OVELO_INTENTDBG") {
                        eprintln!("[intentdbg] package uninstall intent treated as cancelled");
                    }
                } else if action
                    .as_deref()
                    .is_some_and(|a| a.starts_with("android.settings."))
                {
                    // Platform Settings is part of Android, so these intents
                    // resolve on-device even though ovelo has no separate
                    // com.android.settings activity to swap in. Treat the
                    // system panel as a completed no-op rather than throwing
                    // ActivityNotFoundException into callers (Applications
                    // Info's usage-access positive button otherwise dies
                    // inside its dialog click listener).
                    if crate::dbg_flag("OVELO_INTENTDBG") {
                        eprintln!("[intentdbg] platform settings intent no-op {:?}", action);
                    }
                } else if matches!(
                    action.as_deref(),
                    Some(
                        "android.intent.action.OPEN_DOCUMENT"
                            | "android.intent.action.CREATE_DOCUMENT"
                            | "android.intent.action.PICK"
                            | "android.intent.action.GET_CONTENT"
                            | "android.media.RINGTONE_PICKER"
                            | "android.intent.action.CHOOSER"
                    )
                ) {
                    // On-device these actions resolve to the platform's
                    // own document/ringtone pickers, so the throw below
                    // never fires for them. ovelo has no picker UI to
                    // offer; the closest faithful degradation is a
                    // cancelled pick — no result is ever delivered. Apps
                    // that don't catch ActivityNotFoundException (tiny
                    // music players opening SAF at startup) otherwise
                    // crash inside onCreate before drawing anything.
                    let dbg = crate::dbg_flag("OVELO_STUBDBG");
                    if dbg {
                        eprintln!("stub: implicit picker intent no-op {:?}", action);
                    }
                } else {
                    // Android resolves the component before dispatch and
                    // throws ActivityNotFoundException synchronously when
                    // neither an explicit component nor any implicit
                    // intent-filter matches. Apps use that signal to show
                    // their "no app found" fallback; silently succeeding
                    // hides the failure and leaves listeners looking dead.
                    return Err(vm.throw_builtin(
                        "Landroid/content/ActivityNotFoundException;",
                        "No Activity found to handle Intent",
                    ));
                }
            }
            Some(Some(V::I32(0)))
        }
        "startService" | "startForegroundService" => {
            // Launch the named Service for real — apps like NewPipe do
            // their feed fetch in `FeedLoadService.onStartCommand`, so a
            // stub here means the whole feature never runs. The Intent's
            // P_COMPONENT holds a ComponentName (class name in P_DATA),
            // a Class mirror or a bare class-name string.
            let mut component = V::Ref(0);
            let mut desc_out = String::new();
            let svc = (|| -> Option<u32> {
                let V::Ref(ih) = args.get(1).copied()? else {
                    return None;
                };
                let desc = match pseudo_get(vm, ih, P_COMPONENT) {
                    Some(V::Ref(ch)) if ch != 0 => {
                        component = V::Ref(ch);
                        let d = vm
                            .class_descriptor_of(ch)
                            .or_else(|| sv(vm, V::Ref(ch)))
                            .or_else(|| pseudo_get(vm, ch, P_DATA).and_then(|v| sv(vm, v)))?;
                        if d.starts_with('L') {
                            d
                        } else {
                            format!("L{};", d.replace('.', "/"))
                        }
                    }
                    _ => resolve_implicit_service(vm, ih)?,
                };
                desc_out = desc.clone();
                let sh = match vm.services.get(&desc) {
                    Some(&h) => h,
                    None => {
                        let h = vm.instantiate(&desc).ok()?;
                        let _ = vm.call_virtual(h, "onCreate", &[]);
                        if vm.service_stop_pending.remove(&h) {
                            // onCreate already self-stopped: AOSP runs
                            // onDestroy without onStartCommand and
                            // never registers the service.
                            return None;
                        }
                        vm.services.insert(desc.clone(), h);
                        h
                    }
                };
                vm.service_started.insert(sh);
                vm.service_seq += 1;
                let sid = vm.service_seq;
                vm.service_start_id.insert(sh, sid);
                let _ = vm.call_virtual(
                    sh,
                    "onStartCommand",
                    &[V::Ref(ih), V::I32(0), V::I32(sid as i32)],
                );
                Some(sh)
            })();
            // The return must be a real ComponentName — callers check-cast
            // it to Comparable (ComponentName implements Comparable), and
            // handing back the raw intent token (a java.lang.Class mirror
            // for Intent(Context, Class) intents) kills the caller right
            // there — keepassdx's post-action epilogue died exactly this
            // way, stalling the whole progress-dismiss chain.
            let ret = if svc.is_some() {
                let already = matches!(component, V::Ref(ch) if ch != 0
                    && vm.class_descriptor_of(ch)
                        .is_some_and(|d| d == "Landroid/content/ComponentName;"));
                if already {
                    component
                } else {
                    let cn = host(vm, "Landroid/content/ComponentName;", HostState::Empty);
                    if let V::Ref(cnh) = cn {
                        let pkg = vm.guest_package.clone().unwrap_or_default();
                        let cls = desc_out
                            .trim_start_matches('L')
                            .trim_end_matches(';')
                            .replace('/', ".");
                        let pv = jstr(vm, &pkg);
                        let cv = jstr(vm, &cls);
                        pseudo_set(vm, cnh, P_COMPONENT, pv);
                        pseudo_set(vm, cnh, P_DATA, cv);
                    }
                    cn
                }
            } else {
                V::Ref(0)
            };
            Some(Some(ret))
        }
        "startForeground" => {
            let id = args.get(1).map(|v| i32v(*v)).unwrap_or(0);
            if let Some(V::Ref(nh)) = args.get(2).copied() {
                if nh != 0 {
                    view::notification_show(vm, nh, id);
                }
            }
            // Remember the foreground notification id on the service so
            // stopForeground(true) can cancel exactly it.
            if let Some(V::Ref(this)) = args.first().copied() {
                pseudo_set(vm, this, P_FLAGS, V::I32(id));
            }
            Some(None)
        }
        "stopForeground" => {
            // stopForeground(removeNotification): true cancels the
            // notification startForeground posted. The boolean arrives
            // as the only argument; legacy no-arg/removeAll forms treat
            // missing as true.
            let remove = match args.get(1).copied() {
                Some(v) => i32v(v) != 0,
                None => true,
            };
            if remove {
                if let Some(V::Ref(this)) = args.first().copied() {
                    if let Some(id) = pseudo_get(vm, this, P_FLAGS).map(i32v) {
                        if id != 0 {
                            view::notification_cancel(vm, id);
                        }
                    }
                }
            }
            Some(None)
        }
        "stopSelf" | "stopSelfResult" => {
            // AOSP: stopSelf marks the service stopped — without
            // dropping the cached instance the next startService would
            // reuse a service that already finished its work (NewPipe's
            // FeedLoadService calls stopSelf when the fetch is done;
            // the next refresh then got no onStartCommand work cycle).
            let this = i64v(args[0]).max(0) as u32;
            // stopSelf(startId)/stopSelfResult(startId) only stop when
            // the id matches the latest delivered start request — an
            // earlier request finishing must not tear down a service
            // a newer onStartCommand still needs.
            if args.len() > 1 && vm.service_start_id.get(&this).copied() != Some(i64v(args[1])) {
                return Ok(Some(Some(V::I32(0))));
            }
            let has_bindings = vm.service_bind_counts.get(&this).copied().unwrap_or(0) > 0;
            if vm.services.values().any(|sh| *sh == this) {
                vm.service_started.remove(&this);
                vm.service_start_id.remove(&this);
                if !has_bindings {
                    vm.services.retain(|_, sh| *sh != this);
                }
            } else if !has_bindings {
                // Self-stop before startService registered the handle
                // (inside onCreate): the starter consults this set and
                // skips insert/onStartCommand entirely.
                vm.service_stop_pending.insert(this);
            }
            // Defer onDestroy to the drain loop: running it inline
            // tears the service down while its own onStartCommand (or
            // the startService call) is still on the stack. Live bound
            // clients keep the service up after the start request ends.
            if !has_bindings && !vm.pending_destroy.contains(&this) {
                vm.pending_destroy.push(this);
            }
            Some(Some(V::I32(1)))
        }
        "bindService" | "bindServiceAsUser" | "bindIsolatedService" => {
            // Bind the live service through its real onBind path and
            // deliver ServiceConnection.onServiceConnected. Media3's
            // MediaController never becomes connected without this
            // round trip, so playback actions queue forever.
            let bound = (|| -> Option<()> {
                let V::Ref(ih) = args.get(1).copied()? else {
                    return None;
                };
                let V::Ref(ch) = pseudo_get(vm, ih, P_COMPONENT)? else {
                    return None;
                };
                let desc = vm
                    .class_descriptor_of(ch)
                    .or_else(|| sv(vm, V::Ref(ch)))
                    .or_else(|| pseudo_get(vm, ch, P_DATA).and_then(|v| sv(vm, v)))?;
                let desc = if desc.starts_with('L') {
                    desc
                } else {
                    format!("L{};", desc.replace('.', "/"))
                };
                let sh = match vm.services.get(&desc) {
                    Some(&h) => h,
                    None => {
                        let h = vm.instantiate(&desc).ok()?;
                        let _ = vm.call_virtual(h, "onCreate", &[]);
                        if vm.service_stop_pending.remove(&h) {
                            return None;
                        }
                        vm.services.insert(desc.clone(), h);
                        h
                    }
                };
                let conn = args.iter().skip(2).find_map(|v| match v {
                    V::Ref(h)
                        if *h != 0
                            && vm.has_dex_virtual(
                                *h,
                                "onServiceConnected",
                                &["Landroid/content/ComponentName;", "Landroid/os/IBinder;"],
                            ) =>
                    {
                        Some(*h)
                    }
                    _ => None,
                })?;
                if !vm.service_bindings.contains_key(&conn) {
                    vm.service_bindings.insert(conn, sh);
                    *vm.service_bind_counts.entry(sh).or_insert(0) += 1;
                    let bind_intent = clone_intent(vm, ih);
                    vm.service_bind_intents.insert(conn, bind_intent);
                }
                let rebind_intent = match vm.service_rebind.get(&sh).copied() {
                    Some(ri @ V::Ref(rh)) if intents_match(vm, rh, ih) => {
                        vm.service_rebind.remove(&sh);
                        Some(ri)
                    }
                    _ => None,
                };
                let binder = if let Some(rebind_intent) = rebind_intent {
                    let _ = vm.call_virtual(sh, "onRebind", &[rebind_intent]);
                    vm.service_binders.get(&sh).copied().unwrap_or(V::Ref(0))
                } else {
                    let bind_result = vm.call_virtual(sh, "onBind", &[V::Ref(ih)]);
                    if crate::dbg_flag("OVELO_BINDDBG") {
                        eprintln!("[binddbg] service={desc} h{sh} onBind={bind_result:?}");
                    }
                    let binder = bind_result.ok().flatten().unwrap_or(V::Ref(0));
                    vm.service_binders.insert(sh, binder);
                    binder
                };
                let component = if vm
                    .class_descriptor_of(ch)
                    .is_some_and(|d| d == "Landroid/content/ComponentName;")
                {
                    V::Ref(ch)
                } else {
                    let cn = host(vm, "Landroid/content/ComponentName;", HostState::Empty);
                    if let V::Ref(cnh) = cn {
                        let pkg = vm.guest_package.clone().unwrap_or_default();
                        let cls = desc
                            .trim_start_matches('L')
                            .trim_end_matches(';')
                            .replace('/', ".");
                        let pv = jstr(vm, &pkg);
                        let cv = jstr(vm, &cls);
                        pseudo_set(vm, cnh, P_COMPONENT, pv);
                        pseudo_set(vm, cnh, P_DATA, cv);
                    }
                    cn
                };
                let connected = if binder == V::Ref(0) {
                    vm.call_virtual(conn, "onNullBinding", &[component])
                } else {
                    vm.call_virtual(conn, "onServiceConnected", &[component, binder])
                };
                if crate::dbg_flag("OVELO_BINDDBG") {
                    eprintln!("[binddbg] conn=h{conn} binder={binder:?} connected={connected:?}");
                }
                Some(())
            })();
            Some(Some(V::I32(if bound.is_some() { 1 } else { 0 })))
        }
        "stopService" => {
            let desc = args
                .get(1)
                .and_then(|a| {
                    let V::Ref(ih) = *a else { return None };
                    let V::Ref(ch) = pseudo_get(vm, ih, P_COMPONENT)? else {
                        return None;
                    };
                    vm.class_descriptor_of(ch)
                        .or_else(|| sv(vm, V::Ref(ch)))
                        .or_else(|| pseudo_get(vm, ch, P_DATA).and_then(|v| sv(vm, v)))
                })
                .map(|d| {
                    if d.starts_with('L') {
                        d
                    } else {
                        format!("L{};", d.replace('.', "/"))
                    }
                });
            if let Some(desc) = desc {
                if let Some(&sh) = vm.services.get(&desc) {
                    vm.service_started.remove(&sh);
                    vm.service_start_id.remove(&sh);
                    if vm.service_bind_counts.get(&sh).copied().unwrap_or(0) == 0 {
                        vm.services.remove(&desc);
                        // Same deferred-teardown rule as stopSelf: the
                        // caller may be this service's own callback.
                        if !vm.pending_destroy.contains(&sh) {
                            vm.pending_destroy.push(sh);
                        }
                    }
                }
            }
            Some(Some(V::I32(1)))
        }
        "unbindService" => {
            if let Some(V::Ref(conn)) = args.get(1).copied() {
                if let Some(sh) = vm.service_bindings.remove(&conn) {
                    let intent = vm.service_bind_intents.remove(&conn).unwrap_or(V::Ref(0));
                    let remaining = vm
                        .service_bind_counts
                        .get(&sh)
                        .copied()
                        .unwrap_or(1)
                        .saturating_sub(1);
                    if remaining == 0 {
                        vm.service_bind_counts.remove(&sh);
                        let unbind = vm.call_virtual(sh, "onUnbind", &[intent]);
                        if matches!(unbind, Ok(Some(V::I32(v))) if v != 0) {
                            vm.service_rebind.insert(sh, intent);
                        }
                        if !vm.service_started.contains(&sh) {
                            vm.services.retain(|_, live| *live != sh);
                            if !vm.pending_destroy.contains(&sh) {
                                vm.pending_destroy.push(sh);
                            }
                        }
                    } else {
                        vm.service_bind_counts.insert(sh, remaining);
                    }
                }
            }
            Some(None)
        }
        "sendBroadcast"
        | "sendOrderedBroadcast"
        | "sendStickyBroadcast"
        | "registerReceiver"
        | "unregisterReceiver"
        | "startInstrumentation"
        | "startIntentSender"
        | "startIntentSenderFromChild"
        | "revokeUriPermission"
        | "grantUriPermission"
        | "enforcePermission"
        | "enforceCallingPermission"
        | "enforceCallingOrSelfPermission"
        | "enforceUriPermission"
        | "checkPermission"
        | "checkSelfPermission"
        | "checkCallingPermission"
        | "checkCallingOrSelfPermission"
        | "checkUriPermission"
        | "checkCallingOrSelfUriPermission"
        | "checkCallingUriPermission"
        | "registerComponentCallbacks"
        | "unregisterComponentCallbacks"
        | "getDisplay"
        | "getDisplayId"
        | "isRestricted"
        | "getAttributionSource"
        | "isDeviceProtectedStorage"
        | "createDeviceProtectedStorageContext"
        | "createPackageContext"
        | "createContextForSplit"
        | "createAttributionContext"
        | "createDisplayContext"
        | "createWindowContext"
        | "createConfigurationContext"
        | "moveResources"
        | "reloadResources"
        | "updateServiceGroup" => {
            if name.starts_with("check") {
                // checkSelfPermission/checkPermission/…: PERMISSION_
                // GRANTED only when the name is in the granted set
                // (manifest normal-level + requestPermissions). Calls
                // that carry no permission-looking arg (checkSignatures
                // and friends) keep the permissive default.
                let g = perm_arg(vm, args)
                    .map(|p| vm.granted_permissions.contains(&p))
                    .unwrap_or(true);
                Some(Some(V::I32(if g { 0 } else { -1 })))
            } else if matches!(name, "stopService") {
                Some(Some(V::I32(1)))
            } else if matches!(
                name,
                "isRestricted"
                    | "isDeviceProtectedStorage"
                    | "createDeviceProtectedStorageContext"
                    | "moveResources"
                    | "reloadResources"
            ) {
                Some(Some(V::I32(0)))
            } else if name == "registerReceiver" {
                let receiver = args.get(1).copied().and_then(|v| match v {
                    V::Ref(h) if h != 0 => Some(h),
                    _ => None,
                });
                // Multi-action filters are the common receiver idiom
                // (`addAction` x2+). Reading only P_DATA — the first
                // action — silently dropped every later action, so a
                // receiver registered for several events fired for just
                // one. Enumerate the full P_FILTER_ACTIONS list addAction
                // maintains, falling back to the legacy first-action slot.
                let actions: Vec<String> = match args.get(2).copied() {
                    Some(V::Ref(h)) if h != 0 => {
                        let mut out: Vec<String> = match pseudo_get(vm, h, P_FILTER_ACTIONS) {
                            Some(V::Ref(l)) if l != 0 => match vm.heap.get(l) {
                                Some(Obj::Host {
                                    state: HostState::List(items),
                                    ..
                                }) => items
                                    .iter()
                                    .filter_map(|v| sv(vm, *v))
                                    .collect(),
                                _ => vec![],
                            },
                            _ => vec![],
                        };
                        if out.is_empty() {
                            if let Some(one) =
                                pseudo_get(vm, h, P_DATA).and_then(|a| sv(vm, a))
                            {
                                out.push(one);
                            }
                        }
                        out
                    }
                    _ => vec![],
                };
                let mut sticky_hit = V::Ref(0);


                if let (Some(V::Ref(ctx)), Some(r)) = (args.first().copied(), receiver) {
                    vm.broadcast_receivers.retain(|(old, _, _)| *old != r);
                    vm.broadcast_receivers.push((r, ctx, actions.clone()));
                    // Sticky contract: a registration whose filter matches
                    // a retained sticky broadcast answers that intent (not
                    // null) and the receiver fires immediately with it.
                    for a in &actions {
                        if let Some(si) = vm.sticky_broadcasts.get(a).copied() {
                            sticky_hit = si;
                            let _ = vm.call_virtual(r, "onReceive", &[V::Ref(ctx), si]);
                            break;
                        }
                    }
                }
                Some(Some(sticky_hit))
            } else if name == "unregisterReceiver" {
                if let Some(V::Ref(r)) = args.get(1).copied() {
                    vm.broadcast_receivers.retain(|(old, _, _)| *old != r);
                }
                Some(None)
            } else if name == "createAttributionContext" {
                let cx = host(vm, "Landroid/content/ContextWrapper;", HostState::Empty);
                if let V::Ref(ch) = cx {
                    let base = args.first().copied().unwrap_or(V::Ref(0));
                    pseudo_set(vm, ch, view::P_CONTEXT, base);
                    if let Some(tag) = args.get(1).copied() {
                        pseudo_set(vm, ch, P_CONTEXT_ATTRIBUTION, tag);
                    }
                }
                Some(Some(cx))
            } else if name == "createDisplayContext"
                || name == "createWindowContext"
                || name == "createConfigurationContext"
            {
                let cx = host(vm, "Landroid/content/ContextWrapper;", HostState::Empty);
                if let V::Ref(ch) = cx {
                    let base = args.first().copied().unwrap_or(V::Ref(0));
                    pseudo_set(vm, ch, view::P_CONTEXT, base);
                }
                Some(Some(cx))
            } else if name == "createPackageContext" {
                let pkg = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
                let known = vm.guest_package.as_deref() == Some(pkg.as_str())
                    || vm.installed_apk_paths.contains_key(&pkg);
                if !known {
                    return Err(vm.throw_builtin(
                        "Landroid/content/pm/PackageManager$NameNotFoundException;",
                        &pkg,
                    ));
                }
                let cx = host(vm, "Landroid/content/ContextWrapper;", HostState::Empty);
                if let V::Ref(ch) = cx {
                    let pkg_v = jstr(vm, &pkg);
                    pseudo_set(vm, ch, P_PACKAGE, pkg_v);
                    pseudo_set(vm, ch, P_TARGET, args.first().copied().unwrap_or(V::Ref(0)));
                }
                Some(Some(cx))
            } else if matches!(
                name,
                "sendBroadcast" | "sendOrderedBroadcast" | "sendStickyBroadcast"
            ) {
                // The registration side and the framework's internal
                // sends (PACKAGE_ADDED, session-install) were live, but
                // the guest's own send fell into the shared no-op arm —
                // every app-emitted broadcast (event buses, widget
                // updates, completion notices) vanished before reaching
                // any registered receiver. Deliver by action exactly
                // like the internal paths; sticky sends additionally
                // stick around for later registrations.
                let intent = args.get(1).copied().unwrap_or(V::Ref(0));
                let action = match intent {
                    V::Ref(ih) if ih != 0 => pseudo_get(vm, ih, P_ACTION).and_then(|a| sv(vm, a)),
                    _ => None,
                };
                if let Some(action) = action {
                    if name == "sendStickyBroadcast" {
                        vm.sticky_broadcasts.insert(action.clone(), intent);
                    }
                    send_action_broadcast(vm, &action, intent);
                }
                Some(None)
            } else if name.starts_with("create") || name == "getDisplay" {
                Some(Some(V::Ref(0)))
            } else {
                Some(None)
            }
        }
        "getClassLoader" => Some(Some(host(vm, "Ljava/lang/ClassLoader;", HostState::Empty))),
        "getWallpaper" | "peekWallpaper" => Some(Some(V::Ref(0))),
        "getWallpaperDesiredMinimumWidth" | "getWallpaperDesiredMinimumHeight" => {
            Some(Some(V::I32(0)))
        }
        "setWallpaper" | "clearWallpaper" => Some(None),
        // ----- Activity instance methods
        "getIntent" => {
            let i = match args[0] {
                V::Ref(h) => view::activity_intent(vm, h),
                _ => None,
            };
            Some(Some(i.unwrap_or_else(|| launcher_intent(vm))))
        }
        "requestPermissions" => {
            // (String[] perms, int requestCode): model "user grants
            // everything asked" — dangerous permissions join the
            // granted set — then deliver onRequestPermissionsResult
            // the way AOSP does after the dialog resolves.
            let perms_v = args.get(1).copied().unwrap_or(V::Ref(0));
            let mut names: Vec<String> = Vec::new();
            if let V::Ref(ah) = perms_v {
                if let Some(Obj::Array { data, .. }) = vm.heap.get(ah) {
                    names = data.iter().filter_map(|v| sv(vm, *v)).collect();
                }
            }
            for p in &names {
                vm.granted_permissions.insert(p.clone());
            }
            let code = match args.get(2) {
                Some(V::I32(c)) => *c,
                _ => 0,
            };
            let results = vm.heap.alloc(Obj::Array {
                elem: "I".to_string(),
                data: vec![V::I32(0); names.len()],
            });
            if let V::Ref(this) = args.first().copied().unwrap_or(V::Ref(0)) {
                if this != 0 {
                    let _ = vm.call_virtual(
                        this,
                        "onRequestPermissionsResult",
                        &[V::I32(code), perms_v, V::Ref(results)],
                    );
                }
            }
            Some(None)
        }
        "registerActivityLifecycleCallbacks" => {
            // AOSP keeps these on the Application; our runner dispatches
            // to every registered callback around each lifecycle stage.
            if let Some(V::Ref(cb)) = args.get(1).copied() {
                vm.activity_callbacks.push(cb);
            }
            Some(None)
        }
        "unregisterActivityLifecycleCallbacks" => {
            if let Some(V::Ref(cb)) = args.get(1).copied() {
                vm.activity_callbacks.retain(|h| *h != cb);
            }
            Some(None)
        }
        "setResult" => {
            if let V::Ref(h) = args[0] {
                pseudo_set(
                    vm,
                    h,
                    view::P_RESULT_CODE,
                    args.get(1).copied().unwrap_or(V::I32(0)),
                );
                if let Some(intent) = args.get(2).copied() {
                    pseudo_set(vm, h, view::P_RESULT_INTENT, intent);
                }
            }
            Some(None)
        }
        // Activity-private preferences are keyed by the activity class name.
        "getPreferences" => {
            let cls = crate::jdk::class_of(vm, args[0]);
            let local = cls
                .trim_start_matches('L')
                .trim_end_matches(';')
                .rsplit(['/', '.'])
                .next()
                .unwrap_or("activity");
            Some(Some(prefs_file(vm, &local.replace('$', "_"))))
        }
        "setTitle" | "setSubtitle" => {
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            if this != 0 {
                let text = view::menu_title(vm, args.get(1).copied().unwrap_or(V::Ref(0)));
                let key = if class == "Landroid/app/ActionBar;" {
                    if name == "setSubtitle" {
                        view::P_ACTIONBAR_SUBTITLE
                    } else {
                        view::P_ACTIONBAR_TITLE
                    }
                } else {
                    view::P_ACTIVITY_TITLE
                };
                pseudo_set(vm, this, key, text);
                let activity = if class == "Landroid/app/ActionBar;" {
                    match pseudo_get(vm, this, view::P_ACTIONBAR_ACTIVITY) {
                        Some(V::Ref(a)) => a,
                        _ => 0,
                    }
                } else {
                    this
                };
                if activity != 0 {
                    view::sync_legacy_action_bar(vm, activity);
                }
            }
            Some(None)
        }
        "setCustomView" => {
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            if this != 0 && class == "Landroid/app/ActionBar;" {
                let activity = match pseudo_get(vm, this, view::P_ACTIONBAR_ACTIVITY) {
                    Some(V::Ref(a)) => a,
                    _ => 0,
                };
                let v = args.get(1).copied().unwrap_or(V::Ref(0));
                let custom = match v {
                    V::I32(id) if id != 0 && activity != 0 => {
                        view::inflate_res(vm, id as u32, V::Ref(activity))
                    }
                    _ => v,
                };
                pseudo_set(vm, this, view::P_ACTIONBAR_CUSTOM, custom);
                if activity != 0 {
                    view::sync_legacy_action_bar(vm, activity);
                }
            }
            Some(None)
        }
        "getCustomView" => {
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(
                pseudo_get(vm, this, view::P_ACTIONBAR_CUSTOM).unwrap_or(V::Ref(0)),
            ))
        }
        "onCreatePanelView" => {
            // AOSP's base Window.Callback answers null — "use the
            // default panel view" — and activities only override this
            // for fully custom menu panels. Falling to the typed stub
            // minted a dead View placeholder the menu layer then tried
            // to measure.
            Some(Some(V::Ref(0)))
        }
        "onCreatePanelMenu" => {
            // AOSP: the panel-menu callback delegates to the options-menu
            // callback for FEATURE_OPTIONS_PANEL (0) and answers false
            // otherwise. androidx/appcompat dispatches through this —
            // unimplemented, the stub answered false and the activity's
            // whole menu was treated as empty (Material Files hit both
            // stubs in a scripted drive).
            let feature = args.get(1).copied().map(i32v).unwrap_or(-1);
            if feature == 0 {
                let this = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let menu = args.get(2).copied().unwrap_or(V::Ref(0));
                match vm.call_virtual_rt(this, "onCreateOptionsMenu", &[menu]) {
                    Ok(Some(v)) => return Ok(Some(Some(v))),
                    Ok(None) => return Ok(Some(Some(V::I32(1)))),
                    Err(e) => return Err(e),
                }
            }
            Some(Some(V::I32(0)))
        }
        "onPreparePanel" => {
            let feature = args.get(1).copied().map(i32v).unwrap_or(-1);
            if feature == 0 {
                let this = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let menu = args.get(3).copied().unwrap_or(V::Ref(0));
                match vm.call_virtual_rt(this, "onPrepareOptionsMenu", &[menu]) {
                    Ok(Some(v)) => return Ok(Some(Some(v))),
                    Ok(None) => return Ok(Some(Some(V::I32(1)))),
                    Err(e) => return Err(e),
                }
            }
            Some(Some(V::I32(0)))
        }
        "invalidateOptionsMenu" => {
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            if this != 0 {
                let menu = view::menu_of(vm, this);
                let _ = vm.call_virtual_rt(this, "onPrepareOptionsMenu", &[menu]);
                view::sync_legacy_action_bar(vm, this);
            }
            Some(None)
        }
        "setIntent"
        | "requestWindowFeature"
        | "setVisible"
        | "setTaskDescription"
        | "supportRequestWindowFeature"
        | "onWindowFocusChanged"
        | "openOptionsMenu"
        | "closeOptionsMenu"
        | "openContextMenu"
        | "closeContextMenu"
        | "registerForContextMenu"
        | "unregisterForContextMenu"
        | "showDialog"
        | "dismissDialog"
        | "removeDialog"
        | "managedQuery"
        | "startManagingCursor"
        | "stopManagingCursor"
        | "requestDragAndDropPermissions"
        | "startLocalVoiceInteraction"
        | "stopLocalVoiceInteraction"
        | "startSearch"
        | "triggerSearch"
        | "takeKeyEvents"
        | "overridePendingTransition"
        | "requestShowKeyboardShortcuts"
        | "requestVisibleBehind"
        | "setContentTransitionManager"
        | "setEnterSharedElementCallback"
        | "setExitSharedElementCallback"
        | "setFinishOnTouchOutside"
        | "setInheritShowWhenLocked"
        | "setLocusContext"
        | "setPictureInPictureParams"
        | "setRecentsScreenshotEnabled"
        | "setShouldDockBigOverlays"
        | "setShowWhenLocked"
        | "setTranslucent"
        | "setTurnScreenOn"
        | "setVrModeEnabled"
        | "showAssist"
        | "showLockTaskEscapeMessage"
        | "startLockTask"
        | "stopLockTask"
        | "requestFullscreenMode"
        | "reportFullyDrawn"
        | "dismissKeyboardShortcutsHelper"
        | "dismissKeyguard"
        | "onProvideKeyboardShortcuts" => Some(None),
        // Activity.findViewById searches the decor tree under the content
        // view set by setContentView; miss → null like real Android.
        "findViewById" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let id = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let decor_hit = view::window_of(vm, act)
                .and_then(|w| view::decor_of(vm, w))
                .and_then(|root| view::find_in_tree(vm, root, id))
                .unwrap_or(0);
            let mut hit = if decor_hit != 0 {
                decor_hit
            } else {
                view::content_root(vm, act)
                    .and_then(|root| view::find_in_tree(vm, root, id))
                    .unwrap_or(0)
            };
            if hit == 0 {
                // AppCompat inflates into its own decor subtree whose
                // attachment to the window decor is dex-side best-effort;
                // when that link is missing the lookup must still find the
                // content — retry across every inflated root like the
                // Window arm does. NewPipe's drawer_layout lives exactly
                // there: fully inflated, attached under the DrawerLayout,
                // yet invisible to Activity.findViewById without this.
                for i in (0..vm.view_roots.len()).rev() {
                    if let Some(h) = view::find_in_tree(vm, vm.view_roots[i], id) {
                        hit = h;
                        break;
                    }
                }
            }
            if hit == 0 && crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!(
                    "[viewdbg] actFindViewById {id:#x} miss roots={:?}",
                    vm.view_roots
                );
            }
            Some(Some(V::Ref(hit)))
        }
        "setContentView" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            view::set_content_view(vm, act, args.get(1).copied().unwrap_or(V::Ref(0)));
            Some(None)
        }
        "addContentView" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            view::add_content_view(vm, act, args.get(1).copied().unwrap_or(V::Ref(0)));
            Some(None)
        }
        "setContentView_Int" => Some(None),
        "getListView" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(list_activity_list_view(vm, act)))
        }
        "setListAdapter" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let list = list_activity_list_view(vm, act);
            let adapter = args.get(1).copied().unwrap_or(V::Ref(0));
            if let V::Ref(h) = list {
                pseudo_set(vm, act, P_DATA, adapter);
                let _ = vm.call_virtual(h, "setAdapter", &[adapter]);
            }
            Some(None)
        }
        "getListAdapter" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(pseudo_get(vm, act, P_DATA).unwrap_or(V::Ref(0))))
        }
        "getWindow" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(V::Ref(view::window_of(vm, act).unwrap_or(0))))
        }
        "getLayoutInflater" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let out = view::window_of(vm, act)
                .map(|w| view::window_layout_inflater(vm, w))
                .unwrap_or_else(|| view::inflater(vm, args.first().copied()));
            Some(Some(out))
        }
        "getMenuInflater" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(view::menu_inflater(vm, act)))
        }
        "getOnBackInvokedDispatcher" => Some(Some(host(
            vm,
            "Landroid/window/OnBackInvokedDispatcher;",
            HostState::Empty,
        ))),
        "getCurrentFocus" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(V::Ref(view::current_focus_in_activity(vm, act))))
        }
        "getActionBar" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let ab = match pseudo_get(vm, act, view::P_ACTIVITY_ACTION_BAR) {
                Some(v @ V::Ref(h)) if h != 0 => v,
                _ => {
                    let ab = host(vm, "Landroid/app/ActionBar;", HostState::Empty);
                    if let V::Ref(h) = ab {
                        pseudo_set(vm, act, view::P_ACTIVITY_ACTION_BAR, V::Ref(h));
                        pseudo_set(vm, h, view::P_ACTIONBAR_ACTIVITY, V::Ref(act));
                    }
                    ab
                }
            };
            Some(Some(ab))
        }
        "getFragmentManager" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let fm = match pseudo_get(vm, act, P_FRAG_MANAGER) {
                Some(v @ V::Ref(h)) if h != 0 => v,
                _ => {
                    let h = vm.alloc_host("Landroid/app/FragmentManager;", HostState::List(vec![]));
                    pseudo_set(vm, h, P_FRAG_ACTIVITY, V::Ref(act));
                    pseudo_set(vm, act, P_FRAG_MANAGER, V::Ref(h));
                    V::Ref(h)
                }
            };
            Some(Some(fm))
        }
        "setImmersive" => {
            let v = args.get(1).copied().map(i32v).unwrap_or(0);
            if let V::Ref(h) = args[0] {
                pseudo_set(vm, h, P_IMMERSIVE, V::I32((v != 0) as i32));
            }
            Some(None)
        }
        "isImmersive" => Some(Some(match args[0] {
            V::Ref(h) => pseudo_get(vm, h, P_IMMERSIVE).unwrap_or(V::I32(0)),
            _ => V::I32(0),
        })),
        "getLoaderManager" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let existing = pseudo_get(vm, act, P_LOADER_MANAGER);
            if let Some(v @ V::Ref(h)) = existing {
                if h != 0 {
                    return Ok(Some(Some(v)));
                }
            }
            let lm = host(vm, "Landroid/app/LoaderManager;", HostState::Empty);
            if let V::Ref(lh) = lm {
                pseudo_set(vm, act, P_LOADER_MANAGER, V::Ref(lh));
                pseudo_set(vm, lh, P_LOADER_CONTEXT, V::Ref(act));
            }
            Some(Some(lm))
        }
        "getTitle" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(view::activity_title(vm, act)))
        }
        "getWindowManager" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(view::window_manager(vm, act)))
        }
        "getMediaController"
        | "getSearchEvent"
        | "getCallingActivity"
        | "getCallingPackage"
        | "getReferrer"
        | "getTaskId"
        | "getMaxNumPictureInPictureActions"
        | "getParentActivityIntent"
        | "getLocalClassName"
        | "getLaunchedFromUid"
        | "getComponentName"
        | "getVoiceInteractor"
        | "getActivityToken"
        | "getAssistToken"
        | "getLastNonConfigurationInstance"
        | "onRetainNonConfigurationInstance"
        | "isTaskRoot"
        | "isFinishing"
        | "isDestroyed"
        | "isChangingConfigurations"
        | "isInMultiWindowMode"
        | "isInPictureInPictureMode"
        | "isChild"
        | "isLaunchedFromBubble"
        | "isLocalVoiceInteractionSupported"
        | "hasWindowFocus"
        | "moveTaskToBack"
        | "finish"
        | "finishAffinity"
        | "finishActivity"
        | "finishActivityFromChild"
        | "finishAfterTransition"
        | "finishAndRemoveTask"
        | "finishFromChild"
        | "onBackPressed"
        | "onUserInteraction"
        | "onPostResume"
        | "onPostCreate"
        | "navigateUpTo"
        | "navigateUpToFromChild"
        | "shouldUpRecreateTask"
        | "setProgressBarIndeterminateVisibility"
        | "setProgressBarVisibility"
        | "setProgress"
        | "setSecondaryProgress"
        | "setVolumeControlStream"
        | "setRequestedOrientation"
        | "setFeatureInt"
        | "setTitleColor"
        | "setDefaultKeyMode" => {
            match name {
                "getTaskId" => Some(Some(V::I32(1))),
                "isFinishing" => Some(Some(V::I32(match args[0] {
                    V::Ref(h) => view::is_finishing(vm, h) as i32,
                    _ => 0,
                }))),
                "isTaskRoot"
                | "hasWindowFocus"
                | "isInMultiWindowMode"
                | "isInPictureInPictureMode"
                | "isImmersive"
                | "isChild"
                | "isLaunchedFromBubble"
                | "isLocalVoiceInteractionSupported"
                | "isDestroyed"
                | "isChangingConfigurations" => Some(Some(V::I32(matches!(
                    name,
                    "isTaskRoot" | "hasWindowFocus"
                ) as i32))),
                "finish"
                | "finishAffinity"
                | "finishAfterTransition"
                | "finishAndRemoveTask"
                | "finishFromChild" => {
                    if let V::Ref(h) = args[0] {
                        pseudo_set(vm, h, view::P_FINISHED, V::I32(1));
                    }
                    Some(None)
                }
                // finishActivity*(requestCode) ends a *child* activity
                // started for a result, not the caller — flagging it
                // would mark `this` finished and abort its lifecycle.
                "finishActivity" | "finishActivityFromChild" => Some(None),
                // The platform Activity default is finish(). Modern
                // OnBackPressedDispatcher paths fall through to this
                // after their enabled callbacks have run; treating it
                // as an empty lifecycle callback makes toolbar/up
                // navigation a no-op in Fossify apps.
                "onBackPressed" => {
                    if let V::Ref(h) = args[0] {
                        pseudo_set(vm, h, view::P_FINISHED, V::I32(1));
                    }
                    Some(None)
                }
                "setProgressBarIndeterminateVisibility"
                | "setProgressBarVisibility"
                | "setProgress"
                | "setSecondaryProgress"
                | "setVolumeControlStream"
                | "setRequestedOrientation"
                | "setFeatureInt"
                | "setTitleColor"
                | "setDefaultKeyMode"
                | "onUserInteraction"
                | "onPostResume"
                | "onPostCreate"
                | "onRetainNonConfigurationInstance"
                | "moveTaskToBack" => Some(None),
                "navigateUpTo"
                | "navigateUpToFromChild"
                | "shouldUpRecreateTask"
                | "startActivityIfNeeded"
                | "startNextMatchingActivity" => Some(Some(V::I32(0))),
                "getLocalClassName" => {
                    let c = class_of(vm, args[0]);
                    Some(Some(jstr(vm, &dotted(&c))))
                }
                "getComponentName" => Some(Some(component_name_for(
                    vm,
                    vm.guest_package.clone(),
                    Some(dotted(&class_of(vm, args[0]))),
                ))),
                "getIntent" => {
                    // The launch Intent recorded by the runner when the
                    // activity was started via startActivity; otherwise a
                    // fresh empty one.
                    let i = match args[0] {
                        V::Ref(h) => view::activity_intent(vm, h),
                        _ => None,
                    };
                    Some(Some(i.unwrap_or_else(|| launcher_intent(vm))))
                }
                "getMaxNumPictureInPictureActions" => Some(Some(V::I32(0))),
                // null unless a config-change recreation actually stashed
                // one — the stub-ret placeholder object otherwise passes the
                // non-null check in ViewModelStore lazy-init paths (androidx
                // activity `getViewModelStore` et al) and gets cast/invoked
                // as the retained holder, breaking all downstream dispatch.
                "getLastNonConfigurationInstance" => Some(Some(V::Ref(0))),
                "onProvideKeyboardShortcuts" => Some(None),
                _ => Some(Some(stub_ret(vm, sig))),
            }
        }
        "runOnUiThread" => {
            if let V::Ref(r) = args[1] {
                if crate::dbg_flag("OVELO_VIEWDBG") {
                    eprintln!(
                        "[viewdbg] runOnUiThread runnable={r} dex_run={}",
                        vm.has_dex_virtual(r, "run", &[])
                    );
                }
                // On Android this is synchronous only when already on the
                // main thread. Worker calls post after the worker finishes;
                // inline execution here reverses the app's ordering (Little
                // File Explorer sets its title before updating the path).
                if vm.cur_thread != 0 && vm.cur_thread != vm.main_thread_h {
                    vm.enqueue_runnable(r, true);
                } else if let Err(e) = run_on_main(vm, r) {
                    // The runnable is the app's UI-commit point — a throw
                    // here means the data never reaches the view. Swallowing
                    // it silently leaves every screen looking "empty for no
                    // reason", so surface it under the debug flag.
                    if crate::dbg_flag("OVELO_VIEWDBG") {
                        eprintln!("[viewdbg] runOnUiThread runnable={r} err {e:?}");
                    }
                }
            }
            Some(None)
        }
        "recreate" => {
            let this = match args[0] {
                V::Ref(h) => h,
                _ => 0,
            };
            // AOSP recreate schedules an async relaunch — the current
            // onCreate finishes first, then the activity is torn down and
            // rebuilt. Running the lifecycle inline recurses without bound
            // when the caller is onCreate itself (AnkiDroid recreates over
            // a stale decor background: recreate → onCreate → recreate…),
            // so the relaunch is deferred to the next drain pass and
            // deduped while one is already queued.
            // Cap relaunches per instance: ovelo reuses the same activity
            // object across a recreate (AOSP constructs a fresh one), so a
            // recreate triggered by instance-intrinsic state — AnkiDroid's
            // stale-decor theme ordering — can never resolve itself and
            // would re-queue once per frame tick forever. One relaunch is
            // the legitimate theme/config refresh; anything beyond that is
            // a cycle the runtime cannot satisfy.
            let count = vm.recreate_counts.get(&this).copied().unwrap_or(0);
            if count < 1 && !vm.pending_recreate.contains(&this) {
                vm.recreate_counts.insert(this, count + 1);
                vm.pending_recreate.push(this);
            }
            Some(None)
        }
        "onMenuItemSelected" => {
            // AOSP Activity dispatches panel-menu items to the activity's
            // options-item callback. ComponentActivity/AppCompatActivity
            // call this framework implementation through super, so leaving
            // it as an empty lifecycle default makes every toolbar action
            // report unhandled before the guest override is consulted.
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let feature = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let item = args.get(2).copied().unwrap_or(V::Ref(0));
            let handled = if feature == 0 || feature == 8 {
                matches!(
                    vm.call_virtual_rt(this, "onOptionsItemSelected", &[item])?,
                    Some(V::I32(v)) if v != 0
                )
            } else {
                false
            };
            Some(Some(V::I32(handled as i32)))
        }
        // Legacy ActionBar chrome is host-rendered; most configuration
        // calls are compatibility no-ops, but they must not look like
        // unimplemented framework methods to legacy activities.
        // ActionBar display options round-trip as a bit field — the
        // individual toggles flip DISPLAY_* bits inside it and
        // setDisplayOptions(flags, mask) applies the masked form.
        "setDisplayOptions" => {
            if let V::Ref(this) = args[0] {
                let cur = pseudo_get(vm, this, P_AB_DISPLAYOPTS).map(i32v).unwrap_or(0);
                let flags = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                let next = if args.len() > 2 {
                    let mask = i32v(args[2]);
                    (cur & !mask) | (flags & mask)
                } else {
                    flags
                };
                pseudo_set(vm, this, P_AB_DISPLAYOPTS, V::I32(next));
            }
            Some(None)
        }
        "setDisplayHomeAsUpEnabled" | "setDisplayShowHomeEnabled"
        | "setDisplayUseLogoEnabled" | "setDisplayShowTitleEnabled"
        | "setDisplayShowCustomEnabled" => {
            if let V::Ref(this) = args[0] {
                let bit = match name {
                    "setDisplayUseLogoEnabled" => 1,
                    "setDisplayShowHomeEnabled" => 2,
                    "setDisplayHomeAsUpEnabled" => 4,
                    "setDisplayShowTitleEnabled" => 8,
                    _ => 16,
                };
                let on = i32v(args.get(1).copied().unwrap_or(V::I32(0))) != 0;
                let cur = pseudo_get(vm, this, P_AB_DISPLAYOPTS).map(i32v).unwrap_or(0);
                let next = if on { cur | bit } else { cur & !bit };
                pseudo_set(vm, this, P_AB_DISPLAYOPTS, V::I32(next));
            }
            Some(None)
        }
        "setNavigationMode" => {
            if let V::Ref(this) = args[0] {
                let v = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                pseudo_set(vm, this, P_AB_NAVMODE, V::I32(v));
            }
            Some(None)
        }
        // Legacy tab object. Old activities chain
        // `getActionBar().newTab().setText(...)` during onCreate, so a null
        // tab aborts the whole content setup.
        "newTab" if class == "Landroid/app/ActionBar;" => Some(Some(host(
            vm,
            "Landroid/app/ActionBar$Tab;",
            HostState::Empty,
        ))),
        "setText" | "setIcon" | "setTag" | "setContentDescription" | "setTabListener"
            if class == "Landroid/app/ActionBar$Tab;" =>
        {
            if let (Some(V::Ref(this)), Some(v)) = (args.first().copied(), args.get(1).copied()) {
                let key = match name {
                    "setText" => P_TAB_TEXT,
                    "setIcon" => P_TAB_ICON,
                    "setTag" => P_TAB_TAG,
                    "setTabListener" => P_TAB_LISTENER,
                    _ => P_TAB_DESC,
                };
                pseudo_set(vm, this, key, v);
            }
            Some(Some(args[0]))
        }
        "getIcon" | "getTag" | "getContentDescription"
            if class == "Landroid/app/ActionBar$Tab;" =>
        {
            let key = match name {
                "getIcon" => P_TAB_ICON,
                "getTag" => P_TAB_TAG,
                _ => P_TAB_DESC,
            };
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(pseudo_get(vm, this, key).unwrap_or(V::Ref(0))))
        }
        "getPosition" if class == "Landroid/app/ActionBar$Tab;" => {
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(V::I32(
                pseudo_get(vm, this, P_TAB_POSITION).map(i32v).unwrap_or(0),
            )))
        }
        "addTab" if class == "Landroid/app/ActionBar;" => {
            if let (Some(V::Ref(bar)), Some(tab @ V::Ref(tabh))) =
                (args.first().copied(), args.get(1).copied())
            {
                let list = actionbar_tabs_list(vm, bar);
                let pos = actionbar_tabs(vm, bar).len() as i32;
                pseudo_set(vm, tabh, P_TAB_POSITION, V::I32(pos));
                if let Some(Obj::Host {
                    state: HostState::List(items),
                    ..
                }) = vm.heap.get_mut(list)
                {
                    items.push(tab);
                }
                let explicit = args
                    .iter()
                    .skip(2)
                    .any(|v| matches!(v, V::I32(1) | V::I64(1)));
                if pos == 0 || explicit {
                    actionbar_select_tab(vm, bar, pos);
                }
            }
            Some(None)
        }
        "selectTab" if class == "Landroid/app/ActionBar;" => {
            if let (Some(V::Ref(bar)), Some(V::Ref(tabh))) =
                (args.first().copied(), args.get(1).copied())
            {
                let index = pseudo_get(vm, tabh, P_TAB_POSITION).map(i32v).unwrap_or(0);
                actionbar_select_tab(vm, bar, index);
            }
            Some(None)
        }
        "setSelectedNavigationItem" if class == "Landroid/app/ActionBar;" => {
            if let Some(V::Ref(bar)) = args.first().copied() {
                let index = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                actionbar_select_tab(vm, bar, index);
            }
            Some(None)
        }
        "getSelectedNavigationIndex" if class == "Landroid/app/ActionBar;" => {
            let bar = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(V::I32(
                pseudo_get(vm, bar, P_AB_SELECTED).map(i32v).unwrap_or(0),
            )))
        }
        "getTabCount" if class == "Landroid/app/ActionBar;" => {
            let bar = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(V::I32(actionbar_tabs(vm, bar).len() as i32)))
        }
        "getTabAt" if class == "Landroid/app/ActionBar;" => {
            let bar = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let index = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            Some(Some(
                actionbar_tabs(vm, bar)
                    .get(index.max(0) as usize)
                    .copied()
                    .unwrap_or(V::Ref(0)),
            ))
        }
        "setHomeButtonEnabled"
        | "setHomeAsUpIndicator"
        | "setHomeActionContentDescription"
        | "setIcon"
        | "setLogo"
        | "setBackgroundDrawable"
        | "setStackedBackgroundDrawable"
        | "setSplitBackgroundDrawable"
        | "setListNavigationCallbacks"
        | "removeTab"
        | "removeTabAt"
        | "removeAllTabs"
        | "setElevation"
        | "show"
        | "hide" => Some(None),
        "isShowing" | "isTitleTruncated" | "isShowingOverflowMenu" => Some(Some(V::I32(0))),
        "getHeight"
        | "getNavigationItemCount" => Some(Some(V::I32(0))),
        "getDisplayOptions" => Some(Some(match args[0] {
            V::Ref(this) => pseudo_get(vm, this, P_AB_DISPLAYOPTS).unwrap_or(V::I32(0)),
            _ => V::I32(0),
        })),
        "getNavigationMode" => Some(Some(match args[0] {
            V::Ref(this) => pseudo_get(vm, this, P_AB_NAVMODE).unwrap_or(V::I32(0)),
            _ => V::I32(0),
        })),
        "newTab" | "getThemedContext" | "getTabAt" => Some(Some(V::Ref(0))),
        "onOptionsItemSelected" => {
            // Framework Activity dispatch reaches fragments that called
            // setHasOptionsMenu. Applications Info handles only About in
            // MainActivity and delegates sort/refresh actions through
            // super to MainListFragment.
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let item = args.get(1).copied().unwrap_or(V::Ref(0));
            let handled = legacy_options_menu_fragments(vm, this)
                .into_iter()
                .any(|frag| {
                    matches!(
                        vm.call_virtual(frag, "onOptionsItemSelected", &[item]),
                        Ok(Some(rv)) if i32v(rv) != 0
                    )
                });
            Some(Some(V::I32(handled as i32)))
        }
        // Boolean-returning menu callbacks: keeping these in the void
        // fallback answered no value to invoke-super, and the guest's
        // move-result unwound the whole callback with dexrt.result.void
        // (Alarm Klock's menu never materialized). AOSP defaults are
        // false for create/context-item; onMenuOpened's base reports
        // false unless the action bar handles it.
        "onCreateOptionsMenu" | "onPrepareOptionsMenu" | "onContextItemSelected"
        | "onMenuOpened" => Some(Some(V::I32(0))),
        "onCreate"
        | "onStart"
        | "onResume"
        | "onPause"
        | "onStop"
        | "onDestroy"
        | "onRestart"
        | "onSaveInstanceState"
        | "onRestoreInstanceState"
        | "onActivityResult"
        | "onNewIntent"
        | "onRequestPermissionsResult"
        | "onCreateContextMenu"
        | "onOptionsMenuClosed"
        | "onConfigurationChanged"
        | "onLowMemory"
        | "onTrimMemory"
        | "onMultiWindowModeChanged"
        | "onPictureInPictureModeChanged"
        | "onWindowAttributesChanged"
        | "onContextMenuClosed"
        | "onAttachedToWindow"
        | "onDetachedFromWindow"
        | "onEnterAnimationComplete"
        | "onGetDirectActions"
        | "onPerformDirectAction"
        | "onProvideAssistContent"
        | "onProvideAssistData"
        | "onStateNotSaved"
        | "onTopResumedActivityChanged" => {
            // Reached only via invoke-super — direct calls resolve to
            // the guest override first, and host-side lifecycle delivery
            // goes through call_virtual. The framework default is empty;
            // re-dispatching here would recurse through super.onX().
            Some(None)
        }
        _ => {
            let _ = (class, sig);
            None
        }
    })
}

// ---------------------------------------------------------------------
// PackageManager / Resources / res misc

/// The permission-name argument of a check*/enforce* call: the first
/// string arg containing "permission" — covers both
/// `checkSelfPermission(String)` (args[1]) and
/// `PackageManager.checkPermission(String, String)` (args[1]),
/// whatever wrapper the app bundles.
fn perm_arg(vm: &Vm, args: &[V]) -> Option<String> {
    args.iter()
        .skip(1)
        .filter_map(|a| sv(vm, *a))
        .find(|s| s.contains("permission"))
}


/// Application label lookup keyed by the installed APK's path and file
/// identity. `PackageItemInfo.loadLabel` is called once per component row
/// by package inspectors; re-reading and reparsing a multi-megabyte APK for
/// every row otherwise dominates expandable detail generation.
fn package_label_for_package(vm: &Vm, pkg: &str) -> Option<String> {
    let path = vm.installed_apk_paths.get(pkg)?.clone();
    let meta = std::fs::metadata(&path).ok()?;
    let key = (
        path.clone(),
        meta.len(),
        meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0),
    );
    thread_local! {
        static LABEL_CACHE: std::cell::RefCell<hashbrown::HashMap<(std::path::PathBuf, u64, u128), Option<String>>> =
            std::cell::RefCell::new(hashbrown::HashMap::new());
    }
    if let Some(hit) = LABEL_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return hit;
    }
    let out = std::fs::read(&path)
        .ok()
        .and_then(|bytes| crate::package_label(&bytes));
    LABEL_CACHE.with(|c| c.borrow_mut().insert(key, out.clone()));
    out
}

fn system_service_name_for_class(desc: &str) -> Option<&'static str> {
    Some(match desc {
        "Landroid/app/ActivityManager;" => "activity",
        "Landroid/app/AlarmManager;" => "alarm",
        "Landroid/app/AppOpsManager;" => "appops",
        "Landroid/media/AudioManager;" => "audio",
        "Landroid/hardware/camera2/CameraManager;" => "camera",
        "Landroid/content/ClipboardManager;" => "clipboard",
        "Landroid/net/ConnectivityManager;" => "connectivity",
        "Landroid/app/admin/DevicePolicyManager;" => "device_policy",
        "Landroid/hardware/display/DisplayManager;" => "display",
        "Landroid/app/DownloadManager;" => "download",
        "Landroid/view/inputmethod/InputMethodManager;" => "input_method",
        "Landroid/app/job/JobScheduler;" => "jobscheduler",
        "Landroid/app/KeyguardManager;" => "keyguard",
        "Landroid/view/LayoutInflater;" => "layout_inflater",
        "Landroid/app/LocaleManager;" => "locale",
        "Landroid/location/LocationManager;" => "location",
        "Landroid/media/session/MediaSessionManager;" => "media_session",
        "Landroid/app/NotificationManager;" => "notification",
        "Landroid/content/pm/PackageManager;" => "package",
        "Landroid/os/PowerManager;" => "power",
        "Landroid/app/SearchManager;" => "search",
        "Landroid/hardware/SensorManager;" => "sensor",
        "Landroid/os/storage/StorageManager;" => "storage",
        "Landroid/telephony/TelephonyManager;" => "telephony",
        "Landroid/app/UiModeManager;" => "uimode",
        "Landroid/app/usage/UsageStatsManager;" => "usagestats",
        "Landroid/os/Vibrator;" => "vibrator",
        "Landroid/os/VibratorManager;" => "vibrator_manager",
        "Landroid/net/wifi/WifiManager;" => "wifi",
        "Landroid/view/WindowManager;" => "window",
        "Landroid/os/UserManager;" => "user",
        "Landroid/view/accessibility/AccessibilityManager;" => "accessibility",
        "Landroid/accounts/AccountManager;" => "account",
        "Landroid/nfc/NfcManager;" => "nfc",
        "Landroid/bluetooth/BluetoothManager;" => "bluetooth",
        "Landroid/app/role/RoleManager;" => "role",
        "Landroid/content/pm/ShortcutManager;" => "shortcut",
        "Landroid/view/textservice/TextServicesManager;" => "textservices",
        "Landroid/app/WallpaperManager;" => "wallpaper",
        _ => return None,
    })
}


/// `PackageItemInfo` family (ResolveInfo, *Info, AppWidgetProviderInfo)
/// — `loadLabel`/`loadIcon` over the pseudo fields `mint_info` fills.
fn item_info_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return Ok(None);
    };
    Ok(match name {
        // IME/service XML metadata: parsing service-declared resources
        // is out of scope; null is the contract-correct answer for
        // components without a metadata resource, and callers probe it.
        "loadXmlMetaData" => Some(Some(V::Ref(0))),
        "loadLabel" => {
            // The real application label from the installed APK's
            // manifest (`@android:label` → arsc string or literal) —
            // not the component's class name. The package travels as a
            // dotted string in P_COMPONENT, same walk `loadIcon` does.
            let pkg = {
                let mut found = None;
                let mut cur = Some(h);
                for _ in 0..4 {
                    let Some(ch) = cur else { break };
                    if let Some(V::Ref(s)) = pseudo_get(vm, ch, P_COMPONENT) {
                        if let Some(p) = vm.heap.str_val(s) {
                            if p.contains('.') {
                                found = Some(p.to_string());
                                break;
                            }
                        }
                    }
                    cur =
                        [P_APPINFO, P_META, P_TARGET as u64]
                            .iter()
                            .find_map(|k| match pseudo_get(vm, ch, *k) {
                                Some(V::Ref(x)) if x != 0 => Some(x),
                                _ => None,
                            });
                }
                found
            };
            if let Some(label) = pkg.and_then(|p| package_label_for_package(vm, &p)) {
                return Ok(Some(Some(jstr(vm, &label))));
            }
            // App label: the *Info's name (P_DATA), else its package —
            // chasing ResolveInfo→*Info and *Info→applicationInfo when
            // the receiver itself only carries links.
            let live = |v: Option<V>| v.filter(|v| matches!(v, V::Ref(x) if *x != 0));
            let via = |vh: u32, key: u32| live(pseudo_get(vm, vh, key));
            let v = via(h, P_DATA).or_else(|| via(h, P_COMPONENT)).or_else(|| {
                live(pseudo_get(vm, h, P_META)).and_then(|m| {
                    if let V::Ref(mh) = m {
                        live(pseudo_get(vm, mh, P_COMPONENT))
                    } else {
                        None
                    }
                })
            });
            let v = v
                .or_else(|| match live(pseudo_get(vm, h, P_TARGET)) {
                    Some(V::Ref(th)) => {
                        via(th, P_DATA)
                            .or_else(|| via(th, P_COMPONENT))
                            .or_else(|| {
                                live(pseudo_get(vm, th, P_META)).and_then(|m| {
                                    if let V::Ref(mh) = m {
                                        live(pseudo_get(vm, mh, P_COMPONENT))
                                    } else {
                                        None
                                    }
                                })
                            })
                    }
                    _ => None,
                })
                .unwrap_or_else(|| jstr(vm, "app"));
            Some(Some(v))
        }
        // Banners are a leanback/TV asset almost no phone app defines —
        // AOSP answers null when the manifest has no banner resource,
        // which is the correct rendering for every enumerated package here.
        "loadBanner" => Some(Some(V::Ref(0))),
        "loadIcon" | "loadUnbadgedIcon" => {
            // Real icon: decode the installed APK's application icon.
            // The package travels as P_COMPONENT (a package-like
            // dotted string) on the *Info itself or one hop through
            // P_META/P_TARGET — same linkage `loadLabel` walks.
            let pkg = {
                let mut found = None;
                let mut cur = Some(h);
                for _ in 0..4 {
                    let Some(ch) = cur else { break };
                    if let Some(V::Ref(s)) = pseudo_get(vm, ch, P_COMPONENT) {
                        if let Some(p) = vm.heap.str_val(s) {
                            if p.contains('.') {
                                found = Some(p.to_string());
                                break;
                            }
                        }
                    }
                    cur =
                        [P_APPINFO, P_META, P_TARGET as u64]
                            .iter()
                            .find_map(|k| match pseudo_get(vm, ch, *k) {
                                Some(V::Ref(x)) if x != 0 => Some(x),
                                _ => None,
                            });
                }
                found
            };
            match pkg.and_then(|p| super::vector::package_icon_drawable(vm, &p)) {
                Some(d) => Some(Some(d)),
                None => Some(Some(host(
                    vm,
                    "Landroid/graphics/drawable/Drawable;",
                    HostState::Empty,
                ))),
            }
        }
        "getLongVersionCode" => Some(Some(pseudo_get(vm, h, P_FLAGS).unwrap_or(V::I64(1)))),
        "isResourceOverlay" => {
            const PRIVATE_FLAG_IS_RESOURCE_OVERLAY: i32 = 1 << 28;
            let key = vm
                .field_index_of("Landroid/content/pm/ApplicationInfo;", "privateFlags")
                .map(|g| vm.canon_field(g));
            let flags = key
                .and_then(|k| match vm.heap.get(h) {
                    Some(Obj::Host { fields, .. } | Obj::Instance { fields, .. }) => {
                        fields.get(&k).copied()
                    }
                    _ => None,
                })
                .map(i32v)
                .unwrap_or(0);
            Some(Some(V::I32(
                ((flags & PRIVATE_FLAG_IS_RESOURCE_OVERLAY) != 0) as i32,
            )))
        }
        _ => None,
    })
}

#[allow(clippy::collapsible_match)]
fn html_text(input: &str) -> String {
    let mut out = String::new();
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            if chars.peek() == Some(&'!') {
                chars.next();
                if chars.peek() == Some(&'-') {
                    chars.next();
                    if chars.peek() == Some(&'-') {
                        chars.next();
                        let mut dashes = 0;
                        for c in chars.by_ref() {
                            if c == '-' {
                                dashes += 1;
                            } else if c == '>' && dashes >= 2 {
                                break;
                            } else {
                                dashes = 0;
                            }
                        }
                        continue;
                    }
                }
                for c in chars.by_ref() {
                    if c == '>' {
                        break;
                    }
                }
                continue;
            }
            let mut tag = String::new();
            let mut quote = None;
            for c in chars.by_ref() {
                if let Some(q) = quote {
                    if c == q {
                        quote = None;
                    }
                } else if c == '"' || c == '\'' {
                    quote = Some(c);
                } else if c == '>' {
                    break;
                } else {
                    tag.push(c.to_ascii_lowercase());
                }
            }
            let name = tag
                .trim_start_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches('/');
            match name {
                "br" => out.push('\n'),
                "p" | "div" | "li" | "ul" | "ol" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                }
                _ => {}
            }
            continue;
        }
        if c == '&' {
            let mut ent = String::new();
            let mut done = false;
            for c in chars.by_ref() {
                if c == ';' {
                    done = true;
                    break;
                }
                if !c.is_ascii_alphanumeric() && c != '#' {
                    ent.push(c);
                    break;
                }
                ent.push(c);
                if ent.len() > 12 {
                    break;
                }
            }
            if done {
                let decoded = match ent.as_str() {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some(' '),
                    _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                        u32::from_str_radix(&ent[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                    }
                    _ if ent.starts_with('#') => {
                        ent[1..].parse::<u32>().ok().and_then(char::from_u32)
                    }
                    _ => None,
                };
                if let Some(c) = decoded {
                    out.push(c);
                    continue;
                }
                out.push('&');
                out.push_str(&ent);
                out.push(';');
            } else {
                out.push('&');
                out.push_str(&ent);
            }
            continue;
        }
        out.push(c);
    }
    out.split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}


fn path_size(path: &std::path::Path, depth: u8) -> u64 {
    if depth > 16 {
        return 0;
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .map(|e| path_size(&e.path(), depth + 1))
        .sum()
}

fn pm_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "getSystemAvailableFeatures" => {
            let names = [
                "android.hardware.touchscreen",
                "android.hardware.touchscreen.multitouch",
                "android.hardware.wifi",
            ];
            let vals = names
                .iter()
                .map(|name| {
                    let fv = host(vm, "Landroid/content/pm/FeatureInfo;", HostState::Empty);
                    if let V::Ref(h) = fv {
                        let name_v = jstr(vm, name);
                        pseudo_set(vm, h, P_DATA, name_v);
                    }
                    fv
                })
                .collect();
            Some(Some(arr(vm, "Landroid/content/pm/FeatureInfo;", vals)))
        }
        "getPackageInfo" => {
            if crate::dbg_flag("OVELO_PKGDBG") {
                eprintln!("[pkgdbg] getPackageInfo args={args:?} guest={:?} installed={:?}", vm.guest_package, vm.installed_apk_paths.keys().collect::<Vec<_>>());
            }
            // Unknown package names must throw NameNotFoundException —
            // callers like fossify's isPackageInstalled probe sibling
            // apps this way and branch on the catch.
            let want = args.iter().skip(1).find_map(|a| sv(vm, *a));
            let mine = vm.guest_package.clone().unwrap_or_default();
            if let Some(w) = want.as_deref() {
                if w != mine
                    && !vm.installed_apk_paths.contains_key(w)
                    && !w.starts_with("android")
                    && !w.starts_with("com.android")
                {
                    return Err(vm.throw_builtin(
                        "Landroid/content/pm/PackageManager$NameNotFoundException;",
                        w,
                    ));
                }
            }
            let pkg = want
                .clone()
                .or(vm.guest_package.clone())
                .unwrap_or_else(|| "app".into());
            let out = mint_package_info(vm, &pkg);
            if crate::dbg_flag("OVELO_PKGDBG") {
                eprintln!("[pkgdbg] getPackageInfo pkg={pkg} -> {out:?}");
            }
            Some(Some(out))
        }
        "getApplicationInfo" => {
            let want = args.iter().skip(1).find_map(|a| sv(vm, *a));
            let mine = vm.guest_package.clone().unwrap_or_default();
            if let Some(w) = want.as_deref() {
                if w != mine
                    && !vm.installed_apk_paths.contains_key(w)
                    && !w.starts_with("android")
                    && !w.starts_with("com.android")
                {
                    return Err(vm.throw_builtin(
                        "Landroid/content/pm/PackageManager$NameNotFoundException;",
                        w,
                    ));
                }
            }
            let pkg = want
                .clone()
                .or(vm.guest_package.clone())
                .unwrap_or_else(|| "app".into());
            Some(Some(app_info_for_package(vm, &pkg)))
        }
        "getPackageSizeInfo" => {
            let pkg = args.iter().skip(1).find_map(|a| sv(vm, *a)).unwrap_or_default();
            let observer = args
                .iter()
                .skip(1)
                .find_map(|a| match a {
                    V::Ref(h) if *h != 0 => Some(*h),
                    _ => None,
                })
                .unwrap_or(0);
            let stats = host(vm, "Landroid/content/pm/PackageStats;", HostState::Empty);
            if let V::Ref(sh) = stats {
                let pv = jstr(vm, &pkg);
                pseudo_set(vm, sh, P_COMPONENT, pv);
                let code = vm
                    .installed_apk_paths
                    .get(&pkg)
                    .and_then(|p| std::fs::metadata(p).ok())
                    .map(|m| m.len())
                    .unwrap_or(0);
                let (data, cache) = if vm.guest_package.as_deref() == Some(pkg.as_str()) {
                    let base = vm.guest_root.parent().map(|p| p.to_path_buf());
                    (
                        base.as_ref().map(|p| path_size(&p.join("files"), 0)).unwrap_or(0),
                        base.as_ref().map(|p| path_size(&p.join("cache"), 0)).unwrap_or(0),
                    )
                } else {
                    (0, 0)
                };
                pseudo_set(vm, sh, P_STATS_CODE_SIZE, V::I64(code as i64));
                pseudo_set(vm, sh, P_STATS_DATA_SIZE, V::I64(data as i64));
                pseudo_set(vm, sh, P_STATS_CACHE_SIZE, V::I64(cache as i64));
                pseudo_set(vm, sh, P_STATS_EXTERNAL_CODE_SIZE, V::I64(0));
                pseudo_set(vm, sh, P_STATS_EXTERNAL_DATA_SIZE, V::I64(0));
                pseudo_set(vm, sh, P_STATS_EXTERNAL_CACHE_SIZE, V::I64(0));
                pseudo_set(vm, sh, P_STATS_EXTERNAL_MEDIA_SIZE, V::I64(0));
                pseudo_set(vm, sh, P_STATS_EXTERNAL_OBB_SIZE, V::I64(0));
            }
            if observer != 0 {
                let _ = vm.call_virtual(observer, "onGetStatsCompleted", &[stats, V::I32(1)]);
            }
            Some(None)
        }
        "getActivityInfo"
        | "getServiceInfo"
        | "getReceiverInfo"
        | "getProviderInfo"
        | "resolveActivity"
        | "resolveService"
        | "resolveContentProvider"
        | "getInstallerPackageName"
        | "getLaunchIntentForPackage"
        | "getLeanbackLaunchIntentForPackage"
        | "getDrawable"
        | "getActivityIcon"
        | "getApplicationIcon"
        | "getDefaultActivityIcon"
        | "getActivityBanner"
        | "getApplicationBanner"
        | "getApplicationLabel"
        | "getPermissionGroupInfo"
        | "getPermissionInfo"
        | "getPackageArchiveInfo"
        | "getResourcesForActivity"
        | "getResourcesForApplication"
        | "getText"
        | "getXml"
        | "getSystemSharedLibraryNames"
        | "getChangedPackages"
        | "getSharedLibraries"
        | "getInstantAppCookie"
        | "getSuspendedPackageAppExtras"
        | "getUnbadgedIcon"
        | "getUserBadgedIcon"
        | "getUserBadgedLabel"
        | "getUserBadgedDrawableForDensity"
        | "getPackagesForUid"
        | "getNameForUid"
        | "getSyntheticAppDetailsActivityEnabled"
        | "queryIntentActivities"
        | "queryIntentActivityOptions"
        | "queryIntentServices"
        | "queryIntentContentProviders"
        | "queryBroadcastReceivers"
        | "getInstalledPackages"
        | "getInstalledApplications"
        | "getPackagesHoldingPermissions"
        | "checkPermission"
        | "checkSignatures"
        | "hasSystemFeature"
        | "isInstantApp"
        | "isPackageSuspended"
        | "canRequestPackageInstalls"
        | "hasSigningCertificate"
        | "addPermission"
        | "addPermissionAsync"
        | "removePermission"
        | "clearPackagePreferredActivities"
        | "addPackageToPreferred"
        | "removePackageFromPreferred"
        | "getPreferredPackages"
        | "getPreferredActivities"
        | "setComponentEnabledSetting"
        | "getComponentEnabledSetting"
        | "setApplicationEnabledSetting"
        | "getApplicationEnabledSetting"
        | "isSafeMode"
        | "getPackageInstaller"
        | "extendVerificationTimeout"
        | "verifyPendingInstall"
        | "setInstallerPackageName"
        | "updateInstantAppCookie"
        | "clearInstantAppCookie"
        | "getModuleInfo"
        | "getInstallReason"
        | "getInstallSourceInfo" => match name {
            "getActivityInfo" => Some(Some(host(
                vm,
                "Landroid/content/pm/ActivityInfo;",
                HostState::Empty,
            ))),
            "getServiceInfo" => {
                // Component-aware: CameraX reads the camera2 config
                // provider class from the MetadataHolderService meta-data
                // bundle — a bare object has no metaData and discovery
                // dies with "not configured properly".
                let h = match host(vm, "Landroid/content/pm/ServiceInfo;", HostState::Empty) {
                    V::Ref(h) => h,
                    _ => unreachable!(),
                };
                let pkg = vm.guest_package.clone().unwrap_or_else(|| "app".into());
                let pkg_v = jstr(vm, &pkg);
                pseudo_set(vm, h, P_COMPONENT, pkg_v);
                let dotted = component_class_key(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                    .map(|d| {
                        d.trim_start_matches('L')
                            .trim_end_matches(';')
                            .replace('/', ".")
                    })
                    .unwrap_or_default();
                let name_v = jstr(vm, &dotted);
                pseudo_set(vm, h, P_DATA, name_v);
                let bundle = meta_bundle(vm, &dotted);
                pseudo_set(vm, h, P_METABUNDLE, bundle);
                Some(Some(V::Ref(h)))
            }
            "getReceiverInfo" => Some(Some(host(
                vm,
                "Landroid/content/pm/ActivityInfo;",
                HostState::Empty,
            ))),
            "getProviderInfo" => Some(Some(host(
                vm,
                "Landroid/content/pm/ProviderInfo;",
                HostState::Empty,
            ))),
            "getLaunchIntentForPackage" | "getLeanbackLaunchIntentForPackage" => {
                // Launchers resolve installed packages to an Intent
                // carrying a ComponentName; unknown package → null.
                let want = args
                    .iter()
                    .skip(1)
                    .find_map(|a| sv(vm, *a))
                    .unwrap_or_default();
                match vm.installed_launchers.iter().find(|(p, _)| *p == want) {
                    Some((pkg, act)) => {
                        let act = act.clone();
                        let pkg = pkg.clone();
                        let cn = host(vm, "Landroid/content/ComponentName;", HostState::Empty);
                        if let V::Ref(ch) = cn {
                            let av = jstr(vm, &act);
                            let pv = jstr(vm, &pkg);
                            pseudo_set(vm, ch, P_DATA, av);
                            pseudo_set(vm, ch, P_COMPONENT, pv);
                        }
                        let ih = host(vm, "Landroid/content/Intent;", HostState::Map(vec![]));
                        if let V::Ref(ih2) = ih {
                            pseudo_set(vm, ih2, P_COMPONENT, cn);
                        }
                        Some(Some(ih))
                    }
                    None => Some(Some(V::Ref(0))),
                }
            }
            "getApplicationIcon" => {
                let pkg = args.iter().skip(1).find_map(|a| sv(vm, *a));
                match pkg.and_then(|p| super::vector::package_icon_drawable(vm, &p)) {
                    Some(d) => Some(Some(d)),
                    None => Some(Some(V::Ref(0))),
                }
            }
            "getPackagesForUid" => {
                let pkg = vm.guest_package.clone().unwrap_or_default();
                let pv = jstr(vm, &pkg);
                Some(Some(vm.alloc_array("Ljava/lang/String;", vec![pv])))
            }
            "getNameForUid" => {
                let pkg = vm.guest_package.clone().unwrap_or_default();
                Some(Some(jstr(vm, &pkg)))
            }
            "getResourcesForActivity" | "getResourcesForApplication" => {
                let pkg = args.iter().skip(1).find_map(|a| sv(vm, *a)).unwrap_or_default();
                let known = pkg == "android"
                    || pkg.starts_with("com.android.")
                    || vm.installed_apk_paths.contains_key(&pkg)
                    || vm.guest_package.as_deref() == Some(pkg.as_str());
                if known {
                    Some(Some(host(vm, "Landroid/content/res/Resources;", HostState::Empty)))
                } else {
                    Some(Some(V::Ref(0)))
                }
            }
            "getPermissionInfo" => {
                let perm = args.iter().skip(1).find_map(|a| sv(vm, *a)).unwrap_or_default();
                let dangerous = matches!(
                    perm.as_str(),
                    "android.permission.READ_CONTACTS"
                        | "android.permission.WRITE_CONTACTS"
                        | "android.permission.GET_ACCOUNTS"
                        | "android.permission.ACCESS_FINE_LOCATION"
                        | "android.permission.ACCESS_COARSE_LOCATION"
                        | "android.permission.RECORD_AUDIO"
                        | "android.permission.CAMERA"
                        | "android.permission.READ_EXTERNAL_STORAGE"
                        | "android.permission.WRITE_EXTERNAL_STORAGE"
                        | "android.permission.POST_NOTIFICATIONS"
                        | "android.permission.READ_CALENDAR"
                        | "android.permission.WRITE_CALENDAR"
                        | "android.permission.SEND_SMS"
                        | "android.permission.READ_SMS"
                        | "android.permission.CALL_PHONE"
                        | "android.permission.READ_PHONE_STATE"
                );
                let h = host(vm, "Landroid/content/pm/PermissionInfo;", HostState::Empty);
                if let V::Ref(ph) = h {
                    let nv = jstr(vm, &perm);
                    pseudo_set(vm, ph, P_DATA, nv);
                    pseudo_set(vm, ph, P_FLAGS, V::I32(dangerous as i32));
                }
                Some(Some(h))
            }
            "getInstallerPackageName"
            | "getDrawable"
            | "getActivityIcon"
            | "getDefaultActivityIcon"
            | "getActivityBanner"
            | "getApplicationBanner"
            | "getPermissionGroupInfo"
            | "getPackageArchiveInfo"
            | "getText"
            | "getXml"
            | "getSystemSharedLibraryNames"
            | "getChangedPackages"
            | "getSharedLibraries"
            | "getInstantAppCookie"
            | "getSuspendedPackageAppExtras"
            | "getUnbadgedIcon"
            | "getUserBadgedIcon"
            | "getUserBadgedLabel"
            | "getUserBadgedDrawableForDensity"
            | "resolveActivity"
            | "resolveService"
            | "resolveContentProvider"
            | "getModuleInfo"
            | "getInstallSourceInfo"
            | "getPackageInstaller" => {
                if name == "getPackageInstaller" {
                    // A real handle — install managers take
                    // `installer.getClass()`/`createSession` on it and
                    // an NPE here kills Hilt singleton construction.
                    Some(Some(host(
                        vm,
                        "Landroid/content/pm/PackageInstaller;",
                        HostState::Empty,
                    )))
                } else if name == "getApplicationLabel" {
                    Some(Some(jstr(vm, "app")))
                } else {
                    Some(Some(V::Ref(0)))
                }
            }
            "getApplicationLabel" => Some(Some(jstr(vm, "app"))),
            "getInstalledPackages" => {
                let vals = installed_package_names(vm)
                    .into_iter()
                    .map(|pkg| mint_package_info(vm, &pkg))
                    .collect();
                Some(Some(host(vm, "Ljava/util/List;", HostState::List(vals))))
            }
            "getInstalledApplications" => {
                let vals = installed_package_names(vm)
                    .into_iter()
                    .map(|pkg| app_info_for_package(vm, &pkg))
                    .collect();
                Some(Some(host(vm, "Ljava/util/List;", HostState::List(vals))))
            }
            "queryIntentActivities"
            | "queryIntentActivityOptions"
            | "queryIntentServices"
            | "queryIntentContentProviders"
            | "queryBroadcastReceivers"
            | "getPackagesHoldingPermissions"
            | "getPreferredPackages" => {
                Some(Some(host(vm, "Ljava/util/List;", HostState::List(vec![]))))
            }
            "checkPermission" | "checkSignatures" => {
                let g = perm_arg(vm, args)
                    .map(|p| vm.granted_permissions.contains(&p))
                    .unwrap_or(true);
                Some(Some(V::I32(if g { 0 } else { -1 })))
            }
            "hasSystemFeature" => {
                let feature = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
                let yes = matches!(
                    feature.as_str(),
                    "android.hardware.touchscreen"
                        | "android.hardware.touchscreen.multitouch"
                        | "android.hardware.wifi"
                );
                Some(Some(V::I32(yes as i32)))
            }
            "isInstantApp"
            | "isPackageSuspended"
            | "canRequestPackageInstalls"
            | "hasSigningCertificate"
            | "isSafeMode"
            | "getSyntheticAppDetailsActivityEnabled" => Some(Some(V::I32(0))),
            "getComponentEnabledSetting" | "getApplicationEnabledSetting" => Some(Some(V::I32(1))),
            "getPreferredActivities" | "getInstallReason" => Some(Some(V::I32(0))),
            _ => Some(None),
        },
        _ => None,
    })
}

fn format_resource_string(vm: &mut Vm, base: String, args: &[V], start: usize) -> String {
    if args.len() <= start {
        return base;
    }
    let rest = &args[start..];
    let flat: Vec<V> = match rest.first() {
        Some(V::Ref(h)) if rest.len() == 1 => match vm.heap.get(*h) {
            Some(Obj::Array { data, .. }) => data.clone(),
            _ => rest.to_vec(),
        },
        _ => rest.to_vec(),
    };
    io::simple_format(vm, &base, &flat)
}

fn resources_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let res_id = || -> u32 { i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32 };
    Ok(match name {
        "<init>" => {
            // Resources(AssetManager, DisplayMetrics, Configuration):
            // package contexts mint package-aware AssetManagers; keep the
            // package association on the Resources wrapper too so manifest
            // inspection resolves the target APK's string table.
            if let (Some(V::Ref(this)), Some(V::Ref(assets))) =
                (args.first().copied(), args.get(1).copied())
            {
                inherit_package(vm, assets, this);
                pseudo_set(vm, this, P_RESOURCES_ASSETS, V::Ref(assets));
            }
            Some(None)
        }
        "getString" | "getText" => Some(Some(
            match args
                .first()
                .and_then(|v| match v {
                    V::Ref(h) if *h != 0 => Some(*h),
                    _ => None,
                })
                .and_then(|h| resources_for_object(vm, h))
                .and_then(|r| r.string_of(res_id()).map(|s| s.to_string()))
            {
                Some(s) => {
                    let formatted = format_resource_string(vm, s, args, 2);
                    jstr(vm, &formatted)
                }
                None => jstr(vm, ""),
            },
        )),
        "getQuantityString" | "getQuantityText" => {
            let id = res_id();
            let qty = i64v(args.get(2).copied().unwrap_or(V::I32(0)));
            let res = resources_for_args(vm, args);
            let text = res
                .and_then(|r| r.plural_string(id, qty))
                .map(|v| {
                    v.string
                        .clone()
                        .or_else(|| {
                            if v.data_type == 0x03 || v.data_type == 0x01 {
                                // Inline string or a reference to
                                // another resource (`@string/…`).
                                res.and_then(|r| r.string_of(v.data).map(|s| s.to_string()))
                            } else {
                                Some(v.data.to_string())
                            }
                        })
                        .unwrap_or_default()
                })
                .unwrap_or_default();
            // Format only the 3-arg `getQuantityString(id, n, args...)`:
            // `getQuantityText` and the 2-arg form hand the caller a
            // template to format later — `%d`/`%s` must survive.
            if name == "getQuantityText" || args.len() < 4 {
                return Ok(Some(Some(jstr(vm, &text))));
            }
            let out = format_resource_string(vm, text, args, 3);
            Some(Some(jstr(vm, &out)))
        }
        "getStringArray" | "getTextArray" => {
            let res = resources_for_args(vm, args);
            let items = res.map(|r| r.array_items(res_id())).unwrap_or_default();
            let resolved: Vec<Option<String>> = items
                .iter()
                .map(|it| match it.data_type {
                    0x03 => it.string.clone(),
                    0x01 => res
                        .and_then(|r| r.string_of(it.data))
                        .map(|s| s.to_string()),
                    _ => None,
                })
                .collect();
            let vals: Vec<V> = resolved
                .iter()
                .map(|s| s.as_deref().map(|s| jstr(vm, s)).unwrap_or(V::Ref(0)))
                .collect();
            Some(Some(arr(vm, STRING, vals)))
        }
        "getIntArray" => {
            if crate::dbg_flag("OVELO_VIEWDBG") {
                let rid = res_id();
                let n = resources_for_args(vm, args)
                    .map(|r| r.array_items(rid).len())
                    .unwrap_or(0);
                let name = resources_for_args(vm, args)
                    .and_then(|r| r.resource_name(rid))
                    .unwrap_or_default();
                eprintln!("[viewdbg] getIntArray rid={rid:#x} name={name:?} items={n}");
            }
            let vals: Vec<V> = resources_for_args(vm, args)
                .map(|r| {
                    let items = r.array_items(res_id());
                    if items.is_empty() {
                        // A plain value resource loads as a 1-element TypedArray.
                        return r
                            .entry_value(res_id())
                            .map(|e| vec![V::I32(e.data as i32)])
                            .unwrap_or_default();
                    }
                    items
                        .iter()
                        .map(|it| match it.data_type {
                            0x01 => r
                                .entry_value(it.data)
                                .map(|e| V::I32(e.data as i32))
                                .unwrap_or(V::I32(0)),
                            _ => V::I32(it.data as i32),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(Some(arr(vm, "I", vals)))
        }
        "getBoolean" | "getInteger" => Some(Some(V::I32(
            resources_for_args(vm, args)
                .and_then(|r| r.entry_value(res_id()))
                .map(|v| v.data as i32)
                .unwrap_or(0),
        ))),
        "getColor" => {
            let id = res_id();
            let color = resolve_pkg_color(vm, args, id).unwrap_or_else(|| resolve_color_id(vm, id));
            Some(Some(V::I32(color as i32)))
        }
        "getDimension" | "getFraction" => Some(Some(V::F32(
            resources_for_args(vm, args)
                .and_then(|r| r.dimen(res_id()))
                .unwrap_or(0.0),
        ))),
        // Java rounds for PixelSize ((int)(f + 0.5f)) but truncates
        // for PixelOffset — padding/etc sized with rounding land one
        // pixel off when both truncate.
        "getDimensionPixelSize" => Some(Some(V::I32(
            resources_for_args(vm, args)
                .and_then(|r| r.dimen(res_id()))
                .map(|f| (f + 0.5) as i32)
                .unwrap_or(0),
        ))),
        "getDimensionPixelOffset" => Some(Some(V::I32(
            resources_for_args(vm, args)
                .and_then(|r| r.dimen(res_id()))
                .map(|f| f as i32)
                .unwrap_or(0),
        ))),
        "getIdentifier" => {
            // (name, defType, defPackage): look the entry up by name —
            // needed for getIdentifier("drawer_layout", "id", pkg).
            let name_s = args.get(1).and_then(|a| sv(vm, *a)).unwrap_or_default();
            let def_type = args.get(2).and_then(|a| sv(vm, *a)).unwrap_or_default();
            let def_pkg = args.get(3).and_then(|a| sv(vm, *a)).unwrap_or_default();
            let hit = if def_pkg == "android" && def_type == "id" && name_s == "action_bar" {
                0x0102_0052
            } else {
                resources_for_args(vm, args)
                    .and_then(|r| {
                        // `id_by_name` covers only R.id-style entries —
                        // drawable/string lookups (what Glide's
                        // ResourceUriParser performs for android.resource
                        // URIs) must go through the type-qualified table.
                        if def_type.is_empty() {
                            r.id_named(&name_s)
                        } else {
                            r.typed_id_named(&name_s, &def_type)
                                .or_else(|| r.id_named(&name_s))
                        }
                    })
                    .unwrap_or(0)
            };
            Some(Some(V::I32(hit as i32)))
        }
        "getDrawable" | "getDrawableForDensity" => {
            // Rasterize the resource when it is an image (vector AXML or
            // PNG/JPEG): a BitmapDrawable host whose bitmap the renderer's
            // field walk finds. Otherwise AppCompat's ResourceManagerInternal
            // throws when the drawable is not a bundled VectorDrawableCompat
            // AND its class is literally
            // `android.graphics.drawable.VectorDrawable` ("configure your
            // build for VectorDrawableCompat") — hand back a guest
            // VectorDrawableCompat so the instanceof check passes, or a
            // plain Drawable host for anything else.
            let res_id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
            // The receiver Resources object carries its package tag —
            // resolve through that table, not always the guest's.
            let pkg = match args.first() {
                Some(V::Ref(h)) => pseudo_package(vm, *h),
                _ => None,
            };
            let d = if res_id > 0
                && super::vector::rctx_pkg(vm, pkg.as_deref())
                    .and_then(|r| super::vector::drawable_bitmap(r, res_id))
                    .is_some()
            {
                super::vector::framework_drawable_for_res_pkg(vm, res_id, pkg.as_deref())
            } else {
                // Not a rasterizable bitmap/vector: `<ripple>`/`<selector>`/
                // `<shape>`/… drawables land here. `drawable_for_res` types
                // the host by the XML root element — minting a
                // VectorDrawableCompat regardless made typed casts like
                // `(RippleDrawable) getDrawable(ripple_res)` throw.
                super::vector::drawable_for_res_pkg(vm, res_id, pkg.as_deref())
            };
            Some(Some(d))
        }
        "getColorStateList" => {
            // A color resource is often a selector XML. Until stateful
            // resolution exists, carry its default/flat color in the
            // slot so getDefaultColor does not collapse text to black.
            let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
            let color = resolve_pkg_color(vm, args, id)
                .unwrap_or_else(|| resolve_color_id(vm, id)) as i32;
            Some(Some(host(
                vm,
                "Landroid/content/res/ColorStateList;",
                HostState::Slot(V::I32(color)),
            )))
        }
        "getFont" => Some(Some(host(
            vm,
            "Landroid/graphics/Typeface;",
            HostState::Empty,
        ))),
        "getLayout"
        | "obtainTypedArray"
        | "obtainAttributes"
        | "getXml"
        | "getRawResource"
        | "openRawResource"
        | "openRawResourceFd"
        | "getValue"
        | "getValueForDensity"
        | "getResourceName"
        | "getResourcePackageName"
        | "getResourceTypeName"
        | "getResourceEntryName"
        | "getDisplayMetrics"
        | "getConfiguration"
        | "getAssets"
        | "getSystem"
        | "newTheme"
        | "getMovie" => match name {
            "getLayout" => {
                let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
                let doc = resources_for_args(vm, args).and_then(|r| r.document(id));
                Some(Some(xml::parser_or_throw(vm, id, doc)?))
            }
            "openRawResourceFd" => {
                let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
                let res = resources_for_args(vm, args);
                let bytes = res
                    .and_then(|r| r.file_path(id).map(str::to_string))
                    .and_then(|p| res.and_then(|r| r.read(&p)));
                Some(Some(match bytes {
                    Some(b) => {
                        let h = vm.alloc_host(
                            "Landroid/content/res/AssetFileDescriptor;",
                            HostState::Bytes(std::rc::Rc::new(b), 0),
                        );
                        V::Ref(h)
                    }
                    None => V::Ref(0),
                }))
            }
            "openRawResource" | "getRawResource" => {
                let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
                let res = resources_for_args(vm, args);
                let bytes = res
                    .and_then(|r| r.file_path(id).map(str::to_string))
                    .and_then(|p| res.and_then(|r| r.read(&p)));
                if crate::dbg_flag("OVELO_ASSETDBG") {
                    let path = res.and_then(|r| r.file_path(id).map(str::to_string));
                    eprintln!(
                        "[assetdbg] {name} id={id:#x} path={path:?} bytes={}",
                        bytes.as_ref().map(|b| b.len()).unwrap_or(0)
                    );
                }
                Some(Some(match bytes {
                    Some(b) => {
                        let h = vm.alloc_host(
                            "Ljava/io/ByteArrayInputStream;",
                            HostState::Bytes(std::rc::Rc::new(b), 0),
                        );
                        V::Ref(h)
                    }
                    None => V::Ref(0),
                }))
            }
            "getDisplayMetrics" => {
                let res = match args.first() {
                    Some(V::Ref(h)) if *h != 0 => *h,
                    _ => 0,
                };
                if let Some(cached) = resources_cached(vm, res, P_RESOURCES_DISPLAY_METRICS) {
                    Some(Some(cached))
                } else {
                    let metrics = host(vm, "Landroid/util/DisplayMetrics;", HostState::Empty);
                    resources_cache(vm, res, P_RESOURCES_DISPLAY_METRICS, metrics);
                    Some(Some(metrics))
                }
            }
            "getConfiguration" => {
                let res = match args.first() {
                    Some(V::Ref(h)) if *h != 0 => *h,
                    _ => 0,
                };
                if let Some(cached) = resources_cached(vm, res, P_RESOURCES_CONFIGURATION) {
                    return Ok(Some(Some(cached)));
                }
                let h = host(vm, "Landroid/content/res/Configuration;", HostState::Empty);
                if let V::Ref(hh) = h {
                    // `uiMode` night bit: apps gate text/icon colors on
                    // `isSystemInDarkMode` — derive it from the theme's
                    // resolved surface color so fossify's dark themes
                    // get light text instead of black-on-dark.
                    let lum = crate::theme_color_named(vm, "colorSurface")
                        .or_else(|| crate::theme_color_named(vm, "colorBackground"))
                        .map(|argb| {
                            let (r, g, b) = ((argb >> 16) as u8, (argb >> 8) as u8, argb as u8);
                            (299 * r as u32 + 587 * g as u32 + 114 * b as u32) as f32 / 255_000.0
                        });
                    let night = if crate::day_mode() {
                        false
                    } else {
                        match lum {
                            Some(l) => l < 0.5,
                            None => true, // no resolvable theme: default dark
                        }
                    };
                    // UI_MODE_TYPE_NORMAL | NIGHT_YES/NIGHT_NO
                    let ui_mode = 1 | if night { 0x20 } else { 0x10 };
                    if let Some(fidx) = vm
                        .field_index_of("Landroid/content/res/Configuration;", "uiMode")
                        .map(|g| vm.canon_field(g))
                    {
                        pseudo_set(vm, hh, fidx, V::I32(ui_mode));
                    }
                    pseudo_set(vm, hh, crate::P_META, V::I32(ui_mode));
                    // Pre-API24 callers read the public `locale` field
                    // directly. Mint the same en-US Locale object that
                    // `getLocales().get(0)` would produce.
                    let locale = host(vm, "Ljava/util/Locale;", HostState::StrBuf("en-US".into()));
                    if let Some(fidx) = vm
                        .field_index_of("Landroid/content/res/Configuration;", "locale")
                        .map(|g| vm.canon_field(g))
                    {
                        pseudo_set(vm, hh, fidx, locale);
                    }
                    pseudo_set(vm, hh, P_DATA, locale);
                }
                resources_cache(vm, res, P_RESOURCES_CONFIGURATION, h);
                Some(Some(h))
            }
            "getAssets" => {
                let res = match args.first() {
                    Some(V::Ref(h)) if *h != 0 => *h,
                    _ => 0,
                };
                Some(Some(resources_assets(vm, res)))
            }
            "getSystem" | "newTheme" => Some(Some(host(
                vm,
                "Landroid/content/res/Resources;",
                HostState::Empty,
            ))),
            "obtainTypedArray" => {
                let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
                let vals: Vec<V> = resources_for_args(vm, args)
                    .map(|r| r.array_items(id))
                    .unwrap_or_default()
                    .iter()
                    .map(|ev| view::entry_v(vm, ev))
                    .collect();
                let items = arr(vm, "Ljava/lang/Object;", vals);
                let h = vm.alloc_host("Landroid/content/res/TypedArray;", HostState::Empty);
                pseudo_set(vm, h, view::P_TA_ITEMS, items);
                if let Some(V::Ref(res)) = args.first() {
                    inherit_package(vm, *res, h);
                }
                Some(Some(V::Ref(h)))
            }
            "obtainAttributes" => {
                let ta = view::typed_array(vm, args);
                if let V::Ref(h) = ta {
                    pseudo_set(vm, h, view::P_TA_XML_ONLY, V::I32(1));
                    if let Some(V::Ref(res)) = args.first() {
                        inherit_package(vm, *res, h);
                    }
                }
                Some(Some(ta))
            }
            "getResourceName" => {
                // AOSP throws NotFoundException for ids that don't resolve —
                // callers probe candidate ids in retry loops that only
                // terminate when the lookup throws (androidx appcompat's
                // collision-free id allocation spins forever otherwise).
                match resources_for_args(vm, args)
                    .and_then(|r| {
                        r.resource_name(i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32)
                    }) {
                    Some(n) => Some(Some(jstr(vm, &n))),
                    None => {
                        return Err(vm.throw_builtin(
                            "Landroid/content/res/Resources$NotFoundException;",
                            "resource id not found",
                        ))
                    }
                }
            }
            "getResourceEntryName" => {
                let n = resources_for_args(vm, args)
                    .and_then(|r| {
                        r.entry_name(i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32)
                    })
                    .map(str::to_string);
                if crate::dbg_flag("OVELO_VIEWDBG") {
                    eprintln!("[viewdbg] getResourceEntryName({:?}) -> {n:?}", args.get(1));
                }
                match n {
                    Some(n) => Some(Some(jstr(vm, &n))),
                    None => {
                        return Err(vm.throw_builtin(
                            "Landroid/content/res/Resources$NotFoundException;",
                            "resource id not found",
                        ))
                    }
                }
            }
            "getResourceTypeName" => {
                let n = resources_for_args(vm, args)
                    .and_then(|r| {
                        r.type_name(i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32)
                    })
                    .map(str::to_string);
                match n {
                    Some(n) => Some(Some(jstr(vm, &n))),
                    None => {
                        return Err(vm.throw_builtin(
                            "Landroid/content/res/Resources$NotFoundException;",
                            "resource id not found",
                        ))
                    }
                }
            }
            "getResourcePackageName" => {
                let n = resources_for_args(vm, args)
                    .and_then(|r| r.package_name())
                    .map(str::to_string);
                Some(Some(jstr(vm, n.as_deref().unwrap_or(""))))
            }
            "getXml" => {
                let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
                let doc = resources_for_args(vm, args).and_then(|r| r.document(id));
                Some(Some(xml::parser_or_throw(vm, id, doc)?))
            }
            "getValue" | "getValueForDensity" => {
                // Fill the caller's TypedValue from the arsc entry —
                // callers (ColorStateListInflaterCompat, …) branch on
                // `tv.type`, so an unfilled value misroutes them.
                let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
                // getValueForDensity(id, density, outValue, resolveRefs)
                // has an extra density arg before the out TypedValue.
                let tv_idx = if name == "getValueForDensity" { 3 } else { 2 };
                if let Some(tv) = args.get(tv_idx).copied() {
                    if let Some(ev) = resources_for_args(vm, args)
                        .and_then(|r| r.entry_value(id))
                        .cloned()
                    {
                        fill_typed_value_ev(vm, tv, &ev, id);
                    } else if (0x0101_0000..0x0102_0000).contains(&id) {
                        // A framework ATTR id leaking into resource
                        // resolution: androidx theme-attr resolution in
                        // dex space can hand the raw attr id downstream
                        // (textColorPrimary et al.), where real Android
                        // would have produced the themed value. Resolving
                        // it here keeps ColorStateListInflaterCompat on
                        // the color branch instead of crashing into
                        // getXml's NotFoundException.
                        if let Some(color) = crate::theme_color_apk(vm, id)
                            .or_else(|| crate::theme_color(vm, id))
                        {
                            fill_typed_value_ev(
                                vm,
                                tv,
                                &ovelo_apk::arsc::EntryValue {
                                    data_type: 0x1c,
                                    data: color,
                                    string: None,
                                },
                                id,
                            );
                        }
                    } else if vm
                        .apk_res
                        .as_ref()
                        .and_then(|r| r.type_name(id).map(|t| t == "attr"))
                        .unwrap_or(false)
                    {
                        // App-namespace attr ids (?attr/colorError et al.)
                        // leak downstream exactly like framework attrs —
                        // material's bottom-nav tint chain hands them to
                        // ResourcesCompat, where the unfilled TypedValue
                        // crashes into getXml's NotFoundException. Same
                        // rescue as the framework range above, keyed on
                        // the arsc type lookup rather than a hardcoded
                        // range since app type ids vary per package.
                        if let Some(color) = crate::theme_color_apk(vm, id)
                            .or_else(|| crate::theme_color(vm, id))
                        {
                            fill_typed_value_ev(
                                vm,
                                tv,
                                &ovelo_apk::arsc::EntryValue {
                                    data_type: 0x1c,
                                    data: color,
                                    string: None,
                                },
                                id,
                            );
                        }
                    } else if let Some(color) = crate::res::framework_color(id) {
                        // android.R.color entries live in the framework
                        // table, not the APK arsc. ResourcesCompat still
                        // expects getValue to report them as colors; an
                        // unfilled TypedValue makes it parse the id as XML
                        // and eventually return no ColorStateList.
                        fill_typed_value_ev(
                            vm,
                            tv,
                            &ovelo_apk::arsc::EntryValue {
                                data_type: 0x1c,
                                data: color,
                                string: None,
                            },
                            id,
                        );
                    }
                }
                Some(None)
            }
            _ => Some(Some(V::Ref(0))),
        },
        "updateConfiguration"
        | "flushLayoutCache"
        | "finishPreloading"
        | "clearCachesForUntrustedConfigs"
        | "registerResourcePaths"
        | "getCompatibilityInfo"
        | "getCompatibilityInfo0" => Some(None),
        "getQuantityText0" => Some(Some(V::Ref(0))),
        _ => None,
    })
}

extern "C" {
    #[link_name = "pipe"]
    fn libc_pipe(fds: *mut i32) -> i32;
    #[link_name = "socketpair"]
    fn libc_socketpair(domain: i32, typ: i32, protocol: i32, fds: *mut i32) -> i32;
    fn poll(fds: *mut c_void, nfds: u32, timeout: i32) -> i32;
    fn read(fd: i32, buf: *mut c_void, n: usize) -> isize;
    fn write(fd: i32, buf: *const c_void, n: usize) -> isize;
    fn close(fd: i32) -> i32;
    #[link_name = "lseek"]
    fn libc_lseek(fd: i32, offset: i64, whence: i32) -> i64;
}

#[repr(C)]
struct OsPollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

const OS_POLLIN: i16 = 0x0001;
const OS_POLLHUP: i16 = 0x0010;

/// Resolve the heap key for a named instance field: dex-resolved when
/// the class is dex-defined, otherwise the stable JNI-named slot that
/// native writers use for framework classes the dex never references
/// (`StructPollfd.fd`, `FileDescriptor.descriptor`, ...). App-side
/// iget/iput and JNI writers share that slot, so host readers must too.
fn guest_field_key(vm: &Vm, cls: &str, name: &str) -> Option<u64> {
    if let Some(g) = vm.field_index_of(cls, name) {
        return Some(vm.canon_field(g));
    }
    vm.jni_named_fields
        .iter()
        .position(|(o, n, _)| o == cls && n == name)
        .map(|idx| crate::jni::GX_NAMED | idx as u64)
}

/// Read a reference-valued instance field of a guest object by name.
fn guest_field_ref(vm: &mut Vm, h: u32, name: &str) -> Option<V> {
    let cls = class_of(vm, V::Ref(h));
    let f = guest_field_key(vm, &cls, name)?;
    match vm.heap.get(h) {
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
            fields.get(&f).copied()
        }
        _ => None,
    }
}

/// Read an int-valued instance field of a guest object by name.
fn guest_ifield(vm: &mut Vm, h: u32, name: &str) -> Option<i32> {
    let cls = class_of(vm, V::Ref(h));
    let f = guest_field_key(vm, &cls, name)?;
    match vm.heap.get(h) {
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
            fields.get(&f).map(|v| i32v(*v))
        }
        _ => None,
    }
}

/// Write an int-valued instance field of a guest object by name.
fn set_guest_ifield(vm: &mut Vm, h: u32, name: &str, v: V) {
    let cls = class_of(vm, V::Ref(h));
    if let Some(f) = guest_field_key(vm, &cls, name) {
        match vm.heap.get_mut(h) {
            Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                fields.insert(f, v);
            }
            _ => {}
        }
    }
}

/// Extract the integer host fd from a FileDescriptor-ish argument:
/// guest objects carry a dex `fd` int field; host carriers keep it in
/// a pseudo slot. Returns -1 when no real fd is recoverable.
fn os_fd_of(vm: &mut Vm, v: Option<V>) -> i32 {
    let Some(V::Ref(h)) = v else { return -1 };
    if h == 0 {
        return -1;
    }
    // The descriptor int is written either by guest bytecode against a
    // dex field reference or purely inside JNI syscall libs under the
    // stable JNI-named slot — try both names on the object's own class.
    let cls = class_of(vm, V::Ref(h));
    for name in ["fd", "descriptor"] {
        if let Some(f) = guest_field_key(vm, &cls, name) {
            match vm.heap.get(h) {
                Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                    if let Some(v) = fields.get(&f) {
                        return i32v(*v);
                    }
                }
                _ => {}
            }
        }
    }
    pseudo_get(vm, h, P_META).map(i32v).unwrap_or(-1)
}

/// Fill a TypedValue host's guest-visible fields (`type`, `string`,
/// `data`, `resourceId`) from a resolved TypedArray value — the write
/// goes through the dex field index so `iget` reads it back.
fn fill_typed_value(vm: &mut Vm, tv: V, v: V) {
    let V::Ref(h) = tv else {
        return;
    };
    // A @string/ reference resolves eagerly — preference defaults and
    // titles read `.string`; other refs keep type/resourceId/data.
    let (ty, string, data, res_id) = match v {
        V::I32(id) if (id as u32) >> 24 == 0x7f || (id as u32) >> 24 == 0x01 => {
            match vm
                .apk_res
                .as_ref()
                .and_then(|r| r.string_of(id as u32).map(|s| s.to_string()))
            {
                Some(s) => (0x03, jstr(vm, &s), id, id as u32),
                None => (0x01, V::Ref(0), id, id as u32),
            }
        }
        V::I32(i) => (0x10, V::Ref(0), i, 0),
        V::I64(i) => (0x10, V::Ref(0), i as i32, 0),
        V::F32(f) => (0x04, V::Ref(0), f.to_bits() as i32, 0),
        V::F64(f) => (0x04, V::Ref(0), (f as f32).to_bits() as i32, 0),
        s @ V::Ref(_) => (0x03, s, 0, 0),
    };
    for (name, val) in [
        ("type", V::I32(ty)),
        ("string", string),
        ("data", V::I32(data)),
        ("resourceId", V::I32(res_id as i32)),
    ] {
        if let Some(f) = vm
            .field_index_of("Landroid/util/TypedValue;", name)
            .map(|g| vm.canon_field(g))
        {
            if let Some(m) = fields_mut(vm, h) {
                m.insert(f, val);
            }
        }
    }
}

/// Like `fill_typed_value` but from a raw arsc entry — the arsc
/// `data_type` numbering IS `android.util.TypedValue.TYPE_*`, so
/// boolean/dimension/color attrs keep their exact type and a
/// `TYPE_REFERENCE` keeps its resource id.
fn fill_typed_value_ev(vm: &mut Vm, tv: V, ev: &ovelo_apk::arsc::EntryValue, res_id: u32) {
    let V::Ref(h) = tv else {
        return;
    };
    let string = if ev.data_type == 0x03 {
        ev.string
            .as_deref()
            .map(|s| jstr(vm, s))
            .unwrap_or(V::Ref(0))
    } else {
        V::Ref(0)
    };
    let res_id = if ev.data_type == 0x01 {
        ev.data as i32
    } else {
        res_id as i32
    };
    for (name, val) in [
        ("type", V::I32(ev.data_type as i32)),
        ("string", string),
        ("data", V::I32(ev.data as i32)),
        ("resourceId", V::I32(res_id)),
    ] {
        if let Some(f) = vm
            .field_index_of("Landroid/util/TypedValue;", name)
            .map(|g| vm.canon_field(g))
        {
            if let Some(m) = fields_mut(vm, h) {
                m.insert(f, val);
            }
        }
    }
}

fn res_misc(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match (class, name) {
        (
            "Landroid/content/res/Configuration;"
            | "Landroid/util/TypedValue;"
            | "Landroid/util/DisplayMetrics;",
            "<init>",
        ) => Some(None),
        // static getComplexUnit(int data): bits 4-7 hold the unit —
        // COMPLEX_UNIT_SHIFT/MASK per the platform constant layout.
        // Instance dimension read: the value the typed-value carries in
        // its data field, scaled is unnecessary — guests use this for
        // already-complex dimensions. Static applyDimension falls out of
        // the same densityless host metrics the inflater uses.
        ("Landroid/util/TypedValue;", "getDimension") => {
            let data = args
                .first()
                .copied()
                .and_then(|v| match v {
                    V::Ref(h) if h != 0 => {
                        let keys = vm.field_keys_named("data", "I");
                        match vm.heap.get(h) {
                            Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                                keys.iter().find_map(|(_, k)| fields.get(k).copied())
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                })
                .map(i32v)
                .unwrap_or(0);
            Some(Some(V::F32(crate::res::complex_to_float(data as u32))))
        }
        ("Landroid/util/TypedValue;", "getComplexUnit") => {
            let data = args.first().copied().map(i32v).unwrap_or(0);
            Some(Some(V::I32((data >> 4) & 0xf)))
        }
        ("Landroid/util/DisplayMetrics;", "scaledDensity") => Some(Some(V::F32(1.0))),
        ("Landroid/util/DisplayMetrics;", _) => None,
        // TypedArray.getResources — drawable/xml inflation paths pull the
        // owning Resources out of the array; one host serves all.
        ("Landroid/content/res/TypedArray;", "getResources") => Some(Some(host(
            vm,
            "Landroid/content/res/Resources;",
            HostState::Empty,
        ))),
        ("Landroid/content/res/TypedArray;", "recycle") => Some(None),
        ("Landroid/content/res/TypedArray;", "getString" | "getText") => {
            let found = ta_index(vm, args).and_then(|(h, i)| view::ta_lookup(vm, h, i));
            // A string attr may hold a @string/ reference — resolve it.
            let found = match found {
                Some(V::I32(id)) if (id as u32) >> 24 == 0x7f => vm
                    .apk_res
                    .as_ref()
                    .and_then(|r| r.string_of(id as u32).map(|s| s.to_string()))
                    .map(|s| jstr(vm, &s)),
                other => other,
            };
            Some(Some(
                found
                    .filter(|v| matches!(v, V::Ref(h) if *h != 0))
                    .unwrap_or_else(|| args.get(2).copied().unwrap_or(V::Ref(0))),
            ))
        }
        (
            "Landroid/content/res/TypedArray;",
            "getInt"
            | "getColor"
            | "getBoolean"
            | "getInteger"
            | "getResourceId"
            | "getDimensionPixelSize"
            | "getDimensionPixelOffset"
            | "getLayoutDimension",
        ) => {
            let def = args.get(2).copied().unwrap_or(V::I32(0));
            let found = ta_index(vm, args)
                .and_then(|(h, i)| view::ta_lookup(vm, h, i))
                .map(|v| match v {
                    // A @res/ reference: `getResourceId` wants the id
                    // itself; the numeric getters dereference the arsc
                    // entry value (int data or scaled px for dims).
                    // arsc type ids are 1-based, so a literal whose
                    // type byte is 0 (e.g. color 0x7f00_0000) is a
                    // value, not a reference.
                    V::I32(id) if (id as u32) >> 24 == 0x7f && (id as u32) >> 16 & 0xff != 0 => {
                        // `?attr/x` entries arrive as the attr's res id;
                        // the theme bind rewrites them to the real
                        // resource/value (AOSP resolveAttributeReference).
                        let (rid, entry) = match view::resolve_ta_id(vm, id as u32) {
                            Some((r, ev)) => (r, Some(ev)),
                            None => (
                                id as u32,
                                ta_index(vm, args)
                                    .map(|(h, _)| h)
                                    .and_then(|h| resources_for_object(vm, h))
                                    .and_then(|r| r.entry_value(id as u32).cloned()),
                            ),
                        };
                        if name == "getResourceId" {
                            V::I32(rid as i32)
                        } else {
                            match entry {
                                Some(v)
                                    if name.starts_with("getDimension")
                                        || name == "getLayoutDimension" =>
                                {
                                    V::I32(crate::res::typed_px(&v) as i32)
                                }
                                Some(v) => V::I32(v.data as i32),
                                None => V::I32(id),
                            }
                        }
                    }
                    V::I32(_) | V::I64(_) => V::I32(i64v(v) as i32),
                    V::F32(f) => V::I32(f as i32),
                    other => other,
                })
                .filter(|v| matches!(v, V::I32(_)));
            Some(Some(found.unwrap_or(def)))
        }
        ("Landroid/content/res/TypedArray;", "getFloat" | "getDimension") => {
            let def = args.get(2).copied().unwrap_or(V::F32(0.0));
            let found = ta_index(vm, args)
                .and_then(|(h, i)| view::ta_lookup(vm, h, i))
                .map(|v| match v {
                    // A @dimen/ reference resolves to its decoded px
                    // value (type byte nonzero — see getInt's guard).
                    V::I32(id) if (id as u32) >> 24 == 0x7f && (id as u32) >> 16 & 0xff != 0 => {
                        V::F32(
                            ta_index(vm, args)
                                .map(|(h, _)| h)
                                .and_then(|h| resources_for_object(vm, h))
                                .and_then(|r| r.dimen(id as u32))
                                .unwrap_or(id as f32),
                        )
                    }
                    other => V::F32(f64v(other) as f32),
                });
            Some(Some(found.unwrap_or(def)))
        }
        ("Landroid/content/res/TypedArray;", "getTextArray" | "getIntArray") => {
            // An @array/ reference decodes through the arsc item map.
            let items = ta_index(vm, args)
                .and_then(|(h, i)| view::ta_lookup(vm, h, i))
                .and_then(|v| match v {
                    V::I32(id) if (id as u32) >> 24 == 0x7f => Some(id as u32),
                    _ => None,
                })
                .and_then(|id| {
                    ta_index(vm, args)
                        .map(|(h, _)| h)
                        .and_then(|h| resources_for_object(vm, h))
                        .map(|r| r.array_items(id))
                })
                .unwrap_or_default();
            if items.is_empty() {
                return Ok(Some(Some(V::Ref(0))));
            }
            let vals: Vec<V> = if name == "getTextArray" {
                items
                    .iter()
                    .map(|v| match v.string.as_deref() {
                        Some(s) => jstr(vm, s),
                        // A string-array may hold @string/ references —
                        // chase them so callers see the resolved text,
                        // not a decimal res id.
                        None if v.data_type == 0x01 => {
                            let resolved = ta_index(vm, args)
                                .map(|(h, _)| h)
                                .and_then(|h| resources_for_object(vm, h))
                                .and_then(|r| r.string_of(v.data))
                                .map(|s| s.to_string());
                            jstr(vm, &resolved.unwrap_or_else(|| v.data.to_string()))
                        }
                        None => jstr(vm, &v.data.to_string()),
                    })
                    .collect()
            } else {
                items.iter().map(|v| V::I32(v.data as i32)).collect()
            };
            Some(Some(arr(vm, OBJ, vals)))
        }
        ("Landroid/content/res/TypedArray;", "getDrawable") => {
            // Drawable-typed styleable attrs resolve to a res id; render
            // vectors/bitmaps into a BitmapDrawable callers can draw.
            // `TintTypedArray` delegates to the wrapped TypedArray and
            // lands here too.
            let found = ta_index(vm, args).and_then(|(h, i)| view::ta_lookup(vm, h, i));
            let d = match found {
                Some(V::I32(res)) if res > 0 => {
                    let pkg =
                        ta_index(vm, args).and_then(|(h, _)| pseudo_package(vm, h));
                    super::vector::drawable_for_res_pkg(vm, res as u32, pkg.as_deref())
                }
                _ => {
                    // Framework drawable attrs (`selectableItemBackground`
                    // et al.) resolve through the platform theme, which
                    // the app's resources.arsc does not package. Surface
                    // a transparent stand-in rather than null — callers
                    // like `getDrawableByAttr` dereference the result.
                    let theme_scoped = ta_index(vm, args).is_some_and(|(h, _)| {
                        !matches!(pseudo_get(vm, h, view::P_TA_SET), Some(V::Ref(s)) if s != 0)
                    });
                    let attr = ta_index(vm, args)
                        .and_then(|(h, i)| view::ta_attrs(vm, h).get(i).copied())
                        .map(|a| a as u32);
                    let fastscroll = attr.and_then(|a| {
                        ta_index(vm, args)
                            .map(|(h, _)| h)
                            .and_then(|h| resources_for_object(vm, h))
                            .and_then(|r| r.attr_name(a).map(|n| n.starts_with("fastScroll")))
                    });
                    match attr {
                        Some(a) if theme_scoped && (0x0101_0000..0x0102_0000).contains(&a) => host(
                            vm,
                            "Landroid/graphics/drawable/ColorDrawable;",
                            HostState::Slot(V::I32(0)),
                        ),
                        // androidx `FastScroller` hard-throws when the
                        // thumb/track drawables are null, killing the
                        // whole RecyclerView inflation (AnkiDroid's deck
                        // list). Themed resolution of these attrs is not
                        // wired yet; a transparent stand-in keeps the
                        // inflation correct-by-construction — the scroller
                        // simply renders nothing.
                        _ if fastscroll == Some(true) => host(
                            vm,
                            // RecyclerView's constructor check-casts the
                            // fastScroll thumb/track drawables to
                            // StateListDrawable — a ColorDrawable stand-in
                            // threw and killed the whole inflation
                            // (AnkiDroid deck list never built).
                            "Landroid/graphics/drawable/StateListDrawable;",
                            HostState::Slot(V::I32(0)),
                        ),
                        _ => V::Ref(0),
                    }
                }
            };
            Some(Some(d))
        }
        ("Landroid/content/res/TypedArray;", "getColorStateList") => {
            // TypedArray styleable values carry the color/resource id.
            // Resolve selectors to their resting/default color in the
            // object slot; importantly a real 0x00000000 color remains
            // Some(0), distinguishable from an absent attribute.
            let csl = match ta_index(vm, args) {
                Some((h, i)) => {
                    if let Some(color) = typed_array_color(vm, h, i as i32) {
                        host(
                            vm,
                            "Landroid/content/res/ColorStateList;",
                            HostState::Slot(V::I32(color)),
                        )
                    } else {
                        match view::ta_lookup(vm, h, i) {
                            Some(V::I32(raw)) => {
                                // Runtime-map values have already lost
                                // their binary type; this range split is
                                // only the legacy fallback.
                                let u = raw as u32;
                                let color = if raw >= 0 && (0x0101_0000..0x0102_0000).contains(&u) {
                                    crate::theme_color(vm, u)
                                        .unwrap_or_else(|| resolve_color_id(vm, u))
                                        as i32
                                } else if raw >= 0
                                    && (u >= 0x7f00_0000 || (0x0106_0000..0x0107_0000).contains(&u))
                                {
                                    resource_or_attr_color(vm, u)
                                } else {
                                    raw
                                };
                                host(
                                    vm,
                                    "Landroid/content/res/ColorStateList;",
                                    HostState::Slot(V::I32(color)),
                                )
                            }
                            _ => V::Ref(0),
                        }
                    }
                }
                _ => V::Ref(0),
            };
            Some(Some(csl))
        }
        ("Landroid/content/res/TypedArray;", "getFont") => Some(Some(V::Ref(0))),
        ("Landroid/content/res/TypedArray;", "hasValue" | "hasValueOrEmpty") => {
            let yes = ta_index(vm, args).is_some_and(|(h, i)| {
                if view::ta_lookup(vm, h, i).is_some() {
                    return true;
                }
                // Theme-scoped arrays (no AttributeSet) answer true for
                // every in-range index — material's ThemeEnforcement
                // (`hasValue(colorPrimary)`) needs that to accept the
                // (stubbed) theme.
                let set = pseudo_get(vm, h, view::P_TA_SET);
                !matches!(set, Some(V::Ref(s)) if s != 0)
            });
            Some(Some(V::I32(yes as i32)))
        }
        ("Landroid/content/res/TypedArray;", "length") => {
            // AOSP: `length()` is the requested styleable array's size —
            // callers iterate 0..length and check `hasValue` per index.
            let n = match args.first() {
                Some(V::Ref(h)) => {
                    if let Some(V::Ref(items_h)) = pseudo_get(vm, *h, view::P_TA_ITEMS) {
                        match vm.heap.get(items_h) {
                            Some(Obj::Array { data, .. }) => data.len() as i32,
                            _ => 0,
                        }
                    } else {
                        view::ta_attrs(vm, *h).len() as i32
                    }
                }
                _ => 0,
            };
            Some(Some(V::I32(n)))
        }
        ("Landroid/content/res/TypedArray;", "getIndexCount") => {
            // AOSP: the count of attributes that resolved to a value.
            let n = match args.first() {
                Some(V::Ref(h)) => {
                    if pseudo_get(vm, *h, view::P_TA_ITEMS).is_some() {
                        // Resource arrays have item indices, not styleable
                        // attribute indices: AOSP leaves `mIndices` empty.
                        0
                    } else {
                        let attrs = view::ta_attrs(vm, *h);
                        // Theme-scoped arrays (no AttributeSet) answer `set`
                        // for every in-range index — mirror `hasValue`.
                        if matches!(pseudo_get(vm, *h, view::P_TA_SET), Some(V::Ref(s)) if s != 0) {
                            (0..attrs.len())
                                .filter(|i| view::ta_lookup(vm, *h, *i).is_some())
                                .count() as i32
                        } else {
                            attrs.len() as i32
                        }
                    }
                }
                _ => 0,
            };
            Some(Some(V::I32(n)))
        }
        ("Landroid/content/res/TypedArray;", "getIndex") => {
            let v = ta_index(vm, args)
                .and_then(|(h, i)| {
                    let attrs = view::ta_attrs(vm, h);
                    if matches!(pseudo_get(vm, h, view::P_TA_SET), Some(V::Ref(s)) if s != 0) {
                        // The i-th *set* attribute's position in the
                        // styleable array (AOSP `mIndices` entry).
                        (0..attrs.len())
                            .filter(|j| view::ta_lookup(vm, h, *j).is_some())
                            .nth(i)
                            .map(|j| j as i32)
                    } else {
                        attrs.get(i).map(|_| i as i32)
                    }
                })
                .unwrap_or(0);
            Some(Some(V::I32(v)))
        }
        ("Landroid/content/res/TypedArray;", "getType") => Some(Some(V::I32(0))),
        ("Landroid/content/res/TypedArray;", "getValue" | "peekValue") => {
            // getValue(index, TypedValue) fills the caller's TypedValue
            // in place and answers bool; peekValue answers a fresh one.
            let found = ta_index(vm, args).and_then(|(h, i)| view::ta_lookup(vm, h, i));
            let Some(v) = found else {
                return Ok(Some(Some(V::I32(0))));
            };
            // Theme binding resolves `?attr/x` and nested @color/@dimen
            // references before exposing the TypedValue. Keeping the
            // intermediate TYPE_REFERENCE makes color-valued attrs look
            // like array resources (Material ProgressIndicator then
            // reads them with getIntArray and crashes).
            let resolved = match v {
                V::I32(id) if (id as u32) >> 24 == 0x7f || (id as u32) >> 24 == 0x01 => {
                    view::resolve_ta_id(vm, id as u32)
                }
                _ => None,
            };
            let fill = |vm: &mut Vm, tv: V| {
                if let Some((rid, ev)) = resolved.clone() {
                    fill_typed_value_ev(vm, tv, &ev, rid);
                } else {
                    fill_typed_value(vm, tv, v);
                }
            };
            if name == "peekValue" {
                let t = host(vm, "Landroid/util/TypedValue;", HostState::Empty);
                fill(vm, t);
                return Ok(Some(Some(t)));
            }
            if let Some(tv) = args.get(2).copied() {
                fill(vm, tv);
            }
            Some(Some(V::I32(1)))
        }
        ("Landroid/content/res/TypedArray;", "extractThemeAttrs") => Some(Some(V::Ref(0))),
        ("Landroid/content/res/TypedArray;", "getChangingConfigurations") => Some(Some(V::I32(0))),
        (
            "Landroid/util/TypedValue;",
            "applyDimension"
            | "complexToDimension"
            | "complexToDimensionPixelSize"
            | "complexToDimensionPixelOffset"
            | "complexToFloat"
            | "complexToFraction",
        ) => {
            // Density is modeled at exactly 1.0 (mdpi), so px/dip/sp
            // coincide — but pt/in/mm conversions differ even then, and
            // fractions scale by their base. The unit constants:
            // 0=px 1=dip 2=sp 3=pt 4=in 5=mm.
            let unit = i32v(args.first().copied().unwrap_or(V::I32(0)));
            let value = f64v(args.get(1).copied().unwrap_or(V::F32(0.0)));
            let scale = match unit {
                3 => 160.0 / 72.0,
                4 => 160.0,
                5 => 160.0 / 25.4,
                _ => 1.0,
            };
            let base = if name == "complexToFraction" {
                f64v(args.get(3).copied().unwrap_or(V::F32(1.0)))
            } else {
                1.0
            };
            Some(Some(V::F32((value * scale * base) as f32)))
        }
        ("Landroid/content/res/ColorStateList;", "<init>") => {
            // ColorStateList(int[][] states, int[] colors): the default
            // color is the first color entry. Keep it in the object slot
            // and keep the parallel state/color rows for state matching.
            if let (Some(V::Ref(this)), Some(states), Some(V::Ref(colors))) =
                (args.first(), args.get(1).copied(), args.get(2))
            {
                pseudo_set(vm, *this, P_CSL_STATES, states);
                pseudo_set(vm, *this, P_CSL_COLORS, V::Ref(*colors));
                if let Some(c) = list_get(vm, *colors, 0) {
                    slot_put(vm, *this, c);
                }
                if let Some(c) = color_state_list_resting_color(vm, *this) {
                    pseudo_set(vm, *this, P_CSL_RESTING, c);
                }
            }
            Some(None)
        }
        ("Landroid/content/res/ColorStateList;", "valueOf") => {
            Some(Some(host(vm, class, HostState::Slot(args[0]))))
        }
        ("Landroid/content/res/ColorStateList;", "getDefaultColor") => Some(Some(match args[0] {
            V::Ref(h) => slot_of(vm, h).unwrap_or(V::I32(0)),
            v => v,
        })),
        ("Landroid/content/res/ColorStateList;", "getColorForState") => Some(Some(match args[0] {
            V::Ref(h) => {
                let state_set = match args.get(1) {
                    Some(V::Ref(s)) if *s != 0 => Some(*s),
                    _ => None,
                };
                color_state_list_match(vm, h, state_set)
                    .or_else(|| args.get(2).copied())
                    .unwrap_or(V::I32(0))
            }
            _ => V::I32(0),
        })),
        (
            "Landroid/content/res/AssetManager;",
            "open" | "openFd" | "openNonAssetFd" | "openXmlResourceParser" | "list",
        ) => {
            if name == "list" {
                // AOSP lists immediate children (files and subdirectory
                // names) of the given assets/ subdir — apps enumerate
                // bundled data this way (game levels, font dirs, …) and
                // an unconditional empty list silently zeroes them.
                let sub = sv(vm, args.get(1).copied().unwrap_or(V::I32(0)))
                    .unwrap_or_default();
                let prefix = if sub.is_empty() {
                    "assets/".to_string()
                } else {
                    format!("assets/{}/", sub.trim_matches('/'))
                };
                let mut names: Vec<String> = Vec::new();
                if let Some(res) = resources_for_args(vm, args) {
                    for full in res.zip_entry_names() {
                        let Some(rest) = full.strip_prefix(prefix.as_str()) else {
                            continue;
                        };
                        if rest.is_empty() {
                            continue;
                        }
                        let child = rest.split('/').next().unwrap_or(rest).to_string();
                        if !child.is_empty() && !names.contains(&child) {
                            names.push(child);
                        }
                    }
                }
                let vals: Vec<V> = names.iter().map(|n| jstr(vm, n)).collect();
                return Ok(Some(Some(arr(vm, STRING, vals))));
            }
            let asset_h = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let file_arg = if matches!(args.get(1), Some(V::I32(_))) { 2 } else { 1 };
            let fname = sv(vm, args.get(file_arg).copied().unwrap_or(V::I32(0))).unwrap_or_default();
            if name == "openXmlResourceParser" {
                let elements = asset_file_bytes(vm, asset_h, &fname)
                    .and_then(|b| ovelo_apk::manifest::parse_axml(&b).ok())
                    .map(std::rc::Rc::new);
                return Ok(Some(match elements {
                    Some(elements) => Some(xml::parser_for_elements(vm, elements)),
                    None => {
                        return Err(vm.throw_builtin("Ljava/io/FileNotFoundException;", &fname))
                    }
                }));
            }
            // Asset reads serve real bytes out of the APK's assets/ dir.
            let bytes = asset_file_bytes(vm, asset_h, &fname);
            if crate::dbg_flag("OVELO_ASSETDBG") {
                match &bytes {
                    Some(b) => {
                        eprintln!("[asset] {name} '{fname}' -> {} bytes h-alloc-next", b.len())
                    }
                    None => eprintln!("[asset] {name} '{fname}' -> MISSING (FileNotFound)"),
                }
            }
            let Some(b) = bytes else {
                // AOSP throws FileNotFoundException for a missing
                // asset — callers probe locale variants this way and
                // catch IOException to fall back (e.g. values-en →
                // values). A null stream NPEs in the wrong frame.
                return Err(vm.throw_builtin("Ljava/io/FileNotFoundException;", &fname));
            };
            Some(Some({
                // openFd/openNonAssetFd hand the caller a parcelled
                // descriptor, not a stream — returning the stream type
                // crashes the caller's cast before any bytes are read.
                let d = if name == "open" {
                    "Ljava/io/ByteArrayInputStream;"
                } else {
                    "Landroid/os/ParcelFileDescriptor;"
                };
                let h = vm.alloc_host(d, HostState::Bytes(std::rc::Rc::new(b), 0));
                if crate::dbg_flag("OVELO_ASSETDBG") {
                    eprintln!("[asset] {name} '{fname}' -> stream #{h}");
                }
                V::Ref(h)
            }))
        }
        (
            "Landroid/content/res/AssetManager;",
            "close" | "addAssetPath" | "isUpToDate" | "getLocales" | "getConfigurations",
        ) => match name {
            "addAssetPath" => Some(Some(V::I32(0))),
            "isUpToDate" => Some(Some(V::I32(1))),
            "getLocales" => Some(Some(host(
                vm,
                "Landroid/os/LocaleList;",
                HostState::StrBuf("en-US".into()),
            ))),
            "getConfigurations" => {
                Some(Some(arr(vm, "Landroid/content/res/Configuration;", vec![])))
            }
            _ => Some(None),
        },
        ("Landroid/content/res/Resources$Theme;", "obtainStyledAttributes") => {
            Some(Some(view::typed_array(vm, args)))
        }
        ("Landroid/content/res/Resources$Theme;", "resolveAttribute") => {
            // resolveAttribute(attrResId, TypedValue out, resolveRefs):
            // fill the TypedValue from the theme and answer bool.
            let attr = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
            let resolve_refs = i32v(args.get(3).copied().unwrap_or(V::I32(0))) != 0;
            match view::theme_attr_entry(vm, attr) {
                Some(mut ev) => {
                    // resolveRefs=true resolves a @ref to the target's
                    // own type/value (e.g. a @color yields a color int).
                    // resourceId keeps pointing at the resource the
                    // final value came from (AOSP getResourceValue).
                    let mut res_id = 0;
                    for _ in 0..8 {
                        if !resolve_refs {
                            break;
                        }
                        if ev.data_type == 0x01 {
                            res_id = ev.data;
                            match vm.apk_res.as_ref().and_then(|r| r.entry_value(ev.data)) {
                                Some(next) => ev = next.clone(),
                                None => break,
                            }
                        } else if ev.data_type == 0x02 {
                            // TYPE_ATTRIBUTE: `?attr/foo` values re-resolve in
                            // the same theme when resolveRefs is set — AOSP
                            // resolveAttributeReference recurses on these.
                            match view::theme_attr_entry(vm, ev.data) {
                                Some(next) => {
                                    ev = next.clone();
                                }
                                None => break,
                            }
                        } else {
                            break;
                        }
                    }
                    if let Some(tv) = args.get(2).copied() {
                        fill_typed_value_ev(vm, tv, &ev, res_id);
                    }
                    Some(Some(V::I32(1)))
                }
                None => Some(Some(V::I32(0))),
            }
        }
        (
            "Landroid/content/res/Resources$Theme;",
            "applyStyle" | "setTo" | "rebase" | "dump" | "getKey" | "newTheme",
        ) => Some(None),
        ("Landroid/content/res/Configuration;", "isNightModeActive") => {
            // fossify's isSystemInDarkMode → this; answer from the
            // uiMode `getConfiguration` minted (default dark).
            let night = if crate::day_mode() {
                false
            } else {
                match args.first() {
                    Some(V::Ref(ch)) => match pseudo_get(vm, *ch, crate::P_META) {
                        Some(V::I32(m)) => m & 0x30 == 0x20,
                        _ => true,
                    },
                    _ => true,
                }
            };
            Some(Some(V::I32(if night { 1 } else { 0 })))
        }
        (
            "Landroid/content/res/Configuration;",
            "setTo"
            | "updateFrom"
            | "diff"
            | "isLayoutSizeAtLeast"
            | "setLayoutDirection"
            | "setLocale"
            | "setLocales"
            | "readFromProto"
            | "writeToProto"
            | "describeContents"
            | "writeToParcel"
            | "getLayoutDirection"
            | "isScreenWideColorGamut"
            | "isScreenHdr"
            | "isScreenRound"
            | "getLocales"
            | "getGrammaticalGender",
        ) => match name {
            "getLocales" => Some(Some(host(
                vm,
                "Landroid/os/LocaleList;",
                HostState::StrBuf("en-US".into()),
            ))),
            // AOSP updateFrom returns the diff bitmask (int), not void —
            // a void result here breaks the dex call site.
            _ if name.starts_with("is")
                || name == "getLayoutDirection"
                || name == "diff"
                || name == "updateFrom"
                || name == "getGrammaticalGender" =>
            {
                Some(Some(V::I32(0)))
            }
            _ => Some(None),
        },
        ("Landroid/os/LocaleList;", _) => match name {
            "forLanguageTags" | "getEmptyLocaleList" | "getDefault" | "getAdjustedDefault" => {
                let tags = if name == "forLanguageTags" {
                    args.first().and_then(|v| sv(vm, *v)).unwrap_or_default()
                } else if name == "getEmptyLocaleList" {
                    String::new()
                } else {
                    "en-US".into()
                };
                Some(Some(host(
                    vm,
                    "Landroid/os/LocaleList;",
                    HostState::StrBuf(tags),
                )))
            }
            "setDefault" => Some(None),
            "get" | "getFirstMatch" => {
                let tags = args
                    .first()
                    .and_then(|v| {
                        s(
                            vm,
                            match v {
                                V::Ref(h) => *h,
                                _ => 0,
                            },
                        )
                    })
                    .unwrap_or_else(|| "en-US".into());
                let list: Vec<&str> = tags.split(',').filter(|t| !t.is_empty()).collect();
                let idx = if name == "get" {
                    i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize
                } else {
                    0
                };
                let tag = list.get(idx).copied().unwrap_or("en-US");
                Some(Some(host(
                    vm,
                    "Ljava/util/Locale;",
                    HostState::StrBuf(tag.into()),
                )))
            }
            "size" => {
                let n = args
                    .first()
                    .and_then(|v| {
                        s(
                            vm,
                            match v {
                                V::Ref(h) => *h,
                                _ => 0,
                            },
                        )
                    })
                    .map(|t| t.split(',').filter(|x| !x.is_empty()).count())
                    .unwrap_or(0);
                Some(Some(V::I32(n as i32)))
            }
            "isEmpty" => {
                let empty = args
                    .first()
                    .and_then(|v| {
                        s(
                            vm,
                            match v {
                                V::Ref(h) => *h,
                                _ => 0,
                            },
                        )
                    })
                    .map(|t| t.is_empty())
                    .unwrap_or(true);
                Some(Some(V::I32(empty as i32)))
            }
            "indexOf" => Some(Some(V::I32(0))),
            "toString" | "toLanguageTags" => {
                let tags = args
                    .first()
                    .and_then(|v| {
                        s(
                            vm,
                            match v {
                                V::Ref(h) => *h,
                                _ => 0,
                            },
                        )
                    })
                    .unwrap_or_default();
                Some(Some(jstr(vm, &tags)))
            }
            "matchesLanguageAndScript" => {
                let lang = |v: V| {
                    let V::Ref(h) = v else {
                        return String::new();
                    };
                    super::io::locale_tag(vm, h)
                        .split(['-', '_'])
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                };
                let script = |v: V| {
                    let V::Ref(h) = v else {
                        return String::new();
                    };
                    super::io::locale_tag(vm, h)
                        .split(['-', '_'])
                        .skip(1)
                        .find(|p| p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()))
                        .unwrap_or("")
                        .to_ascii_lowercase()
                };
                let la = lang(args.first().copied().unwrap_or(V::Ref(0)));
                let lb = lang(args.get(1).copied().unwrap_or(V::Ref(0)));
                let sa = script(args.first().copied().unwrap_or(V::Ref(0)));
                let sb = script(args.get(1).copied().unwrap_or(V::Ref(0)));
                Some(Some(V::I32(
                    ((la.is_empty() || lb.is_empty() || la == lb)
                        && (sa.is_empty() || sb.is_empty() || sa == sb)) as i32,
                )))
            }
            _ => Some(None),
        },
        _ => None,
    })
}

// ---------------------------------------------------------------------
// Handler / Looper — run posted work inline (single looper model)

fn handler_message_matches(vm: &Vm, r: u32, target: u32, what: V, obj: Option<V>) -> bool {
    pseudo_get(vm, r, P_MSG_TARGET) == Some(V::Ref(target))
        && pseudo_get(vm, r, P_MSG_WHAT) == Some(what)
        && obj.is_none_or(|o| {
            matches!(o, V::Ref(0) | V::I32(0)) || pseudo_get(vm, r, P_MSG_OBJ) == Some(o)
        })
}

fn handler_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "post"
        | "postDelayed"
        | "postAtTime"
        | "postAtFrontOfQueue"
        | "postAtTimeWithDelivery"
        | "sendMessage"
        | "sendMessageDelayed"
        | "sendMessageAtTime"
        | "sendMessageAtFrontOfQueue"
        | "sendEmptyMessage"
        | "sendEmptyMessageDelayed"
        | "sendEmptyMessageAtTime"
        | "postWithDeliveryResult"
        | "postAsIdle"
        | "executeOrSendMessage"
        | "sendToTarget" => {
            let mut message = None;
            if name.starts_with("sendEmpty") {
                if let (Some(&V::Ref(target)), Some(&what)) = (args.first(), args.get(1)) {
                    let m = host(vm, "Landroid/os/Message;", HostState::Empty);
                    if let V::Ref(mh) = m {
                        pseudo_set(vm, mh, P_MSG_TARGET, V::Ref(target));
                        pseudo_set(vm, mh, P_MSG_WHAT, what);
                        message = Some(V::Ref(mh));
                    }
                }
            }
            if let Some(r) = args
                .get(1)
                .copied()
                .filter(|v| matches!(v, V::Ref(_)))
                .or(message)
                .and_then(|v| if let V::Ref(h) = v { Some(h) } else { None })
            {
                // Handler posts land on the main looper — deferred so a
                // re-posting callback can't spin inside its own frame.
                // For sendMessage* the posted object is a Message —
                // stamp this handler as its target so the drain-time
                // dispatch can route it back here.
                if let Some(&V::Ref(h)) = args.first() {
                    pseudo_set(vm, r, P_MSG_TARGET, V::Ref(h));
                }
                // *Delayed takes (r, delayMs); *AtTime takes (r, when) —
                // our clocks are epoch-ms so `when - now` is the delay.
                let delay = if name.contains("Delayed") {
                    args.get(2).copied().map(i64v).unwrap_or(0)
                } else if name.contains("AtTime") {
                    args.get(2).copied().map(i64v).unwrap_or(0) - crate::jdk::now_mono_ms()
                } else {
                    0
                };
                if delay > 0 {
                    vm.enqueue_runnable_delayed(r, true, delay);
                } else if name.contains("AtFrontOfQueue") {
                    vm.pending_runnables.push_front((r, true));
                } else {
                    vm.enqueue_runnable(r, true);
                }
            }
            Some(Some(V::I32(1)))
        }
        "handleMessage" | "dispatchMessage" | "callback" => {
            if let V::Ref(h) = args[0] {
                // `call_virtual_rt` — no builtin fallback: `call_virtual`
                // would route a non-overridden handleMessage back here
                // and recurse until the stack blows.
                let v = vm.call_virtual_rt(h, "handleMessage", &args[1..])?;
                return Ok(Some(v));
            }
            Some(None)
        }
        "removeMessages" => {
            if let (Some(&V::Ref(target)), Some(&what)) = (args.first(), args.get(1)) {
                let pending_match: Vec<bool> = vm
                    .pending_runnables
                    .iter()
                    .map(|(r, _)| {
                        handler_message_matches(vm, *r, target, what, args.get(2).copied())
                    })
                    .collect();
                let delayed_match: Vec<bool> = vm
                    .delayed_runnables
                    .iter()
                    .map(|(r, _, _)| {
                        handler_message_matches(vm, *r, target, what, args.get(2).copied())
                    })
                    .collect();
                let mut pi = 0;
                vm.pending_runnables.retain(|_| {
                    let hit = pending_match[pi];
                    pi += 1;
                    !hit
                });
                let mut di = 0;
                vm.delayed_runnables.retain(|_| {
                    let hit = delayed_match[di];
                    di += 1;
                    !hit
                });
            }
            Some(None)
        }
        "removeCallbacks" | "removeCallbacksAndMessages" | "removeEqualMessages" => {
            let target = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let wanted = args.get(1).copied();
            let token = args.get(2).copied();
            let matches = |vm: &Vm, r: u32| {
                if pseudo_get(vm, r, P_MSG_TARGET) != Some(V::Ref(target)) {
                    return false;
                }
                match name {
                    "removeCallbacks" => wanted == Some(V::Ref(r)),
                    "removeEqualMessages" => pseudo_get(vm, r, P_MSG_WHAT) == token,
                    _ => token.is_none_or(|t| {
                        matches!(t, V::Ref(0) | V::I32(0))
                            || pseudo_get(vm, r, P_MSG_OBJ) == Some(t)
                    }),
                }
            };
            let pm: Vec<bool> = vm
                .pending_runnables
                .iter()
                .map(|(r, _)| matches(vm, *r))
                .collect();
            let dm: Vec<bool> = vm
                .delayed_runnables
                .iter()
                .map(|(r, _, _)| matches(vm, *r))
                .collect();
            let mut pi = 0;
            vm.pending_runnables.retain(|_| {
                let hit = pm[pi];
                pi += 1;
                !hit
            });
            let mut di = 0;
            vm.delayed_runnables.retain(|_| {
                let hit = dm[di];
                di += 1;
                !hit
            });
            Some(None)
        }
        "hasMessages" => {
            let found = if let (Some(&V::Ref(target)), Some(&what)) = (args.first(), args.get(1)) {
                vm.pending_runnables.iter().any(|(r, _)| {
                    handler_message_matches(vm, *r, target, what, args.get(2).copied())
                }) || vm.delayed_runnables.iter().any(|(r, _, _)| {
                    handler_message_matches(vm, *r, target, what, args.get(2).copied())
                })
            } else {
                false
            };
            Some(Some(V::I32(found as i32)))
        }
        "hasCallbacks" | "hasEqualMessages" => Some(Some(V::I32(0))),
        "obtainMessage" => {
            // obtainMessage(what[, obj|arg1,arg2,obj]) — target is `this`.
            let m = host(vm, "Landroid/os/Message;", HostState::Empty);
            if let (V::Ref(mh), Some(&V::Ref(h))) = (m, args.first()) {
                pseudo_set(vm, mh, P_MSG_TARGET, V::Ref(h));
                let mut ints = args
                    .iter()
                    .skip(1)
                    .filter(|a| matches!(a, V::I32(_) | V::I64(_)));
                if let Some(&w) = ints.next() {
                    pseudo_set(vm, mh, P_MSG_WHAT, w);
                }
                if let Some(&a1) = ints.next() {
                    pseudo_set(vm, mh, P_MSG_ARG1, a1);
                }
                if let Some(&a2) = ints.next() {
                    pseudo_set(vm, mh, P_MSG_ARG2, a2);
                }
                if let Some(&V::Ref(o)) = args.iter().skip(1).find(|a| matches!(a, V::Ref(_))) {
                    pseudo_set(vm, mh, P_MSG_OBJ, V::Ref(o));
                }
            }
            Some(Some(m))
        }
        "<init>" => {
            // <init>(Looper?, Callback?, boolean?) — remember the
            // bound looper and Handler.Callback so dispatch routes
            // handleMessage there.
            if let Some(&V::Ref(this)) = args.first() {
                for a in &args[1..] {
                    let V::Ref(h) = a else { continue };
                    let is_looper = matches!(
                        vm.heap.get(*h),
                        Some(Obj::Host { desc, .. }) if desc == "Landroid/os/Looper;"
                    );
                    if is_looper {
                        pseudo_set(vm, this, P_HANDLER_LOOPER, V::Ref(*h));
                    } else if *h != 0 {
                        pseudo_set(vm, this, P_HANDLER_CB, V::Ref(*h));
                        break;
                    }
                }
            }
            Some(None)
        }
        "getLooper" => Some(Some(
            args.first()
                .and_then(|v| {
                    if let V::Ref(h) = v {
                        pseudo_get(vm, *h, P_HANDLER_LOOPER)
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| main_looper(vm)),
        )),
        "getMessageName" | "getTraceName" => Some(Some(jstr(vm, ""))),
        "createAsync" => Some(Some(args[0])),
        _ => None,
    })
}

fn looper_call(vm: &mut Vm, name: &str, _args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "getMainLooper" => Some(Some(main_looper(vm))),
        "myLooper" => {
            // A background thread has no looper unless it prepared one —
            // Looper.myLooper()==getMainLooper() must be false on workers.
            let on_main = vm.cur_thread == 0 || vm.cur_thread == vm.main_thread_h;
            if crate::dbg_flag("OVELO_DDISDBG") {
                eprintln!(
                    "[ddis] myLooper cur={} main_h={} on_main={}",
                    vm.cur_thread, vm.main_thread_h, on_main as i32
                );
            }
            if !on_main {
                Some(Some(V::Ref(0)))
            } else {
                Some(Some(main_looper(vm)))
            }
        }
        "prepare" | "prepareMainLooper" => Some(None),
        "loop" | "quit" | "quitSafely" => Some(None),
        "isCurrentThread" => Some(Some(V::I32(
            (vm.cur_thread == 0 || vm.cur_thread == vm.main_thread_h) as i32,
        ))),
        "getThread" => Some(Some(main_thread(vm))),
        "getQueue" => Some(Some(host(
            vm,
            "Landroid/os/MessageQueue;",
            HostState::Empty,
        ))),
        "setMessageLogging" | "dump" => Some(None),
        _ => None,
    })
}

// ---------------------------------------------------------------------
// android.graphics — Rect/Point/Color/Bitmap stubs

fn invalidate_drawable(vm: &mut Vm, h: u32) -> Rt<()> {
    if let Some(V::Ref(cb)) = pseudo_get(vm, h, P_DRAWABLE_CALLBACK) {
        if cb != 0 {
            let _ = vm
                .call_virtual(cb, "invalidateDrawable", &[V::Ref(h)])
                .map_err(E::Vm)?;
        }
    }
    Ok(())
}

fn graphics_call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    // Canvas/Paint fall through to jdk::gfx's recording model — the
    // generic set*/draw* stubs below would silently eat every call.
    if matches!(
        class,
        "Landroid/graphics/Canvas;"
            | "Landroid/graphics/RecordingCanvas;"
            | "Landroid/view/DisplayListCanvas;"
            | "Landroid/graphics/Path;"
            | "Landroid/graphics/RenderNode;"
            | "Landroid/view/RenderNode;"
            | "Landroid/graphics/Paint;"
            | "Landroid/text/TextPaint;"
            | "Landroid/graphics/BlendModeColorFilter;"
            | "Landroid/graphics/PorterDuffColorFilter;"
            | "Landroid/graphics/LightingColorFilter;"
            | "Landroid/graphics/ColorFilter;"
            | "Landroid/graphics/Matrix;"
            | "Landroid/graphics/PathMeasure;"
    ) {
        return Ok(None);
    }
    Ok(match (class, name) {
        ("Landroid/graphics/Insets;", "of") => {
            // Static factory — the four edges ride the shared rect
            // pseudo slots, the same storage WindowMetrics bounds use.
            let v = host(vm, "Landroid/graphics/Insets;", HostState::Empty);
            if let V::Ref(h) = v {
                pseudo_set(vm, h, P_RECT_L, V::I32(i32v(args.first().copied().unwrap_or(V::I32(0)))));
                pseudo_set(vm, h, P_RECT_T, V::I32(i32v(args.get(1).copied().unwrap_or(V::I32(0)))));
                pseudo_set(vm, h, P_RECT_R, V::I32(i32v(args.get(2).copied().unwrap_or(V::I32(0)))));
                pseudo_set(vm, h, P_RECT_B, V::I32(i32v(args.get(3).copied().unwrap_or(V::I32(0)))));
            }
            // Mirror into canon fields so direct `iget insets.left`
            // reads agree with the pseudo slots (same contract as Rect).
            if let V::Ref(h) = v {
                for (ix, fname) in [(0usize, "left"), (1, "top"), (2, "right"), (3, "bottom")] {
                    let val = i32v(args.get(ix).copied().unwrap_or(V::I32(0)));
                    if let Some(f) = vm
                        .field_index_of("Landroid/graphics/Insets;", fname)
                        .map(|g| vm.canon_field(g))
                    {
                        if let Some(Obj::Host { fields, .. }) = vm.heap.get_mut(h) {
                            fields.insert(f, V::I32(val));
                        }
                    }
                }
            }
            Some(Some(v))
        }
        // Icon factories — notification actions carry these. The
        // resource id is recorded for any later rasterization; the
        // object being live is what builder chains need.
        ("Landroid/graphics/drawable/Icon;", "createWithResource")
        | ("Landroid/graphics/drawable/Icon;", "createWithBitmap")
        | ("Landroid/graphics/drawable/Icon;", "createWithData")
        | ("Landroid/graphics/drawable/Icon;", "createWithFilePath")
        | ("Landroid/graphics/drawable/Icon;", "createWithContentUri")
        | ("Landroid/graphics/drawable/Icon;", "createWithAdaptiveBitmap") => {
            let h = host(vm, class, HostState::Empty);
            if let (V::Ref(ih), Some(res)) = (h, args.get(2).copied()) {
                pseudo_set(vm, ih, P_APP_ICON_RES, res);
            }
            Some(Some(h))
        }
        // Custom font loading — ovelo renders with one host typeface
        // regardless; the object just needs to be live so setTypeface
        // chains proceed.
        ("Landroid/graphics/Typeface;", "createFromAsset")
        | ("Landroid/graphics/Typeface;", "createFromFile")
        | ("Landroid/graphics/Typeface;", "createFromResources")
        | ("Landroid/graphics/Typeface;", "create")
        | ("Landroid/graphics/Typeface;", "defaultFromStyle") => Some(Some(host(
            vm,
            "Landroid/graphics/Typeface;",
            HostState::Empty,
        ))),
        ("Landroid/graphics/Typeface;", "getStyle") => Some(Some(V::I32(0))),
        // Stateful drawables: an empty state set is the default; null
        // here NPEs every stateful drawable user (selectors, ripples).
        ("Landroid/graphics/drawable/Drawable;", "getState") => {
            Some(Some(vm.alloc_array("I", vec![])))
        }
        ("Landroid/graphics/drawable/Drawable;", "mutate") => Some(Some(args[0])),
        ("Landroid/graphics/drawable/Drawable;", "setLayoutDirection") => {
            // Store the direction and answer whether it changed — RTL
            // resolution machinery gates on the result (26 stub hits in
            // one MF startup).
            const P_LAYOUT_DIR: u32 = 0xFFFD_FE10;
            let dir = args.get(1).copied().unwrap_or(V::I32(0));
            let changed = match args.first() {
                Some(V::Ref(h)) => {
                    let prev = pseudo_get(vm, *h, P_LAYOUT_DIR).unwrap_or(V::I32(-1));
                    pseudo_set(vm, *h, P_LAYOUT_DIR, dir);
                    (prev != dir) as i32
                }
                _ => 0,
            };
            Some(Some(V::I32(changed)))
        }
        ("Landroid/graphics/drawable/Drawable;", "getLayoutDirection") => {
            const P_LAYOUT_DIR: u32 = 0xFFFD_FE10;
            let d = match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_LAYOUT_DIR).unwrap_or(V::I32(0)),
                _ => V::I32(0),
            };
            Some(Some(d))
        }
        ("Landroid/graphics/drawable/Drawable;", "isStateful") => Some(Some(V::I32(0))),
        ("Landroid/graphics/Typeface;", "isBold" | "isItalic") => Some(Some(V::I32(0))),
        ("Landroid/graphics/Color;", "argb") | ("Landroid/graphics/Color;", "rgb") => {
            let (a, r, g, b) = if name == "argb" && args.len() >= 4 {
                (i32v(args[0]), i32v(args[1]), i32v(args[2]), i32v(args[3]))
            } else {
                (255, i32v(args[0]), i32v(args[1]), i32v(args[2]))
            };
            Some(Some(V::I32(
                (a & 0xff) << 24 | (r & 0xff) << 16 | (g & 0xff) << 8 | (b & 0xff),
            )))
        }
        ("Landroid/graphics/Color;", "alpha" | "red" | "green" | "blue") => {
            let c = i32v(args[0]);
            Some(Some(V::I32(match name {
                "alpha" => (c >> 24) & 0xff,
                "red" => (c >> 16) & 0xff,
                "green" => (c >> 8) & 0xff,
                _ => c & 0xff,
            })))
        }
        ("Landroid/graphics/Color;", "parseColor") => {
            let raw = sv(vm, args[0]).unwrap_or_default();
            let lower = raw.to_ascii_lowercase();
            let named = match lower.as_str() {
                "black" => Some(0xff000000),
                "dkgray" | "darkgray" | "darkgrey" => Some(0xff444444),
                "gray" | "grey" => Some(0xff888888),
                "ltgray" | "lightgray" | "lightgrey" => Some(0xffcccccc),
                "white" => Some(0xffffffff),
                "red" => Some(0xffff0000),
                // android.graphics.Color.GREEN is 0xff008800 — darker
                // than pure green; the constants table leaks into
                // parseColor("green")
                "green" => Some(0xff008800),
                "blue" => Some(0xff0000ff),
                "yellow" => Some(0xffffff00),
                "cyan" => Some(0xff00ffff),
                "magenta" => Some(0xffff00ff),
                "transparent" => Some(0x00000000),
                _ => None,
            };
            let t = raw.trim_start_matches('#');
            let v = match named {
                Some(c) => c,
                None => {
                    let valid_len = t.len() == 6 || t.len() == 8;
                    match u32::from_str_radix(t, 16).ok().filter(|_| valid_len) {
                        Some(parsed) if t.len() == 6 => parsed | 0xFF000000,
                        Some(parsed) => parsed,
                        None => {
                            return Err(vm.throw_builtin(
                                "Ljava/lang/IllegalArgumentException;",
                                &format!("Unknown color: {raw}"),
                            ));
                        }
                    }
                }
            };
            Some(Some(V::I32(v as i32)))
        }
        ("Landroid/graphics/Color;", "HSVToColor") => {
            // hsv = [hue 0..360, saturation 0..1, value 0..1]; the
            // two-arg overload carries an explicit alpha first.
            let (alpha, arr_i) = if args.len() >= 2 && matches!(args[0], V::I32(_)) {
                (i32v(args[0]) as u32 & 0xff, 1)
            } else {
                (0xff, 0)
            };
            let (h, s, v) = match args.get(arr_i) {
                Some(V::Ref(ah)) => match vm.heap.get(*ah) {
                    Some(Obj::Array { data, .. }) => {
                        let f = |i: usize| data.get(i).map(|x| f64v(*x) as f32).unwrap_or(0.0);
                        (f(0), f(1), f(2))
                    }
                    _ => (0.0, 0.0, 0.0),
                },
                _ => (0.0, 0.0, 0.0),
            };
            let h = h.rem_euclid(360.0);
            let c = v * s;
            let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
            let m = v - c;
            let (r, g, b) = match h as u32 / 60 {
                0 => (c, x, 0.0),
                1 => (x, c, 0.0),
                2 => (0.0, c, x),
                3 => (0.0, x, c),
                4 => (x, 0.0, c),
                _ => (c, 0.0, x),
            };
            let ch = |w: f32| ((w + m) * 255.0 + 0.5) as u32 & 0xff;
            let out = (alpha << 24) | (ch(r) << 16) | (ch(g) << 8) | ch(b);
            Some(Some(V::I32(out as i32)))
        }
        ("Landroid/graphics/Color;", "colorToHSV") => {
            // colorToHSV(color, hsv[]) — writes h/s/v into the array
            let color = i32v(args[0]) as u32;
            let r = ((color >> 16) & 0xff) as f32 / 255.0;
            let g = ((color >> 8) & 0xff) as f32 / 255.0;
            let b = (color & 0xff) as f32 / 255.0;
            let max = r.max(g).max(b);
            let min = r.min(g).min(b);
            let d = max - min;
            let h = if d == 0.0 {
                0.0
            } else if max == r {
                60.0 * (((g - b) / d) % 6.0)
            } else if max == g {
                60.0 * ((b - r) / d + 2.0)
            } else {
                60.0 * ((r - g) / d + 4.0)
            };
            let h = h.rem_euclid(360.0);
            let s = if max == 0.0 { 0.0 } else { d / max };
            if let Some(V::Ref(ah)) = args.get(1) {
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(*ah) {
                    for (i, val) in [(0usize, h), (1, s), (2, max)] {
                        if let Some(slot) = data.get_mut(i) {
                            *slot = V::F32(val);
                        }
                    }
                }
            }
            Some(None)
        }
        ("Landroid/graphics/Color;", "luminance") => {
            // WCAG relative luminance — theming contrast decisions
            // branch on it; a constant 0 pins every contrast check to
            // the dark-theme answer.
            let color = i32v(args[0]) as u32;
            let lin = |ch: u32| {
                let c = ch as f64 / 255.0;
                if c <= 0.03928 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            let lum = 0.2126 * lin((color >> 16) & 0xff)
                + 0.7152 * lin((color >> 8) & 0xff)
                + 0.0722 * lin(color & 0xff);
            Some(Some(V::F64(lum)))
        }
        ("Landroid/graphics/Color;", "valueOf") => Some(Some(V::Ref(0))),
        (
            "Landroid/graphics/Rect;",
            "set" | "offset" | "offsetTo" | "contains" | "width" | "height" | "isEmpty" | "centerX"
            | "centerY" | "exactCenterX" | "exactCenterY" | "equals" | "setEmpty" | "<init>"
            | "intersect" | "intersects" | "inset" | "union",
        ) => {
            let h = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let (l, t, r, b) = rect_edges(vm, h);
            Some(match name {
                "set" | "<init>" => {
                    // set(l,t,r,b) / set(Rect) or <init>(l,t,r,b) /
                    // <init>() / <init>(Rect).
                    let vals: Vec<i32> = args[1..]
                        .iter()
                        .filter(|a| matches!(a, V::I32(_)))
                        .map(|a| i32v(*a))
                        .collect();
                    let (l2, t2, r2, b2) = if vals.len() == 4 {
                        (vals[0], vals[1], vals[2], vals[3])
                    } else {
                        match args.get(1) {
                            Some(&V::Ref(src)) => rect_edges(vm, src),
                            _ => (0, 0, 0, 0),
                        }
                    };
                    rect_write(vm, h, l2, t2, r2, b2);
                    Some(V::Ref(0))
                }
                "setEmpty" => {
                    rect_write(vm, h, 0, 0, 0, 0);
                    Some(V::Ref(0))
                }
                "offset" => {
                    let dx = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                    let dy = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
                    rect_write(vm, h, l + dx, t + dy, r + dx, b + dy);
                    Some(V::Ref(0))
                }
                "offsetTo" => {
                    let nl = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                    let nt = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
                    rect_write(vm, h, nl, nt, r - l + nl, b - t + nt);
                    Some(V::Ref(0))
                }
                "width" => Some(V::I32(r - l)),
                "height" => Some(V::I32(b - t)),
                "isEmpty" => Some(V::I32((l >= r || t >= b) as i32)),
                "centerX" => Some(V::I32((l + r) >> 1)),
                "centerY" => Some(V::I32((t + b) >> 1)),
                "exactCenterX" => Some(V::F32((l + r) as f32 * 0.5)),
                "exactCenterY" => Some(V::F32((t + b) as f32 * 0.5)),
                "contains" => {
                    // contains(x, y) tests a point; contains(l, t, r, b)
                    // tests a whole rectangle.
                    let inside = if args.len() >= 5 {
                        let il = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                        let it = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
                        let ir = i32v(args.get(3).copied().unwrap_or(V::I32(0)));
                        let ib = i32v(args.get(4).copied().unwrap_or(V::I32(0)));
                        l < r && t < b && l <= il && t <= it && r >= ir && b >= ib
                    } else {
                        let x = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                        let y = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
                        l < r && t < b && x >= l && x < r && y >= t && y < b
                    };
                    Some(V::I32(inside as i32))
                }
                "equals" => {
                    let that = args.get(1).copied().unwrap_or(V::Ref(0));
                    let (l2, t2, r2, b2) = match that {
                        V::Ref(h2) => rect_edges(vm, h2),
                        _ => (0, 0, 0, 0),
                    };
                    Some(V::I32((l == l2 && t == t2 && r == r2 && b == b2) as i32))
                }
                "intersect" => {
                    // intersect(l,t,r,b) or intersect(Rect) — clamps this
                    // rect to the overlap, empties when disjoint.
                    let (al, at, ar, ab) = if args.len() >= 5 {
                        (
                            i32v(args.get(1).copied().unwrap_or(V::I32(0))),
                            i32v(args.get(2).copied().unwrap_or(V::I32(0))),
                            i32v(args.get(3).copied().unwrap_or(V::I32(0))),
                            i32v(args.get(4).copied().unwrap_or(V::I32(0))),
                        )
                    } else if let Some(V::Ref(o)) = args.get(1).copied() {
                        rect_edges(vm, o)
                    } else {
                        (0, 0, 0, 0)
                    };
                    let hit = l < ar && al < r && t < ab && at < b;
                    if hit {
                        rect_write(vm, h, l.max(al), t.max(at), r.min(ar), b.min(ab));
                    } else {
                        rect_write(vm, h, 0, 0, 0, 0);
                    }
                    Some(V::I32(hit as i32))
                }
                "intersects" => {
                    // instance intersects(l,t,r,b); the static two-Rect form
                    // also lands here with both operands as arguments.
                    let (al, at, ar, ab) = if args.len() >= 5 {
                        (
                            i32v(args.get(1).copied().unwrap_or(V::I32(0))),
                            i32v(args.get(2).copied().unwrap_or(V::I32(0))),
                            i32v(args.get(3).copied().unwrap_or(V::I32(0))),
                            i32v(args.get(4).copied().unwrap_or(V::I32(0))),
                        )
                    } else if let Some(V::Ref(o)) = args.get(1).copied().filter(|v| matches!(v, V::Ref(x) if *x != 0)) {
                        rect_edges(vm, o)
                    } else {
                        (0, 0, 0, 0)
                    };
                    Some(V::I32((l < ar && al < r && t < ab && at < b) as i32))
                }
                "inset" => {
                    // inset(dx, dy) or inset(l,t,r,b) or inset(Rect) —
                    // shrink (negative grows) the rect inward.
                    if args.len() >= 5 {
                        let (il, it, ir, ib) = (
                            i32v(args.get(1).copied().unwrap_or(V::I32(0))),
                            i32v(args.get(2).copied().unwrap_or(V::I32(0))),
                            i32v(args.get(3).copied().unwrap_or(V::I32(0))),
                            i32v(args.get(4).copied().unwrap_or(V::I32(0))),
                        );
                        rect_write(vm, h, l + il, t + it, r - ir, b - ib);
                    } else if let Some(V::Ref(o)) = args.get(1).copied().filter(|v| matches!(v, V::Ref(x) if *x != 0)) {
                        let (il, it, ir, ib) = rect_edges(vm, o);
                        rect_write(vm, h, l + il, t + it, r - ir, b - ib);
                    } else {
                        let dx = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                        let dy = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
                        rect_write(vm, h, l + dx, t + dy, r - dx, b - dy);
                    }
                    Some(V::Ref(0))
                }
                "union" => {
                    // union(l,t,r,b) or union(Rect) — expand to cover both.
                    let (al, at, ar, ab) = if args.len() >= 5 {
                        (
                            i32v(args.get(1).copied().unwrap_or(V::I32(0))),
                            i32v(args.get(2).copied().unwrap_or(V::I32(0))),
                            i32v(args.get(3).copied().unwrap_or(V::I32(0))),
                            i32v(args.get(4).copied().unwrap_or(V::I32(0))),
                        )
                    } else if let Some(V::Ref(o)) = args.get(1).copied() {
                        rect_edges(vm, o)
                    } else {
                        (l, t, r, b)
                    };
                    rect_write(vm, h, l.min(al), t.min(at), r.max(ar), b.max(ab));
                    Some(V::Ref(0))
                }
                _ => Some(V::Ref(0)),
            })
        }
        // `ShapeDrawable.getPaint()`: a real Paint object — callers
        // (SwipeRefreshLayout) immediately call setColor on it.
        (c, "getPaint") if c.ends_with("Drawable;") => match args.first() {
            Some(V::Ref(h)) => {
                if let Some(v @ V::Ref(_)) = pseudo_get(vm, *h, P_PAINT) {
                    Some(Some(v))
                } else {
                    let p = host(vm, "Landroid/graphics/Paint;", HostState::Empty);
                    pseudo_set(vm, *h, P_PAINT, p);
                    Some(Some(p))
                }
            }
            _ => Some(Some(V::Ref(0))),
        },
        // Drawable constant-state cloning. Material components copy menu
        // icons through getConstantState().newDrawable(); without carrying
        // the original bitmap payload across that copy the cloned drawable
        // is an empty shell and the icon never renders.
        (c, "getConstantState") if c.ends_with("Drawable;") => match args.first().copied() {
            Some(V::Ref(h)) => {
                if let Some(cs @ V::Ref(_)) = pseudo_get(vm, h, P_CONST_STATE) {
                    Some(Some(cs))
                } else {
                    let cs = host(
                        vm,
                        "Landroid/graphics/drawable/Drawable$ConstantState;",
                        HostState::Empty,
                    );
                    if let V::Ref(csh) = cs {
                        pseudo_set(vm, csh, P_DATA, V::Ref(h));
                    }
                    pseudo_set(vm, h, P_CONST_STATE, cs);
                    Some(Some(cs))
                }
            }
            _ => Some(Some(V::Ref(0))),
        },
        (c, "newDrawable") if c.ends_with("Drawable$ConstantState;") => {
            let src = match args.first().copied() {
                Some(V::Ref(h)) => pseudo_get(vm, h, P_DATA),
                _ => None,
            };
            let cloned = src.and_then(|v| match v {
                V::Ref(h) => {
                    let (desc, mut fields) = match vm.heap.get(h) {
                        Some(Obj::Host { desc, fields, .. }) => (desc.clone(), fields.clone()),
                        _ => (
                            "Landroid/graphics/drawable/Drawable;".to_string(),
                            Default::default(),
                        ),
                    };
                    // Bounds live in a Rect object; copying the field map
                    // would share that Rect between original and clone.
                    // ConstantState creates an unbound drawable, so drop it.
                    fields.remove(&(P_BOUNDS as u64));
                    let out = host(vm, &desc, HostState::Empty);
                    if let V::Ref(oh) = out {
                        if let Some(dst) = fields_mut(vm, oh) {
                            dst.extend(fields);
                        }
                    }
                    Some(out)
                }
                _ => None,
            });
            Some(cloned.or(Some(V::Ref(0))))
        }
        // Drawable bounds: a cached Rect mirroring setBounds writes —
        // TabLayout's indicator path reads `drawable.getBounds().left`.
        (
            c,
            "getBounds" | "copyBounds" | "setBounds" | "mutate" | "getIntrinsicWidth"
            | "getIntrinsicHeight" | "invalidateSelf" | "setAlpha" | "setColorFilter"
            | "getOpacity" | "setVisible" | "isVisible" | "getCallback" | "setCallback"
            | "setColor" | "setCornerRadius" | "setCornerRadii" | "setStroke" | "setShape"
            | "setSize" | "setOrientation" | "setColors" | "setGradientType" | "setUseLevel"
            | "jumpToCurrentState" | "setState" | "clearColorFilter" | "setLevel" | "getLevel",
        ) if c.ends_with("Drawable;")
            || vm.assignable_desc(c, "Landroid/graphics/drawable/Drawable;") =>
        {
            let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
                return Ok(Some(None));
            };
            match name {
                "getBounds" => Some(Some(bounds_rect(vm, h))),
                "copyBounds" => {
                    if let Some(&V::Ref(dst)) = args.get(1) {
                        // copyBounds(Rect) — write the caller's rect, void.
                        let (l, t, r, b) = rect_edges(vm, bounds_h(vm, h).unwrap_or(0));
                        rect_write(vm, dst, l, t, r, b);
                        Some(None)
                    } else {
                        // copyBounds() — returns the bounds Rect.
                        Some(Some(bounds_rect(vm, h)))
                    }
                }
                "setBounds" => {
                    // (l,t,r,b) or (Rect)
                    let ints: Vec<i32> = args[1..]
                        .iter()
                        .filter(|a| matches!(a, V::I32(_)))
                        .map(|a| i32v(*a))
                        .collect();
                    let (l, t, r, b) = if ints.len() == 4 {
                        (ints[0], ints[1], ints[2], ints[3])
                    } else {
                        args.get(1)
                            .and_then(|a| {
                                if let V::Ref(rh) = a {
                                    Some(rect_edges(vm, *rh))
                                } else {
                                    None
                                }
                            })
                            .unwrap_or((0, 0, 0, 0))
                    };
                    // Create the cached rect when setBounds precedes
                    // getBounds — the first bounds write must land too.
                    let rh = match bounds_rect(vm, h) {
                        V::Ref(rh) => rh,
                        _ => 0,
                    };
                    rect_write(vm, rh, l, t, r, b);
                    Some(None)
                }
                "mutate" => Some(Some(V::Ref(h))),
                "setColor" => {
                    let color = match args.get(1).copied().unwrap_or(V::I32(0)) {
                        V::Ref(csl) if csl != 0 => {
                            color_state_list_resting_color(vm, csl).unwrap_or(V::Ref(csl))
                        }
                        v => v,
                    };
                    pseudo_set(vm, h, P_DRAW_COLOR, color);
                    invalidate_drawable(vm, h)?;
                    Some(None)
                }
                "invalidateSelf" => {
                    invalidate_drawable(vm, h)?;
                    Some(None)
                }
                "getIntrinsicWidth" => {
                    // BitmapDrawable: intrinsic size is the bitmap's;
                    // bounds and -1 (unspecified) come after that.
                    if let Some((w, ..)) = bitmap_pixels(vm, V::Ref(h)) {
                        return Ok(Some(Some(V::I32(w as i32))));
                    }
                    let (l, _, r, _) = rect_edges(vm, bounds_h(vm, h).unwrap_or(0));
                    Some(Some(V::I32(r - l)))
                }
                "getIntrinsicHeight" => {
                    if let Some((_, hgt, _)) = bitmap_pixels(vm, V::Ref(h)) {
                        return Ok(Some(Some(V::I32(hgt as i32))));
                    }
                    let (_, t, _, b) = rect_edges(vm, bounds_h(vm, h).unwrap_or(0));
                    Some(Some(V::I32(b - t)))
                }
                "getOpacity" => Some(Some(V::I32(-3))), // TRANSLUCENT
                "getCallback" => Some(Some(
                    pseudo_get(vm, h, P_DRAWABLE_CALLBACK).unwrap_or(V::Ref(0)),
                )),
                "setCallback" => {
                    pseudo_set(
                        vm,
                        h,
                        P_DRAWABLE_CALLBACK,
                        args.get(1).copied().unwrap_or(V::Ref(0)),
                    );
                    Some(None)
                }
                // A Drawable is visible by default. Lottie gates starting
                // its animator on this; the framework stub returning false
                // leaves the play/pause morph permanently at its initial frame.
                "getCurrent" => Some(Some(V::Ref(h))),
                "getLevel" => Some(Some(V::I32(0))),
                "setLevel" => Some(Some(V::I32(1))),
                "getState" => Some(Some(
                    pseudo_get(vm, h, P_DRAWABLE_STATE)
                        .unwrap_or_else(|| arr(vm, "I", vec![])),
                )),
                // boolean contract — dex callers fault when the void
                // fallthrough answers a `[I)Z` call. Report change by
                // comparing the incoming state set against the stored one.
                "setState" => {
                    let ints = |v: V| -> Vec<i32> {
                        match v {
                            V::Ref(ah) => match vm.heap.get(ah) {
                                Some(Obj::Array { data, .. }) => {
                                    data.iter().map(|x| i32v(*x)).collect()
                                }
                                _ => vec![],
                            },
                            _ => vec![],
                        }
                    };
                    let incoming_v = args.get(1).copied().unwrap_or(V::Ref(0));
                    let incoming = ints(incoming_v);
                    let prior = pseudo_get(vm, h, P_DRAWABLE_STATE)
                        .map(ints)
                        .unwrap_or_default();
                    let changed = incoming != prior;
                    if changed {
                        pseudo_set(vm, h, P_DRAWABLE_STATE, incoming_v);
                        invalidate_drawable(vm, h)?;
                    }
                    Some(Some(V::I32(changed as i32)))
                }
                "isStateful" => Some(Some(V::I32(0))),
                "isVisible" => Some(Some(V::I32(
                    if matches!(pseudo_get(vm, h, 0xFFFD_FE40u64), Some(V::I32(0))) {
                        0
                    } else {
                        1
                    },
                ))),
                "setVisible" => {
                    let vis = i32v(args.get(1).copied().unwrap_or(V::I32(1)));
                    let old = if matches!(pseudo_get(vm, h, 0xFFFD_FE40u64), Some(V::I32(0))) {
                        0
                    } else {
                        1
                    };
                    pseudo_set(vm, h, 0xFFFD_FE40u64, V::I32(vis));
                    Some(Some(V::I32((vis != old) as i32)))
                }
                _ => Some(None),
            }
        }
        // `Drawable.draw(Canvas)` — guest views (ImageView/FAB onDraw)
        // paint their drawable through this call; it must emit a bitmap
        // op into the recording canvas or the icon is invisible.
        (c, "draw") if c.ends_with("Drawable;") => {
            let Some(canvas) = args.get(1).copied() else {
                return Ok(Some(None));
            };
            let px = bitmap_pixels(vm, args[0]);
            if crate::dbg_flag("OVELO_DRAWDBG") {
                eprintln!(
                    "[drawdbg] {c}.draw px={} canvas_arg={:?}",
                    px.as_ref()
                        .map(|(w, h, _)| format!("{w}x{h}"))
                        .unwrap_or_else(|| "-".into()),
                    args.get(1)
                );
            }
            // ColorDrawable: fill the drawable's bounds.
            if px.is_none() {
                if let (V::Ref(dh), Some(V::I32(argb))) = (
                    args.first().copied().unwrap_or(V::I32(0)),
                    args.first().and_then(|a| match a {
                        V::Ref(h) => pseudo_get(vm, *h, P_DRAW_COLOR),
                        _ => None,
                    }),
                ) {
                    let (l, t, r, b) = rect_edges(vm, bounds_h(vm, dh).unwrap_or(0));
                    if r > l && b > t {
                        gfx::rec(
                            vm,
                            canvas,
                            CanvasOp::Rect {
                                l: l as f32,
                                t: t as f32,
                                r: r as f32,
                                b: b as f32,
                                paint: PaintState {
                                    argb,
                                    ..PaintState::default()
                                },
                            },
                        );
                    }
                }
            }
            if let Some((sw, sh, rgba)) = px {
                let rect_h = args
                    .first()
                    .and_then(|a| match a {
                        V::Ref(h) => bounds_h(vm, *h),
                        _ => None,
                    })
                    .unwrap_or(0);
                let (l, t, r, b) = rect_edges(vm, rect_h);
                let (x, y, dw, dh) = if r > l && b > t {
                    (l as f32, t as f32, (r - l) as f32, (b - t) as f32)
                } else {
                    (0.0, 0.0, sw as f32, sh as f32)
                };
                gfx::rec(
                    vm,
                    canvas,
                    CanvasOp::Bitmap {
                        x,
                        y,
                        w: dw.max(0.0) as u32,
                        h: dh.max(0.0) as u32,
                        src_w: sw,
                        src_h: sh,
                        rgba,
                        paint: crate::PaintState::default(),
                    },
                );
            }
            Some(None)
        }
        ("Landroid/graphics/Region;", n) => {
            let this = match args.first() {
                Some(&V::Ref(h)) => h,
                _ => 0,
            };
            // Region is tracked as one bounding rect — enough for the
            // view/contentcapture traversal paths that ask getBounds.
            let bounds = |vm: &Vm, h: u32| rect_edges(vm, h);
            Some(match n {
                "<init>" => {
                    let ints: Vec<i32> = args[1..]
                        .iter()
                        .filter(|a| matches!(a, V::I32(_)))
                        .map(|a| i32v(*a))
                        .collect();
                    let (l, t, r, b) = if ints.len() == 4 {
                        (ints[0], ints[1], ints[2], ints[3])
                    } else {
                        match args.get(1) {
                            Some(&V::Ref(src)) => rect_edges(vm, src),
                            _ => (0, 0, 0, 0),
                        }
                    };
                    rect_write(vm, this, l, t, r, b);
                    None
                }
                "set" | "setPath" | "union" | "freeStorage" => {
                    let ints: Vec<i32> = args[1..]
                        .iter()
                        .filter(|a| matches!(a, V::I32(_)))
                        .map(|a| i32v(*a))
                        .collect();
                    let (l, t, r, b) = if ints.len() == 4 {
                        (ints[0], ints[1], ints[2], ints[3])
                    } else {
                        match args.get(1) {
                            Some(&V::Ref(src)) => rect_edges(vm, src),
                            _ => (0, 0, 0, 0),
                        }
                    };
                    if n == "union" {
                        let (l0, t0, r0, b0) = bounds(vm, this);
                        if l0 < r0 && t0 < b0 {
                            rect_write(vm, this, l0.min(l), t0.min(t), r0.max(r), b0.max(b));
                        } else {
                            rect_write(vm, this, l, t, r, b);
                        }
                    } else if n != "freeStorage" {
                        rect_write(vm, this, l, t, r, b);
                    }
                    if n == "set" || n == "union" {
                        Some(V::I32(1))
                    } else {
                        None
                    }
                }
                "setEmpty" => {
                    rect_write(vm, this, 0, 0, 0, 0);
                    Some(V::I32(1))
                }
                "op" => {
                    // op(Rect|Region, Op) — Op: DIFFERENCE=0, INTERSECT=1,
                    // UNION=2, XOR=3, REVERSE_DIFFERENCE=4, REPLACE=5.
                    let op = args.last().map(|v| i64v(*v)).unwrap_or(2);
                    let (src_l, src_t, src_r, src_b) = match args.get(1) {
                        Some(&V::Ref(src)) => rect_edges(vm, src),
                        _ => (0, 0, 0, 0),
                    };
                    let (l, t, r, b) = bounds(vm, this);
                    let empty = !(l < r && t < b);
                    let mut ok = true;
                    match op {
                        1 => {
                            // INTERSECT
                            if empty || src_l >= src_r || src_t >= src_b {
                                rect_write(vm, this, 0, 0, 0, 0);
                                ok = false;
                            } else {
                                rect_write(
                                    vm,
                                    this,
                                    l.max(src_l),
                                    t.max(src_t),
                                    r.min(src_r),
                                    b.min(src_b),
                                );
                                let (nl, nt, nr, nb) = bounds(vm, this);
                                ok = nl < nr && nt < nb;
                            }
                        }
                        2 | 3 => {
                            // UNION / XOR ≈ union of bounds.
                            if empty {
                                rect_write(vm, this, src_l, src_t, src_r, src_b);
                            } else {
                                rect_write(
                                    vm,
                                    this,
                                    l.min(src_l),
                                    t.min(src_t),
                                    r.max(src_r),
                                    b.max(src_b),
                                );
                            }
                        }
                        5 => {
                            // REPLACE
                            rect_write(vm, this, src_l, src_t, src_r, src_b);
                        }
                        _ => {} // DIFFERENCE / REVERSE_DIFFERENCE ≈ no-op
                    }
                    Some(V::I32(ok as i32))
                }
                "getBounds" => {
                    let (l, t, r, b) = bounds(vm, this);
                    if let Some(&V::Ref(out)) = args.get(1) {
                        rect_write(vm, out, l, t, r, b);
                        Some(V::I32((l < r && t < b) as i32))
                    } else {
                        let rh = host(vm, "Landroid/graphics/Rect;", HostState::Empty);
                        if let V::Ref(h) = rh {
                            rect_write(vm, h, l, t, r, b);
                        }
                        Some(rh)
                    }
                }
                "isEmpty" => {
                    let (l, t, r, b) = bounds(vm, this);
                    Some(V::I32(!(l < r && t < b) as i32))
                }
                "contains" | "quickContains" => {
                    let (l, t, r, b) = bounds(vm, this);
                    let x = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                    let y = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
                    Some(V::I32((x >= l && x < r && y >= t && y < b) as i32))
                }
                "quickReject" => {
                    let (l, t, r, b) = bounds(vm, this);
                    let (sl, st, sr, sb) = match args.get(1) {
                        Some(&V::Ref(src)) => rect_edges(vm, src),
                        _ => (0, 0, 0, 0),
                    };
                    Some(V::I32((sr <= l || sl >= r || sb <= t || st >= b) as i32))
                }
                "translate" => {
                    let dx = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                    let dy = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
                    let (l, t, r, b) = bounds(vm, this);
                    rect_write(vm, this, l + dx, t + dy, r + dx, b + dy);
                    if args.len() > 3 {
                        if let Some(&V::Ref(dst)) = args.get(3) {
                            rect_write(vm, dst, l + dx, t + dy, r + dx, b + dy);
                        }
                    }
                    None
                }
                "isComplex" | "isRect" | "isConvex" => {
                    let (l, t, r, b) = bounds(vm, this);
                    Some(V::I32((n != "isComplex" && l < r && t < b) as i32))
                }
                "getBoundaryPath" => Some(V::I32(0)),
                "describeContents" | "writeToParcel" | "equals" | "hashCode" => Some(V::I32(0)),
                _ => return Ok(None),
            })
        }
        ("Landroid/graphics/RectF;", n) => {
            let this = match args.first().copied() {
                Some(V::Ref(h)) => h,
                _ => 0,
            };
            match n {
                "<init>" => {
                    if args.len() >= 5 {
                        rectf_write(
                            vm,
                            this,
                            flt32(args[1]),
                            flt32(args[2]),
                            flt32(args[3]),
                            flt32(args[4]),
                        );
                    } else if let Some(V::Ref(src)) = args.get(1).copied() {
                        let (l, t, r, b) = rectf_edges(vm, src);
                        rectf_write(vm, this, l, t, r, b);
                    } else {
                        rectf_write(vm, this, 0.0, 0.0, 0.0, 0.0);
                    }
                    Some(None)
                }
                "set" => {
                    if args.len() >= 5 {
                        rectf_write(
                            vm,
                            this,
                            flt32(args[1]),
                            flt32(args[2]),
                            flt32(args[3]),
                            flt32(args[4]),
                        );
                    } else if let Some(V::Ref(src)) = args.get(1).copied() {
                        let (l, t, r, b) = rectf_edges(vm, src);
                        rectf_write(vm, this, l, t, r, b);
                    }
                    Some(None)
                }
                "offset" => {
                    let (l, t, r, b) = rectf_edges(vm, this);
                    rectf_write(
                        vm,
                        this,
                        l + flt32(args.get(1).copied().unwrap_or(V::F32(0.0))),
                        t + flt32(args.get(2).copied().unwrap_or(V::F32(0.0))),
                        r + flt32(args.get(1).copied().unwrap_or(V::F32(0.0))),
                        b + flt32(args.get(2).copied().unwrap_or(V::F32(0.0))),
                    );
                    Some(None)
                }
                "width" => {
                    let (l, _, r, _) = rectf_edges(vm, this);
                    Some(Some(V::F32(r - l)))
                }
                "height" => {
                    let (_, t, _, b) = rectf_edges(vm, this);
                    Some(Some(V::F32(b - t)))
                }
                "centerX" => {
                    let (l, _, r, _) = rectf_edges(vm, this);
                    Some(Some(V::F32((l + r) * 0.5)))
                }
                "centerY" => {
                    let (_, t, _, b) = rectf_edges(vm, this);
                    Some(Some(V::F32((t + b) * 0.5)))
                }
                "isEmpty" => {
                    let (l, t, r, b) = rectf_edges(vm, this);
                    Some(Some(V::I32((l >= r || t >= b) as i32)))
                }
                "contains" => {
                    let (l, t, r, b) = rectf_edges(vm, this);
                    let inside = if args.len() >= 4 {
                        let (x, y) = (flt32(args[1]), flt32(args[2]));
                        x >= l && x < r && y >= t && y < b
                    } else if args.len() >= 5 {
                        // contains(l, t, r, b) — true when this rect fully
                        // contains the argument rect.
                        let (al, at, ar, ab) = (
                            flt32(args[1]),
                            flt32(args[2]),
                            flt32(args[3]),
                            flt32(args[4]),
                        );
                        l < r && t < b && l <= al && t <= at && r >= ar && b >= ab
                    } else if let Some(V::Ref(o)) = args.get(1).copied() {
                        let (al, at, ar, ab) = rectf_edges(vm, o);
                        l < r && t < b && l <= al && t <= at && r >= ar && b >= ab
                    } else {
                        false
                    };
                    Some(Some(V::I32(inside as i32)))
                }
                "intersect" => {
                    // intersect(l, t, r, b) or intersect(RectF) — clamps this
                    // rect to the overlap; empty when they do not overlap.
                    let (l, t, r, b) = rectf_edges(vm, this);
                    let (al, at, ar, ab) = if args.len() >= 5 {
                        (flt32(args[1]), flt32(args[2]), flt32(args[3]), flt32(args[4]))
                    } else if let Some(V::Ref(o)) = args.get(1).copied() {
                        rectf_edges(vm, o)
                    } else {
                        (0.0, 0.0, 0.0, 0.0)
                    };
                    let hit = l < ar && al < r && t < ab && at < b;
                    if hit {
                        rectf_write(
                            vm,
                            this,
                            l.max(al),
                            t.max(at),
                            r.min(ar),
                            b.min(ab),
                        );
                    } else {
                        rectf_write(vm, this, 0.0, 0.0, 0.0, 0.0);
                    }
                    Some(Some(V::I32(hit as i32)))
                }
                "intersects" => {
                    // static intersects(RectF, RectF) or instance
                    // intersects(l, t, r, b).
                    let (hit, write_back) = if args.len() >= 2
                        && matches!(args.first(), Some(V::Ref(_)))
                        && matches!(args.get(1), Some(V::Ref(_)))
                        && this == match args.first().copied() { Some(V::Ref(h)) => h, _ => 0 }
                        && args.len() == 2
                    {
                        // static form: both operands are arguments
                        let (l, t, r, b) = rectf_edges(vm, this);
                        let o = match args.get(1).copied() {
                            Some(V::Ref(h)) => h,
                            _ => 0,
                        };
                        let (al, at, ar, ab) = rectf_edges(vm, o);
                        (l < ar && al < r && t < ab && at < b, false)
                    } else if args.len() >= 5 {
                        let (l, t, r, b) = rectf_edges(vm, this);
                        let (al, at, ar, ab) = (
                            flt32(args[1]),
                            flt32(args[2]),
                            flt32(args[3]),
                            flt32(args[4]),
                        );
                        (l < ar && al < r && t < ab && at < b, false)
                    } else {
                        (false, false)
                    };
                    let _ = write_back;
                    Some(Some(V::I32(hit as i32)))
                }
                "setEmpty" => {
                    rectf_write(vm, this, 0.0, 0.0, 0.0, 0.0);
                    Some(None)
                }
                "round" | "roundOut" => {
                    // round(Rect) — write integer-rounded edges into the
                    // argument Rect's pseudo fields.
                    if let Some(V::Ref(o)) = args.get(1).copied() {
                        let (l, t, r, b) = rectf_edges(vm, this);
                        let ir = (
                            l.round() as i32,
                            t.round() as i32,
                            r.round() as i32,
                            b.round() as i32,
                        );
                        for (fname, val) in [
                            ("left", ir.0),
                            ("top", ir.1),
                            ("right", ir.2),
                            ("bottom", ir.3),
                        ] {
                            if let Some(idx) = vm
                                .field_index_of("Landroid/graphics/Rect;", fname)
                                .map(|g| vm.canon_field(g))
                            {
                                pseudo_set(vm, o, idx, V::I32(val));
                            }
                        }
                    }
                    Some(None)
                }
                _ => return Ok(None),
            }
        }
        ("Landroid/graphics/PointF;", n) => {
            let this = match args.first().copied() {
                Some(V::Ref(h)) => h,
                _ => 0,
            };
            match n {
                "<init>" => {
                    if args.len() >= 3 {
                        pointf_write(vm, this, flt32(args[1]), flt32(args[2]));
                    } else if let Some(V::Ref(src)) = args.get(1).copied() {
                        let (x, y) = pointf_xy(vm, src);
                        pointf_write(vm, this, x, y);
                    } else {
                        pointf_write(vm, this, 0.0, 0.0);
                    }
                    Some(None)
                }
                "set" => {
                    if args.len() >= 3 {
                        pointf_write(vm, this, flt32(args[1]), flt32(args[2]));
                    } else if let Some(V::Ref(src)) = args.get(1).copied() {
                        let (x, y) = pointf_xy(vm, src);
                        pointf_write(vm, this, x, y);
                    }
                    Some(None)
                }
                "offset" => {
                    let (x, y) = pointf_xy(vm, this);
                    pointf_write(
                        vm,
                        this,
                        x + flt32(args.get(1).copied().unwrap_or(V::F32(0.0))),
                        y + flt32(args.get(2).copied().unwrap_or(V::F32(0.0))),
                    );
                    Some(None)
                }
                "negate" => {
                    let (x, y) = pointf_xy(vm, this);
                    pointf_write(vm, this, -x, -y);
                    Some(None)
                }
                "equals" => {
                    let (x, y) = pointf_xy(vm, this);
                    let eq = if args.len() >= 3 {
                        x == flt32(args[1]) && y == flt32(args[2])
                    } else {
                        match args.get(1).copied() {
                            Some(V::Ref(other)) if other != 0 => (x, y) == pointf_xy(vm, other),
                            _ => false,
                        }
                    };
                    Some(Some(V::I32(eq as i32)))
                }
                "hashCode" => {
                    let (x, y) = pointf_xy(vm, this);
                    Some(Some(V::I32(
                        x.to_bits() as i32 ^ (y.to_bits() as i32).rotate_left(16),
                    )))
                }
                "toString" => {
                    let (x, y) = pointf_xy(vm, this);
                    Some(Some(jdynstr(vm, &format!("PointF({x}, {y})"))))
                }
                _ => return Ok(None),
            }
        }
        (
            "Landroid/graphics/Point;",
            "<init>" | "set" | "offset" | "negate" | "equals" | "hashCode" | "toString",
        ) => {
            let this = match args.first().copied() {
                Some(V::Ref(h)) => h,
                _ => 0,
            };
            match name {
                "<init>" => {
                    if args.len() >= 3 {
                        point_write(vm, this, i32v(args[1]), i32v(args[2]));
                    } else if let Some(V::Ref(src)) = args.get(1).copied() {
                        let (x, y) = point_xy(vm, src);
                        point_write(vm, this, x, y);
                    }
                    Some(None)
                }
                "set" => {
                    point_write(vm, this, i32v(args[1]), i32v(args[2]));
                    Some(None)
                }
                "offset" => {
                    let (x, y) = point_xy(vm, this);
                    point_write(
                        vm,
                        this,
                        x + i32v(args.get(1).copied().unwrap_or(V::I32(0))),
                        y + i32v(args.get(2).copied().unwrap_or(V::I32(0))),
                    );
                    Some(None)
                }
                "negate" => {
                    let (x, y) = point_xy(vm, this);
                    point_write(vm, this, -x, -y);
                    Some(None)
                }
                "hashCode" => {
                    let (x, y) = point_xy(vm, this);
                    Some(Some(V::I32(x.wrapping_mul(31).wrapping_add(y))))
                }
                "toString" => {
                    let (x, y) = point_xy(vm, this);
                    Some(Some(jdynstr(vm, &format!("Point({x}, {y})"))))
                }
                _ => {
                    let (x, y) = point_xy(vm, this);
                    let eq = if args.len() >= 3 {
                        x == i32v(args[1]) && y == i32v(args[2])
                    } else {
                        match args.get(1).copied() {
                            Some(V::Ref(other)) if other != 0 => (x, y) == point_xy(vm, other),
                            _ => false,
                        }
                    };
                    Some(Some(V::I32(eq as i32)))
                }
            }
        }
        (
            "Landroid/util/AttributeSet;",
            "getAttributeValue"
            | "getAttributeName"
            | "getAttributeResourceValue"
            | "getAttributeIntValue"
            | "getAttributeBooleanValue"
            | "getAttributeFloatValue"
            | "getAttributeCount"
            | "getAttributeNameResource"
            | "getPositionDescription"
            | "getIdAttribute"
            | "getIdAttributeResourceValue"
            | "getClassAttribute"
            | "getStyleAttribute"
            | "getAttributeUnsignedIntValue",
        ) => {
            // An XmlResourceParser receiver IS an AttributeSet too —
            // reads follow its cursor, not this generic stub.
            if let Some(V::Ref(h)) = args.first() {
                if let Some(Obj::Host {
                    state: HostState::Xml { .. },
                    ..
                }) = vm.heap.get(*h)
                {
                    return xml::pull_call(vm, class, name, "()V", args);
                }
            }
            if name.contains("Count")
                || name.contains("Resource")
                || name.contains("Int")
                || name == "getStyleAttribute"
                || name == "getIdAttributeResourceValue"
            {
                Some(Some(args.last().copied().unwrap_or(V::I32(0))))
            } else if name == "getAttributeBooleanValue" {
                Some(Some(V::I32(0)))
            } else {
                Some(Some(V::Ref(0)))
            }
        }
        ("Landroid/util/Patterns;", _) => Some(Some(V::Ref(0))),
        ("Landroid/util/Size;", "getWidth" | "getHeight") => Some(Some(V::I32(0))),
        ("Landroid/graphics/drawable/BitmapDrawable;", "<init>") => {
            // Keep the Bitmap arg discoverable: the renderer walks an
            // ImageView's drawable fields for pixels (and getBitmap
            // reads them back). Signatures: (Resources, Bitmap),
            // (Bitmap), (Resources, Bitmap, Paint), (Resources,
            // DisplayMetrics, Bitmap, Paint).
            if let Some(V::Ref(this)) = args.first() {
                let bm = args[1..]
                    .iter()
                    .find(|a| bitmap_dims(vm, **a) != (0, 0))
                    .copied();
                if let Some(bm) = bm {
                    pseudo_set(vm, *this, P_BITMAP_SLOT, bm);
                }
            }
            Some(None)
        }
        ("Landroid/graphics/drawable/LayerDrawable;", "<init>")
        | ("Landroid/graphics/drawable/TransitionDrawable;", "<init>") => {
            // Keep the `Drawable[]` layers arg discoverable: the
            // renderer's bitmap field-walk descends into it to reach
            // the wrapped drawables (Glide fades through a
            // TransitionDrawable).
            if let Some(V::Ref(this)) = args.first() {
                let layers = args[1..]
                    .iter()
                    .find(|a| {
                        matches!(a, V::Ref(h)
                            if matches!(vm.heap.get(*h), Some(Obj::Array { .. })))
                    })
                    .copied();
                if let Some(l) = layers {
                    pseudo_set(vm, *this, P_LAYERS, l);
                }
            }
            Some(None)
        }
        ("Landroid/graphics/drawable/TransitionDrawable;", "startTransition")
        | ("Landroid/graphics/drawable/TransitionDrawable;", "resetTransition")
        | ("Landroid/graphics/drawable/TransitionDrawable;", "reverseTransition") => {
            // Crossfade frames are not animated; the layered drawables
            // remain composited in order, which is the settled end state.
            Some(None)
        }
        ("Landroid/graphics/drawable/LayerDrawable;", "findDrawableByLayerId") => {
            // Layers are kept in P_LAYERS as a drawable array; per-layer
            // ids surface from XML inflation as the view-id pseudo slot.
            // Absent any match the honest answer is null.
            let want = args.get(1).copied().map(i32v).unwrap_or(0);
            let mut found = V::Ref(0);
            if let Some(V::Ref(this)) = args.first() {
                // The layers array may live on a sibling object rather than
                // the receiver: mutate()/constantState sharing hands the app
                // a different drawable instance than the one inflation
                // stamped (keyboard preview backgrounds crash on this).
                // Fall back to a one-level field walk for the carrier.
                let mut carriers = vec![*this];
                if pseudo_get(vm, *this, P_LAYERS).is_none() {
                    if let Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) =
                        vm.heap.get(*this)
                    {
                        for v in fields.values() {
                            if let V::Ref(nh) = v {
                                if *nh != 0 && pseudo_get(vm, *nh, P_LAYERS).is_some() {
                                    carriers.push(*nh);
                                }
                            }
                        }
                    }
                }
                'outer: for c in carriers {
                    if let Some(V::Ref(layers)) = pseudo_get(vm, c, P_LAYERS) {
                        if let Some(Obj::Array { data, .. }) = vm.heap.get(layers) {
                            for d in data.clone() {
                                if let V::Ref(dh) = d {
                                    if pseudo_get(vm, dh, view::P_VIEW_ID).map(i32v) == Some(want) {
                                        found = d;
                                        break 'outer;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Some(Some(found))
        }
        ("Landroid/graphics/drawable/BitmapDrawable;", "getBitmap") => {
            Some(Some(match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_BITMAP_SLOT).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            }))
        }
        ("Landroid/provider/MediaStore$Images$Media;", "getBitmap") => {
            let uri = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let bytes = media_uri_path(vm, &uri)
                .and_then(|p| std::fs::read(io::fspath(vm, &p)).ok())
                .unwrap_or_default();
            Some(bitmap_decode(vm, &bytes))
        }
        ("Landroid/media/ThumbnailUtils;", "createAudioThumbnail" | "createVideoThumbnail") => {
            let path = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let bytes = std::fs::read(io::fspath(vm, &path)).unwrap_or_default();
            Some(match audio_embedded_image(&bytes) {
                Some(img) => bitmap_decode(vm, &img),
                None => Some(V::Ref(0)),
            })
        }
        ("Landroid/graphics/BitmapFactory;", "decodeFile") => {
            let path = sv(vm, args[0]).unwrap_or_default();
            let bytes = std::fs::read(io::fspath(vm, &path)).unwrap_or_default();
            Some(bitmap_decode_opts(vm, &bytes, args))
        }
        ("Landroid/graphics/BitmapFactory;", "decodeByteArray") => {
            let data = match args.first().copied() {
                Some(V::Ref(h)) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => {
                        data.iter().map(|v| i32v(*v) as u8).collect::<Vec<u8>>()
                    }
                    _ => vec![],
                },
                _ => vec![],
            };
            let off = i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize;
            let len =
                i32v(args.get(2).copied().unwrap_or(V::I32(data.len() as i32))).max(0) as usize;
            let bytes = &data[off.min(data.len())..(off + len).min(data.len())];
            Some(bitmap_decode_opts(vm, bytes, args))
        }
        ("Landroid/graphics/BitmapFactory;", "decodeStream") => {
            let bytes = match args.first().copied() {
                Some(V::Ref(h)) => stream_bytes(vm, h),
                _ => vec![],
            };
            Some(bitmap_decode_opts(vm, &bytes, args))
        }
        ("Landroid/graphics/BitmapFactory;", "decodeFileDescriptor") => {
            let bytes = match args.first().copied() {
                Some(V::Ref(h)) => stream_bytes(vm, h),
                _ => vec![],
            };
            Some(bitmap_decode_opts(vm, &bytes, args))
        }
        ("Landroid/graphics/BitmapFactory;", "decodeResource") => {
            // (Resources, resId): vector drawables rasterize too, then
            // fall back to the packaged file's PNG/JPEG decode.
            let res_id = i32v(*args.get(1).unwrap_or(args.first().unwrap_or(&V::I32(0)))) as u32;
            // args[0] is the Resources receiver — its package tag picks
            // the table both for vector rasterization and for the raw
            // PNG/JPEG byte fallback.
            let pkg = match args.first() {
                Some(V::Ref(h)) => pseudo_package(vm, *h),
                _ => None,
            };
            let raster = super::vector::rctx_pkg(vm, pkg.as_deref())
                .and_then(|r| super::vector::drawable_bitmap(r, res_id));
            Some(
                match raster {
                    Some((w, h, rgba)) => Some(V::Ref(vm.alloc_host(
                        "Landroid/graphics/Bitmap;",
                        HostState::Bitmap { w, h, rgba },
                    ))),
                    None => {
                        let bytes = match pkg.as_deref() {
                            Some(p) if !p.is_empty() => resources_for_package(vm, p)
                                .and_then(|r| r.file_path(res_id).and_then(|fp| r.read(fp))),
                            _ => vm
                                .apk_res
                                .as_ref()
                                .and_then(|r| r.file_path(res_id).and_then(|fp| r.read(fp))),
                        }
                        .unwrap_or_default();
                        bitmap_decode(vm, &bytes)
                    }
                },
            )
        }
        (
            "Landroid/graphics/Bitmap;",
            "getWidth" | "getHeight" | "getByteCount" | "getRowBytes" | "hasAlpha" | "isRecycled"
            | "getDensity" | "getGenerationId",
        ) => {
            let (w, h) = bitmap_dims(vm, args[0]);
            Some(Some(match name {
                "getWidth" => V::I32(w as i32),
                "getHeight" => V::I32(h as i32),
                "getByteCount" => V::I32((w * h * 4) as i32),
                "getRowBytes" => V::I32((w * 4) as i32),
                "getDensity" => V::I32(160),
                "isRecycled" => V::I32(0),
                _ => V::I32(1), // hasAlpha / getGenerationId
            }))
        }
        ("Landroid/graphics/Bitmap;", "isMutable") => Some(Some(V::I32(1))),
        ("Landroid/graphics/Bitmap;", "prepareToDraw") => Some(None),
        ("Landroid/graphics/Bitmap;", "getConfig") => Some(Some(lang::enum_const(vm, "Landroid/graphics/Bitmap$Config;", "ARGB_8888"))),
        ("Landroid/graphics/Bitmap;", "getAllocationByteCount") => {
            let n = if let V::Ref(bh) = args[0] {
                match vm.heap.get(bh) {
                    Some(Obj::Host {
                        state: HostState::Bitmap { w, h, .. },
                        ..
                    }) => (*w * *h * 4) as i32,
                    _ => 0,
                }
            } else {
                0
            };
            Some(Some(V::I32(n)))
        }
        ("Landroid/graphics/Bitmap;", "setHasAlpha") | ("Landroid/graphics/Bitmap;", "setDensity") | ("Landroid/graphics/Bitmap;", "setPremultiplied") => Some(None),
        ("Landroid/graphics/Bitmap;", "eraseColor") => {
            if let V::Ref(bh) = args[0] {
                let c = i32v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
                if let Some(Obj::Host {
                    state: HostState::Bitmap { rgba, .. },
                    ..
                }) = vm.heap.get_mut(bh)
                {
                    let mut px = rgba.as_ref().clone();
                    for p in px.as_chunks_mut::<4>().0 {
                        p[0] = ((c >> 16) & 0xff) as u8;
                        p[1] = ((c >> 8) & 0xff) as u8;
                        p[2] = (c & 0xff) as u8;
                        p[3] = ((c >> 24) & 0xff) as u8;
                    }
                    gfx::bitmap_commit(vm, bh, px);
                }
            }
            Some(None)
        }
        ("Landroid/graphics/Bitmap;", "getPixels") => {
            // getPixels(int[] dst, int offset, int stride, int x, int y, int w, int h)
            Some(Some({
                if let Some((bw, bh, rgba)) = bitmap_pixels(vm, args[0]) {
                    if let V::Ref(arr) = args.get(1).copied().unwrap_or(V::I32(0)) {
                        let (off, stride, x0, y0, w, h) = (
                            i32v(args.get(2).copied().unwrap_or(V::I32(0))).max(0) as usize,
                            i32v(args.get(3).copied().unwrap_or(V::I32(0))).max(0) as usize,
                            i32v(args.get(4).copied().unwrap_or(V::I32(0))).max(0) as u32,
                            i32v(args.get(5).copied().unwrap_or(V::I32(0))).max(0) as u32,
                            i32v(args.get(6).copied().unwrap_or(V::I32(0))).max(0) as u32,
                            i32v(args.get(7).copied().unwrap_or(V::I32(0))).max(0) as u32,
                        );
                        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(arr) {
                            for y in 0..h.min(bh.saturating_sub(y0)) {
                                for x in 0..w.min(bw.saturating_sub(x0)) {
                                    let s = (((y0 + y) * bw + (x0 + x)) * 4) as usize;
                                    // Color ints are 0xAARRGGBB.
                                    let v = (rgba[s + 3] as i32) << 24
                                        | (rgba[s] as i32) << 16
                                        | (rgba[s + 1] as i32) << 8
                                        | rgba[s + 2] as i32;
                                    let d = off + y as usize * stride + x as usize;
                                    if let Some(slot) = data.get_mut(d) {
                                        *slot = V::I32(v);
                                    }
                                }
                            }
                        }
                    }
                }
                args[0]
            }))
        }
        ("Landroid/graphics/Bitmap;", "setPixels") => {
            // setPixels(int[] src, int offset, int stride, int x, int y, int w, int h)
            Some(Some({
                if let V::Ref(bh) = args[0] {
                    if let (
                        Some(Obj::Host {
                            state:
                                HostState::Bitmap {
                                    w: bw,
                                    h: bh2,
                                    rgba,
                                },
                            ..
                        }),
                        V::Ref(arr),
                    ) = (vm.heap.get(bh), args.get(1).copied().unwrap_or(V::I32(0)))
                    {
                        if let Some(Obj::Array { data, .. }) = vm.heap.get(arr) {
                            let src: Vec<i32> = data.iter().map(|v| i32v(*v)).collect();
                            let (off, stride, x0, y0, w, h) = (
                                i32v(args.get(2).copied().unwrap_or(V::I32(0))).max(0) as usize,
                                i32v(args.get(3).copied().unwrap_or(V::I32(0))).max(0) as usize,
                                i32v(args.get(4).copied().unwrap_or(V::I32(0))).max(0) as u32,
                                i32v(args.get(5).copied().unwrap_or(V::I32(0))).max(0) as u32,
                                i32v(args.get(6).copied().unwrap_or(V::I32(0))).max(0) as u32,
                                i32v(args.get(7).copied().unwrap_or(V::I32(0))).max(0) as u32,
                            );
                            let mut px = rgba.as_ref().clone();
                            for y in 0..h.min(bh2.saturating_sub(y0)) {
                                for x in 0..w.min(bw.saturating_sub(x0)) {
                                    let v = src
                                        .get(off + y as usize * stride + x as usize)
                                        .copied()
                                        .unwrap_or(0)
                                        as u32;
                                    let d = (((y0 + y) * bw + (x0 + x)) * 4) as usize;
                                    px[d] = ((v >> 16) & 0xFF) as u8;
                                    px[d + 1] = ((v >> 8) & 0xFF) as u8;
                                    px[d + 2] = (v & 0xFF) as u8;
                                    px[d + 3] = ((v >> 24) & 0xFF) as u8;
                                }
                            }
                            gfx::bitmap_commit(vm, bh, px);
                        }
                    }
                }
                args[0]
            }))
        }
        ("Landroid/graphics/Bitmap;", "copyPixelsToBuffer") => {
            // copyPixelsToBuffer(Buffer dst): writes packed ARGB ints —
            // byte order is CPU-native (LE), giving R,G,B,A byte lanes
            // which is what GL_RGBA/ubyte expects on upload.
            Some(Some({
                if let (Some((bw, bh, rgba)), V::Ref(dh)) = (
                    bitmap_pixels(vm, args[0]),
                    args.get(1).copied().unwrap_or(V::I32(0)),
                ) {
                    if let Some(Obj::Host {
                        state: HostState::Slot(V::Ref(arr)),
                        ..
                    }) = vm.heap.get(dh)
                    {
                        let esz = i32v(pseudo_get(vm, dh, super::P_BBUF_ESZ).unwrap_or(V::I32(1)))
                            .clamp(1, 8) as usize;
                        let pos = i32v(pseudo_get(vm, dh, super::P_BBUF_POS).unwrap_or(V::I32(0)))
                            .max(0) as usize;
                        let base = i32v(pseudo_get(vm, dh, super::P_BBUF_BASE).unwrap_or(V::I32(0)))
                            .max(0) as usize;
                        let mut d = base + pos * esz;
                        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(*arr) {
                            let n = ((bw * bh) as usize).min(rgba.len() / 4);
                            for p in 0..n {
                                for k in 0..4 {
                                    if let Some(slot) = data.get_mut(d + k) {
                                        *slot = V::I32(rgba[p * 4 + k] as i8 as i32);
                                    }
                                }
                                d += 4;
                            }
                            pseudo_set(
                                vm,
                                dh,
                                super::P_BBUF_POS,
                                V::I32(pos as i32 + ((bw * bh * 4) / esz as u32) as i32),
                            );
                        }
                    }
                }
                args[0]
            }))
        }
        ("Landroid/graphics/Bitmap;", "copyPixelsFromBuffer") => Some(Some({
            if let (V::Ref(bh), V::Ref(dh)) = (args[0], args.get(1).copied().unwrap_or(V::I32(0))) {
                if let (
                    Some(Obj::Host {
                        state:
                            HostState::Bitmap {
                                w: bw,
                                h: bh2,
                                rgba,
                            },
                        ..
                    }),
                    Some(Obj::Host {
                        state: HostState::Slot(V::Ref(arr)),
                        ..
                    }),
                ) = (vm.heap.get(bh), vm.heap.get(dh))
                {
                    let esz = i32v(pseudo_get(vm, dh, super::P_BBUF_ESZ).unwrap_or(V::I32(1)))
                        .clamp(1, 8) as usize;
                    let pos = i32v(pseudo_get(vm, dh, super::P_BBUF_POS).unwrap_or(V::I32(0)))
                        .max(0) as usize;
                    let base = i32v(pseudo_get(vm, dh, super::P_BBUF_BASE).unwrap_or(V::I32(0)))
                        .max(0) as usize;
                    let mut px = rgba.as_ref().clone();
                    if let Some(Obj::Array { data, .. }) = vm.heap.get(*arr) {
                        let n = ((bw * bh2) as usize).min(px.len() / 4);
                        let mut s = base + pos * esz;
                        for p in 0..n {
                            for k in 0..4 {
                                px[p * 4 + k] =
                                    data.get(s + k).map(|v| i32v(*v) as u8).unwrap_or(0);
                            }
                            s += 4;
                        }
                    }
                    gfx::bitmap_commit(vm, bh, px);
                }
            }
            args[0]
        })),
        ("Landroid/graphics/Bitmap;", "compress") => {
            let encoded = (|| {
                let (w, h, rgba) = bitmap_pixels(vm, args[0])?;
                if w == 0 || h == 0 {
                    return None;
                }
                let format = gfx::enum_name(vm, args.get(1).copied().unwrap_or(V::I32(0)))
                    .unwrap_or_else(|| "PNG".into());
                let quality = i32v(args.get(2).copied().unwrap_or(V::I32(90))).clamp(0, 100) as u8;
                let mut out = Vec::new();
                let ok = if format == "JPEG" {
                    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
                    for px in rgba.as_chunks::<4>().0 {
                        rgb.extend_from_slice(&px[..3]);
                    }
                    use image::ImageEncoder;
                    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
                        .write_image(&rgb, w, h, image::ExtendedColorType::Rgb8)
                        .is_ok()
                } else {
                    use image::ImageEncoder;
                    image::codecs::png::PngEncoder::new(&mut out)
                        .write_image(&rgba, w, h, image::ExtendedColorType::Rgba8)
                        .is_ok()
                };
                ok.then_some(out)
            })();
            let mut ok = false;
            if let (Some(bytes), V::Ref(sh)) = (encoded, args.get(3).copied().unwrap_or(V::I32(0)))
            {
                match vm.heap.get_mut(sh) {
                    Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) => {
                        use std::io::Write;
                        ok = f.write_all(&bytes).is_ok();
                    }
                    Some(Obj::Host {
                        state: HostState::Bytes(data, _),
                        ..
                    }) => {
                        std::rc::Rc::make_mut(data).extend_from_slice(&bytes);
                        ok = true;
                    }
                    _ => {}
                }
            }
            Some(Some(V::I32(ok as i32)))
        }
        ("Landroid/graphics/Bitmap;", "createBitmap" | "createScaledBitmap") => {
            // createBitmap(w, h, Config, ...) / createScaledBitmap(src, w, h, filter)
            let (w, h, src) = if name == "createScaledBitmap" {
                (
                    i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as u32,
                    i32v(args.get(2).copied().unwrap_or(V::I32(0))).max(0) as u32,
                    Some(args[0]),
                )
            } else {
                // API 26 adds a leading nullable DisplayMetrics to the
                // overload Compose uses; static builtins receive every
                // real parameter (there is no implicit `this`).
                let shift = usize::from(sig.starts_with("(Landroid/util/DisplayMetrics;"));
                (
                    i32v(args.get(shift).copied().unwrap_or(V::I32(0))).max(0) as u32,
                    i32v(args.get(shift + 1).copied().unwrap_or(V::I32(0))).max(0) as u32,
                    None,
                )
            };
            let rgba = match src.and_then(|s| bitmap_pixels(vm, s)) {
                Some((sw, sh, px)) => scale_rgba(sw, sh, &px, w, h),
                None => vec![0u8; (w * h * 4) as usize],
            };
            Some(Some(host(
                vm,
                "Landroid/graphics/Bitmap;",
                HostState::Bitmap {
                    w,
                    h,
                    rgba: std::rc::Rc::new(rgba),
                },
            )))
        }
        ("Landroid/util/SizeF;", "getWidth" | "getHeight") => Some(Some(V::F32(0.0))),
        // Fluent builder: setters return `this`, build() mints the config.
        (
            "Landroid/graphics/text/LineBreakConfig$Builder;",
            "setLineBreakStyle" | "setLineBreakWordStyle" | "setHyphenationStyle",
        ) => Some(Some(args[0])),
        ("Landroid/graphics/text/LineBreakConfig$Builder;", "build") => Some(Some(host(
            vm,
            "Landroid/graphics/text/LineBreakConfig;",
            HostState::Empty,
        ))),
        (
            _,
            "createBitmap"
            | "createScaledBitmap"
            | "decodeResource"
            | "decodeFile"
            | "decodeStream"
            | "decodeByteArray"
            | "decodeFileDescriptor"
            | "inflate"
            | "getDrawable"
            | "obtain"
            | "obtainStyledAttributes",
        ) => {
            if name == "inflate" {
                Some(Some(host(
                    vm,
                    "Landroid/content/res/TypedArray;",
                    HostState::Empty,
                )))
            } else if name == "obtainStyledAttributes" {
                Some(Some(view::typed_array(vm, args)))
            } else {
                Some(Some(host(vm, class, HostState::Empty)))
            }
        }
        // Void-only fallbacks — answering `void` for a fluent setter
        // (LineBreakConfig$Builder.setLineBreakStyle → Builder) makes the
        // caller's move-result blow up with `dexrt.result.void`, which
        // unwinds past guest try/finally and leaves Compose's
        // duringMeasureLayout flag stuck. Non-void misses fall through
        // to the proto-typed stub instead.
        (_, n) if (n.starts_with("set") || n.starts_with("draw")) && sig.ends_with(")V") => {
            Some(None)
        }
        (_, n)
            if (n.starts_with("get") || n.starts_with("is") || n.starts_with("has"))
                && (sig.ends_with(")Z") || sig.ends_with(")I")) =>
        {
            Some(Some(V::I32(0)))
        }
        _ => None,
    })
}

// ---------------------------------------------------------------------
// Rect / Drawable bounds helpers

/// `Rect`'s four edges. A guest `rect.left = x` iput lands in the
/// object's canon field map — read it first, pseudo ints second, so
/// methods and direct field access never disagree.
pub(crate) fn rect_edges(vm: &Vm, h: u32) -> (i32, i32, i32, i32) {
    let read = |name: &str, key: u32| -> i32 {
        if let Some(f) = vm
            .field_index_of("Landroid/graphics/Rect;", name)
            .map(|g| vm.canon_field(g))
        {
            if let Some(Obj::Instance { fields, .. } | Obj::Host { fields, .. }) = vm.heap.get(h) {
                if let Some(v) = fields.get(&f) {
                    return i32v(*v);
                }
            }
        }
        i32v(pseudo_get(vm, h, key).unwrap_or(V::I32(0)))
    };
    (
        read("left", P_RECT_L),
        read("top", P_RECT_T),
        read("right", P_RECT_R),
        read("bottom", P_RECT_B),
    )
}

pub(crate) fn rect_write(vm: &mut Vm, h: u32, l: i32, t: i32, r: i32, b: i32) {
    pseudo_set(vm, h, P_RECT_L, V::I32(l));
    pseudo_set(vm, h, P_RECT_T, V::I32(t));
    pseudo_set(vm, h, P_RECT_R, V::I32(r));
    pseudo_set(vm, h, P_RECT_B, V::I32(b));
    // Mirror into the canon field map so a following `iget rect.left`
    // sees the method-side write too.
    for (name, v) in [("left", l), ("top", t), ("right", r), ("bottom", b)] {
        if let Some(f) = vm
            .field_index_of("Landroid/graphics/Rect;", name)
            .map(|g| vm.canon_field(g))
        {
            if let Some(Obj::Instance { fields, .. } | Obj::Host { fields, .. }) =
                vm.heap.get_mut(h)
            {
                fields.insert(f, V::I32(v));
            }
        }
    }
}

/// `Gravity.getAbsoluteGravity`: resolve START/END relative bits
/// against a layout direction (0 = LTR, 1 = RTL).
fn absolute_gravity(gravity: i32, dir: i32) -> i32 {
    let mut result = gravity;
    const RELATIVE_LAYOUT_DIRECTION: i32 = 0x0080_0000;
    const START: i32 = 0x0080_0003;
    const END: i32 = 0x0080_0005;
    const LEFT: i32 = 0x0000_0003;
    const RIGHT: i32 = 0x0000_0005;
    if result > 0 && (result & RELATIVE_LAYOUT_DIRECTION) == RELATIVE_LAYOUT_DIRECTION {
        result &= !RELATIVE_LAYOUT_DIRECTION;
        if dir == 1 {
            if (result & START) == START {
                result = (result & !START) | RIGHT;
            } else if (result & END) == END {
                result = (result & !END) | LEFT;
            }
        } else {
            if (result & START) == START {
                result = (result & !START) | LEFT;
            } else if (result & END) == END {
                result = (result & !END) | RIGHT;
            }
        }
    }
    result
}

/// `Gravity.apply`: place a `w`×`h` child inside `container` per the
/// gravity flags and write the resulting frame into `out`. Without
/// this the AOSP `GravityCompat.apply(container, out)` idiom leaves
/// `out` at (0,0,0,0) — every child then gets `layout(0,0,0,0)`.
#[allow(clippy::too_many_arguments)]
fn gravity_apply(
    vm: &mut Vm,
    gravity: i32,
    w: i32,
    h: i32,
    container: V,
    x_adj: i32,
    y_adj: i32,
    out: V,
    dir: i32,
) {
    let (V::Ref(ch), V::Ref(oh)) = (container, out) else {
        if crate::dbg_flag("OVELO_VIEWDBG") {
            eprintln!("[viewdbg] gravity apply not-refs c={container:?} o={out:?}");
        }
        return;
    };
    if oh == 0 {
        return;
    }
    let (cl, ct, cr, cb) = rect_edges(vm, ch);
    const LEFT: i32 = 0x3;
    const RIGHT: i32 = 0x5;
    const CENTER_H: i32 = 0x1;
    const FILL_H: i32 = 0x7;
    const TOP: i32 = 0x30;
    const BOTTOM: i32 = 0x50;
    const CENTER_V: i32 = 0x10;
    const FILL_V: i32 = 0x70;
    let abs = absolute_gravity(gravity, dir);
    // Unset axes default to TOP|START per AOSP callers (NO_GRAVITY is
    // resolved upstream, but skeleton callers pass it straight in).
    let hg = match abs & FILL_H {
        0 => LEFT,
        m => m,
    };
    let vg = match gravity & FILL_V {
        0 => TOP,
        m => m,
    };
    let (l, r) = match hg {
        FILL_H => (cl + x_adj, cr - x_adj),
        RIGHT => (cr - x_adj - w, cr - x_adj),
        CENTER_H => {
            let lft = cl + (cr - cl - w) / 2 + x_adj;
            (lft, lft + w)
        }
        _ => (cl + x_adj, cl + x_adj + w),
    };
    let (t, b) = match vg {
        FILL_V => (ct + y_adj, cb - y_adj),
        BOTTOM => (cb - y_adj - h, cb - y_adj),
        CENTER_V => {
            let tp = ct + (cb - ct - h) / 2 + y_adj;
            (tp, tp + h)
        }
        _ => (ct + y_adj, ct + y_adj + h),
    };
    if crate::dbg_flag("OVELO_VIEWDBG") {
        eprintln!("[viewdbg] gravity apply h{oh} c=({cl},{ct},{cr},{cb}) -> ({l},{t},{r},{b})");
    }
    rect_write(vm, oh, l, t, r, b);
}

/// `ApplicationInfo` with the path fields populated — guests read
/// `dataDir`/`sourceDir`/`nativeLibraryDir` directly (Korgw seeds its
/// VFS root from `dataDir`) and null paths poison downstream caches.
fn app_info_for_package(vm: &mut Vm, pkg: &str) -> V {
    let installed = installed_apk_info(vm, pkg);
    let h = match host(vm, "Landroid/content/pm/ApplicationInfo;", HostState::Empty) {
        V::Ref(h) => h,
        _ => unreachable!(),
    };
    let data = jstr(vm, &format!("/data/data/{pkg}"));
    let src = jstr(vm, &format!("/data/app/{pkg}/base.apk"));
    let libs = jstr(vm, &format!("/data/app/{pkg}/lib/arm64"));
    let pkg_v = jstr(vm, pkg);
    pseudo_set(vm, h, P_COMPONENT, pkg_v);
    pseudo_set(vm, h, P_PROCESS, pkg_v);
    // Android assigns every installed package a nonzero kernel-style
    // application uid. Persisting real uids is outside the install
    // store, but a deterministic nonzero value keeps legacy package
    // inspectors truthful instead of rendering root-like `uid0`.
    let uid_hash = pkg
        .bytes()
        .fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(u32::from(b)));
    pseudo_set(vm, h, P_APP_UID, V::I32(10_000 + (uid_hash % 90_000) as i32));
    pseudo_set(vm, h, P_DATA, data);
    pseudo_set(vm, h, P_META, src);
    pseudo_set(vm, h, P_FLAGS, libs);
    // ApplicationInfo.metaData — application-scoped manifest <meta-data>
    // keys on the empty owner; CameraX-style library config discovery
    // reads it off the app info object.
    let bundle = meta_bundle(vm, "");
    pseudo_set(vm, h, P_METABUNDLE, bundle);
    let app_class = if vm.guest_package.as_deref() == Some(pkg) {
        vm.guest_app_class.clone()
    } else {
        None
    }
    .or_else(|| {
        installed
            .as_ref()
            .and_then(|i| i.manifest.application_class.clone())
    });
    if let Some(cls) = app_class {
        let cv = jstr(vm, &cls);
        pseudo_set(vm, h, crate::jdk::P_APPCLASS, cv);
    }
    if let Some(cls) = installed
        .as_ref()
        .and_then(|i| i.manifest.app_component_factory.clone())
    {
        let cv = jstr(vm, &cls);
        pseudo_set(vm, h, P_APP_COMPONENT_FACTORY, cv);
    }
    if let Some(info) = installed.as_ref() {
        let flags = if info.manifest.debuggable { 0x2 } else { 0 };
        named_field_write(
            vm,
            h,
            "Landroid/content/pm/ApplicationInfo;",
            "flags",
            V::I32(flags),
        );
        if let Some(min) = info.manifest.min_sdk {
            pseudo_set(vm, h, P_APP_MIN_SDK, V::I32(min as i32));
        }
        if let Some(target) = info.manifest.target_sdk {
            pseudo_set(vm, h, P_APP_TARGET_SDK, V::I32(target as i32));
        }
        if let Some(icon) = info.manifest.icon {
            pseudo_set(vm, h, P_APP_ICON_RES, V::I32(icon as i32));
        }
        match info.manifest.label.clone() {
            Some(ovelo_apk::Value::Reference(r)) => {
                pseudo_set(vm, h, P_APP_LABEL_RES, V::I32(r as i32));
            }
            Some(ovelo_apk::Value::Str(s)) => {
                let sv = jstr(vm, &s);
                pseudo_set(vm, h, P_APP_LABEL_TEXT, sv);
            }
            _ => {}
        }
    }
    let bundle = if let Some(info) = installed.as_ref() {
        meta_bundle_entries(vm, "", &info.manifest.meta_data)
    } else if vm.guest_package.as_deref() == Some(pkg) {
        meta_bundle(vm, "")
    } else {
        host(vm, "Landroid/os/Bundle;", HostState::Map(vec![]))
    };
    pseudo_set(vm, h, P_METABUNDLE, bundle);
    V::Ref(h)
}

fn app_info(vm: &mut Vm) -> V {
    let pkg = vm.guest_package.clone().unwrap_or_else(|| "app".into());
    app_info_for_package(vm, &pkg)
}

/// Pseudo key for the manifest `<meta-data>` Bundle attached to
/// ApplicationInfo/ActivityInfo host objects.
pub const P_METABUNDLE: u32 = u32::MAX - 1020;
pub(crate) const P_APP_UID: u32 = u32::MAX - 1175;
pub(crate) const P_APP_COMPONENT_FACTORY: u32 = u32::MAX - 1176;
pub(crate) const P_STATS_CODE_SIZE: u32 = u32::MAX - 1177;
pub(crate) const P_STATS_DATA_SIZE: u32 = u32::MAX - 1178;
pub(crate) const P_STATS_CACHE_SIZE: u32 = u32::MAX - 1179;
pub(crate) const P_STATS_EXTERNAL_CODE_SIZE: u32 = u32::MAX - 1180;
pub(crate) const P_STATS_EXTERNAL_DATA_SIZE: u32 = u32::MAX - 1181;
pub(crate) const P_STATS_EXTERNAL_CACHE_SIZE: u32 = u32::MAX - 1182;
pub(crate) const P_STATS_EXTERNAL_MEDIA_SIZE: u32 = u32::MAX - 1183;
pub(crate) const P_STATS_EXTERNAL_OBB_SIZE: u32 = u32::MAX - 1184;

/// Build a Bundle of the manifest `<meta-data>` entries belonging to
/// `owner` ("" selects application-scoped entries).
pub fn meta_bundle(vm: &mut Vm, owner: &str) -> V {
    let entries = vm.manifest_meta_data.clone();
    meta_bundle_entries(vm, owner, &entries)
}

fn meta_bundle_entries(
    vm: &mut Vm,
    owner: &str,
    manifest_entries: &[(String, String, ovelo_apk::manifest::Value)],
) -> V {
    use ovelo_apk::manifest::Value as MV;
    let mut entries: Vec<(V, V)> = Vec::new();
    let owned: Vec<(String, MV)> = manifest_entries
        .iter()
        .filter(|(o, _, _)| o == owner)
        .map(|(_, n, v)| (n.clone(), v.clone()))
        .collect();
    for (name, value) in owned {
        let key = jstr(vm, &name);
        let v = match value {
            MV::Str(s) => jstr(vm, &s),
            MV::Int(i) => V::I32(i as i32),
            MV::Bool(b) => V::I32(b as i32),
            MV::Reference(r) => V::I32(r as i32),
            _ => continue,
        };
        entries.push((key, v));
    }
    host(vm, "Landroid/os/Bundle;", HostState::Map(entries))
}

/// `SharedPreferences` host object interned per file name — Android
/// prefs are file-backed, so every getter for one file must share a
/// map (a fresh empty map per call silently dropped every write).
fn xml_unescape(s: &str) -> String {
    s.replace("&#10;", "\n")
        .replace("&#13;", "\r")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\"', "&quot;")
        .replace('\n', "&#10;")
        .replace('\r', "&#13;")
}

fn pref_name(line: &str) -> Option<String> {
    line.split("name=\"")
        .nth(1)
        .and_then(|x| x.split('\"').next())
        .map(xml_unescape)
}

fn pref_strings(line: &str) -> Vec<String> {
    line.split("<string>")
        .skip(1)
        .filter_map(|x| x.split("</string>").next())
        .map(xml_unescape)
        .collect()
}

fn prefs_file(vm: &mut Vm, file: &str) -> V {
    if let Some(&h) = vm.prefs_files.get(file) {
        return V::Ref(h);
    }
    let mut entries = Vec::new();
    let path = io::fspath(vm, &format!("/data/local/ovelo/shared_prefs/{file}.xml"));
    if std::env::var("OVELO_PREFDBG").is_ok() {
        eprintln!(
            "prefdbg load-path file={file} path={} exists={}",
            path.display(),
            path.exists()
        );
    }
    if let Ok(xml) = std::fs::read_to_string(&path) {
        for line in xml.lines().map(str::trim_start) {
            let Some(name) = pref_name(line) else {
                continue;
            };
            let key = jstr(vm, &name);
            // Values load boxed for the same reason editor writes are
            // boxed: getAll() consumers type-check with getClass().
            let v = if line.starts_with("<boolean") {
                Some(boxed_boolean(vm, line.contains("value=\"true\"")))
            } else if line.starts_with("<int") {
                line.split("value=\"")
                    .nth(1)
                    .and_then(|x| x.split('\"').next())
                    .and_then(|x| x.parse::<i32>().ok())
                    .map(|i| boxed_integer(vm, i))
            } else if line.starts_with("<long") {
                line.split("value=\"")
                    .nth(1)
                    .and_then(|x| x.split('\"').next())
                    .and_then(|x| x.parse::<i64>().ok())
                    .map(|l| host(vm, "Ljava/lang/Long;", HostState::Slot(V::I64(l))))
            } else if line.starts_with("<float") {
                line.split("value=\"")
                    .nth(1)
                    .and_then(|x| x.split('\"').next())
                    .and_then(|x| x.parse::<f32>().ok())
                    .map(|f| host(vm, "Ljava/lang/Float;", HostState::Slot(V::F32(f))))
            } else if line.starts_with("<string") {
                line.split_once('>')
                    .and_then(|(_, rest)| rest.split("</string>").next())
                    .map(xml_unescape)
                    .map(|x| jstr(vm, &x))
            } else if line.starts_with("<set") {
                let items = pref_strings(line)
                    .into_iter()
                    .map(|x| jstr(vm, &x))
                    .collect();
                Some(host(
                    vm,
                    "Ljava/util/LinkedHashSet;",
                    HostState::List(items),
                ))
            } else {
                None
            };
            if let Some(v) = v {
                entries.push((key, v));
            }
        }
    }
    let V::Ref(h) = host(
        vm,
        "Landroid/content/SharedPreferences;",
        HostState::Map(entries),
    ) else {
        unreachable!()
    };
    if std::env::var("OVELO_PREFDBG").is_ok() {
        eprintln!("prefdbg load file={file} entries={}", entries_len(vm, h));
    }
    vm.prefs_files.insert(file.to_string(), h);
    V::Ref(h)
}

fn entries_len(vm: &Vm, h: u32) -> usize {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Map(m),
            ..
        }) => m.len(),
        _ => 0,
    }
}

fn save_prefs(vm: &mut Vm, file: &str, h: u32) {
    let Some(Obj::Host {
        state: HostState::Map(m),
        ..
    }) = vm.heap.get(h)
    else {
        return;
    };
    let mut out = String::from("<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n<map>\n");
    for (k, v) in m.clone() {
        let Some(key) = sv(vm, k) else { continue };
        let key = xml_escape(&key);
        // Values are boxed in the map (getAll type-check contract) —
        // unwrap slot-backed Integer/Long/Float/Boolean for serialization.
        let v = match v {
            V::Ref(rh) if rh != 0 => slot_of(vm, rh).unwrap_or(v),
            _ => v,
        };
        match v {
            V::I32(x) => out.push_str(&format!("<int name=\"{key}\" value=\"{x}\" />\n")),
            V::I64(x) => out.push_str(&format!("<long name=\"{key}\" value=\"{x}\" />\n")),
            V::F32(x) => out.push_str(&format!("<float name=\"{key}\" value=\"{x}\" />\n")),
            V::Ref(rh) => {
                if let Some(x) = sv(vm, v) {
                    out.push_str(&format!(
                        "<string name=\"{key}\">{}</string>\n",
                        xml_escape(&x)
                    ));
                } else if let Some(items) = list_snapshot(vm, rh) {
                    let items: Vec<String> = items
                        .iter()
                        .filter_map(|item| sv(vm, *item).map(|x| xml_escape(&x)))
                        .collect();
                    out.push_str(&format!("<set name=\"{key}\">"));
                    for item in items {
                        out.push_str(&format!("<string>{item}</string>"));
                    }
                    out.push_str("</set>\n");
                }
            }
            _ => {}
        }
    }
    out.push_str("</map>\n");
    let path = io::fspath(vm, &format!("/data/local/ovelo/shared_prefs/{file}.xml"));
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, out);
}

/// The drawable's cached bounds Rect handle (None until created).
fn bounds_h(vm: &Vm, h: u32) -> Option<u32> {
    match pseudo_get(vm, h, P_BOUNDS) {
        Some(V::Ref(rh)) => Some(rh),
        _ => None,
    }
}

/// `getBounds()`: lazily create and cache a `Rect` on the drawable so
/// later `setBounds` writes land in the same object the guest reads.
fn bounds_rect(vm: &mut Vm, h: u32) -> V {
    if let Some(rh) = bounds_h(vm, h) {
        return V::Ref(rh);
    }
    let rh = host(vm, "Landroid/graphics/Rect;", HostState::Empty);
    pseudo_set(vm, h, P_BOUNDS, rh);
    rh
}

// ---------------------------------------------------------------------
// Bitmap decode / scale
//

/// Drain an `InputStream`-ish handle to bytes: host Bytes/Path fast
/// path, then a `read(byte[],off,len)` loop for guest wrappers
/// (Glide's RecyclableBufferedInputStream, ContentLengthInputStream…).
fn stream_bytes(vm: &mut Vm, h: u32) -> Vec<u8> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Bytes(b, pos),
            ..
        }) => return b[*pos..].to_vec(),
        Some(Obj::Host {
            state: HostState::Path(p),
            ..
        }) => return std::fs::read(io::fspath(vm, p)).unwrap_or_default(),
        _ => {}
    }
    const CHUNK: usize = 65536;
    let buf = vm.heap.alloc(Obj::Array {
        elem: "B".into(),
        data: vec![V::I32(0); CHUNK],
    });
    let mut out = Vec::new();
    for _ in 0..4096 {
        let r = vm.call_virtual_sig(
            h,
            "read",
            &["[B", "I", "I"],
            &[V::Ref(buf), V::I32(0), V::I32(CHUNK as i32)],
        );
        let n = match r {
            Ok(Some(V::I32(n))) if n > 0 => n as usize,
            _ => break,
        };
        if let Some(Obj::Array { data, .. }) = vm.heap.get(buf) {
            out.extend(data[..n.min(data.len())].iter().map(|v| i32v(*v) as u8));
        } else {
            break;
        }
    }
    out
}

/// Decode real image bytes into a `Bitmap` host object. Empty or
/// undecodable input -> null, matching `BitmapFactory` returning null.
fn bitmap_decode(vm: &mut Vm, bytes: &[u8]) -> Option<V> {
    // Undecodable input -> null, matching `BitmapFactory` returning null
    // for corrupt/unsupported images (guest then null-checks normally).
    let Ok(img) = image::load_from_memory(bytes) else {
        if crate::dbg_flag("OVELO_IMGDBG") {
            eprintln!(
                "[imgdbg] bitmap decode failed bytes={} head={:?}",
                bytes.len(),
                &bytes[..bytes.len().min(16)]
            );
        }
        return Some(V::Ref(0));
    };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(host(
        vm,
        "Landroid/graphics/Bitmap;",
        HostState::Bitmap {
            w,
            h,
            rgba: std::rc::Rc::new(rgba.into_raw()),
        },
    ))
}

/// Embedded image bytes in an ID3v2 APIC frame, when present.
/// WAV files and tagless audio have none; returning `None` lets the
/// caller follow Android's no-artwork path instead of inventing pixels.
fn audio_embedded_image(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 10 || &bytes[..3] != b"ID3" {
        return None;
    }
    let major = bytes[3];
    let syncsafe = |b: &[u8]| -> usize {
        ((b[0] & 0x7f) as usize) << 21
            | ((b[1] & 0x7f) as usize) << 14
            | ((b[2] & 0x7f) as usize) << 7
            | (b[3] & 0x7f) as usize
    };
    let tag_end = (10 + syncsafe(&bytes[6..10])).min(bytes.len());
    let mut pos = 10usize;
    // Skip an extended header when present.
    if bytes[5] & 0x40 != 0 && pos + 4 <= tag_end {
        let ext = if major == 3 {
            u32::from_be_bytes(bytes[pos..pos + 4].try_into().ok()?) as usize
        } else {
            syncsafe(&bytes[pos..pos + 4])
        };
        pos = (pos + ext + usize::from(major == 3) * 4).min(tag_end);
    }
    while pos + 10 <= tag_end {
        let id = &bytes[pos..pos + 4];
        if id == [0, 0, 0, 0] {
            break;
        }
        let size = if major == 4 {
            syncsafe(&bytes[pos + 4..pos + 8])
        } else {
            u32::from_be_bytes(bytes[pos + 4..pos + 8].try_into().ok()?) as usize
        };
        let start = pos + 10;
        let end = start.saturating_add(size).min(tag_end);
        if id == b"APIC" && start + 4 < end {
            let f = &bytes[start..end];
            let encoding = f[0];
            let mut i = 1usize;
            while i < f.len() && f[i] != 0 {
                i += 1;
            }
            i = (i + 2).min(f.len()); // MIME NUL + picture type
                                      // Description is NUL-terminated; UTF-16 encodings use a
                                      // two-byte terminator. Artwork almost always has an empty
                                      // description, so scan conservatively for the terminator.
            if matches!(encoding, 1 | 2) {
                while i + 1 < f.len() && !(f[i] == 0 && f[i + 1] == 0) {
                    i += 2;
                }
                i = (i + 2).min(f.len());
            } else {
                while i < f.len() && f[i] != 0 {
                    i += 1;
                }
                i = (i + 1).min(f.len());
            }
            if i < end - start {
                return Some(f[i..].to_vec());
            }
        }
        pos = end.max(pos + 10);
    }
    None
}

/// Decode honoring `Options.inBitmap`: Glide's BitmapPool pre-allocates
/// the destination Bitmap and reads it back from the options object —
/// ignoring the returned handle would leave the pool bitmap blank.
/// Pixels are scaled into the reused bitmap's dimensions.
fn bitmap_decode_opts(vm: &mut Vm, bytes: &[u8], args: &[V]) -> Option<V> {
    if crate::dbg_flag("OVELO_IMGDBG") {
        eprintln!(
            "[imgdbg] bitmap decode bytes={} png={}",
            bytes.len(),
            bytes.starts_with(b"\x89PNG")
        );
    }
    let in_bm = args.iter().find_map(|a| match a {
        V::Ref(h) if *h != 0 => vm
            .get_object_field(*h, "Landroid/graphics/BitmapFactory$Options;", "inBitmap")
            .and_then(|v| match v {
                V::Ref(b) if b != 0 => Some(b),
                _ => None,
            }),
        _ => None,
    });
    if let Some(in_bm) = in_bm {
        if let Ok(img) = image::load_from_memory(bytes) {
            let rgba = img.to_rgba8();
            let (sw, sh) = rgba.dimensions();
            let raw = rgba.into_raw();
            let dims = match vm.heap.get(in_bm) {
                Some(Obj::Host {
                    state: HostState::Bitmap { w, h, .. },
                    ..
                }) => (*w, *h),
                _ => (0, 0),
            };
            if dims != (0, 0) {
                let px = if dims == (sw, sh) {
                    raw
                } else {
                    scale_rgba(sw, sh, &raw, dims.0, dims.1)
                };
                gfx::bitmap_commit(vm, in_bm, px);
                return Some(V::Ref(in_bm));
            }
        }
    }
    bitmap_decode(vm, bytes)
}

/// (w, h) of a Bitmap host; (0, 0) for anything else.
pub(crate) fn bitmap_dims(vm: &Vm, v: V) -> (u32, u32) {
    match v {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::Bitmap { w, h, .. },
                ..
            }) => (*w, *h),
            _ => (0, 0),
        },
        _ => (0, 0),
    }
}

/// (w, h, pixels) of a Bitmap host — or of a `Drawable`/`ImageView`-
/// like object holding a bitmap in any ref field (BitmapDrawable.mBitmapState.mBitmap,
/// Glide's BitmapDrawable, …).
pub(crate) fn bitmap_pixels(vm: &Vm, v: V) -> Option<(u32, u32, std::rc::Rc<Vec<u8>>)> {
    // Breadth-first wrapper scan: BitmapDrawable/TransitionDrawable
    // graphs contain many unrelated references, and depth-first field
    // order can exhaust the cycle bound before reaching the nearby bitmap.
    let mut seen = hashbrown::HashSet::new();
    let mut queue = std::collections::VecDeque::from([(v, 0u32)]);
    while let Some((cur, depth)) = queue.pop_front() {
        if depth > 8 {
            continue;
        }
        let V::Ref(h) = cur else { continue };
        if !seen.insert(h) {
            continue;
        }
        match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::Bitmap { w, h, rgba },
                ..
            }) => return Some((*w, *h, rgba.clone())),
            Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                for f in fields.values() {
                    queue.push_back((*f, depth + 1));
                }
            }
            // LayerDrawable/TransitionDrawable keep drawables in an array.
            Some(Obj::Array { data, .. }) => {
                for f in data {
                    queue.push_back((*f, depth + 1));
                }
            }
            _ => {}
        }
    }
    None
}

/// Nearest-neighbor RGBA8 scale.
fn scale_rgba(sw: u32, sh: u32, src: &[u8], dw: u32, dh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return out;
    }
    for y in 0..dh {
        for x in 0..dw {
            let sx = (x * sw / dw).min(sw - 1);
            let sy = (y * sh / dh).min(sh - 1);
            let s = ((sy * sw + sx) * 4) as usize;
            let d = ((y * dw + x) * 4) as usize;
            out[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    out
}

/// Guest filesystem path behind a `content://media/.../<id>` uri (via the
/// runtime's media id table), a `file://` uri, or a raw absolute path.
pub(crate) fn media_uri_path(vm: &Vm, uri: &str) -> Option<String> {
    if uri.is_empty() {
        return None;
    }
    if let Some(rest) = uri.strip_prefix("file://") {
        return Some(db::pct_dec(rest));
    }
    if uri.starts_with('/') {
        return Some(uri.to_string());
    }
    if uri.starts_with("content://media/") {
        // Album-art URIs are keyed by album id, not media row id. Resolving
        // them through the media table can collide with an unrelated image
        // (ovelo's seeded forest.png) and make Glide show it as cover art.
        if uri.contains("/audio/albumart/") {
            return None;
        }
        if let Some(id) = uri.rsplit('/').next().and_then(|t| t.parse::<i64>().ok()) {
            for (data, i) in &vm.media_ids {
                if *i == id {
                    return Some(data.clone());
                }
            }
        }
    }
    if uri.contains("externalstorage.documents") {
        // Return the GUEST path — callers pass it through `io::fspath`
        // which maps the external-storage alias back to external_root.
        let (_id, rel) = db::saf_doc_rel(uri);
        return Some(format!("/storage/emulated/0/{rel}"));
    }
    None
}

// ---------------------------------------------------------------------
// Framework fragments (android.app.*). Pre-appcompat apps put their
// whole content in framework fragments: without a real manager the
// activity inflates its drawer/actionbar shell but the content area
// stays empty (me.tsukanov.counter). The fragment objects themselves
// are dex instances — the manager only tracks attachment and drives
// the view-creating part of the lifecycle.

pub(crate) const P_FRAG_VIEW: u32 = u32::MAX - 930;
pub(crate) const P_FRAG_ACTIVITY: u32 = u32::MAX - 931;
pub(crate) const P_FRAG_TAG: u32 = u32::MAX - 932;
pub(crate) const P_FRAG_CONTAINER: u32 = u32::MAX - 933;
pub(crate) const P_FRAG_MANAGER: u32 = u32::MAX - 934;
pub(crate) const P_FRAG_TX_FM: u32 = u32::MAX - 935;
pub(crate) const P_TAB_TEXT: u32 = u32::MAX - 1160;
pub(crate) const P_TAB_ICON: u32 = u32::MAX - 1161;
pub(crate) const P_TAB_TAG: u32 = u32::MAX - 1162;
pub(crate) const P_TAB_LISTENER: u32 = u32::MAX - 1163;
pub(crate) const P_TAB_DESC: u32 = u32::MAX - 1164;
pub(crate) const P_AB_TABS: u32 = u32::MAX - 1165;
pub(crate) const P_AB_SELECTED: u32 = u32::MAX - 1166;
pub(crate) const P_TAB_POSITION: u32 = u32::MAX - 1167;
pub(crate) const P_FRAG_HAS_MENU: u32 = u32::MAX - 1168;
const P_FRAG_ARGUMENTS: u32 = u32::MAX - 1169;
pub(crate) const P_FRAG_OP: u32 = u32::MAX - 936;
pub(crate) const P_FRAG_PARENTV: u32 = u32::MAX - 937;
pub(crate) const P_FRAG_DIALOG: u32 = u32::MAX - 938;
/// Preference XML resource id captured by addPreferencesFromResource.
pub(crate) const P_FRAG_PREF_XML: u32 = u32::MAX - 1034;
const P_LOADER_MANAGER: u32 = u32::MAX - 1035;
const P_LOADER_CALLBACK: u32 = u32::MAX - 1036;
const P_LOADER_STARTED: u32 = u32::MAX - 1037;
const P_LOADER_CONTEXT: u32 = u32::MAX - 1038;
const P_NOTIF_IMPORTANCE: u32 = u32::MAX - 939;
const P_IMMERSIVE: u32 = u32::MAX - 5053;
pub(crate) const P_AB_DISPLAYOPTS: u32 = u32::MAX - 5054;
const P_AB_NAVMODE: u32 = u32::MAX - 942;

pub(crate) fn ensure_legacy_fragment_manager(vm: &mut Vm, activity: u32) -> u32 {
    if activity == 0 {
        return 0;
    }
    if let Some(V::Ref(fm)) = pseudo_get(vm, activity, P_FRAG_MANAGER) {
        if fm != 0 {
            return fm;
        }
    }
    let fm = vm.alloc_host("Landroid/app/FragmentManager;", HostState::List(vec![]));
    pseudo_set(vm, fm, P_FRAG_ACTIVITY, V::Ref(activity));
    pseudo_set(vm, activity, P_FRAG_MANAGER, V::Ref(fm));
    fm
}

pub(crate) fn register_static_legacy_fragment(
    vm: &mut Vm,
    frag: u32,
    activity: u32,
    container_id: i32,
    tag: V,
) {
    if frag == 0 || activity == 0 {
        return;
    }
    let desc = class_of(vm, V::Ref(frag));
    if !vm.assignable_desc(&desc, "Landroid/app/Fragment;") {
        return;
    }
    let fm = ensure_legacy_fragment_manager(vm, activity);
    if fm == 0 {
        return;
    }
    pseudo_set(vm, frag, P_FRAG_ACTIVITY, V::Ref(activity));
    pseudo_set(vm, frag, P_FRAG_MANAGER, V::Ref(fm));
    pseudo_set(vm, frag, P_FRAG_CONTAINER, V::I32(container_id));
    if !matches!(tag, V::Ref(0)) {
        pseudo_set(vm, frag, P_FRAG_TAG, tag);
    }
    frag_list_push(vm, fm, frag);
}

pub(crate) fn legacy_options_menu_fragments(vm: &mut Vm, activity: u32) -> Vec<u32> {
    let Some(V::Ref(fm)) = pseudo_get(vm, activity, P_FRAG_MANAGER) else {
        return Vec::new();
    };
    frag_entries(vm, fm)
        .into_iter()
        .filter(|frag| pseudo_get(vm, *frag, P_FRAG_HAS_MENU) == Some(V::I32(1)))
        .collect()
}

fn frag_entries(vm: &Vm, fm: u32) -> Vec<u32> {
    match vm.heap.get(fm) {
        Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) => l
            .iter()
            .filter_map(|v| match v {
                V::Ref(h) if *h != 0 => Some(*h),
                _ => None,
            })
            .collect(),
        _ => vec![],
    }
}

fn frag_list_push(vm: &mut Vm, fm: u32, frag: u32) {
    if let Some(Obj::Host {
        state: HostState::List(l),
        ..
    }) = vm.heap.get_mut(fm)
    {
        if !l.contains(&V::Ref(frag)) {
            l.push(V::Ref(frag));
        }
    }
}

fn frag_list_remove(vm: &mut Vm, fm: u32, frag: u32) {
    if let Some(Obj::Host {
        state: HostState::List(l),
        ..
    }) = vm.heap.get_mut(fm)
    {
        l.retain(|v| *v != V::Ref(frag));
    }
}

fn find_container(vm: &mut Vm, container_id: i32) -> u32 {
    for i in (0..vm.view_roots.len()).rev() {
        let r = vm.view_roots[i];
        if let Some(h) = view::find_in_tree(vm, r, container_id) {
            return h;
        }
    }
    0
}

fn default_prefs_name(vm: &Vm) -> String {
    format!(
        "{}_preferences",
        vm.guest_package.as_deref().unwrap_or("app")
    )
}

/// Read a boolean from the default SharedPreferences file — the backing
/// legacy preference rows toggle against.
pub(crate) fn get_default_preference_boolean(vm: &mut Vm, key: &str, default: bool) -> bool {
    let file = default_prefs_name(vm);
    let prefs = prefs_file(vm, &file);
    if let V::Ref(h) = prefs {
        let key_v = jstr(vm, key);
        if let Some(v) = map_get(vm, h, key_v) {
            return i32v(v) != 0;
        }
    }
    default
}

/// Persist a boolean into the default SharedPreferences file.
pub(crate) fn set_default_preference_boolean(vm: &mut Vm, key: &str, value: bool) {
    let file = default_prefs_name(vm);
    let prefs = prefs_file(vm, &file);
    if let V::Ref(h) = prefs {
        let key_v = jstr(vm, key);
        map_put(vm, h, key_v, V::I32(value as i32));
        save_prefs(vm, &file, h);
    }
}

fn pref_text_value(vm: &mut Vm, v: &ovelo_apk::manifest::Value) -> Option<String> {
    match v {
        ovelo_apk::manifest::Value::Str(text) => Some(text.clone()),
        ovelo_apk::manifest::Value::Reference(id) => vm
            .apk_res
            .as_ref()
            .and_then(|r| r.string_of(*id))
            .map(|s| s.to_string()),
        ovelo_apk::manifest::Value::Bool(b) => Some(b.to_string()),
        ovelo_apk::manifest::Value::Int(i) => Some(i.to_string()),
        _ => {
            let value = view::attr_v(vm, v);
            sv(vm, value)
        }
    }
}

fn pref_text_view(vm: &mut Vm, text: &str, size: f32, color: i32) -> u32 {
    let h = vm.alloc_host("Landroid/widget/TextView;", HostState::Empty);
    pseudo_set(vm, h, view::P_IS_VIEW, V::I32(1));
    let text_v = jstr(vm, text);
    pseudo_set(vm, h, view::P_TEXT, text_v);
    pseudo_set(vm, h, view::P_TSIZE, V::F32(size));
    pseudo_set(vm, h, view::P_TCOLOR, V::I32(color));
    pseudo_set(vm, h, view::P_LP_WIDTH, V::I32(-1));
    pseudo_set(vm, h, view::P_LP_HEIGHT, V::I32(-2));
    h
}

/// Materialize a legacy `android.preference.PreferenceFragment`'s XML as
/// host rows: category headers, title+summary pairs, and toggleable
/// CheckBox/Switch rows whose state persists into the default
/// SharedPreferences file. Legacy preference fragments build their list
/// through a platform adapter the dex hierarchy cannot supply on the
/// host, so the runtime renders the XML directly.
fn preference_fragment_view(vm: &mut Vm, fragment: u32) -> V {
    let res_id = match pseudo_get(vm, fragment, P_FRAG_PREF_XML) {
        Some(V::I32(id)) if id > 0 => id as u32,
        _ => return V::Ref(0),
    };
    let Some(doc) = vm.apk_res.as_ref().and_then(|r| r.document(res_id)) else {
        return V::Ref(0);
    };
    let root = vm.alloc_host("Landroid/widget/LinearLayout;", HostState::Empty);
    pseudo_set(vm, root, view::P_IS_VIEW, V::I32(1));
    pseudo_set(vm, root, view::P_IS_GROUP, V::I32(1));
    pseudo_set(vm, root, view::P_ORIENTATION, V::I32(1));
    pseudo_set(vm, root, view::P_LP_WIDTH, V::I32(-1));
    pseudo_set(vm, root, view::P_LP_HEIGHT, V::I32(-1));
    pseudo_set(vm, root, view::P_PAD_L, V::I32(16));
    pseudo_set(vm, root, view::P_PAD_R, V::I32(16));
    pseudo_set(vm, root, view::P_PAD_T, V::I32(12));
    pseudo_set(vm, root, view::P_PAD_B, V::I32(12));
    pseudo_set(vm, root, view::P_BGCOLOR, V::I32(0xffff_ffffu32 as i32));
    for el in doc.iter() {
        let is_category = el.name == "PreferenceCategory";
        let is_preference = el.name.ends_with("Preference");
        if !is_category && !is_preference {
            continue;
        }
        let title = el
            .android("title")
            .and_then(|v| pref_text_value(vm, v))
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        if is_category {
            let head = pref_text_view(vm, &title, 13.0, 0xff76_7676u32 as i32);
            pseudo_set(vm, head, view::P_PAD_T, V::I32(14));
            pseudo_set(vm, head, view::P_PAD_B, V::I32(6));
            view::attach(vm, root, V::Ref(head));
            continue;
        }
        let row = vm.alloc_host("Landroid/widget/LinearLayout;", HostState::Empty);
        pseudo_set(vm, row, view::P_IS_VIEW, V::I32(1));
        pseudo_set(vm, row, view::P_IS_GROUP, V::I32(1));
        pseudo_set(vm, row, view::P_ORIENTATION, V::I32(1));
        pseudo_set(vm, row, view::P_LP_WIDTH, V::I32(-1));
        pseudo_set(vm, row, view::P_LP_HEIGHT, V::I32(-2));
        pseudo_set(vm, row, view::P_PAD_T, V::I32(10));
        pseudo_set(vm, row, view::P_PAD_B, V::I32(10));
        let title_h = pref_text_view(vm, &title, 16.0, 0xff21_2121u32 as i32);
        view::attach(vm, row, V::Ref(title_h));
        if let Some(summary) = el
            .android("summary")
            .and_then(|v| pref_text_value(vm, v))
            .filter(|t| !t.is_empty())
        {
            let summary_h = pref_text_view(vm, &summary, 13.0, 0xff75_7575u32 as i32);
            pseudo_set(vm, summary_h, view::P_PAD_T, V::I32(2));
            view::attach(vm, row, V::Ref(summary_h));
        }
        if el.name == "SwitchPreference" || el.name == "CheckBoxPreference" {
            let key = el
                .android("key")
                .and_then(|v| pref_text_value(vm, v))
                .unwrap_or_default();
            let default = el
                .android("defaultValue")
                .and_then(|v| pref_text_value(vm, v))
                .map(|v| v != "false" && v != "0")
                .unwrap_or(false);
            let state = if key.is_empty() {
                default
            } else {
                get_default_preference_boolean(vm, &key, default)
            };
            let state_h = pref_text_view(
                vm,
                if state { "ON" } else { "OFF" },
                13.0,
                0xff42_85f4u32 as i32,
            );
            pseudo_set(vm, state_h, view::P_PAD_T, V::I32(4));
            if !key.is_empty() {
                let key_v = jstr(vm, &key);
                pseudo_set(vm, row, view::P_PREFERENCE_KEY, key_v);
                pseudo_set(vm, row, view::P_PREFERENCE_STATE_VIEW, V::Ref(state_h));
                pseudo_set(vm, row, view::P_CHECKED, V::I32(state as i32));
                pseudo_set(vm, row, view::P_CLICKABLE, V::I32(1));
            }
            view::attach(vm, row, V::Ref(state_h));
        }
        view::attach(vm, root, V::Ref(row));
    }
    V::Ref(root)
}

/// Drive the view-producing part of the framework fragment lifecycle
/// and attach the resulting view into its container. AOSP orders this
/// through the manager's state machine; the subset here (onCreate →
/// onCreateView → onViewCreated → onStart/onResume) is what content
/// fragments need to materialize.
fn fragment_attach(vm: &mut Vm, fm: u32, frag: u32, container_id: i32, tag: V) {
    if crate::dbg_flag("OVELO_FRAGDBG") {
        eprintln!(
            "[fragdbg] attach frag h{frag} class={} container={container_id:#x}",
            class_of(vm, V::Ref(frag))
        );
    }
    if frag_entries(vm, fm).contains(&frag) {
        return;
    }
    let act = crate::jdk::pseudo_get(vm, fm, P_FRAG_ACTIVITY).unwrap_or(V::Ref(0));
    crate::jdk::pseudo_set(vm, frag, P_FRAG_ACTIVITY, act);
    crate::jdk::pseudo_set(vm, frag, P_FRAG_MANAGER, V::Ref(fm));
    crate::jdk::pseudo_set(vm, frag, P_FRAG_CONTAINER, V::I32(container_id));
    if !matches!(tag, V::Ref(0)) {
        crate::jdk::pseudo_set(vm, frag, P_FRAG_TAG, tag);
    }
    let create_r = vm.call_virtual_rt(frag, "onCreate", &[V::Ref(0)]);
    if crate::dbg_flag("OVELO_FRAGDBG") {
        match &create_r {
            Err(crate::E::Throw(h)) => eprintln!("[fragdbg]   onCreate THROW h{h}"),
            Err(crate::E::Vm(e)) => eprintln!("[fragdbg]   onCreate VMERR {e}"),
            Ok(_) => eprintln!("[fragdbg]   onCreate ok"),
        }
    }
    let container = if container_id != 0 {
        find_container(vm, container_id)
    } else {
        0
    };
    let inf = view::inflater(vm, Some(act));
    let view_r = vm.call_virtual_rt(
        frag,
        "onCreateView",
        &[inf, V::Ref(container), V::Ref(0)],
    );
    if crate::dbg_flag("OVELO_FRAGDBG") {
        if let Err(e) = &view_r {
            match e {
                crate::E::Throw(h) => eprintln!("[fragdbg]   onCreateView THROW h{h}"),
                _ => eprintln!("[fragdbg]   onCreateView VMERR"),
            }
        }
    }
    let view = match view_r.ok().flatten() {
        Some(V::Ref(0)) | None => {
            // Legacy PreferenceFragment: the platform builds the list
            // through a host-side adapter the dex hierarchy cannot
            // supply, so onCreateView resolves to nothing. Materialize
            // the preference XML directly instead.
            let fallback = preference_fragment_view(vm, frag);
            if matches!(fallback, V::Ref(0)) {
                Some(V::Ref(0))
            } else {
                Some(fallback)
            }
        }
        other => other,
    };
    if crate::dbg_flag("OVELO_FRAGDBG") {
        eprintln!("[fragdbg]   onCreateView -> {view:?} container h{container}");
    }
    if let Some(V::Ref(v)) = view {
        if v != 0 {
            crate::jdk::pseudo_set(vm, frag, P_FRAG_VIEW, V::Ref(v));
            if container != 0 {
                crate::jdk::pseudo_set(vm, frag, P_FRAG_PARENTV, V::Ref(container));
                let _ = vm.call_virtual(container, "addView", &[V::Ref(v)]);
            }
            let _ = vm.call_virtual_rt(frag, "onViewCreated", &[V::Ref(v), V::Ref(0)]);
        }
    }
    // DialogFragment: the content is a dialog built in `onCreateDialog`,
    // not a view — dex subclasses override it, plain fragments don't
    // resolve it at all and error quietly. A returned dialog is shown
    // like the framework's own `DialogFragment` lifecycle would.
    let dlg = vm
        .call_virtual_rt(frag, "onCreateDialog", &[V::Ref(0)])
        .ok()
        .flatten();
    if let Some(V::Ref(d)) = dlg {
        if d != 0 {
            if crate::dbg_flag("OVELO_FRAGDBG") {
                eprintln!("[fragdbg]   onCreateDialog -> h{d}");
            }
            crate::jdk::pseudo_set(vm, frag, P_FRAG_DIALOG, V::Ref(d));
            let _ = vm.call_virtual(d, "show", &[]);
        }
    }
    frag_list_push(vm, fm, frag);
    // Real Android caps fragment lifecycle progression at the host
    // activity's state: a fragment committed during the activity's
    // onCreate must NOT see onStart/onResume inside that onCreate —
    // its events arrive once the activity itself gets there. Driving
    // them synchronously here let legacy ReportFragments dispatch
    // ON_START/ON_RESUME into the activity's LifecycleRegistry before
    // performRestore ran, and savedstate's initialization-stage check
    // threw (simplemobiletools calculator). Defer the lifecycle tail to
    // the frame loop — post-onCreate ordering matches the platform.
    if !vm.pending_frag_lifecycle.contains(&frag) {
        vm.pending_frag_lifecycle.push(frag);
    }
}

/// Deliver the deferred lifecycle tail for freshly attached fragments.
/// Runs from the frame loop — after the activity's own callbacks — so
/// fragment events never precede the host activity stage they mirror.
/// onActivityCreated rides first: legacy ReportFragment dispatches the
/// owner's ON_CREATE from it, which is the only ON_CREATE source on
/// pre-2.2 androidx (no ALC registration in those versions).
pub fn flush_fragment_lifecycle(vm: &mut Vm) {
    let pending: Vec<u32> = std::mem::take(&mut vm.pending_frag_lifecycle);
    for frag in pending {
        // Fragments detached in the meantime skip the tail entirely —
        // same as the platform dropping events for removed fragments.
        if vm.heap.get(frag).is_none() {
            continue;
        }
        let _ = vm.call_virtual_rt(frag, "onActivityCreated", &[V::Ref(0)]);
        let _ = vm.call_virtual_rt(frag, "onStart", &[]);
        let _ = vm.call_virtual_rt(frag, "onResume", &[]);
    }
}

fn fragment_detach(vm: &mut Vm, fm: u32, frag: u32) {
    // DialogFragment removal must also dismiss the dialog it showed —
    // the content of a dialog fragment is not a view in the container
    // but the dialog's own window root. Without this the root stays in
    // the hit-test registry forever: non-cancelable progress dialogs
    // (keepassdx database-open) kept consuming every tap as modal
    // outside-touches long after the task completed.
    if let Some(V::Ref(d)) = crate::jdk::pseudo_get(vm, frag, P_FRAG_DIALOG) {
        if d != 0 {
            crate::jdk::view::dialog_dismiss(vm, d);
            let _ = vm.call_virtual(d, "dismiss", &[]);
            crate::jdk::pseudo_set(vm, frag, P_FRAG_DIALOG, V::Ref(0));
        }
    }
    if let (Some(V::Ref(v)), Some(V::Ref(parent))) = (
        crate::jdk::pseudo_get(vm, frag, P_FRAG_VIEW),
        crate::jdk::pseudo_get(vm, frag, P_FRAG_PARENTV),
    ) {
        if v != 0 && parent != 0 {
            let _ = vm.call_virtual(parent, "removeView", &[V::Ref(v)]);
        }
    }
    let _ = vm.call_virtual_rt(frag, "onPause", &[]);
    let _ = vm.call_virtual_rt(frag, "onStop", &[]);
    let _ = vm.call_virtual_rt(frag, "onDestroyView", &[]);
    frag_list_remove(vm, fm, frag);
}

fn fragment_tx_commit(vm: &mut Vm, tx: u32) {
    let fm = match crate::jdk::pseudo_get(vm, tx, P_FRAG_TX_FM) {
        Some(V::Ref(h)) => h,
        _ => return,
    };
    let ops: Vec<u32> = match vm.heap.get(tx) {
        Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) => l
            .iter()
            .filter_map(|v| match v {
                V::Ref(h) if *h != 0 => Some(*h),
                _ => None,
            })
            .collect(),
        _ => vec![],
    };
    if let Some(Obj::Host {
        state: HostState::List(l),
        ..
    }) = vm.heap.get_mut(tx)
    {
        l.clear();
    }
    for op in ops {
        let kind = match crate::jdk::pseudo_get(vm, op, P_FRAG_OP) {
            Some(V::I32(k)) => k,
            _ => continue,
        };
        let frag = match vm.heap.get(op) {
            Some(Obj::Host {
                state: HostState::Slot(V::Ref(f)),
                ..
            }) => *f,
            _ => continue,
        };
        let container = match crate::jdk::pseudo_get(vm, op, P_FRAG_CONTAINER) {
            Some(V::I32(c)) => c,
            _ => 0,
        };
        let tag = crate::jdk::pseudo_get(vm, op, P_FRAG_TAG).unwrap_or(V::Ref(0));
        match kind {
            1 | 2 => {
                if kind == 2 {
                    // replace: detach fragments currently in this container.
                    for f in frag_entries(vm, fm) {
                        if crate::jdk::pseudo_get(vm, f, P_FRAG_CONTAINER)
                            == Some(V::I32(container))
                        {
                            fragment_detach(vm, fm, f);
                        }
                    }
                }
                fragment_attach(vm, fm, frag, container, tag);
            }
            3 | 5 => fragment_detach(vm, fm, frag),
            4 => {
                // AOSP attach re-creates the view of a still-registered
                // fragment. This runtime's detach unregisters, so attach
                // re-runs the full add path against the container the
                // original add recorded — the observable end state (view
                // back in the container, fragment reachable through the
                // manager) matches either way.
                let container = crate::jdk::pseudo_get(vm, frag, P_FRAG_CONTAINER)
                    .map(i32v)
                    .unwrap_or(0);
                let tag = crate::jdk::pseudo_get(vm, frag, P_FRAG_TAG).unwrap_or(V::Ref(0));
                fragment_attach(vm, fm, frag, container, tag);
            }
            _ => {}
        }
    }
}

pub(crate) fn actionbar_tabs_list(vm: &mut Vm, bar: u32) -> u32 {
    if let Some(V::Ref(list)) = pseudo_get(vm, bar, P_AB_TABS) {
        if list != 0 {
            return list;
        }
    }
    let list = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
    if let V::Ref(h) = list {
        pseudo_set(vm, bar, P_AB_TABS, V::Ref(h));
        return h;
    }
    0
}

pub(crate) fn actionbar_tabs(vm: &Vm, bar: u32) -> Vec<V> {
    match pseudo_get(vm, bar, P_AB_TABS) {
        Some(V::Ref(list)) => match vm.heap.get(list) {
            Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) => items.clone(),
            _ => vec![],
        },
        _ => vec![],
    }
}

/// Select a legacy actionbar tab and drive the TabListener lifecycle the
/// way `android.app.ActionBar` does: unselect the old tab, select the new
/// one, and commit the fragment transaction the listener recorded its
/// content swaps into. Without the transaction the listener's
/// replace/attach calls vanish and the tab strip flips nothing.
pub(crate) fn actionbar_select_tab(vm: &mut Vm, bar: u32, index: i32) {
    let tabs = actionbar_tabs(vm, bar);
    let Some(tab) = tabs.get(index.max(0) as usize).copied() else {
        return;
    };
    let cur = pseudo_get(vm, bar, P_AB_SELECTED).map(i32v).unwrap_or(-1);
    let activity = match pseudo_get(vm, bar, view::P_ACTIONBAR_ACTIVITY) {
        Some(V::Ref(a)) => a,
        _ => 0,
    };
    let fm = match pseudo_get(vm, activity, P_FRAG_MANAGER) {
        Some(V::Ref(h)) if h != 0 => h,
        _ => {
            let h = vm.alloc_host("Landroid/app/FragmentManager;", HostState::List(vec![]));
            pseudo_set(vm, h, P_FRAG_ACTIVITY, V::Ref(activity));
            pseudo_set(vm, activity, P_FRAG_MANAGER, V::Ref(h));
            h
        }
    };
    let txv = vm.alloc_host("Landroid/app/FragmentTransaction;", HostState::List(vec![]));
    pseudo_set(vm, txv, P_FRAG_TX_FM, V::Ref(fm));
    let tx = V::Ref(txv);
    if cur != index {
        if let Some(Some(V::Ref(oldh))) = (cur >= 0)
            .then(|| tabs.get(cur as usize).copied())
            .flatten()
            .map(|v| match v {
                V::Ref(h) => Some(V::Ref(h)),
                _ => None,
            })
        {
            if let Some(V::Ref(listener)) = pseudo_get(vm, oldh, P_TAB_LISTENER) {
                let _ = vm.call_virtual(listener, "onTabUnselected", &[V::Ref(oldh), tx]);
            }
        }
        pseudo_set(vm, bar, P_AB_SELECTED, V::I32(index));
        if let V::Ref(tabh) = tab {
            pseudo_set(vm, tabh, P_TAB_POSITION, V::I32(index));
            if let Some(V::Ref(listener)) = pseudo_get(vm, tabh, P_TAB_LISTENER) {
                let _ = vm.call_virtual(listener, "onTabSelected", &[tab, tx]);
            }
        }
    } else if let V::Ref(tabh) = tab {
        // Reselecting the current tab still fires onTabReselected.
        if let Some(V::Ref(listener)) = pseudo_get(vm, tabh, P_TAB_LISTENER) {
            let _ = vm.call_virtual(listener, "onTabReselected", &[tab, tx]);
        }
    }
    fragment_tx_commit(vm, txv);
}

fn fragment_manager_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let V::Ref(fm) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return None;
    };
    match name {
        // Lifecycle-callback registration: the androidx fragment host path
        // drives lifecycle directly; registered app-level observers are
        // rare and never load-bearing for boot, so registration absorbs.
        "registerFragmentLifecycleCallbacks" | "unregisterFragmentLifecycleCallbacks" => Some(None),
        "beginTransaction" => {
            let tx = vm.alloc_host("Landroid/app/FragmentTransaction;", HostState::List(vec![]));
            crate::jdk::pseudo_set(vm, tx, P_FRAG_TX_FM, V::Ref(fm));
            Some(Some(V::Ref(tx)))
        }
        "findFragmentByTag" => {
            let want = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let hit = frag_entries(vm, fm).into_iter().find(|f| {
                crate::jdk::pseudo_get(vm, *f, P_FRAG_TAG)
                    .and_then(|v| sv(vm, v))
                    .map(|t| t == want)
                    .unwrap_or(false)
            });
            Some(Some(V::Ref(hit.unwrap_or(0))))
        }
        "findFragmentById" => {
            let want = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let hit = frag_entries(vm, fm).into_iter().find(|f| {
                crate::jdk::pseudo_get(vm, *f, P_FRAG_CONTAINER) == Some(V::I32(want))
            });
            Some(Some(V::Ref(hit.unwrap_or(0))))
        }
        "executePendingTransactions" => {
            let pending: Vec<u32> = std::mem::take(&mut vm.pending_frag_tx);
            for t in pending {
                fragment_tx_commit(vm, t);
            }
            Some(Some(V::I32(1)))
        }
        "popBackStackImmediate" => Some(Some(V::I32(1))),
        "popBackStack" => Some(None),
        "getBackStackEntryCount" => Some(Some(V::I32(0))),
        "isDestroyed" | "isStateSaved" => Some(Some(V::I32(0))),
        _ => None,
    }
}

fn fragment_tx_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let V::Ref(tx) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return None;
    };
    match name {
        "attach" | "detach" => {
            // AOSP detach tears down the fragment's view but keeps it
            // registered with the manager; attach re-creates the view in
            // the container the original add used. Legacy tab listeners
            // swap content almost exclusively through this pair.
            let kind = if name == "attach" { 4 } else { 5 };
            let frag = args[1..]
                .iter()
                .filter_map(|a| match a {
                    V::Ref(h) if *h != 0 => Some(*h),
                    _ => None,
                })
                .next()
                .unwrap_or(0);
            if frag != 0 {
                let op =
                    vm.alloc_host("Landroid/app/FragmentTransaction;", HostState::Slot(V::Ref(frag)));
                crate::jdk::pseudo_set(vm, op, P_FRAG_OP, V::I32(kind));
                if let Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) = vm.heap.get_mut(tx)
                {
                    l.push(V::Ref(op));
                }
            }
            Some(Some(args[0]))
        }
        "add" | "replace" | "remove" => {
            // Overloads: add(int, Fragment[, String]) / add(Fragment, String)
            // / replace(...) / remove(Fragment). Pick the pieces out of the
            // argument list by type.
            let kind = match name {
                "add" => 1,
                "replace" => 2,
                _ => 3,
            };
            let mut container = 0i32;
            let mut frag = 0u32;
            let mut tag = V::Ref(0);
            for a in &args[1..] {
                match a {
                    V::I32(i) => container = *i,
                    V::Ref(h) if *h != 0 => {
                        if crate::jdk::class_of(vm, *a) == "Ljava/lang/String;" {
                            tag = *a;
                        } else {
                            frag = *h;
                        }
                    }
                    _ => {}
                }
            }
            if crate::dbg_flag("OVELO_FRAGDBG") {
                let argdesc: Vec<String> = args
                    .iter()
                    .map(|a| match a {
                        V::I32(i) => format!("i32:{i:#x}"),
                        V::Ref(h) => format!("ref:h{}({})", h, class_of(vm, *a)),
                        other => format!("{other:?}"),
                    })
                    .collect();
                eprintln!(
                    "[fragdbg] tx op kind={kind} frag h{frag}({}) container={container:#x} args=[{}]",
                    class_of(vm, V::Ref(frag)),
                    argdesc.join(", ")
                );
            }
            if frag == 0 {
                return Some(Some(args[0]));
            }
            let op = vm.alloc_host("Landroid/app/FragmentTransaction;", HostState::Slot(V::Ref(frag)));
            crate::jdk::pseudo_set(vm, op, P_FRAG_OP, V::I32(kind));
            crate::jdk::pseudo_set(vm, op, P_FRAG_CONTAINER, V::I32(container));
            if !matches!(tag, V::Ref(0)) {
                crate::jdk::pseudo_set(vm, op, P_FRAG_TAG, tag);
            }
            if let Some(Obj::Host {
                state: HostState::List(l),
                ..
            }) = vm.heap.get_mut(tx)
            {
                l.push(V::Ref(op));
            }
            Some(Some(args[0]))
        }
        "commit" | "commitAllowingStateLoss" => {
            // AOSP queues the transaction onto the main loop — execution
            // must not reenter the interpreter inside the commit call
            // itself, or the fragment lifecycle corrupts the caller's
            // frame state (KISS blacked its content this way).
            if !vm.pending_frag_tx.contains(&tx) {
                vm.pending_frag_tx.push(tx);
            }
            Some(Some(V::I32(1)))
        }
        "commitNow" | "commitNowAllowingStateLoss" => {
            fragment_tx_commit(vm, tx);
            Some(None)
        }
        // Fluent configuration calls all hand the transaction back.
        "addToBackStack" | "disallowAddToBackStack" | "setTransition" | "setTransitionStyle"
        | "setCustomAnimations" | "setBreadCrumbTitle" | "setBreadCrumbShortTitle"
        | "setBreadCrumbText" | "hide" | "show" | "setPrimaryNavigationFragment"
        | "setReorderingAllowed" => Some(Some(args[0])),
        "isEmpty" => Some(Some(V::I32(0))),
        _ => None,
    }
}

pub(crate) fn is_list_fragment(vm: &mut Vm, frag: u32) -> bool {
    let desc = class_of(vm, V::Ref(frag));
    desc == "Landroid/app/ListFragment;" || vm.assignable_desc(&desc, "Landroid/app/ListFragment;")
}

pub(crate) fn list_fragment_view(vm: &mut Vm, frag: u32) -> V {
    if let Some(v @ V::Ref(h)) = crate::jdk::pseudo_get(vm, frag, P_FRAG_VIEW) {
        if h != 0 {
            return v;
        }
    }
    let list = host(vm, "Landroid/widget/ListView;", HostState::Empty);
    if let V::Ref(h) = list {
        pseudo_set(vm, h, view::P_IS_VIEW, V::I32(1));
        pseudo_set(vm, h, view::P_IS_GROUP, V::I32(1));
        pseudo_set(vm, h, view::P_VIEW_ID, V::I32(0x0102_000a));
        pseudo_set(vm, h, view::P_LP_WIDTH, V::I32(-1));
        pseudo_set(vm, h, view::P_LP_HEIGHT, V::I32(-1));
        crate::jdk::pseudo_set(vm, frag, P_FRAG_VIEW, V::Ref(h));
    }
    list
}

fn loader_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(V::Ref(h)) if *h != 0 => *h,
        _ => 0,
    };
    Ok(match name {
        "<init>" => {
            if let Some(ctx) = args.get(1).copied() {
                pseudo_set(vm, this, P_LOADER_CONTEXT, ctx);
            }
            Some(None)
        }
        "getContext" => Some(Some(pseudo_get(vm, this, P_LOADER_CONTEXT).unwrap_or(V::Ref(0)))),
        "isStarted" => Some(Some(pseudo_get(vm, this, P_LOADER_STARTED).unwrap_or(V::I32(0)))),
        "isReset" | "isAbandoned" => Some(Some(V::I32(0))),
        "takeContentChanged" => Some(Some(V::I32(0))),
        "forceLoad" => {
            let desc = crate::jdk::class_of(vm, V::Ref(this));
            if desc.contains("AsyncTaskLoader")
                || vm.assignable_desc(&desc, "Landroid/content/AsyncTaskLoader;")
            {
                if !vm.pending_loaders.contains(&this) {
                    vm.pending_loaders.push_back(this);
                }
                if crate::dbg_flag("OVELO_LOADERDBG") {
                    eprintln!("[loaderdbg] forceLoad queued h{this}");
                }
            }
            Some(None)
        }
        "deliverResult" => {
            let data = args.get(1).copied().unwrap_or(V::Ref(0));
            if let Some(V::Ref(cb)) = pseudo_get(vm, this, P_LOADER_CALLBACK) {
                if cb != 0 {
                    let finished = vm.call_virtual(cb, "onLoadFinished", &[V::Ref(this), data]);
                    if crate::dbg_flag("OVELO_LOADERDBG") {
                        match &finished {
                            Ok(_) => eprintln!("[loaderdbg] onLoadFinished cb h{cb} ok"),
                            Err(e) => eprintln!("[loaderdbg] onLoadFinished cb h{cb} err {e}"),
                        }
                    }
                }
            }
            Some(None)
        }
        "onStartLoading" => {
            let desc = crate::jdk::class_of(vm, V::Ref(this));
            if desc.contains("AsyncTaskLoader")
                || vm.assignable_desc(&desc, "Landroid/content/AsyncTaskLoader;")
            {
                let forced = vm.call_virtual(this, "forceLoad", &[]);
                if crate::dbg_flag("OVELO_LOADERDBG") {
                    eprintln!("[loaderdbg] start-force h{this} result={}", if forced.is_ok() { "ok" } else { "err" });
                }
            }
            Some(None)
        }
        "onReleaseResources" | "onStopLoading" | "onReset" => Some(None),
        _ => None,
    })
}

pub(crate) fn drain_loaders(vm: &mut Vm) {
    for _ in 0..vm.pending_loaders.len() {
        let Some(loader) = vm.pending_loaders.pop_front() else {
            break;
        };
        if pseudo_get(vm, loader, P_LOADER_STARTED) != Some(V::I32(1)) {
            continue;
        }
        let loaded = vm.call_virtual(loader, "loadInBackground", &[]);
        if crate::dbg_flag("OVELO_LOADERDBG") {
            match &loaded {
                Ok(v) => eprintln!("[loaderdbg] loadInBackground h{loader} ok {v:?}"),
                Err(e) => eprintln!("[loaderdbg] loadInBackground h{loader} err {e}"),
            }
        }
        let Ok(Some(data)) = loaded else {
            continue;
        };
        let delivered = vm.call_virtual(loader, "deliverResult", &[data]);
        if crate::dbg_flag("OVELO_LOADERDBG") {
            match &delivered {
                Ok(_) => eprintln!("[loaderdbg] deliver h{loader} data={data:?} ok"),
                Err(e) => eprintln!("[loaderdbg] deliver h{loader} data={data:?} err {e}"),
            }
        }
    }
}

fn loader_manager_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "initLoader" | "restartLoader" => {
            let cb = args.get(3).copied().unwrap_or(V::Ref(0));
            let id = args.get(1).copied().unwrap_or(V::I32(0));
            let bundle = args.get(2).copied().unwrap_or(V::Ref(0));
            let cbh = match cb {
                V::Ref(h) => h,
                _ => 0,
            };
            let loader = vm
                .call_virtual_rt(cbh, "onCreateLoader", &[id, bundle])
                .ok()
                .flatten()
                .unwrap_or(V::Ref(0));
            if crate::dbg_flag("OVELO_LOADERDBG") {
                eprintln!("[loaderdbg] initLoader cb={cb:?} loader={loader:?}");
            }
            if let V::Ref(h) = loader {
                if h != 0 {
                    pseudo_set(vm, h, P_LOADER_CALLBACK, cb);
                    pseudo_set(vm, h, P_LOADER_STARTED, V::I32(1));
                    if pseudo_get(vm, h, P_LOADER_CONTEXT).is_none() {
                        if let Some(V::Ref(manager)) = args.first().copied() {
                            if let Some(ctx) = pseudo_get(vm, manager, P_LOADER_CONTEXT) {
                                pseudo_set(vm, h, P_LOADER_CONTEXT, ctx);
                            }
                        }
                    }
                    let started = vm.call_virtual(h, "onStartLoading", &[]);
                    if crate::dbg_flag("OVELO_LOADERDBG") {
                        eprintln!("[loaderdbg] onStartLoading h{h} result={}", if started.is_ok() { "ok" } else { "err" });
                    }
                }
            }
            Some(Some(loader))
        }
        "destroyLoader" => Some(None),
        _ => None,
    })
}

fn fragment_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let V::Ref(frag) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return None;
    };
    if name == "instantiate" {
        let fname = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
        let desc = if fname.starts_with('L') {
            fname
        } else {
            format!("L{};", fname.replace('.', "/"))
        };
        return Some(Some(vm.instantiate(&desc).map(V::Ref).unwrap_or(V::Ref(0))));
    }
    match name {
        "onCreateView" if is_list_fragment(vm, frag) => Some(Some(list_fragment_view(vm, frag))),
        "getListView" if is_list_fragment(vm, frag) => Some(Some(list_fragment_view(vm, frag))),
        "setListAdapter" if is_list_fragment(vm, frag) => {
            let adapter = args.get(1).copied().unwrap_or(V::Ref(0));
            crate::jdk::pseudo_set(vm, frag, P_DATA, adapter);
            if let V::Ref(h) = list_fragment_view(vm, frag) {
                let _ = vm.call_virtual(h, "setAdapter", &[adapter]);
            }
            Some(None)
        }
        "getListAdapter" if is_list_fragment(vm, frag) => Some(Some(
            crate::jdk::pseudo_get(vm, frag, P_DATA).unwrap_or(V::Ref(0)),
        )),
        "getView" => Some(Some(
            crate::jdk::pseudo_get(vm, frag, P_FRAG_VIEW).unwrap_or(V::Ref(0)),
        )),
        "getActivity" => Some(Some(
            crate::jdk::pseudo_get(vm, frag, P_FRAG_ACTIVITY).unwrap_or(V::Ref(0)),
        )),
        "getContext" => Some(Some(
            crate::jdk::pseudo_get(vm, frag, P_FRAG_ACTIVITY).unwrap_or(V::Ref(0)),
        )),
        "getTag" => Some(Some(
            crate::jdk::pseudo_get(vm, frag, P_FRAG_TAG).unwrap_or(V::Ref(0)),
        )),
        "getId" => Some(Some(
            crate::jdk::pseudo_get(vm, frag, P_FRAG_CONTAINER).unwrap_or(V::I32(0)),
        )),
        "getFragmentManager" => Some(Some(
            crate::jdk::pseudo_get(vm, frag, P_FRAG_MANAGER).unwrap_or(V::Ref(0)),
        )),
        "addPreferencesFromResource" | "setPreferencesFromResource" => {
            // Legacy PreferenceFragment: capture the XML res id; the
            // fragment attach path materializes it when onCreateView
            // yields nothing (the platform adapter path cannot run on
            // the host).
            if let Some(id) = args.get(1).copied().map(i32v) {
                crate::jdk::pseudo_set(vm, frag, P_FRAG_PREF_XML, V::I32(id));
            }
            Some(None)
        }
        // AOSP: `isAdded` tracks manager membership, not the view —
        // headless fragments (androidx ReportFragment, which gates
        // lifecycle-event propagation for the whole activity) are added
        // and resumed without ever having a view.
        "isAdded" | "isResumed" => {
            let added = match crate::jdk::pseudo_get(vm, frag, P_FRAG_MANAGER) {
                Some(V::Ref(fm)) if fm != 0 => frag_entries(vm, fm).contains(&frag),
                _ => false,
            };
            Some(Some(V::I32(added as i32)))
        }
        "isVisible" => Some(Some(V::I32(
            matches!(crate::jdk::pseudo_get(vm, frag, P_FRAG_VIEW), Some(V::Ref(v)) if v != 0)
                as i32,
        ))),
        "isHidden" | "isDetached" | "isRemoving" => Some(Some(V::I32(0))),
        "setArguments" => {
            crate::jdk::pseudo_set(
                vm,
                frag,
                P_FRAG_ARGUMENTS,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            Some(None)
        }
        "getArguments" => Some(Some(
            crate::jdk::pseudo_get(vm, frag, P_FRAG_ARGUMENTS).unwrap_or(V::Ref(0)),
        )),
        "setHasOptionsMenu" => {
            let enabled = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            crate::jdk::pseudo_set(vm, frag, P_FRAG_HAS_MENU, V::I32((enabled != 0) as i32));
            Some(None)
        }
        "setRetainInstance" | "setUserVisibleHint" => Some(None),
        "startActivity" | "startActivityForResult" => {
            // Legacy Fragment.startActivity is not a no-op base method:
            // it forwards through the host Context/Activity. Detail
            // inspectors use this path for exported component launch
            // buttons, so dropping it makes enabled buttons look dead.
            let act = crate::jdk::pseudo_get(vm, frag, P_FRAG_ACTIVITY).unwrap_or(V::Ref(0));
            if crate::dbg_flag("OVELO_INTENTDBG") {
                eprintln!("[intentdbg] fragment {name} frag={frag} act={act:?} args={args:?}");
            }
            match act {
                V::Ref(h) if h != 0 => {
                    // call_virtual supplies the receiver itself; the
                    // low-level fragment compatibility args still carry
                    // the fragment in slot 0, so forward only the real
                    // method parameters. Duplicating the receiver makes
                    // Context.startActivity read the Activity as its
                    // Intent and silently drop the launch.
                    let forwarded: Vec<V> = args.iter().skip(1).copied().collect();
                    let out = vm
                        .call_virtual(h, name, &forwarded)
                        .ok()
                        .flatten()
                        .unwrap_or(V::I32(0));
                    Some(Some(out))
                }
                _ => Some(None),
            }
        }
        "getLoaderManager" => {
            let act = crate::jdk::pseudo_get(vm, frag, P_FRAG_ACTIVITY).unwrap_or(V::Ref(0));
            match act {
                V::Ref(h) if h != 0 => {
                    let lm = vm
                        .call_virtual(h, "getLoaderManager", &[])
                        .ok()
                        .flatten()
                        .unwrap_or(V::Ref(0));
                    Some(Some(lm))
                }
                _ => Some(Some(V::Ref(0))),
            }
        }
        "getResources" => {
            let act = crate::jdk::pseudo_get(vm, frag, P_FRAG_ACTIVITY).unwrap_or(V::Ref(0));
            let out = match act {
                V::Ref(h) if h != 0 => vm
                    .call_virtual(h, "getResources", &[])
                    .ok()
                    .flatten()
                    .unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            };
            let out = if matches!(out, V::Ref(0)) {
                host(vm, "Landroid/content/res/Resources;", HostState::Empty)
            } else {
                out
            };
            Some(Some(out))
        }
        "getString" | "getText" => {
            let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
            let base = vm
                .apk_res
                .as_ref()
                .and_then(|r| r.string_of(id))
                .unwrap_or("")
                .to_string();
            let formatted = format_resource_string(vm, base, args, 2);
            Some(Some(jstr(vm, &formatted)))
        }
        // Lifecycle callbacks: the framework base implementations are
        // empty — dex subclasses override them, and explicit super.onX()
        // calls correctly execute nothing.
        "onAttach" => {
            if let Some(v @ V::Ref(h)) = args.get(1).copied() {
                if h != 0 {
                    crate::jdk::pseudo_set(vm, frag, P_FRAG_ACTIVITY, v);
                }
            }
            Some(None)
        }
        "onStart" | "onResume" | "onPause" | "onStop" | "onDestroy" | "onDestroyView"
        | "onDetach" | "onViewCreated" | "onActivityCreated" | "onCreate"
        | "onViewStateRestored" | "onSaveInstanceState" | "onPrepareOptionsMenu" => Some(None),
        // DialogFragment.show(fm, tag): AOSP builds a transaction adding
        // the fragment and commits it — the dialog itself is created in
        // the fragment's lifecycle (`onCreateDialog`) when the
        // transaction executes. Queue the same way commit() does.
        "show" | "showNow" => {
            let fm = args.get(1).copied().unwrap_or(V::Ref(0));
            let tag = args.get(2).copied().unwrap_or(V::Ref(0));
            if let V::Ref(fmh) = fm {
                if fmh != 0 {
                    let tx = vm.alloc_host(
                        "Landroid/app/FragmentTransaction;",
                        HostState::List(vec![]),
                    );
                    crate::jdk::pseudo_set(vm, tx, P_FRAG_TX_FM, V::Ref(fmh));
                    let op = vm.alloc_host(
                        "Landroid/app/FragmentTransaction;",
                        HostState::Slot(V::Ref(frag)),
                    );
                    crate::jdk::pseudo_set(vm, op, P_FRAG_OP, V::I32(1));
                    crate::jdk::pseudo_set(vm, op, P_FRAG_CONTAINER, V::I32(0));
                    if !matches!(tag, V::Ref(0)) {
                        crate::jdk::pseudo_set(vm, op, P_FRAG_TAG, tag);
                    }
                    if let Some(Obj::Host {
                        state: HostState::List(l),
                        ..
                    }) = vm.heap.get_mut(tx)
                    {
                        l.push(V::Ref(op));
                    }
                    if name == "showNow" {
                        fragment_tx_commit(vm, tx);
                    } else if !vm.pending_frag_tx.contains(&tx) {
                        vm.pending_frag_tx.push(tx);
                    }
                }
            }
            Some(None)
        }
        "dismiss" | "dismissAllowingStateLoss" => {
            if let Some(V::Ref(fm)) = crate::jdk::pseudo_get(vm, frag, P_FRAG_MANAGER) {
                if fm != 0 {
                    fragment_detach(vm, fm, frag);
                }
            }
            Some(None)
        }
        "getDialog" => Some(Some(
            crate::jdk::pseudo_get(vm, frag, P_FRAG_DIALOG).unwrap_or(V::Ref(0)),
        )),
        _ => None,
    }
}

/// Run deferred fragment transactions at the drain point — the same
/// shape as `pending_recreate`: the dispatch that queued them has fully
/// unwound, so lifecycle reentrancy is safe here.
pub(crate) fn drain_frag_tx(vm: &mut Vm) {
    for tx in std::mem::take(&mut vm.pending_frag_tx) {
        fragment_tx_commit(vm, tx);
    }
}

#[cfg(test)]
mod host_field_tests {
    use super::*;
    unsafe fn libc_close(fd: i32) {
        extern "C" {
            #[link_name = "close"]
            fn c_close(fd: i32) -> i32;
        }
        unsafe { c_close(fd) };
    }

    fn raw_fd_of(path: &std::path::Path) -> i32 {
        use std::os::unix::io::IntoRawFd;
        std::fs::File::open(path).unwrap().into_raw_fd()
    }

    // Regression for the DialogFragment-detach leaf (keepassdx entry-list
    // input blackout): removing a dialog fragment must dismiss its dialog —
    // the dialog root otherwise stays in the hit-test registry forever and
    // a non-cancelable progress dialog consumes every later tap as a modal
    // outside-touch.
    #[test]
    fn fragment_detach_dismisses_dialog() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let frag = vm.alloc_host("Landroidx/fragment/app/DialogFragment;", HostState::Empty);
        let dialog = vm.alloc_host("Landroidx/appcompat/app/AlertDialog;", HostState::Empty);
        let root = vm.alloc_host("Landroid/widget/LinearLayout;", HostState::Empty);
        crate::jdk::pseudo_set(&mut vm, root, view::P_IS_VIEW, V::I32(1));
        crate::jdk::pseudo_set(&mut vm, dialog, view::P_POPUP_ROOT, V::Ref(root));
        crate::jdk::pseudo_set(&mut vm, root, view::P_POPUP_ROOT, V::Ref(dialog));
        crate::jdk::pseudo_set(&mut vm, frag, P_FRAG_DIALOG, V::Ref(dialog));
        vm.view_roots.push(root);
        assert!(vm.view_roots.contains(&root));
        fragment_detach(&mut vm, 0, frag);
        assert!(
            !vm.view_roots.contains(&root),
            "fragment detach must remove the dialog root from hit-test registration"
        );
        assert!(
            matches!(
                crate::jdk::pseudo_get(&vm, dialog, view::P_POPUP_ROOT),
                Some(V::Ref(0)) | None
            ),
            "dialog popup linkage must be cleared"
        );
    }

    // Regression for the file-scheme output stream fix: the tasks.org
    // backup export writes through ContentResolver.openOutputStream with
    // a file:// URI — unhandled, the stream was Empty-backed and swallowed
    // every write, leaving backup.json zero bytes despite worker SUCCESS.
    #[test]
    fn open_output_stream_file_scheme_persists_writes() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let guest = "/data/local/ovelo-openoutputstream-test.json";
        let _ = std::fs::remove_file(io::fspath(&vm, guest));
        let uri = jstr(&mut vm, &format!("file://{guest}"));
        let r = crate::jdk::call(
            &mut vm,
            "Landroid/content/ContentResolver;",
            "openOutputStream",
            "",
            &[V::Ref(0), uri],
        );
        let stream = r.ok().flatten().flatten().expect("stream");
        let sh = match stream {
            V::Ref(h) if h != 0 => h,
            _ => panic!("no stream"),
        };
        // Write bytes through the stream and close it.
        let payload = arr(&mut vm, "B", vec![V::I32(123), V::I32(34), V::I32(125)]);
        let _ = crate::jdk::call(
            &mut vm,
            "Ljava/io/FileOutputStream;",
            "write",
            "",
            &[V::Ref(sh), payload],
        );
        let _ = crate::jdk::call(
            &mut vm,
            "Ljava/io/FileOutputStream;",
            "close",
            "",
            &[V::Ref(sh)],
        );
        let hostpath = io::fspath(&vm, guest);
        let written = std::fs::read(&hostpath).unwrap_or_default();
        assert_eq!(written, vec![123u8, 34, 125], "writes must reach the host file");
    }

    #[test]
    fn package_context_resources_and_assets_retain_target_package() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cx = vm.alloc_host("Landroid/content/ContextWrapper;", HostState::Empty);
        let pkg = jstr(&mut vm, "com.target.app");
        pseudo_set(&mut vm, cx, P_PACKAGE, pkg);

        let resources = crate::jdk::call(
            &mut vm,
            "Landroid/content/ContextWrapper;",
            "getResources",
            "",
            &[V::Ref(cx)],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("resources");
        let rh = match resources {
            V::Ref(h) if h != 0 => h,
            _ => panic!("resources must be a host object"),
        };
        assert_eq!(pseudo_package(&vm, rh).as_deref(), Some("com.target.app"));

        let cached = crate::jdk::call(
            &mut vm,
            "Landroid/content/ContextWrapper;",
            "getResources",
            "",
            &[V::Ref(cx)],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("cached resources");
        assert_eq!(cached, resources);
        assert_eq!(pseudo_package(&vm, rh).as_deref(), Some("com.target.app"));

        let res_assets = crate::jdk::call(
            &mut vm,
            "Landroid/content/res/Resources;",
            "getAssets",
            "",
            &[resources],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("resources assets");
        let rah = match res_assets {
            V::Ref(h) if h != 0 => h,
            _ => panic!("assets must be a host object"),
        };
        assert_eq!(pseudo_package(&vm, rah).as_deref(), Some("com.target.app"));

        let res_assets_again = crate::jdk::call(
            &mut vm,
            "Landroid/content/res/Resources;",
            "getAssets",
            "",
            &[resources],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("cached resources assets");
        assert_eq!(res_assets_again, res_assets);

        let context_assets = crate::jdk::call(
            &mut vm,
            "Landroid/content/ContextWrapper;",
            "getAssets",
            "",
            &[V::Ref(cx)],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("context assets");
        let cah = match context_assets {
            V::Ref(h) if h != 0 => h,
            _ => panic!("assets must be a host object"),
        };
        assert_eq!(pseudo_package(&vm, cah).as_deref(), Some("com.target.app"));
        assert_eq!(context_assets, res_assets);

        let wrapped = vm.alloc_host("Landroid/content/ContextWrapper;", HostState::Empty);
        pseudo_set(&mut vm, wrapped, view::P_CONTEXT, V::Ref(cx));
        let wrapped_resources = crate::jdk::call(
            &mut vm,
            "Landroid/content/ContextWrapper;",
            "getResources",
            "",
            &[V::Ref(wrapped)],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("wrapped resources");
        let wrh = match wrapped_resources {
            V::Ref(h) if h != 0 => h,
            _ => panic!("wrapped resources must be a host object"),
        };
        assert_eq!(pseudo_package(&vm, wrh).as_deref(), Some("com.target.app"));
        assert_eq!(wrapped_resources, resources);

        let explicit_assets = vm.alloc_host("Landroid/content/res/AssetManager;", HostState::Empty);
        let explicit_resources = vm.alloc_host("Landroid/content/res/Resources;", HostState::Empty);
        let _ = crate::jdk::call(
            &mut vm,
            "Landroid/content/res/Resources;",
            "<init>",
            "",
            &[V::Ref(explicit_resources), V::Ref(explicit_assets)],
        );
        let explicit_out = crate::jdk::call(
            &mut vm,
            "Landroid/content/res/Resources;",
            "getAssets",
            "",
            &[V::Ref(explicit_resources)],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("explicit constructor assets");
        assert_eq!(explicit_out, V::Ref(explicit_assets));
    }

    #[test]
    fn resources_metrics_and_configuration_are_stable_per_resources_object() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let resources = vm.alloc_host("Landroid/content/res/Resources;", HostState::Empty);
        let object_call = |vm: &mut Vm, name: &str| {
            crate::jdk::call(
                vm,
                "Landroid/content/res/Resources;",
                name,
                "",
                &[V::Ref(resources)],
            )
            .ok()
            .flatten()
            .flatten()
            .expect("resources object")
        };
        assert_eq!(
            object_call(&mut vm, "getDisplayMetrics"),
            object_call(&mut vm, "getDisplayMetrics")
        );
        assert_eq!(
            object_call(&mut vm, "getConfiguration"),
            object_call(&mut vm, "getConfiguration")
        );

        let other = vm.alloc_host("Landroid/content/res/Resources;", HostState::Empty);
        let other_metrics = crate::jdk::call(
            &mut vm,
            "Landroid/content/res/Resources;",
            "getDisplayMetrics",
            "",
            &[V::Ref(other)],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("other metrics");
        assert_ne!(other_metrics, object_call(&mut vm, "getDisplayMetrics"));
    }

    #[test]
    fn package_context_identity_and_paths_follow_the_target_package() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.guest_package = Some("com.host.app".into());
        let string_call = |vm: &mut Vm, cx: u32, name: &str| {
            match crate::jdk::call(
                vm,
                "Landroid/content/ContextWrapper;",
                name,
                "",
                &[V::Ref(cx)],
            ) {
                Ok(Some(Some(v))) => sv(vm, v),
                _ => panic!("{name} unresolved"),
            }
        };

        let plain = vm.alloc_host("Landroid/content/ContextWrapper;", HostState::Empty);
        assert_eq!(
            string_call(&mut vm, plain, "getPackageName").as_deref(),
            Some("com.host.app")
        );
        assert_eq!(
            string_call(&mut vm, plain, "getPackageCodePath").as_deref(),
            Some("/data/app/com.host.app/base.apk")
        );

        let target = vm.alloc_host("Landroid/content/ContextWrapper;", HostState::Empty);
        let pkg = jstr(&mut vm, "com.target.app");
        pseudo_set(&mut vm, target, P_PACKAGE, pkg);
        assert_eq!(
            string_call(&mut vm, target, "getPackageName").as_deref(),
            Some("com.target.app")
        );
        assert_eq!(
            string_call(&mut vm, target, "getOpPackageName").as_deref(),
            Some("com.target.app")
        );
        assert_eq!(
            string_call(&mut vm, target, "getPackageCodePath").as_deref(),
            Some("/data/app/com.target.app/base.apk")
        );
        assert_eq!(
            string_call(&mut vm, target, "getPackageResourcePath").as_deref(),
            Some("/data/app/com.target.app/base.apk")
        );
        assert_eq!(
            string_call(&mut vm, target, "getProcessName").as_deref(),
            Some("com.host.app")
        );

        let wrapped = vm.alloc_host("Landroid/content/ContextWrapper;", HostState::Empty);
        pseudo_set(&mut vm, wrapped, view::P_CONTEXT, V::Ref(target));
        assert_eq!(
            string_call(&mut vm, wrapped, "getPackageName").as_deref(),
            Some("com.target.app")
        );

        let tag = jstr(&mut vm, "photos");
        let attributed = crate::jdk::call(
            &mut vm,
            "Landroid/content/ContextWrapper;",
            "createAttributionContext",
            "",
            &[V::Ref(target), tag],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("attribution context");
        let ah = match attributed {
            V::Ref(h) if h != 0 => h,
            _ => panic!("attribution context must be non-null"),
        };
        assert_eq!(
            string_call(&mut vm, ah, "getAttributionTag").as_deref(),
            Some("photos")
        );
        assert_eq!(
            string_call(&mut vm, ah, "getPackageName").as_deref(),
            Some("com.target.app")
        );

        match crate::jdk::call(
            &mut vm,
            "Landroid/content/ContextWrapper;",
            "getAttributionTag",
            "",
            &[V::Ref(target)],
        ) {
            Ok(Some(Some(V::Ref(0)))) => {}
            _ => panic!("attribution tag must be null"),
        }
    }

    // invoke-virtual keys on the DECLARING class: Animator.addListener
    // is declared on the base Animator class, so even ObjectAnimator
    // instances are called through Landroid/animation/Animator; — the
    // routing must handle the base descriptor or listeners never
    // register (census: 14 unhandled addListener + 2 cancel per run).
    #[test]
    fn animator_base_class_descriptor_routes_to_implementation() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // Option<Option<V>>: outer Some = handled (inner None for void),
        // outer None = unrouted stub fallthrough.
        let jcall = |vm: &mut Vm, class: &str, name: &str, args: &[V]| {
            crate::jdk::call(vm, class, name, "", args).ok().flatten()
        };
        let vals = arr(&mut vm, "F", vec![V::F32(0.0), V::F32(1.0)]);
        let anim = jcall(&mut vm, "Landroid/animation/ValueAnimator;", "ofFloat", &[vals])
            .and_then(|x| x)
            .expect("animator");
        let h = match anim {
            V::Ref(h) => h,
            _ => panic!("animator not a ref"),
        };
        let listener = host(&mut vm, "Ltest/Listener;", HostState::Empty);
        // Register through the BASE class descriptor — the shape real
        // bytecode uses. Unrouted this returns None (stub fallthrough).
        let r = jcall(
            &mut vm,
            "Landroid/animation/Animator;",
            "addListener",
            &[anim, listener],
        );
        assert!(r.is_some(), "base-descriptor addListener must be handled");
        let registered = vm
            .animators
            .get(&h)
            .map(|st| !st.listeners.is_empty())
            .unwrap_or(false);
        assert!(registered, "listener must reach the animator state");
        // cancel through the base descriptor is handled too.
        let r = jcall(&mut vm, "Landroid/animation/Animator;", "cancel", &[anim]);
        assert!(r.is_some(), "base-descriptor cancel must be handled");
    }

    // onCreatePanelMenu/onPreparePanel must delegate to the options-menu
    // callbacks for feature 0 — unimplemented, the stub answered false
    // and androidx concluded the activity menu was empty.
    #[test]
    fn panel_menu_delegates_to_options_menu() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Act;",
            sup: Some("Landroid/app/Activity;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "onCreateOptionsMenu",
                ret: "Z",
                params: &["Landroid/view/Menu;"],
                is_virtual: true,
                regs: 2,
                ins: 2,
                outs: 0,
                // const/4 v0,#1 ; return v0
                insns: vec![0x1012, 0x000f],
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let act = vm.instantiate("Ltest/Act;").expect("activity class");
        let menu = vm.alloc_host("Landroid/view/Menu;", HostState::Empty);
        let created = crate::jdk::call(
            &mut vm,
            "Landroid/app/Activity;",
            "onCreatePanelMenu",
            "",
            &[V::Ref(act), V::I32(0), V::Ref(menu)],
        );
        match created {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("feature 0 must delegate to onCreateOptionsMenu (true)"),
        }
        let other = crate::jdk::call(
            &mut vm,
            "Landroid/app/Activity;",
            "onCreatePanelMenu",
            "",
            &[V::Ref(act), V::I32(8), V::Ref(menu)],
        );
        match other {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("nonzero feature must answer false"),
        }
    }

    // NetworkRequest.canBeSatisfiedBy: unimplemented, it answered false
    // for everything — androidx.work's SharedNetworkCallback gates all
    // network-constrained work on it, so ConstraintsNotMet cancelled
    // tasks.org's BackupWork/RefreshWork into a reschedule loop.
    #[test]
    fn network_request_can_be_satisfied_by_capability_bits() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/View;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let req = vm.alloc_host("Landroid/net/NetworkRequest;", HostState::Empty);
        // require INTERNET (12) like androidx.work's constraint controller
        pseudo_set(&mut vm, req, P_NET_CAPS, V::I32(1 << 12));
        let offered = vm.alloc_host("Landroid/net/NetworkCapabilities;", HostState::Empty);
        // no pseudo bits: falls back to the host default (INTERNET+VALIDATED)
        let satisfied = network_call(
            &mut vm,
            "Landroid/net/NetworkRequest;",
            "canBeSatisfiedBy",
            "(Landroid/net/NetworkCapabilities;)Z",
            &[V::Ref(req), V::Ref(offered)],
        );
        assert!(
            matches!(satisfied, Some(Some(V::I32(1)))),
            "INTERNET requirement must be satisfied by the host network"
        );
        // a requirement the host lacks (MMS=0) must not be satisfied
        pseudo_set(&mut vm, req, P_NET_CAPS, V::I32(1));
        let unsatisfied = network_call(
            &mut vm,
            "Landroid/net/NetworkRequest;",
            "canBeSatisfiedBy",
            "(Landroid/net/NetworkCapabilities;)Z",
            &[V::Ref(req), V::Ref(offered)],
        );
        assert!(matches!(unsatisfied, Some(Some(V::I32(0)))));
        // transport constraint: request wifi-only, offered cellular-only fails
        pseudo_set(&mut vm, req, P_NET_CAPS, V::I32(0));
        pseudo_set(&mut vm, req, P_NET_TRANSPORTS, V::I32(1 << 1));
        pseudo_set(&mut vm, offered, P_NET_TRANSPORTS, V::I32(1));
        let transport_miss = network_call(
            &mut vm,
            "Landroid/net/NetworkRequest;",
            "canBeSatisfiedBy",
            "(Landroid/net/NetworkCapabilities;)Z",
            &[V::Ref(req), V::Ref(offered)],
        );
        assert!(matches!(transport_miss, Some(Some(V::I32(0)))));
    }

    // Connectivity callbacks must never be delivered inline inside
    // registerNetworkCallback: androidx.work's constraint controller
    // arms its listener state after register returns, so inline delivery
    // is swallowed and the 1000ms fallback declares ConstraintsNotMet.
    #[test]
    fn network_callback_delivery_is_async() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/View;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cm = vm.alloc_host("Landroid/net/ConnectivityManager;", HostState::Empty);
        let cb = vm.alloc_host(
            "Landroid/net/ConnectivityManager$NetworkCallback;",
            HostState::Empty,
        );
        let queued_before = vm.pending_runnables.len();
        network_call(
            &mut vm,
            "Landroid/net/ConnectivityManager;",
            "registerDefaultNetworkCallback",
            "(Landroid/net/ConnectivityManager$NetworkCallback;)V",
            &[V::Ref(cm), V::Ref(cb)],
        );
        assert!(
            vm.pending_runnables.len() > queued_before,
            "the initial callback must be posted, never delivered inline"
        );
        let (r, _) = *vm.pending_runnables.back().unwrap();
        assert_eq!(
            pseudo_get(&vm, r, crate::jdk::P_NETCB_CALLBACK),
            Some(V::Ref(cb))
        );
        assert!(pseudo_get(&vm, r, crate::jdk::P_NETCB_CAPS).is_some());
    }
    use ovelo_dex::testdex::*;
    use hashbrown::HashMap;

    // Legacy PreferenceFragment: addPreferencesFromResource captures the
    // XML res id for the materialization fallback.
    // Fragment attach/detach ops (PR #161 finish): detach unregisters
    // the fragment and attach re-adds it against the recorded container,
    // so a tab listener's detach/attach swap round-trips through the
    // fragment manager instead of vanishing.
    #[test]
    fn fragment_detach_attach_ops_round_trip() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/View;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let activity = vm.alloc_host("Landroid/app/Activity;", HostState::Empty);
        let fm = vm.alloc_host("Landroid/app/FragmentManager;", HostState::List(vec![]));
        pseudo_set(&mut vm, fm, P_FRAG_ACTIVITY, V::Ref(activity));
        let frag = vm.alloc_host("Landroid/app/Fragment;", HostState::Empty);

        // add + commit: fragment registered with its container recorded.
        let tx = vm.alloc_host("Landroid/app/FragmentTransaction;", HostState::List(vec![]));
        pseudo_set(&mut vm, tx, P_FRAG_TX_FM, V::Ref(fm));
        let op = vm.alloc_host("Landroid/app/FragmentTransaction;", HostState::Slot(V::Ref(frag)));
        pseudo_set(&mut vm, op, P_FRAG_OP, V::I32(1));
        pseudo_set(&mut vm, op, P_FRAG_CONTAINER, V::I32(16_908_290));
        if let Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) = vm.heap.get_mut(tx)
        {
            l.push(V::Ref(op));
        }
        fragment_tx_commit(&mut vm, tx);
        assert!(
            frag_entries(&vm, fm).contains(&frag),
            "add must register the fragment"
        );

        // detach op (kind 5): unregisters.
        let tx2 = vm.alloc_host("Landroid/app/FragmentTransaction;", HostState::List(vec![]));
        pseudo_set(&mut vm, tx2, P_FRAG_TX_FM, V::Ref(fm));
        let op = vm.alloc_host("Landroid/app/FragmentTransaction;", HostState::Slot(V::Ref(frag)));
        pseudo_set(&mut vm, op, P_FRAG_OP, V::I32(5));
        if let Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) = vm.heap.get_mut(tx2)
        {
            l.push(V::Ref(op));
        }
        fragment_tx_commit(&mut vm, tx2);
        assert!(
            !frag_entries(&vm, fm).contains(&frag),
            "detach must unregister the fragment"
        );

        // attach op (kind 4): re-registers against the recorded container.
        let tx3 = vm.alloc_host("Landroid/app/FragmentTransaction;", HostState::List(vec![]));
        pseudo_set(&mut vm, tx3, P_FRAG_TX_FM, V::Ref(fm));
        let op = vm.alloc_host("Landroid/app/FragmentTransaction;", HostState::Slot(V::Ref(frag)));
        pseudo_set(&mut vm, op, P_FRAG_OP, V::I32(4));
        if let Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) = vm.heap.get_mut(tx3)
        {
            l.push(V::Ref(op));
        }
        fragment_tx_commit(&mut vm, tx3);
        assert!(
            frag_entries(&vm, fm).contains(&frag),
            "attach must re-register the fragment"
        );
    }

    // Legacy actionbar tabs (PR #161 salvage): addTab auto-selects the
    // first tab firing onTabSelected, and selectTab fires onTabUnselected
    // on the old tab plus onTabSelected on the new one — previously the
    // whole tab surface was a silent no-op so tabbed legacy content never
    // materialized.
    #[test]
    fn actionbar_tab_selection_fires_listener_lifecycle() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/TabListener;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[("I", "calls")],
            methods: vec![
                M {
                    name: "onTabSelected",
                    ret: "V",
                    params: &["Landroid/app/ActionBar$Tab;", "Landroid/app/FragmentTransaction;"],
                    is_virtual: true,
                    regs: 4,
                    ins: 3,
                    outs: 0,
                    insns: vec![0x1012, 0x1059, 0x0000, 0x000e],
                    tries: vec![],
                    lits: &[],
                },
                M {
                    name: "onTabUnselected",
                    ret: "V",
                    params: &["Landroid/app/ActionBar$Tab;", "Landroid/app/FragmentTransaction;"],
                    is_virtual: true,
                    regs: 4,
                    ins: 3,
                    outs: 0,
                    insns: vec![0x2012, 0x1059, 0x0000, 0x000e],
                    tries: vec![],
                    lits: &[],
                },
                M {
                    name: "onTabReselected",
                    ret: "V",
                    params: &["Landroid/app/ActionBar$Tab;", "Landroid/app/FragmentTransaction;"],
                    is_virtual: true,
                    regs: 4,
                    ins: 3,
                    outs: 0,
                    insns: vec![0x000e],
                    tries: vec![],
                    lits: &[],
                },
            ],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let listener = vm
            .instantiate("Ltest/TabListener;")
            .expect("listener class");
        let activity = vm.alloc_host("Landroid/app/Activity;", HostState::Empty);
        let bar = vm.alloc_host("Landroid/app/ActionBar;", HostState::Empty);
        pseudo_set(&mut vm, bar, view::P_ACTIONBAR_ACTIVITY, V::Ref(activity));

        // addTab(tab0) — first tab auto-selects and fires onTabSelected.
        let tab0 = vm.alloc_host("Landroid/app/ActionBar$Tab;", HostState::Empty);
        pseudo_set(&mut vm, tab0, P_TAB_LISTENER, V::Ref(listener));
        let list = actionbar_tabs_list(&mut vm, bar);
        pseudo_set(&mut vm, tab0, P_TAB_POSITION, V::I32(0));
        if let Some(Obj::Host {
            state: HostState::List(items),
            ..
        }) = vm.heap.get_mut(list)
        {
            items.push(V::Ref(tab0));
        }
        actionbar_select_tab(&mut vm, bar, 0);
        let key = vm
            .field_keys_named("calls", "I")
            .first()
            .map(|(_, g)| *g)
            .expect("calls field key");
        let read_calls = |vm: &Vm| match vm.heap.get(listener) {
            Some(Obj::Instance { fields, .. }) => fields.get(&key).copied(),
            _ => None,
        };
        assert_eq!(
            read_calls(&vm),
            Some(V::I32(1)),
            "first selection must fire onTabSelected"
        );

        // add tab1 and select it: unselected fires on tab0's listener…
        // both tabs share the listener here, so selection writes 1 last.
        let tab1 = vm.alloc_host("Landroid/app/ActionBar$Tab;", HostState::Empty);
        pseudo_set(&mut vm, tab1, P_TAB_LISTENER, V::Ref(listener));
        pseudo_set(&mut vm, tab1, P_TAB_POSITION, V::I32(1));
        if let Some(Obj::Host {
            state: HostState::List(items),
            ..
        }) = vm.heap.get_mut(list)
        {
            items.push(V::Ref(tab1));
        }
        actionbar_select_tab(&mut vm, bar, 1);
        assert_eq!(
            read_calls(&vm),
            Some(V::I32(1)),
            "selecting tab1 must end with onTabSelected (after unselect)"
        );
    }

    // Picker MIME filtering: image/* maps to a UTI the open panel can
    // filter on; unmapped/blank patterns leave the panel unfiltered.
    #[test]
    fn mime_to_uti_maps_common_patterns() {
        assert_eq!(mime_to_uti("image/*"), Some("public.image"));
        assert_eq!(mime_to_uti("application/pdf"), Some("com.adobe.pdf"));
        assert_eq!(mime_to_uti("audio/mpeg"), None);
        assert_eq!(mime_to_uti("*/*"), None);
    }

    #[test]
    fn add_preferences_from_resource_stores_xml_id() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let frag = vm.alloc_host("Landroid/preference/PreferenceFragment;", HostState::Empty);
        let _ = crate::jdk::call(
            &mut vm,
            "Landroid/preference/PreferenceFragment;",
            "addPreferencesFromResource",
            "(I)V",
            &[V::Ref(frag), V::I32(0x7f120003)],
        );
        assert_eq!(
            crate::jdk::pseudo_get(&vm, frag, P_FRAG_PREF_XML),
            Some(V::I32(0x7f120003)),
        );
    }

    // SAF document pick (PR #161 salvage): startActivityForResult with
    // GET_CONTENT must run the host picker and deliver onActivityResult
    // with RESULT_OK and a DocumentsProvider URI backed by a byte-for-byte
    // copy inside the emulated shared-storage tree — previously the pick
    // was a silent no-op and the callback never fired. The dex activity
    // records resultCode into `result` (iput field@0) and the data intent
    // into `data` (iput field@1).
    #[test]
    fn document_picker_delivers_result_uri_with_copied_bytes() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/PickActivity;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[("I", "result"), ("Landroid/content/Intent;", "data")],
            methods: vec![M {
                name: "onActivityResult",
                ret: "V",
                params: &["I", "I", "Landroid/content/Intent;"],
                is_virtual: true,
                regs: 4,
                ins: 4,
                outs: 0,
                insns: vec![0x0259, 0x0000, 0x0359, 0x0001, 0x000e],
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let payload = b"picker-payload-0123456789";
        let src = std::env::temp_dir().join(format!("ovelo-pick-test-{}", std::process::id()));
        std::fs::write(&src, payload).unwrap();
        vm.picker_file_override = Some(src.clone());

        let caller = vm.alloc_instance_raw("Ltest/PickActivity;").unwrap();
        let intent = vm.alloc_host("Landroid/content/Intent;", HostState::Empty);
        let action = crate::jdk::jstr(&mut vm, "android.intent.action.GET_CONTENT");
        pseudo_set(&mut vm, intent, P_ACTION, action);
        let _ = crate::jdk::call(
            &mut vm,
            "Landroid/app/Activity;",
            "startActivityForResult",
            "(Landroid/content/Intent;I)V",
            &[V::Ref(caller), V::Ref(intent), V::I32(42)],
        );

        let key = |name: &str, ty: &str| {
            vm.field_keys_named(name, ty)
                .first()
                .map(|(_, g)| *g)
                .expect("field key")
        };
        let result_key = key("result", "I");
        let data_key = key("data", "Landroid/content/Intent;");
        let Some(Obj::Instance { fields, .. }) = vm.heap.get(caller) else {
            panic!("caller is not a dex instance")
        };
        assert_eq!(
            fields.get(&result_key),
            Some(&V::I32(-1)),
            "a completed pick must deliver RESULT_OK"
        );
        let Some(V::Ref(data)) = fields.get(&data_key).copied() else {
            panic!("data intent missing")
        };
        assert_ne!(data, 0);
        let uri = pseudo_get(&vm, data, P_DATA).and_then(|v| crate::jdk::sv(&vm, v));
        let uri = uri.expect("result intent must carry a uri");
        assert!(
            uri.starts_with("content://com.android.externalstorage.documents/document/"),
            "unexpected uri {uri}"
        );
        // The copy inside the emulated tree is byte-for-byte the picked file.
        let (_, rel) = db::saf_doc_rel(&uri);
        let copied = io::fspath(&vm, &format!("/sdcard/{rel}"));
        assert_eq!(std::fs::read(&copied).ok().as_deref(), Some(&payload[..]));
        let _ = std::fs::remove_file(&src);
    }

    #[test]
    fn intent_set_class_name_preserves_component_package() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let intent = vm.alloc_host("Landroid/content/Intent;", HostState::Empty);
        let pkg = crate::jdk::jstr(&mut vm, "org.fdroid.fdroid");
        let class = crate::jdk::jstr(&mut vm, "org.fdroid.fdroid.nearby.SwapWorkflowActivity");
        let r = crate::jdk::call(
            &mut vm,
            "Landroid/content/Intent;",
            "setClassName",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[V::Ref(intent), pkg, class],
        );
        assert!(matches!(r, Ok(Some(Some(V::Ref(h)))) if h == intent));
        let Some(V::Ref(component)) = crate::jdk::pseudo_get(&vm, intent, P_COMPONENT) else {
            panic!("setClassName did not store a component")
        };
        let pkg_v = crate::jdk::pseudo_get(&vm, component, P_COMPONENT)
            .and_then(|v| crate::jdk::sv(&vm, v));
        let class_v = crate::jdk::pseudo_get(&vm, component, P_DATA)
            .and_then(|v| crate::jdk::sv(&vm, v));
        assert_eq!(pkg_v.as_deref(), Some("org.fdroid.fdroid"));
        assert_eq!(
            class_v.as_deref(),
            Some("org.fdroid.fdroid.nearby.SwapWorkflowActivity")
        );
        let flags = crate::jdk::call(
            &mut vm,
            "Landroid/content/Intent;",
            "setFlags",
            "(I)Landroid/content/Intent;",
            &[V::Ref(intent), V::I32(0x1000_0000)],
        );
        assert!(matches!(flags, Ok(Some(Some(V::Ref(h)))) if h == intent));
        assert!(
            crate::jdk::pseudo_get(&vm, intent, P_COMPONENT).is_some(),
            "setFlags must not discard the component"
        );
    }

    #[test]
    fn fragment_start_activity_forwards_intent_to_host_activity() {
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "Ltest/HostActivity;",
                sup: Some("Landroid/app/Activity;"),
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: false,
                class: "Ltest/TargetActivity;",
                sup: Some("Landroid/app/Activity;"),
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
        ]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.guest_package = Some("test".into());
        let activity = vm.alloc_instance_raw("Ltest/HostActivity;").unwrap();
        let frag = vm.alloc_host("Landroid/app/Fragment;", HostState::Empty);
        pseudo_set(&mut vm, frag, P_FRAG_ACTIVITY, V::Ref(activity));
        let intent = vm.alloc_host("Landroid/content/Intent;", HostState::Empty);
        let pkg = crate::jdk::jstr(&mut vm, "test");
        let class = crate::jdk::jstr(&mut vm, "test.TargetActivity");
        let r = crate::jdk::call(
            &mut vm,
            "Landroid/content/Intent;",
            "setClassName",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[V::Ref(intent), pkg, class],
        );
        assert!(r.is_ok());

        let out = fragment_call(&mut vm, "startActivity", &[V::Ref(frag), V::Ref(intent)]);
        assert!(out.is_some());
        let Some((desc, _, target_package)) = vm.pending_activity.as_ref() else {
            panic!("fragment startActivity did not queue an activity launch")
        };
        assert_eq!(desc, "Ltest/TargetActivity;");
        assert_eq!(target_package.as_deref(), Some("test"));
    }

    #[test]
    fn platform_settings_intent_does_not_throw_without_settings_apk() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/HostActivity;",
            sup: Some("Landroid/app/Activity;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let activity = vm.alloc_instance_raw("Ltest/HostActivity;").unwrap();
        let intent = vm.alloc_host("Landroid/content/Intent;", HostState::Empty);
        let action = crate::jdk::jstr(&mut vm, "android.settings.USAGE_ACCESS_SETTINGS");
        pseudo_set(&mut vm, intent, P_ACTION, action);
        let r = context_call(
            &mut vm,
            "Landroid/app/Activity;",
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[V::Ref(activity), V::Ref(intent)],
        );
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))));
        assert!(vm.pending_activity.is_none());
    }

    #[test]
    fn missing_foreign_component_throws_to_caller() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/HostActivity;",
            sup: Some("Landroid/app/Activity;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.guest_package = Some("test.host".into());
        let activity = vm.alloc_instance_raw("Ltest/HostActivity;").unwrap();
        let intent = vm.alloc_host("Landroid/content/Intent;", HostState::Empty);
        let pkg = crate::jdk::jstr(&mut vm, "missing.package");
        let class = crate::jdk::jstr(&mut vm, "missing.package.MissingActivity");
        let r = crate::jdk::call(
            &mut vm,
            "Landroid/content/Intent;",
            "setClassName",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[V::Ref(intent), pkg, class],
        );
        assert!(r.is_ok());
        let r = context_call(
            &mut vm,
            "Landroid/app/Activity;",
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[V::Ref(activity), V::Ref(intent)],
        );
        assert!(r.is_err());
        assert!(vm.pending_activity.is_none());
    }

    #[test]
    fn package_uninstall_intent_is_cancelled_not_missing() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/HostActivity;",
            sup: Some("Landroid/app/Activity;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let activity = vm.alloc_instance_raw("Ltest/HostActivity;").unwrap();
        let intent = vm.alloc_host("Landroid/content/Intent;", HostState::Empty);
        let action = crate::jdk::jstr(&mut vm, "android.intent.action.DELETE");
        pseudo_set(&mut vm, intent, P_ACTION, action);
        let data = crate::jdk::jstr(&mut vm, "package:test");
        pseudo_set(&mut vm, intent, P_DATA, data);
        let r = context_call(
            &mut vm,
            "Landroid/app/Activity;",
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[V::Ref(activity), V::Ref(intent)],
        );
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))));
        assert!(vm.pending_activity.is_none());
    }

    #[test]
    fn usage_stats_service_reports_apps_active() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/HostActivity;",
            sup: Some("Landroid/app/Activity;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let activity = vm.alloc_instance_raw("Ltest/HostActivity;").unwrap();
        let service_name = crate::jdk::jstr(&mut vm, "usagestats");
        let service = context_call(
            &mut vm,
            "Landroid/app/Activity;",
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[V::Ref(activity), service_name],
        );
        let Ok(Some(Some(V::Ref(service)))) = service else {
            panic!("usagestats service was not handed out")
        };
        assert_ne!(service, 0);
        let pkg = crate::jdk::jstr(&mut vm, "test");
        let inactive = crate::jdk::call(
            &mut vm,
            "Landroid/app/usage/UsageStatsManager;",
            "isAppInactive",
            "(Ljava/lang/String;)Z",
            &[V::Ref(service), pkg],
        );
        assert!(matches!(inactive, Ok(Some(Some(V::I32(0))))));
    }

    #[test]
    fn job_work_enqueue_dequeues_fifo_and_wraps_intent() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let svc = vm.alloc_host("Ltest/WorkService;", HostState::Empty);
        let i1 = vm.alloc_host("Landroid/content/Intent;", HostState::Empty);
        let i2 = vm.alloc_host("Landroid/content/Intent;", HostState::Empty);
        for intent in [i1, i2] {
            crate::jdk::call(
                &mut vm,
                "Landroid/app/job/JobService;",
                "enqueueWork",
                "(Landroid/app/job/JobService;Landroid/content/Intent;)V",
                &[V::Ref(svc), V::Ref(intent)],
            ).ok();
        }
        let key = crate::jdk::jstr(&mut vm, "Ltest/WorkService;");
        let params = vm.alloc_host("Landroid/app/job/JobParameters;", HostState::Empty);
        pseudo_set(&mut vm, params, P_TARGET, key);
        // FIFO order preserved and intents wrapped in JobWorkItem
        for expect in [i1, i2] {
            let r = crate::jdk::call(
                &mut vm,
                "Landroid/app/job/JobParameters;",
                "dequeueWork",
                "()Landroid/app/job/JobWorkItem;",
                &[V::Ref(params)],
            );
            let Some(V::Ref(item)) = r.ok().flatten().flatten() else {
                panic!("dequeueWork returned nothing")
            };
            assert!(item != 0);
            let got = crate::jdk::call(
                &mut vm,
                "Landroid/app/job/JobWorkItem;",
                "getIntent",
                "()Landroid/content/Intent;",
                &[V::Ref(item)],
            );
            match got.ok().flatten().flatten() {
                Some(V::Ref(g)) if g == expect => {}
                _ => panic!("JobWorkItem intent mismatch"),
            }
        }
        // queue drains to null
        let r = crate::jdk::call(
            &mut vm,
            "Landroid/app/job/JobParameters;",
            "dequeueWork",
            "()Landroid/app/job/JobWorkItem;",
            &[V::Ref(params)],
        );
        match r.ok().flatten().flatten() {
            Some(V::Ref(0)) => {}
            _ => panic!("drained queue must yield null"),
        }
    }

    #[test]
    fn content_provider_mutation_routing_reaches_guest_provider() {
        // Guest provider whose insert returns its uri argument and whose
        // delete returns 1 — mutations must route through the resolver.
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Provider;",
            sup: Some("Landroid/content/ContentProvider;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![
                M {
                    name: "insert",
                    ret: "Landroid/net/Uri;",
                    params: &["Landroid/net/Uri;", "Landroid/content/ContentValues;"],
                    is_virtual: true,
                    regs: 3,
                    ins: 3,
                    outs: 0,
                    insns: vec![0x0111], // return-object v1 (the uri)
                    tries: vec![],
                    lits: &[],
                },
                M {
                    name: "delete",
                    ret: "I",
                    params: &["Landroid/net/Uri;", "Ljava/lang/String;", "[Ljava/lang/String;"],
                    is_virtual: true,
                    regs: 4,
                    ins: 4,
                    outs: 0,
                    insns: vec![0x1012, 0x000f], // const/4 v0,1; return v0
                    tries: vec![],
                    lits: &[],
                },
            ],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let ph = vm.alloc_instance_raw("Ltest/Provider;").unwrap();
        vm.provider_authorities.insert("test.auth".into(), ph);
        let resolver = vm.alloc_host("Landroid/content/ContentResolver;", HostState::Empty);
        let uri = jstr(&mut vm, "content://test.auth/items");
        // insert routes and returns the provider's result
        let r = crate::jdk::call(
            &mut vm,
            "Landroid/content/ContentResolver;",
            "insert",
            "(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;",
            &[V::Ref(resolver), uri, V::Ref(0)],
        );
        match r {
            Ok(Some(Some(v))) if v == uri => {}
            _ => panic!("insert did not route to provider"),
        }
        // delete routes and returns the provider's count
        let r = crate::jdk::call(
            &mut vm,
            "Landroid/content/ContentResolver;",
            "delete",
            "(Landroid/net/Uri;Ljava/lang/String;[Ljava/lang/String;)I",
            &[V::Ref(resolver), uri, V::Ref(0), V::Ref(0)],
        );
        match r {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("delete did not route to provider"),
        }
        // unregistered authority falls back without crashing
        let other_uri = jstr(&mut vm, "content://unknown.auth/x");
        let r = crate::jdk::call(
            &mut vm,
            "Landroid/content/ContentResolver;",
            "delete",
            "(Landroid/net/Uri;Ljava/lang/String;[Ljava/lang/String;)I",
            &[V::Ref(resolver), other_uri, V::Ref(0), V::Ref(0)],
        );
        match r {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("unregistered authority must yield 0"),
        }
    }

    #[test]
    fn manifest_meta_data_bundle_per_owner() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        use ovelo_apk::manifest::Value as MV;
        vm.manifest_meta_data = vec![
            (String::new(), "app.key".into(), MV::Str("secret".into())),
            (String::new(), "app.flag".into(), MV::Bool(true)),
            ("com.test.app.MainActivity".into(), "act.key".into(), MV::Int(42)),
        ];
        // application bundle carries only application-scoped entries
        let app = meta_bundle(&mut vm, "");
        let entries = match app {
            V::Ref(h) => match vm.heap.get(h) {
                Some(Obj::Host { state: HostState::Map(e), .. }) => e.clone(),
                _ => panic!("app bundle not a map"),
            },
            _ => panic!("app bundle not a ref"),
        };
        assert_eq!(entries.len(), 2, "application entries only: {entries:?}");
        let lookup = |entries: &[(V, V)], vm: &Vm, want: &str| -> Option<V> {
            entries.iter().find(|(k, _)| sv(vm, *k).as_deref() == Some(want)).map(|(_, v)| *v)
        };
        assert!(matches!(lookup(&entries, &vm, "app.key"), Some(V::Ref(_))));
        assert!(matches!(lookup(&entries, &vm, "app.flag"), Some(V::I32(1))));
        // activity bundle carries only that activity's entries
        let act = meta_bundle(&mut vm, "com.test.app.MainActivity");
        let entries = match act {
            V::Ref(h) => match vm.heap.get(h) {
                Some(Obj::Host { state: HostState::Map(e), .. }) => e.clone(),
                _ => panic!("act bundle not a map"),
            },
            _ => panic!("act bundle not a ref"),
        };
        assert_eq!(entries.len(), 1);
        assert!(matches!(lookup(&entries, &vm, "act.key"), Some(V::I32(42))));
        // app_info carries the application bundle on its pseudo
        let info = app_info(&mut vm);
        let V::Ref(ih) = info else { panic!("no app info") };
        assert!(pseudo_get(&vm, ih, P_METABUNDLE).is_some(), "app_info must carry metaData bundle");
    }

    // Regression test for the parseColor strictness fix: malformed hex
    // threw away the error and returned opaque black, making broken
    // color state invisible. The platform contract throws
    // IllegalArgumentException; valid forms must keep parsing.
    #[test]
    fn parse_color_contract() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/graphics/Color;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let s = |vm: &mut Vm, t: &str| {
            let js = crate::jdk::jstr(vm, t);
            call(vm, "Landroid/graphics/Color;", "parseColor", "(Ljava/lang/String;)I", &[js])
        };
        match s(&mut vm, "#ff0000") {
            Ok(Some(Some(V::I32(c)))) => assert_eq!(c as u32, 0xffff0000),
            _ => panic!("valid RRGGBB must parse"),
        }
        match s(&mut vm, "green") {
            Ok(Some(Some(V::I32(c)))) => assert_eq!(c as u32, 0xff008800),
            _ => panic!("named color must parse"),
        }
        assert!(s(&mut vm, "#xyzxyz").is_err(), "bad digits must throw");
        assert!(s(&mut vm, "#12345").is_err(), "bad width must throw");
        assert!(s(&mut vm, "notacolor").is_err(), "unknown name must throw");
    }

    // Regression test for the Host-object field-storage fix: framework
    // classes instantiate as Obj::Host, and dex iput writes land in the
    // Host variant's field map. Readers that only matched Obj::Instance
    // therefore saw zeroed StructPollfd arrays even though the guest had
    // written fd/events/revents — the poll-keys mystery. Both variants
    // must be written and read through the same key resolution.
    #[test]
    fn named_field_write_lands_on_host_objects() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/system/StructPollfd;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[("Ljava/io/FileDescriptor;", "fd"), ("S", "events")],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let class_idx = vm.type_index_of("Landroid/system/StructPollfd;").unwrap();
        let h = vm.heap.alloc(Obj::Host {
            class_idx: vm.canon(class_idx),
            desc: "Landroid/system/StructPollfd;".to_string(),
            fields: HashMap::<u64, V>::new(),
            state: HostState::Empty,
        });
        write_named_guest_field(&mut vm, h, "fd", "Ljava/io/FileDescriptor;", V::I32(0));
        write_named_guest_field(&mut vm, h, "events", "S", V::I32(1));
        match vm.heap.get(h) {
            Some(Obj::Host { fields, .. }) => {
                assert!(
                    fields.values().any(|v| matches!(v, V::I32(1))),
                    "events write must land in the Host field map"
                );
            }
            _ => panic!("host object missing"),
        }
    }

    // Regression test for the Os.poll park fix: a blocking poll (nonzero
    // timeout) with nothing ready must park the current runnable instead
    // of answering instantly — instant answers hot-spun guest executors
    // at 126k+ failed reads/minute and monopolised the cooperative
    // scheduler. The park must register both the deadline and the waiter.
    #[test]
    fn blocking_poll_with_nothing_ready_parks() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/system/Os;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let arr = vm.heap.alloc(Obj::Array {
            elem: "Landroid/system/StructPollfd;".to_string(),
            data: Vec::new(),
        });
        vm.cur_runnable = 77;
        let r = call(
            &mut vm,
            "Landroid/system/Os;",
            "poll",
            "([Landroid/system/StructPollfd;II)I",
            &[V::Ref(arr), V::I32(0), V::I32(1000)],
        );
        assert!(r.is_err(), "blocking empty poll must park, got ok");
        assert!(
            vm.park_waiters.contains(&77),
            "poller must register as a park waiter"
        );
        assert!(
            vm.sleep_until.contains_key(&77),
            "poller must carry a wake deadline"
        );
    }

    // A zero-timeout poll is a nonblocking probe and must answer
    // immediately even with nothing ready.
    #[test]
    fn nonblocking_poll_answers_immediately() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/system/Os;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let arr = vm.heap.alloc(Obj::Array {
            elem: "Landroid/system/StructPollfd;".to_string(),
            data: Vec::new(),
        });
        vm.cur_runnable = 77;
        let r = call(
            &mut vm,
            "Landroid/system/Os;",
            "poll",
            "([Landroid/system/StructPollfd;II)I",
            &[V::Ref(arr), V::I32(0), V::I32(0)],
        );
        match r {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("zero-timeout poll must answer 0 immediately"),
        }
        assert!(!vm.park_waiters.contains(&77));
    }

    // Os.lseek forwards to the host fd: positioning a real file succeeds,
    // a bad fd answers -1 instead of the old stub zero (which silently
    // corrupted every offset-based read).
    #[test]
    fn lseek_positions_real_fd_and_rejects_bad_fd() {
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "Landroid/system/Os;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: false,
                class: "Ljava/io/FileDescriptor;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
        ]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // A real temp file carrying the payload we seek within.
        let tmp = std::env::temp_dir().join(format!("ovelo-lseek-{}", std::process::id()));
        std::fs::write(&tmp, b"0123456789abcdef").unwrap();
        let fd = raw_fd_of(&tmp);
        assert!(fd >= 0, "temp file must open");
        let class_idx = vm.type_index_of("Ljava/io/FileDescriptor;").unwrap();
        let fdo = vm.heap.alloc(Obj::Host {
            class_idx: vm.canon(class_idx),
            desc: "Ljava/io/FileDescriptor;".to_string(),
            fields: HashMap::<u64, V>::new(),
            state: HostState::Empty,
        });
        pseudo_set(&mut vm, fdo, P_META, V::I32(fd));
        // SEEK_SET(0) to offset 5 reports the new position.
        let r = call(
            &mut vm,
            "Landroid/system/Os;",
            "lseek",
            "(Ljava/io/FileDescriptor;JI)J",
            &[V::Ref(fdo), V::I64(5), V::I32(0)],
        );
        match r {
            Ok(Some(Some(V::I64(5)))) => {}
            _ => panic!("lseek must report new position 5"),
        }
        // SEEK_END(2) from end lands at file length.
        let r = call(
            &mut vm,
            "Landroid/system/Os;",
            "lseek",
            "(Ljava/io/FileDescriptor;JI)J",
            &[V::Ref(fdo), V::I64(0), V::I32(2)],
        );
        match r {
            Ok(Some(Some(V::I64(16)))) => {}
            _ => panic!("seek-end must report 16"),
        }
        // A fd-less descriptor answers -1 rather than the corrupting stub 0.
        let empty = vm.heap.alloc(Obj::Host {
            class_idx: vm.canon(class_idx),
            desc: "Ljava/io/FileDescriptor;".to_string(),
            fields: HashMap::<u64, V>::new(),
            state: HostState::Empty,
        });
        let r = call(
            &mut vm,
            "Landroid/system/Os;",
            "lseek",
            "(Ljava/io/FileDescriptor;JI)J",
            &[V::Ref(empty), V::I64(5), V::I32(0)],
        );
        match r {
            Ok(Some(Some(V::I64(-1)))) => {}
            _ => panic!("bad fd must answer -1"),
        }
        unsafe { libc_close(fd) };
        let _ = std::fs::remove_file(&tmp);
    }

    // getLayoutDirectionFromLocale: bidi RTL languages answer 1, everything
    // else 0 — layout mirroring depends on the distinction.
    #[test]
    fn layout_direction_follows_locale_language() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        for (tag, want) in [("ar-EG", 1), ("he", 1), ("fa", 1), ("en-US", 0), ("ja", 0)] {
            let lh = vm.alloc_host("Ljava/util/Locale;", HostState::StrBuf(tag.into()));
            let r = textutils_call(&mut vm, "getLayoutDirectionFromLocale", &[V::Ref(lh)]);
            match r {
                Ok(Some(Some(V::I32(d)))) => assert_eq!(d, want, "locale {tag}"),
                _ => panic!("unexpected result for {tag}"),
            }
        }
    }

    // Os.socketpair must wire genuine, distinct host fd ints into both
    // FileDescriptor arguments — LocalSocket in-process IPC (Material
    // Files' root probe) reads/writes/polls them as kernel objects.
    #[test]
    fn socketpair_writes_distinct_real_fds() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let d1 = host(&mut vm, "Ljava/io/FileDescriptor;", HostState::Empty);
        let d2 = host(&mut vm, "Ljava/io/FileDescriptor;", HostState::Empty);
        let r = call(
            &mut vm,
            "Landroid/system/Os;",
            "socketpair",
            "(IIILjava/io/FileDescriptor;Ljava/io/FileDescriptor;)V",
            &[V::I32(1), V::I32(1), V::I32(0), d1, d2],
        );
        assert!(matches!(r, Ok(Some(None))), "socketpair is void-handled");
        let f1v = if let (V::Ref(h1), V::Ref(h2)) = (d1, d2) {
            let a = pseudo_get(&vm, h1, P_META);
            let b = pseudo_get(&vm, h2, P_META);
            match (a, b) {
                (Some(V::I32(x)), Some(V::I32(y))) => {
                    assert!(x >= 0 && y >= 0, "fds must be valid host ints");
                    assert_ne!(x, y, "socketpair ends must be distinct");
                    Some((x, y))
                }
                _ => None,
            }
        } else {
            None
        };
        assert!(f1v.is_some(), "both descriptors must carry P_META fd ints");
    }

    // AccountManager.getAccounts answers an empty (non-null) array when no
    // accounts exist — guests iterate the result and null would crash
    // sync-setup probes (tasks.org).
    #[test]
    fn account_manager_answers_empty_nonnull_accounts() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let r = call(
            &mut vm,
            "Landroid/accounts/AccountManager;",
            "getAccounts",
            "()[Landroid/accounts/Account;",
            &[],
        );
        match r {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => match vm.heap.get(h) {
                Some(Obj::Array { data, .. }) => assert!(data.is_empty()),
                _ => panic!("getAccounts must answer an array object"),
            },
            _ => panic!("getAccounts must answer a non-null array ref"),
        }
    }

    // Boxed-integer cache identity: values inside the extended cache
    // range (-128..=1024) must return the SAME object across valueOf
    // calls (reference equality is observable to guests); values
    // outside it must not alias.
    #[test]
    fn integer_cache_identity_holds_in_extended_range() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        for v in [0, 127, 128, 512, 1024] {
            let a = crate::jdk::boxed_integer(&mut vm, v);
            let b = crate::jdk::boxed_integer(&mut vm, v);
            assert_eq!(a, b, "cached valueOf({v}) must be identity-stable");
        }
        let x = crate::jdk::boxed_integer(&mut vm, 2000);
        let y = crate::jdk::boxed_integer(&mut vm, 2000);
        assert!(matches!(x, V::Ref(_)) && matches!(y, V::Ref(_)));
    }

    // Byte/Short/Character/Long valueOf identity in the JVM-mandated
    // ranges — reference equality on cached boxes is observable.
    #[test]
    fn small_box_identity_caches_hold() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        assert_eq!(
            crate::jdk::boxed_byte(&mut vm, 5),
            crate::jdk::boxed_byte(&mut vm, 5)
        );
        assert_eq!(
            crate::jdk::boxed_short(&mut vm, 100),
            crate::jdk::boxed_short(&mut vm, 100)
        );
        assert_eq!(
            crate::jdk::boxed_character(&mut vm, 65),
            crate::jdk::boxed_character(&mut vm, 65)
        );
        assert_eq!(
            crate::jdk::boxed_long(&mut vm, 42),
            crate::jdk::boxed_long(&mut vm, 42)
        );
    }

    // Fragment lifecycle base implementations are handled voids —
    // Some(None), never bare None: the void-arm collapse class turned
    // handled void methods into "unhandled" retries, double-executing
    // guest side effects through ancestor resolution.
    #[test]
    fn fragment_lifecycle_callbacks_are_handled_voids() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let frag = host(&mut vm, "Landroid/app/Fragment;", HostState::Empty);
        for cb in [
            "onStart", "onResume", "onPause", "onStop", "onDestroy",
            "onDestroyView", "onAttach", "onDetach", "onViewCreated",
            "onActivityCreated", "onCreate", "onViewStateRestored",
            "onSaveInstanceState",
        ] {
            let r = fragment_call(&mut vm, cb, &[frag]);
            assert!(
                matches!(r, Some(None)),
                "{cb} must be a handled void (Some(None)), got {r:?}"
            );
        }
    }
    // Regression test for the TextUtils anchor-substitution fix (#439):
    // expandTemplate/replace must substitute ^1..^9 positionally with
    // ^^ escaping — a pass-through left raw anchors in app text — and
    // regionMatches must compare UTF-16 regions rather than whole
    // strings, or template scanners never match their delimiters.
    #[test]
    fn textutils_expand_template_and_region_matches() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/text/TextUtils;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let tmpl = crate::jdk::jstr(&mut vm, "a^1b^2c^^d");
        let v1 = crate::jdk::jstr(&mut vm, "X");
        let v2 = crate::jdk::jstr(&mut vm, "YZ");
        let vals = arr(&mut vm, STRING, vec![v1, v2]);
        let r = call(
            &mut vm,
            "Landroid/text/TextUtils;",
            "expandTemplate",
            "(Ljava/lang/CharSequence;[Ljava/lang/CharSequence;)Ljava/lang/CharSequence;",
            &[tmpl, vals],
        );
        match r {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("aXbYZc^d")),
            _ => panic!("expandTemplate must substitute anchors"),
        }
        // regionMatches: "xxabc" at offset 2 len 3 matches "abc" at 0.
        let a = crate::jdk::jstr(&mut vm, "xxabc");
        let b = crate::jdk::jstr(&mut vm, "abc");
        let r = call(
            &mut vm,
            "Landroid/text/TextUtils;",
            "regionMatches",
            "(Ljava/lang/CharSequence;ILjava/lang/CharSequence;II)Z",
            &[a, V::I32(2), V::I32(0), b, V::I32(0), V::I32(3)],
        );
        match r {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("regionMatches region compare must match"),
        }
    }

    #[test]
    fn static_legacy_fragment_registers_with_activity_manager() {
        let mut vm = pm_test_vm();
        let activity = vm.alloc_host("Landroid/app/Activity;", HostState::Empty);
        let frag = vm.alloc_host("Landroid/app/ListFragment;", HostState::Empty);

        register_static_legacy_fragment(&mut vm, frag, activity, 16_908_290, V::Ref(0));

        let fm = match pseudo_get(&vm, activity, P_FRAG_MANAGER) {
            Some(V::Ref(fm)) => fm,
            _ => panic!("static fragment inflation must mint a legacy manager"),
        };
        assert!(frag_entries(&vm, fm).contains(&frag));
        assert_eq!(
            pseudo_get(&vm, frag, P_FRAG_MANAGER),
            Some(V::Ref(fm)),
            "fragment must point back at the owning manager"
        );
        assert_eq!(
            pseudo_get(&vm, frag, P_FRAG_CONTAINER),
            Some(V::I32(16_908_290))
        );
    }

    #[test]
    fn legacy_fragment_options_menu_flag_is_tracked() {
        let mut vm = pm_test_vm();
        let activity = vm.alloc_host("Landroid/app/Activity;", HostState::Empty);
        let frag = vm.alloc_host("Landroid/app/ListFragment;", HostState::Empty);
        register_static_legacy_fragment(&mut vm, frag, activity, 0, V::Ref(0));

        assert!(legacy_options_menu_fragments(&mut vm, activity).is_empty());
        fragment_call(&mut vm, "setHasOptionsMenu", &[V::Ref(frag), V::I32(1)]);
        assert_eq!(legacy_options_menu_fragments(&mut vm, activity), vec![frag]);
        fragment_call(&mut vm, "setHasOptionsMenu", &[V::Ref(frag), V::I32(0)]);
        assert!(legacy_options_menu_fragments(&mut vm, activity).is_empty());
    }

    #[test]
    fn loader_force_load_is_deferred_to_the_drain() {
        let mut vm = pm_test_vm();
        let loader = vm.alloc_host("Landroid/content/AsyncTaskLoader;", HostState::Empty);

        let r = loader_call(&mut vm, "forceLoad", &[V::Ref(loader)]);

        assert!(matches!(r, Ok(Some(None))));
        assert!(vm.pending_loaders.contains(&loader));
    }

    fn pm_test_vm() -> Vm {
        let (bytes, _ix) = build(&[C {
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

    #[test]
    fn installed_applications_enumerate_store_packages() {
        let mut vm = pm_test_vm();
        vm.guest_package = Some("com.example.current".into());
        vm.installed_apk_paths.insert(
            "com.example.two".into(),
            std::path::PathBuf::from("/missing/two.apk"),
        );
        vm.installed_apk_paths.insert(
            "com.example.one".into(),
            std::path::PathBuf::from("/missing/one.apk"),
        );
        let r = match pm_call(
            &mut vm,
            "getInstalledApplications",
            &[V::Ref(0), V::I32(0)],
        ) {
            Ok(r) => r,
            Err(_) => panic!("getInstalledApplications must not throw"),
        };
        let Some(Some(V::Ref(list))) = r else {
            panic!("getInstalledApplications must answer a list");
        };
        let Some(Obj::Host {
            state: HostState::List(vals),
            ..
        }) = vm.heap.get(list)
        else {
            panic!("getInstalledApplications must answer a host list");
        };
        assert_eq!(vals.len(), 3);
        for (v, pkg) in vals.iter().zip([
            "com.example.current",
            "com.example.one",
            "com.example.two",
        ]) {
            let V::Ref(ah) = v else {
                panic!("each entry must be an ApplicationInfo object");
            };
            let pv = pseudo_get(&vm, *ah, P_COMPONENT).unwrap();
            assert_eq!(sv(&vm, pv).as_deref(), Some(pkg));
            for key in [P_DATA as u64, P_META, P_FLAGS as u64] {
                assert!(
                    matches!(pseudo_get(&vm, *ah, key), Some(V::Ref(x)) if x != 0),
                    "ApplicationInfo path pseudo-field {key:#x} must be populated"
                );
            }
        }
    }

    #[test]
    fn application_info_honors_requested_package_and_rejects_unknown() {
        let mut vm = pm_test_vm();
        vm.guest_package = Some("com.example.current".into());
        vm.installed_apk_paths.insert(
            "com.example.installed".into(),
            std::path::PathBuf::from("/missing/installed.apk"),
        );
        let want = crate::jdk::jstr(&mut vm, "com.example.installed");
        let r = match pm_call(
            &mut vm,
            "getApplicationInfo",
            &[V::Ref(0), want, V::I32(0)],
        ) {
            Ok(r) => r,
            Err(_) => panic!("installed package lookup must not throw"),
        };
        let Some(Some(V::Ref(ai))) = r else {
            panic!("getApplicationInfo must answer an object");
        };
        let pv = pseudo_get(&vm, ai, P_COMPONENT).unwrap();
        assert_eq!(sv(&vm, pv).as_deref(), Some("com.example.installed"));
        let missing = crate::jdk::jstr(&mut vm, "com.example.missing");
        assert!(
            pm_call(
                &mut vm,
                "getApplicationInfo",
                &[V::Ref(0), missing, V::I32(0)],
            )
            .is_err(),
            "unknown package must throw NameNotFoundException"
        );
    }

    #[test]
    fn package_info_links_full_application_info() {
        let mut vm = pm_test_vm();
        vm.installed_apk_paths.insert(
            "com.example.installed".into(),
            std::path::PathBuf::from("/missing/installed.apk"),
        );
        vm.installed_apk_updated_at_ms
            .insert("com.example.installed".into(), 123_456);
        let pi = mint_package_info(&mut vm, "com.example.installed");
        let V::Ref(ph) = pi else {
            panic!("mint_package_info must answer an object");
        };
        let Some(V::Ref(ai)) = pseudo_get(&vm, ph, P_APPINFO) else {
            panic!("PackageInfo must link ApplicationInfo");
        };
        assert_ne!(ai, 0);
        let pv = pseudo_get(&vm, ai, P_COMPONENT).unwrap();
        assert_eq!(sv(&vm, pv).as_deref(), Some("com.example.installed"));
        assert_eq!(
            crate::jdk::ifield(
                &vm,
                ph,
                "Landroid/content/pm/PackageInfo;",
                "applicationInfo"
            ),
            Some(V::Ref(ai))
        );
        let pp = crate::jdk::ifield(&vm, ph, "Landroid/content/pm/PackageInfo;", "packageName")
            .unwrap();
        assert_eq!(sv(&vm, pp).as_deref(), Some("com.example.installed"));
        for field in ["firstInstallTime", "lastUpdateTime"] {
            assert_eq!(
                crate::jdk::ifield(&vm, ph, "Landroid/content/pm/PackageInfo;", field),
                Some(V::I64(123_456)),
                "{field} must use the install-store timestamp"
            );
        }
        for field in [
            "activities",
            "services",
            "receivers",
            "providers",
            "requestedPermissions",
            "requestedPermissionsFlags",
            "permissions",
            "reqFeatures",
            "configPreferences",
            "signatures",
        ] {
            assert!(
                matches!(
                    crate::jdk::ifield(&vm, ph, "Landroid/content/pm/PackageInfo;", field),
                    Some(V::Ref(array)) if array != 0
                ),
                "{field} must expose a real array rather than null"
            );
        }
        let perm = crate::jdk::jstr(&mut vm, "android.permission.CAMERA");
        let pi = pm_call(&mut vm, "getPermissionInfo", &[V::Ref(0), perm, V::I32(0)]);
        let Ok(Some(Some(V::Ref(permission)))) = pi else {
            panic!("getPermissionInfo must answer an object");
        };
        assert_eq!(
            crate::jdk::ifield(
                &vm,
                permission,
                "Landroid/content/pm/PermissionInfo;",
                "protectionLevel"
            ),
            Some(V::I32(1))
        );
    }

    // IntentFilter dropped every action after the first and answered
    // matchAction/hasAction/hasCategory constant true — receiver
    // resolution and launcher queries matched everything. Actions and
    // categories are real membership-tested lists now.
    #[test]
    fn intent_filter_membership_is_real() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let filter = host(
            &mut vm,
            "Landroid/content/IntentFilter;",
            crate::value::HostState::Empty,
        );
        let call = |vm: &mut crate::Vm, name: &str, args: &[V]| {
            let mut a = vec![filter];
            a.extend_from_slice(args);
            super::call(vm, "Landroid/content/IntentFilter;", name, "", &a)
        };
        let boot = jstr(&mut vm, "android.intent.action.BOOT_COMPLETED");
        let _ = call(&mut vm, "<init>", &[boot]);
        let air = jstr(&mut vm, "android.intent.action.AIRPLANE_MODE");
        let _ = call(&mut vm, "addAction", &[air]);
        // Two distinct actions retained.
        match call(&mut vm, "countActions", &[]) {
            Ok(Some(Some(V::I32(2)))) => {}
            _ => panic!("countActions must count both actions"),
        }
        // Membership probes.
        let probe = jstr(&mut vm, "android.intent.action.AIRPLANE_MODE");
        match call(&mut vm, "hasAction", &[probe]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("hasAction must match a registered action"),
        }
        let miss = jstr(&mut vm, "android.intent.action.UNRELATED");
        match call(&mut vm, "hasAction", &[miss]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("hasAction must reject an unregistered action"),
        }
        // Duplicate adds do not double-count.
        let air2 = jstr(&mut vm, "android.intent.action.AIRPLANE_MODE");
        let _ = call(&mut vm, "addAction", &[air2]);
        match call(&mut vm, "countActions", &[]) {
            Ok(Some(Some(V::I32(2)))) => {}
            _ => panic!("duplicate action must not double-count"),
        }
        // Categories.
        let cat = jstr(&mut vm, "android.intent.category.DEFAULT");
        let _ = call(&mut vm, "addCategory", &[cat]);
        let probe2 = jstr(&mut vm, "android.intent.category.DEFAULT");
        match call(&mut vm, "hasCategory", &[probe2]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("hasCategory must match a registered category"),
        }
        let miss2 = jstr(&mut vm, "android.intent.category.HOME");
        match call(&mut vm, "hasCategory", &[miss2]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("hasCategory must reject an unregistered category"),
        }
    }

    #[test]
    fn platform_noop_and_flag_methods_match_android_contracts() {
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "Landroid/content/pm/ApplicationInfo;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[("I", "privateFlags")],
                methods: vec![],
            },
            C {
                ext: false,
                class: "Landroid/os/AsyncTask;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: false,
                class: "Landroid/app/ListFragment;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
        ]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();

        let ai = host(
            &mut vm,
            "Landroid/content/pm/ApplicationInfo;",
            crate::value::HostState::Empty,
        );
        let ai_h = match ai {
            V::Ref(h) => h,
            _ => panic!("ApplicationInfo ref"),
        };
        let overlay = |vm: &mut crate::Vm| {
            crate::jdk::call(
                vm,
                "Landroid/content/pm/ApplicationInfo;",
                "isResourceOverlay",
                "()Z",
                &[V::Ref(ai_h)],
            )
        };
        match overlay(&mut vm) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("normal applications are not resource overlays"),
        }
        named_field_write(
            &mut vm,
            ai_h,
            "Landroid/content/pm/ApplicationInfo;",
            "privateFlags",
            V::I32(1 << 28),
        );
        match overlay(&mut vm) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("PRIVATE_FLAG_IS_RESOURCE_OVERLAY must be observed"),
        }

        let task = host(
            &mut vm,
            "Landroid/os/AsyncTask;",
            crate::value::HostState::Empty,
        );
        for (name, args) in [
            ("onPreExecute", vec![task]),
            ("onPostExecute", vec![task, V::Ref(0)]),
        ] {
            match crate::jdk::call(&mut vm, "Landroid/os/AsyncTask;", name, "", &args) {
                Ok(Some(None)) => {}
                _ => panic!("AsyncTask {name} must be an empty base callback"),
            }
        }

        let frag = host(
            &mut vm,
            "Landroid/app/ListFragment;",
            crate::value::HostState::Empty,
        );
        match crate::jdk::call(
            &mut vm,
            "Landroid/app/ListFragment;",
            "onPrepareOptionsMenu",
            "",
            &[frag, V::Ref(0)],
        ) {
            Ok(Some(None)) => {}
            _ => panic!("Fragment onPrepareOptionsMenu must be an empty base callback"),
        }

        match crate::jdk::call(
            &mut vm,
            "Ljava/security/AccessController;",
            "checkPermission",
            "(Ljava/security/Permission;)V",
            &[V::Ref(0)],
        ) {
            Ok(Some(None)) => {}
            _ => panic!("Android AccessController.checkPermission must be a no-op"),
        }
    }

    #[test]
    fn system_service_class_forms_use_android_service_names() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let ctx = host(&mut vm, "Landroid/content/Context;", crate::value::HostState::Empty);
        let cls = crate::jdk::class_obj(&mut vm, "Landroid/net/ConnectivityManager;".into());
        let got = crate::jdk::call(
            &mut vm,
            "Landroid/content/Context;",
            "getSystemServiceName",
            "",
            &[ctx, cls],
        );
        let name = match got {
            Ok(Some(Some(v))) => sv(&vm, v),
            _ => panic!("getSystemServiceName was not handled"),
        };
        assert_eq!(name.as_deref(), Some("connectivity"));

        let service = crate::jdk::call(
            &mut vm,
            "Landroid/content/Context;",
            "getSystemService",
            "",
            &[ctx, cls],
        );
        let h = match service {
            Ok(Some(Some(V::Ref(h)))) => h,
            _ => panic!("getSystemService(Class) must answer a service object"),
        };
        match vm.heap.get(h) {
            Some(Obj::Host { desc, .. }) => {
                assert_eq!(desc, "Landroid/net/ConnectivityManager;")
            }
            _ => panic!("service must be a typed host object"),
        }
    }

    #[test]
    fn activity_and_window_expose_shared_window_services() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let act = host(
            &mut vm,
            "Landroid/app/Activity;",
            crate::value::HostState::Empty,
        );
        let act_h = match act {
            V::Ref(h) => h,
            _ => panic!("activity ref"),
        };
        let wm = |vm: &mut crate::Vm, class: &str, recv: u32| {
            crate::jdk::call(vm, class, "getWindowManager", "", &[V::Ref(recv)])
        };
        let first = match wm(&mut vm, "Landroid/app/Activity;", act_h) {
            Ok(Some(Some(V::Ref(h)))) => h,
            _ => panic!("Activity.getWindowManager was not handled"),
        };
        let second = match wm(&mut vm, "Landroid/app/Activity;", act_h) {
            Ok(Some(Some(V::Ref(h)))) => h,
            _ => panic!("second Activity.getWindowManager was not handled"),
        };
        assert_eq!(first, second, "the activity WindowManager is a stable object");
        match vm.heap.get(first) {
            Some(Obj::Host { desc, .. }) => assert_eq!(desc, "Landroid/view/WindowManager;"),
            _ => panic!("WindowManager must be a typed host object"),
        }

        let window = view::window_of(&mut vm, act_h).expect("activity window");
        let via_window = match wm(&mut vm, "Landroid/view/Window;", window) {
            Ok(Some(Some(V::Ref(h)))) => h,
            _ => panic!("Window.getWindowManager was not handled"),
        };
        assert_eq!(
            via_window, first,
            "Activity.getWindowManager and Window.getWindowManager share the activity manager"
        );

        let inflater_once = crate::jdk::call(
            &mut vm,
            "Landroid/view/Window;",
            "getLayoutInflater",
            "",
            &[V::Ref(window)],
        );
        let inflater_twice = crate::jdk::call(
            &mut vm,
            "Landroid/view/Window;",
            "getLayoutInflater",
            "",
            &[V::Ref(window)],
        );
        let (a, b) = match (inflater_once, inflater_twice) {
            (Ok(Some(Some(V::Ref(a)))), Ok(Some(Some(V::Ref(b))))) => (a, b),
            _ => panic!("Window.getLayoutInflater was not handled"),
        };
        assert_eq!(a, b, "the window LayoutInflater is a stable object");
        assert_eq!(
            crate::jdk::pseudo_get(&vm, a, view::P_CONTEXT),
            Some(V::Ref(act_h)),
            "the inflater must carry the window context"
        );

        let activity_inflater = crate::jdk::call(
            &mut vm,
            "Landroid/app/Activity;",
            "getLayoutInflater",
            "",
            &[V::Ref(act_h)],
        );
        match activity_inflater {
            Ok(Some(Some(V::Ref(h)))) => assert_eq!(
                h, a,
                "Activity.getLayoutInflater delegates to its Window inflater"
            ),
            _ => panic!("Activity.getLayoutInflater was not handled"),
        }

        let menu_once = crate::jdk::call(
            &mut vm,
            "Landroid/app/Activity;",
            "getMenuInflater",
            "",
            &[V::Ref(act_h)],
        );
        let menu_twice = crate::jdk::call(
            &mut vm,
            "Landroid/app/Activity;",
            "getMenuInflater",
            "",
            &[V::Ref(act_h)],
        );
        let (m1, m2) = match (menu_once, menu_twice) {
            (Ok(Some(Some(V::Ref(m1)))), Ok(Some(Some(V::Ref(m2))))) => (m1, m2),
            _ => panic!("Activity.getMenuInflater was not handled"),
        };
        assert_eq!(m1, m2, "the activity MenuInflater is a stable object");
        match vm.heap.get(m1) {
            Some(Obj::Host { desc, .. }) => assert_eq!(desc, "Landroid/view/MenuInflater;"),
            _ => panic!("MenuInflater must be a typed host object"),
        }
    }

    #[test]
    fn activity_title_and_component_name_reflect_activity_identity() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.guest_package = Some("com.example.app".into());
        let act = host(
            &mut vm,
            "Landroid/app/Activity;",
            crate::value::HostState::Empty,
        );
        let act_h = match act {
            V::Ref(h) => h,
            _ => panic!("activity ref"),
        };
        let title = |vm: &mut crate::Vm| {
            match crate::jdk::call(vm, "Landroid/app/Activity;", "getTitle", "", &[V::Ref(act_h)]) {
                Ok(Some(Some(v))) => sv(vm, v),
                _ => panic!("Activity.getTitle was not handled"),
            }
        };
        assert_eq!(
            title(&mut vm).as_deref(),
            Some("app"),
            "the initial activity title falls back to the package label"
        );
        let custom = jstr(&mut vm, "Custom title");
        let _ = crate::jdk::call(
            &mut vm,
            "Landroid/app/Activity;",
            "setTitle",
            "",
            &[V::Ref(act_h), custom],
        );
        assert_eq!(title(&mut vm).as_deref(), Some("Custom title"));

        let cn = match crate::jdk::call(
            &mut vm,
            "Landroid/app/Activity;",
            "getComponentName",
            "",
            &[V::Ref(act_h)],
        ) {
            Ok(Some(Some(V::Ref(h)))) => h,
            _ => panic!("Activity.getComponentName was not handled"),
        };
        for (method, want) in [
            ("getPackageName", "com.example.app"),
            ("getClassName", "android.app.Activity"),
        ] {
            let got = crate::jdk::call(
                &mut vm,
                "Landroid/content/ComponentName;",
                method,
                "",
                &[V::Ref(cn)],
            );
            match got {
                Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some(want)),
                _ => panic!("ComponentName.{method} was not handled"),
            }
        }
    }

}

#[cfg(test)]
mod localelist_tests {
    use super::*;
    use ovelo_dex::testdex::*;

    #[test]
    fn configuration_locales_carry_the_default_locale() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cfg = host(&mut vm, "Landroid/content/res/Configuration;", HostState::Empty);
        let list = crate::jdk::call(
            &mut vm,
            "Landroid/content/res/Configuration;",
            "getLocales",
            "",
            &[cfg],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("getLocales");
        // The list must answer size/isEmpty/get — an Empty-backed list
        // silently reported zero locales before.
        let size = crate::jdk::call(&mut vm, "Landroid/os/LocaleList;", "size", "", &[list])
            .ok()
            .flatten()
            .flatten();
        assert!(matches!(size, Some(V::I32(1))), "size: {size:?}");
        let first = crate::jdk::call(
            &mut vm,
            "Landroid/os/LocaleList;",
            "get",
            "",
            &[list, V::I32(0)],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("get(0)");
        let lang = crate::jdk::call(&mut vm, "Ljava/util/Locale;", "getLanguage", "", &[first])
            .ok()
            .flatten()
            .flatten()
            .expect("getLanguage");
        assert_eq!(sv(&vm, lang).as_deref(), Some("en"));
    }
}

#[cfg(test)]
mod bundle_remove_tests {
    use super::*;
    use ovelo_dex::testdex::*;

    fn bundle_call(vm: &mut Vm, bundle: V, name: &str, extra: &[V]) -> Option<V> {
        let mut a = vec![bundle];
        a.extend_from_slice(extra);
        crate::jdk::call(vm, "Landroid/os/Bundle;", name, "", &a)
            .ok()
            .flatten()
            .flatten()
    }

    #[test]
    fn bundle_remove_and_clear_actually_delete_entries() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let b = host(&mut vm, "Landroid/os/Bundle;", HostState::Map(vec![]));
        let k1 = jstr(&mut vm, "one");
        let k2 = jstr(&mut vm, "two");
        bundle_call(&mut vm, b, "putInt", &[k1, V::I32(1)]);
        bundle_call(&mut vm, b, "putInt", &[k2, V::I32(2)]);
        assert!(matches!(
            bundle_call(&mut vm, b, "size", &[]),
            Some(V::I32(2))
        ));

        // remove must delete the pair — not null-fill it — so every
        // observer stops seeing the key.
        bundle_call(&mut vm, b, "remove", &[k1]);
        assert!(matches!(
            bundle_call(&mut vm, b, "containsKey", &[k1]),
            Some(V::I32(0))
        ));
        assert!(matches!(
            bundle_call(&mut vm, b, "size", &[]),
            Some(V::I32(1))
        ));
        assert!(matches!(
            bundle_call(&mut vm, b, "containsKey", &[k2]),
            Some(V::I32(1))
        ));

        // The surviving value is intact, and clear empties outright.
        assert!(matches!(
            bundle_call(&mut vm, b, "getInt", &[k2]),
            Some(V::I32(2))
        ));
        bundle_call(&mut vm, b, "clear", &[]);
        assert!(matches!(
            bundle_call(&mut vm, b, "size", &[]),
            Some(V::I32(0))
        ));
        assert!(matches!(
            bundle_call(&mut vm, b, "isEmpty", &[]),
            Some(V::I32(1))
        ));
    }
}

#[cfg(test)]
mod intent_replace_extras_tests {
    use super::*;
    use ovelo_dex::testdex::*;

    #[test]
    fn replace_extras_swaps_the_whole_extras_map() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let intent = host(&mut vm, "Landroid/content/Intent;", HostState::Map(vec![]));
        let old_key = jstr(&mut vm, "old");
        let _ = crate::jdk::call(
            &mut vm,
            "Landroid/content/Intent;",
            "putExtra",
            "",
            &[intent, old_key, V::I32(1)],
        );

        // Replacement bundle carries only the new key.
        let mut bundle = host(&mut vm, "Landroid/os/Bundle;", HostState::Map(vec![]));
        if let V::Ref(bh) = bundle {
            let new_key = jstr(&mut vm, "new");
            map_put(&mut vm, bh, new_key, V::I32(7));
        }
        let _ = crate::jdk::call(
            &mut vm,
            "Landroid/content/Intent;",
            "replaceExtras",
            "",
            &[intent, bundle],
        );
        assert!(matches!(
            crate::jdk::call(&mut vm, "Landroid/content/Intent;", "hasExtra", "", &[intent, old_key])
                .ok()
                .flatten()
                .flatten(),
            Some(V::I32(0))
        ));
        let new_key = jstr(&mut vm, "new");
        assert!(matches!(
            crate::jdk::call(
                &mut vm,
                "Landroid/content/Intent;",
                "getIntExtra",
                "",
                &[intent, new_key, V::I32(0)],
            )
            .ok()
            .flatten()
            .flatten(),
            Some(V::I32(7))
        ));
        let _ = &mut bundle;
    }
}

#[cfg(test)]
mod uri_query_tests {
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

    fn query_param(vm: &mut Vm, uri_text: &str, key: &str) -> Option<String> {
        let src = jstr(vm, uri_text);
        let uri = crate::jdk::call(vm, "Landroid/net/Uri;", "parse", "", &[src])
            .ok()
            .flatten()
            .flatten()
            .expect("parse");
        let k = jstr(vm, key);
        match crate::jdk::call(vm, "Landroid/net/Uri;", "getQueryParameter", "", &[uri, k]) {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => sv(vm, V::Ref(h)),
            Ok(Some(Some(_))) => None,
            _ => panic!("getQueryParameter unresolved"),
        }
    }

    #[test]
    fn query_parameter_decodes_values_and_distinguishes_absent() {
        let mut vm = test_vm();
        let uri = "https://example.com/p?q=a%20b+c&empty=&bare&enc=%E3%81%82#frag";
        // percent-decoding and plus-as-space
        assert_eq!(query_param(&mut vm, uri, "q").as_deref(), Some("a b c"));
        // percent-encoded non-ASCII round-trips
        assert_eq!(query_param(&mut vm, uri, "enc").as_deref(), Some("あ"));
        // present-but-empty stays empty (not null)
        assert_eq!(query_param(&mut vm, uri, "empty").as_deref(), Some(""));
        // absent key answers null, not ""
        assert_eq!(query_param(&mut vm, uri, "missing"), None);
        // fragment must not bleed into the last value
        let u2 = "https://example.com/p?last=v1#section";
        assert_eq!(query_param(&mut vm, u2, "last").as_deref(), Some("v1"));
    }
}

#[cfg(test)]
mod register_receiver_tests {
    use super::*;

    #[test]
    fn multi_action_filter_registers_every_action() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // Two-action filter: constructor action + addAction.
        let filter = host(&mut vm, "Landroid/content/IntentFilter;", HostState::Empty);
        let a1 = jstr(&mut vm, "com.example.ACTION_ONE");
        let a2 = jstr(&mut vm, "com.example.ACTION_TWO");
        let _ = crate::jdk::call(&mut vm, "Landroid/content/IntentFilter;", "<init>", "", &[filter, a1]);
        let _ = crate::jdk::call(&mut vm, "Landroid/content/IntentFilter;", "addAction", "", &[filter, a2]);
        let ctx = host(&mut vm, "Landroid/content/ContextWrapper;", HostState::Empty);
        let receiver = host(&mut vm, "Landroid/content/BroadcastReceiver;", HostState::Empty);
        let _ = crate::jdk::call(
            &mut vm,
            "Landroid/content/ContextWrapper;",
            "registerReceiver",
            "",
            &[ctx, receiver, filter],
        );
        let V::Ref(rh) = receiver else { panic!("receiver not a ref") };
        let registered = vm
            .broadcast_receivers
            .iter()
            .find(|(r, _, _)| *r == rh)
            .map(|(_, _, actions)| actions.clone())
            .unwrap_or_default();
        assert!(
            registered.iter().any(|a| a == "com.example.ACTION_ONE"),
            "first action must register: {registered:?}"
        );
        assert!(
            registered.iter().any(|a| a == "com.example.ACTION_TWO"),
            "second action must register too — was dropped before the fix: {registered:?}"
        );
    }
}

#[cfg(test)]
mod send_broadcast_tests {
    use super::*;

    fn test_vm() -> Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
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

    #[test]
    fn sendbroadcast_delivers_and_sticky_is_retained() {
        let mut vm = test_vm();
        // Register a receiver for the action, then send — delivery must
        // not vanish into the no-op arm. The receiver here has no dex
        // onReceive, so dispatch falls out silently; what we assert is
        // the registration-side observables: the send path reaches the
        // delivery machinery (sticky recorded) without error.
        let ctx = host(&mut vm, "Landroid/content/ContextWrapper;", HostState::Empty);
        let receiver = host(&mut vm, "Landroid/content/BroadcastReceiver;", HostState::Empty);
        let filter = host(&mut vm, "Landroid/content/IntentFilter;", HostState::Empty);
        let act = jstr(&mut vm, "com.example.PING");
        let _ = crate::jdk::call(&mut vm, "Landroid/content/IntentFilter;", "<init>", "", &[filter, act]);
        let _ = crate::jdk::call(
            &mut vm, "Landroid/content/ContextWrapper;", "registerReceiver", "",
            &[ctx, receiver, filter],
        );
        // Build the send intent with the matching action.
        let intent = host(&mut vm, "Landroid/content/Intent;", HostState::Empty);
        let act2 = jstr(&mut vm, "com.example.PING");
        let _ = crate::jdk::call(&mut vm, "Landroid/content/Intent;", "<init>", "", &[intent, act2]);
        // Plain send completes without error (delivery attempted).
        let r = crate::jdk::call(
            &mut vm, "Landroid/content/ContextWrapper;", "sendBroadcast", "",
            &[ctx, intent],
        );
        assert!(r.is_ok(), "sendBroadcast must not error");
        // Sticky send retains the intent under its action.
        let r2 = crate::jdk::call(
            &mut vm, "Landroid/content/ContextWrapper;", "sendStickyBroadcast", "",
            &[ctx, intent],
        );
        assert!(r2.is_ok(), "sendStickyBroadcast must not error");
        assert!(
            vm.sticky_broadcasts.contains_key("com.example.PING"),
            "sticky broadcast must be retained for later registrations"
        );
    }
}

#[cfg(test)]
mod pending_intent_send_tests {
    use super::*;

    #[test]
    fn broadcast_pending_intent_send_completes_without_error() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // Build intent with action, wrap in a broadcast PendingIntent.
        let ctx = host(&mut vm, "Landroid/content/ContextWrapper;", HostState::Empty);
        let intent = host(&mut vm, "Landroid/content/Intent;", HostState::Empty);
        let act = jstr(&mut vm, "com.example.ALARM");
        let _ = crate::jdk::call(&mut vm, "Landroid/content/Intent;", "<init>", "", &[intent, act]);
        let pi = crate::jdk::call(
            &mut vm, "Landroid/app/PendingIntent;", "getBroadcast", "",
            &[ctx, V::I32(0), intent, V::I32(0)],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("getBroadcast must mint a PendingIntent");
        // Register a matching receiver so delivery has a target.
        let receiver = host(&mut vm, "Landroid/content/BroadcastReceiver;", HostState::Empty);
        let filter = host(&mut vm, "Landroid/content/IntentFilter;", HostState::Empty);
        let act2 = jstr(&mut vm, "com.example.ALARM");
        let _ = crate::jdk::call(&mut vm, "Landroid/content/IntentFilter;", "<init>", "", &[filter, act2]);
        let _ = crate::jdk::call(
            &mut vm, "Landroid/content/ContextWrapper;", "registerReceiver", "",
            &[ctx, receiver, filter],
        );
        // Direct send must not error — before the fix this was a no-op
        // that silently dropped every alarm/notification/widget fire.
        let r = crate::jdk::call(
            &mut vm, "Landroid/app/PendingIntent;", "send", "", &[pi],
        );
        assert!(r.is_ok(), "PendingIntent.send must not error");
    }
}

#[cfg(test)]
mod pref_listener_tests {
    use super::*;

    #[test]
    fn change_listeners_register_per_interned_prefs_object() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let prefs = vm.alloc_host("Landroid/content/SharedPreferences;", HostState::Map(vec![]));
        let listener = host(
            &mut vm,
            "Landroid/content/SharedPreferences$OnSharedPreferenceChangeListener;",
            HostState::Empty,
        );
        // Register: stored against the prefs object handle.
        let r = crate::jdk::call(
            &mut vm,
            "Landroid/content/SharedPreferences;",
            "registerOnSharedPreferenceChangeListener",
            "",
            &[V::Ref(prefs), listener],
        );
        assert!(r.is_ok(), "register must not error");
        let V::Ref(lh) = listener else { panic!("listener not a ref") };
        assert!(
            vm.pref_listeners.get(&prefs).is_some_and(|l| l.contains(&lh)),
            "listener must register against the prefs object"
        );
        // Duplicate registration is idempotent.
        let _ = crate::jdk::call(
            &mut vm,
            "Landroid/content/SharedPreferences;",
            "registerOnSharedPreferenceChangeListener",
            "",
            &[V::Ref(prefs), listener],
        );
        assert_eq!(
            vm.pref_listeners.get(&prefs).map(|l| l.len()),
            Some(1),
            "duplicate registration must not double-fire"
        );
        // Writes through an editor commit without error now that the
        // listener dispatch path is live.
        let editor = crate::jdk::call(
            &mut vm, "Landroid/content/SharedPreferences;", "edit", "", &[V::Ref(prefs)],
        )
        .ok().flatten().flatten().expect("edit must mint an editor");
        let key = jstr(&mut vm, "theme");
        let val = jstr(&mut vm, "dark");
        let _ = crate::jdk::call(
            &mut vm, "Landroid/content/SharedPreferences$Editor;", "putString", "",
            &[editor, key, val],
        );
        let c = crate::jdk::call(
            &mut vm, "Landroid/content/SharedPreferences$Editor;", "commit", "", &[editor],
        );
        assert!(c.is_ok(), "commit with a live listener must not error");
        // Unregister drops exactly that listener.
        let _ = crate::jdk::call(
            &mut vm,
            "Landroid/content/SharedPreferences;",
            "unregisterOnSharedPreferenceChangeListener",
            "",
            &[V::Ref(prefs), listener],
        );
        assert!(
            vm.pref_listeners.get(&prefs).is_none_or(|l| !l.contains(&lh)),
            "unregistered listener must be gone"
        );
    }
}

#[cfg(test)]
mod alarm_manager_tests {
    use super::*;

    fn alarm_vm() -> (Vm, V, V) {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let ctx = host(&mut vm, "Landroid/content/ContextWrapper;", HostState::Empty);
        let intent = host(&mut vm, "Landroid/content/Intent;", HostState::Empty);
        let act = jstr(&mut vm, "com.example.ALARM");
        let _ = crate::jdk::call(&mut vm, "Landroid/content/Intent;", "<init>", "", &[intent, act]);
        let pi = crate::jdk::call(
            &mut vm, "Landroid/app/PendingIntent;", "getBroadcast", "",
            &[ctx, V::I32(0), intent, V::I32(0)],
        )
        .ok().flatten().flatten().expect("getBroadcast must mint");
        (vm, ctx, pi)
    }

    #[test]
    fn set_schedules_tagged_runnable_and_cancel_drops_it() {
        let (mut vm, _ctx, pi) = alarm_vm();
        let am = host(&mut vm, "Landroid/app/AlarmManager;", HostState::Empty);
        // set(type=RTC(1), trigger=now+60000, pi)
        let trigger = crate::jdk::now_ms() + 60_000;
        let r = crate::jdk::call(
            &mut vm, "Landroid/app/AlarmManager;", "set", "",
            &[am, V::I32(1), V::I64(trigger), pi],
        );
        assert!(r.is_ok(), "set must not error");
        let V::Ref(pih) = pi else { panic!("pi not a ref") };
        let tagged = vm
            .delayed_runnables
            .iter()
            .any(|(rh, _, _)| pseudo_get(&vm, *rh, crate::jdk::P_ALARM_PI) == Some(V::Ref(pih)));
        assert!(tagged, "alarm must enqueue a PI-tagged runnable — was a no-op before");
        // cancel(pi) drops exactly that entry.
        let c = crate::jdk::call(
            &mut vm, "Landroid/app/AlarmManager;", "cancel", "", &[am, pi],
        );
        assert!(c.is_ok(), "cancel must not error");
        let still = vm
            .delayed_runnables
            .iter()
            .any(|(rh, _, _)| pseudo_get(&vm, *rh, crate::jdk::P_ALARM_PI) == Some(V::Ref(pih)));
        assert!(!still, "cancel must drop the queued alarm");
    }

    #[test]
    fn repeating_alarm_carries_its_interval() {
        let (mut vm, _ctx, pi) = alarm_vm();
        let am = host(&mut vm, "Landroid/app/AlarmManager;", HostState::Empty);
        let trigger = crate::jdk::now_ms() + 60_000;
        let _ = crate::jdk::call(
            &mut vm, "Landroid/app/AlarmManager;", "setRepeating", "",
            &[am, V::I32(1), V::I64(trigger), V::I64(900_000), pi],
        );
        let has_interval = vm.delayed_runnables.iter().any(|(rh, _, _)| {
            matches!(pseudo_get(&vm, *rh, crate::jdk::P_ALARM_INTERVAL), Some(v) if i64v(v) == 900_000)
        });
        assert!(has_interval, "repeating alarm must carry its interval for re-arming");
    }
}
