//! android.* builtins: Log, TextUtils, Uri, Intent, Context family,
//! SharedPreferences, Resources, Handler/Looper (inline), PackageManager.
#![allow(unsafe_code)]

use super::*;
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
const P_TASK_CANCELLED: u64 = 0xFFFD_FD00;
const P_AUDIO_SAMPLE_RATE: u32 = u32::MAX - 320;
const P_AUDIO_CHANNEL_MASK: u32 = u32::MAX - 321;
const P_AUDIO_ENCODING: u32 = u32::MAX - 322;
const P_AUDIO_BUFFER_SIZE: u32 = u32::MAX - 323;
const P_AUDIO_SESSION: u32 = u32::MAX - 324;
const P_AUDIO_TRANSFER: u32 = u32::MAX - 325;
const P_AUDIO_PLAYING: u32 = u32::MAX - 326;
const P_AUDIO_START_MS: u32 = u32::MAX - 327;
const P_AUDIO_WRITTEN: u32 = u32::MAX - 328;
const P_AUDIO_CONSUMED_BASE: u32 = u32::MAX - 333;
const P_AUDIO_PLAY_STATE: u32 = 0xFFFD_FE50;
const P_AUDIO_RESUME_ON_WRITE: u32 = 0xFFFD_FE51;
const P_PLAY_STATE: u32 = u32::MAX - 329;
const P_PLAY_POSITION: u32 = u32::MAX - 330;
const P_PLAY_SPEED: u32 = u32::MAX - 331;
const P_PLAY_ACTIONS: u32 = u32::MAX - 332;
const P_NET_CAPS: u32 = u32::MAX - 334;
const P_NET_TRANSPORTS: u32 = u32::MAX - 335;
const P_CLIP_LABEL: u32 = u32::MAX - 821;
const P_CLIP_TEXT: u32 = u32::MAX - 822;
const P_CLIP_URI: u32 = u32::MAX - 823;
const P_CLIP_INTENT: u32 = u32::MAX - 824;
const P_MEDIA_PREPARED: u32 = u32::MAX - 825;
const P_MEDIA_COMPLETION: u32 = u32::MAX - 826;
const P_LEGACY_FRAGMENT_MANAGER: u32 = u32::MAX - 1022;
const P_LEGACY_FM_ACTIVITY: u32 = u32::MAX - 1023;
const P_LEGACY_TX_OPS: u32 = u32::MAX - 1024;
const P_LEGACY_FRAGMENT_VIEW: u32 = u32::MAX - 1025;
const P_LEGACY_FRAGMENT_ACT: u32 = u32::MAX - 1026;
const P_LEGACY_FRAGMENT_ROOT: u32 = u32::MAX - 1027;
const P_LEGACY_PREF_XML: u32 = u32::MAX - 1028;
const P_LEGACY_FRAGMENTS: u32 = u32::MAX - 1163;
const P_FRAGMENT_HAS_MENU: u32 = u32::MAX - 1164;
const P_FRAGMENT_MENU_CREATED: u32 = u32::MAX - 1165;
const P_COUNTDOWN_TOTAL: u32 = u32::MAX - 1166;
pub(crate) const P_COUNTDOWN_INTERVAL: u32 = u32::MAX - 1167;
pub(crate) const P_COUNTDOWN_DEADLINE: u32 = u32::MAX - 1168;
pub(crate) const P_COUNTDOWN_ACTIVE: u32 = u32::MAX - 1169;
pub(crate) const P_COUNTDOWN_TIMER: u32 = u32::MAX - 1170;
const P_COUNTDOWN_RUNNER: u32 = u32::MAX - 1171;
const P_LEGACY_PREF_SCREEN: u32 = u32::MAX - 1133;
const P_LEGACY_LOADER_MANAGER: u32 = u32::MAX - 1142;
const P_LEGACY_LM_ACTIVITY: u32 = u32::MAX - 1143;
const P_LEGACY_LOADER: u32 = u32::MAX - 1144;
const P_LEGACY_LOADER_CALLBACK: u32 = u32::MAX - 1145;
const P_CURSORLOADER_CTX: u32 = u32::MAX - 1146;
const P_CURSORLOADER_URI: u32 = u32::MAX - 1147;
const P_CURSORLOADER_PROJECTION: u32 = u32::MAX - 1148;
const P_CURSORLOADER_SELECTION: u32 = u32::MAX - 1149;
const P_CURSORLOADER_ARGS: u32 = u32::MAX - 1150;
const P_CURSORLOADER_SORT: u32 = u32::MAX - 1151;
const P_CURSORLOADER_CURSOR: u32 = u32::MAX - 1152;
const P_PREFERENCE_ROW: u32 = u32::MAX - 1137;
const P_TAB_TEXT: u32 = u32::MAX - 1124;
const P_TAB_ICON: u32 = u32::MAX - 1125;
const P_TAB_TAG: u32 = u32::MAX - 1126;
const P_TAB_DESC: u32 = u32::MAX - 1128;
const P_TAB_LISTENER: u32 = u32::MAX - 1127;
const P_AB_TABS: u32 = u32::MAX - 1129;
const P_AB_SELECTED: u32 = u32::MAX - 1130;
const P_TAB_POSITION: u32 = u32::MAX - 1131;
const P_FRAGMENT_ARGUMENTS: u32 = u32::MAX - 1132;
const P_LEGACY_FRAGMENT_TAG: u32 = u32::MAX - 1172;
const P_LEGACY_FRAGMENT_ID: u32 = u32::MAX - 1173;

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

fn default_prefs_name(vm: &Vm) -> String {
    format!(
        "{}_preferences",
        vm.guest_package.as_deref().unwrap_or("app")
    )
}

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

pub(crate) fn set_default_preference_boolean(vm: &mut Vm, key: &str, value: bool) {
    let file = default_prefs_name(vm);
    let prefs = prefs_file(vm, &file);
    if let V::Ref(h) = prefs {
        let key_v = jstr(vm, key);
        map_put(vm, h, key_v, V::I32(value as i32));
        save_prefs(vm, &file, h);
    }
}

fn observable_m_observers_get(vm: &Vm, h: u32, class: &str) -> Option<V> {
    field_get(vm, h, class, "mObservers")
        .or_else(|| field_get(vm, h, "Landroid/database/Observable;", "mObservers"))
}

fn observable_m_observers_set(vm: &mut Vm, h: u32, class: &str, v: V) {
    // Dex field references to inherited members may carry the concrete
    // subclass owner even when the constructor call itself is resolved
    // through android.database.Observable. Populate every plausible owner
    // key so direct dex reads resolve regardless of that reference shape.
    field_set(vm, h, class, "mObservers", v);
    field_set(vm, h, "Landroid/database/Observable;", "mObservers", v);
    let runtime = class_of(vm, V::Ref(h));
    if runtime != class {
        field_set(vm, h, &runtime, "mObservers", v);
    }
}

fn actionbar_tabs_list(vm: &mut Vm, bar: u32) -> u32 {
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

fn actionbar_tabs(vm: &Vm, bar: u32) -> Vec<V> {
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

fn actionbar_select_tab(vm: &mut Vm, bar: u32, index: i32) {
    let tabs = actionbar_tabs(vm, bar);
    let Some(tab) = tabs.get(index.max(0) as usize).copied() else {
        return;
    };
    let cur = pseudo_get(vm, bar, P_AB_SELECTED).map(i32v).unwrap_or(-1);
    if cur == index {
        return;
    }
    let activity = match pseudo_get(vm, bar, view::P_ACTIONBAR_ACTIVITY) {
        Some(V::Ref(a)) => a,
        _ => 0,
    };
    let manager = legacy_fragment_manager(vm, activity);
    let txv = if let V::Ref(mgr) = manager {
        legacy_fragment_transaction(vm, mgr)
    } else {
        V::Ref(0)
    };
    if let Some(old) = (cur >= 0)
        .then(|| tabs.get(cur as usize).copied())
        .flatten()
    {
        if let V::Ref(oldh) = old {
            if let Some(V::Ref(listener)) = pseudo_get(vm, oldh, P_TAB_LISTENER) {
                let _ = vm.call_virtual(listener, "onTabUnselected", &[old, txv]);
            }
        }
    }
    pseudo_set(vm, bar, P_AB_SELECTED, V::I32(index));
    if let V::Ref(tabh) = tab {
        pseudo_set(vm, tabh, P_TAB_POSITION, V::I32(index));
        if let Some(V::Ref(listener)) = pseudo_get(vm, tabh, P_TAB_LISTENER) {
            let _ = vm.call_virtual(listener, "onTabSelected", &[tab, txv]);
        }
    }
    if let V::Ref(tx) = txv {
        if tx != 0 && !legacy_fragment_commit(vm, tx) {
            let task = vm.alloc_host("Ljava/lang/Runnable;", HostState::Empty);
            pseudo_set(vm, task, crate::jdk::P_LEGACY_FRAGMENT_TX, V::Ref(tx));
            vm.enqueue_runnable(task, true);
        }
    }
}

fn legacy_fragment_manager(vm: &mut Vm, activity: u32) -> V {
    if activity != 0 {
        if let Some(v @ V::Ref(mgr)) = pseudo_get(vm, activity, P_LEGACY_FRAGMENT_MANAGER) {
            if mgr != 0 {
                return v;
            }
        }
    }
    let out = host(vm, "Landroid/app/FragmentManager;", HostState::Empty);
    if let V::Ref(mgr) = out {
        pseudo_set(vm, mgr, P_LEGACY_FM_ACTIVITY, V::Ref(activity));
        if activity != 0 {
            pseudo_set(vm, activity, P_LEGACY_FRAGMENT_MANAGER, V::Ref(mgr));
        }
    }
    out
}

fn legacy_loader_manager(vm: &mut Vm, activity: u32) -> V {
    if activity != 0 {
        if let Some(v @ V::Ref(mgr)) = pseudo_get(vm, activity, P_LEGACY_LOADER_MANAGER) {
            if mgr != 0 {
                return v;
            }
        }
    }
    let out = host(vm, "Landroid/app/LoaderManager;", HostState::Empty);
    if let V::Ref(mgr) = out {
        pseudo_set(vm, mgr, P_LEGACY_LM_ACTIVITY, V::Ref(activity));
        if activity != 0 {
            pseudo_set(vm, activity, P_LEGACY_LOADER_MANAGER, V::Ref(mgr));
        }
    }
    out
}

fn cursor_loader_load(vm: &mut Vm, loader: u32) -> V {
    let uri = pseudo_get(vm, loader, P_CURSORLOADER_URI).unwrap_or(V::Ref(0));
    let projection = pseudo_get(vm, loader, P_CURSORLOADER_PROJECTION).unwrap_or(V::Ref(0));
    let selection = pseudo_get(vm, loader, P_CURSORLOADER_SELECTION).unwrap_or(V::Ref(0));
    let selection_args = pseudo_get(vm, loader, P_CURSORLOADER_ARGS).unwrap_or(V::Ref(0));
    let sort_order = pseudo_get(vm, loader, P_CURSORLOADER_SORT).unwrap_or(V::Ref(0));
    let resolver = host(vm, "Landroid/content/ContentResolver;", HostState::Empty);
    let resolver = match resolver {
        V::Ref(h) => h,
        _ => return V::Ref(0),
    };
    let qargs = vec![
        V::Ref(resolver),
        uri,
        projection,
        selection,
        selection_args,
        sort_order,
    ];
    let cursor = match call(vm, "Landroid/content/ContentResolver;", "query", "", &qargs) {
        Ok(Some(Some(v))) => v,
        _ => V::Ref(0),
    };
    pseudo_set(vm, loader, P_CURSORLOADER_CURSOR, cursor);
    cursor
}

fn legacy_fragment_transaction(vm: &mut Vm, manager: u32) -> V {
    let out = host(vm, "Landroid/app/FragmentTransaction;", HostState::Empty);
    let activity = pseudo_get(vm, manager, P_LEGACY_FM_ACTIVITY).unwrap_or(V::Ref(0));
    if let V::Ref(tx) = out {
        pseudo_set(vm, tx, P_LEGACY_FM_ACTIVITY, activity);
        let ops = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
        if let V::Ref(ops) = ops {
            pseudo_set(vm, tx, P_LEGACY_TX_OPS, V::Ref(ops));
        }
    }
    out
}

fn legacy_tx_record(vm: &mut Vm, tx: u32, op: &str, id: i32, fragment: V) {
    let Some(V::Ref(ops)) = pseudo_get(vm, tx, P_LEGACY_TX_OPS) else {
        return;
    };
    let op_name = jstr(vm, op);
    let entry = host(
        vm,
        "Ljava/util/ArrayList;",
        HostState::List(vec![op_name, V::I32(id), fragment]),
    );
    if let Some(Obj::Host {
        state: HostState::List(items),
        ..
    }) = vm.heap.get_mut(ops)
    {
        items.push(entry);
    }
}

fn legacy_fragment_container(vm: &Vm, activity: u32, id: i32) -> Option<u32> {
    // android.R.id.content names the decor frame even when the activity
    // never calls setContentView itself (legacy preference/settings
    // activities). Prefer that real container; activity_content is only
    // a fallback for simpler windows whose root itself is the content.
    if let Some(decor) = vm.decor_roots.get(&activity).copied() {
        if let Some(hit) = view::find_in_tree(vm, decor, id) {
            return Some(hit);
        }
    }
    let root = view::activity_content(vm, activity)?;
    if id == 16_908_290 {
        return Some(root);
    }
    view::find_in_tree(vm, root, id).or(Some(root))
}

fn pref_text_value(vm: &mut Vm, v: &ovelo_apk::manifest::Value) -> Option<String> {
    match v {
        ovelo_apk::manifest::Value::Str(text) => Some(text.clone()),
        ovelo_apk::manifest::Value::Int(x) => Some(x.to_string()),
        ovelo_apk::manifest::Value::Bool(x) => Some(x.to_string()),
        ovelo_apk::manifest::Value::Float(x) => Some(x.to_string()),
        ovelo_apk::manifest::Value::Reference(id) => vm
            .apk_res
            .as_ref()
            .and_then(|r| r.string_of(*id))
            .map(|s| s.to_string()),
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

fn preference_fragment_view(vm: &mut Vm, fragment: u32) -> V {
    let res_id = match pseudo_get(vm, fragment, P_LEGACY_PREF_XML) {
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
        let key = el
            .android("key")
            .and_then(|v| pref_text_value(vm, v))
            .unwrap_or_default();
        if !key.is_empty() {
            let key_v = jstr(vm, &key);
            let kind_v = jstr(vm, &el.name);
            pseudo_set(vm, row, view::P_PREFERENCE_KEY, key_v);
            pseudo_set(vm, row, view::P_PREFERENCE_KIND, kind_v);
            pseudo_set(vm, row, view::P_CLICKABLE, V::I32(1));
        }
        let title_h = pref_text_view(vm, &title, 16.0, 0xff21_2121u32 as i32);
        view::attach(vm, row, V::Ref(title_h));
        let summary = el
            .android("summary")
            .and_then(|v| pref_text_value(vm, v))
            .unwrap_or_default();
        let summary_h = pref_text_view(vm, &summary, 13.0, 0xff75_7575u32 as i32);
        if !summary.is_empty() {
            pseudo_set(vm, summary_h, view::P_PAD_T, V::I32(2));
        }
        if !key.is_empty() {
            pseudo_set(vm, row, view::P_PREFERENCE_SUMMARY_VIEW, V::Ref(summary_h));
        }
        view::attach(vm, row, V::Ref(summary_h));
        if el.name == "SwitchPreference" || el.name == "CheckBoxPreference" {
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
                pseudo_set(vm, row, view::P_PREFERENCE_STATE_VIEW, V::Ref(state_h));
                pseudo_set(vm, row, view::P_CHECKED, V::I32(state as i32));
            }
            view::attach(vm, row, V::Ref(state_h));
        }
        view::attach(vm, root, V::Ref(row));
    }
    V::Ref(root)
}

fn preference_row_by_key(vm: &mut Vm, root: u32, key: &str) -> u32 {
    if root == 0 {
        return 0;
    }
    if pseudo_get(vm, root, view::P_PREFERENCE_KEY)
        .and_then(|v| sv(vm, v))
        .is_some_and(|k| k == key)
    {
        return root;
    }
    for child in view::children(vm, root) {
        if let V::Ref(ch) = child {
            let found = preference_row_by_key(vm, ch, key);
            if found != 0 {
                return found;
            }
        }
    }
    0
}

fn legacy_fragment_register(vm: &mut Vm, activity: u32, fragment: u32) {
    let list_v = match pseudo_get(vm, activity, P_LEGACY_FRAGMENTS) {
        Some(v @ V::Ref(h)) if h != 0 => v,
        _ => {
            let out = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
            if let V::Ref(h) = out {
                pseudo_set(vm, activity, P_LEGACY_FRAGMENTS, V::Ref(h));
            }
            out
        }
    };
    if let V::Ref(list) = list_v {
        if let Some(Obj::Host {
            state: HostState::List(items),
            ..
        }) = vm.heap.get_mut(list)
        {
            if !items.contains(&V::Ref(fragment)) {
                items.push(V::Ref(fragment));
            }
        }
    }
}

fn legacy_fragment_find(vm: &Vm, activity: u32, id: i32, tag: &str) -> V {
    let fragments = match pseudo_get(vm, activity, P_LEGACY_FRAGMENTS) {
        Some(V::Ref(list)) => match vm.heap.get(list) {
            Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) => items.clone(),
            _ => vec![],
        },
        _ => vec![],
    };
    for fv in fragments {
        let V::Ref(f) = fv else { continue };
        if f == 0 {
            continue;
        }
        if id != 0 && pseudo_get(vm, f, P_LEGACY_FRAGMENT_ID).map(i32v) == Some(id) {
            return V::Ref(f);
        }
        if !tag.is_empty()
            && pseudo_get(vm, f, P_LEGACY_FRAGMENT_TAG)
                .and_then(|v| sv(vm, v))
                .as_deref()
                == Some(tag)
        {
            return V::Ref(f);
        }
    }
    V::Ref(0)
}

pub(crate) fn legacy_fragment_bind_activity(vm: &mut Vm, activity: u32, fragment: u32) {
    if activity == 0 || fragment == 0 {
        return;
    }
    pseudo_set(vm, fragment, P_LEGACY_FRAGMENT_ACT, V::Ref(activity));
    legacy_fragment_register(vm, activity, fragment);
}

pub(crate) fn legacy_fragment_set_view(vm: &mut Vm, fragment: u32, view: u32) {
    if fragment != 0 && view != 0 {
        pseudo_set(vm, fragment, P_LEGACY_FRAGMENT_VIEW, V::Ref(view));
        pseudo_set(vm, view, P_LEGACY_FRAGMENT_ROOT, V::I32(1));
    }
}

pub(crate) fn legacy_fragment_resume_all(vm: &mut Vm, activity: u32) {
    let fragments = match pseudo_get(vm, activity, P_LEGACY_FRAGMENTS) {
        Some(V::Ref(list)) => match vm.heap.get(list) {
            Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) => items.clone(),
            _ => vec![],
        },
        _ => vec![],
    };
    for fragment_v in fragments {
        if let V::Ref(fragment) = fragment_v {
            if fragment != 0 {
                let _ = vm.call_virtual(fragment, "onResume", &[]);
            }
        }
    }
}

pub(crate) fn legacy_fragment_sync_options_menu(vm: &mut Vm, activity: u32) {
    let fragments = match pseudo_get(vm, activity, P_LEGACY_FRAGMENTS) {
        Some(V::Ref(list)) => match vm.heap.get(list) {
            Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) => items.clone(),
            _ => vec![],
        },
        _ => vec![],
    };
    if fragments.is_empty() {
        return;
    }
    let menu = vm.menu_for(activity);
    let inflater = host(vm, "Landroid/view/MenuInflater;", HostState::Empty);
    for fragment_v in fragments {
        let V::Ref(fragment) = fragment_v else {
            continue;
        };
        if pseudo_get(vm, fragment, P_FRAGMENT_HAS_MENU) != Some(V::I32(1)) {
            continue;
        }
        if pseudo_get(vm, fragment, P_FRAGMENT_MENU_CREATED) != Some(V::I32(1)) {
            let _ = vm.call_virtual(fragment, "onCreateOptionsMenu", &[menu, inflater]);
            pseudo_set(vm, fragment, P_FRAGMENT_MENU_CREATED, V::I32(1));
        }
        let _ = vm.call_virtual(fragment, "onPrepareOptionsMenu", &[menu]);
    }
    view::sync_legacy_action_bar(vm, activity);
}

fn legacy_fragment_start(vm: &mut Vm, activity: u32, fragment: u32, container: u32) {
    if fragment == 0 || container == 0 {
        return;
    }
    legacy_fragment_bind_activity(vm, activity, fragment);
    let _ = vm.call_virtual(fragment, "onAttach", &[V::Ref(activity)]);
    let _ = vm.call_virtual(fragment, "onCreate", &[V::Ref(0)]);
    let inflater = view::inflater(vm, Some(V::Ref(activity)));
    let mut view_v = vm
        .call_virtual(
            fragment,
            "onCreateView",
            &[inflater, V::Ref(container), V::Ref(0)],
        )
        .ok()
        .flatten()
        .filter(|v| !is_null(*v))
        .unwrap_or(V::Ref(0));
    if is_null(view_v) && pseudo_get(vm, fragment, P_LEGACY_PREF_XML).is_some() {
        view_v = preference_fragment_view(vm, fragment);
    }
    if let V::Ref(view) = view_v {
        if view != 0 {
            pseudo_set(vm, fragment, P_LEGACY_FRAGMENT_VIEW, V::Ref(view));
            pseudo_set(vm, view, P_LEGACY_FRAGMENT_ROOT, V::I32(1));
            if let Some(V::Ref(ctx)) = pseudo_get(vm, container, view::P_CONTEXT) {
                if pseudo_get(vm, view, view::P_CONTEXT).is_none() {
                    pseudo_set(vm, view, view::P_CONTEXT, V::Ref(ctx));
                }
            }
            view::attach(vm, container, V::Ref(view));
        }
    }
    let _ = vm.call_virtual(fragment, "onActivityCreated", &[V::Ref(0)]);
    let _ = vm.call_virtual(fragment, "onStart", &[]);
    let _ = vm.call_virtual(fragment, "onResume", &[]);
    view::mark_layout_requested(vm, container);
    vm.view_gen = vm.view_gen.wrapping_add(1);
    legacy_fragment_sync_options_menu(vm, activity);
}

pub(crate) fn legacy_fragment_commit(vm: &mut Vm, tx: u32) -> bool {
    let activity = match pseudo_get(vm, tx, P_LEGACY_FM_ACTIVITY) {
        Some(V::Ref(a)) => a,
        _ => 0,
    };
    let ops = match pseudo_get(vm, tx, P_LEGACY_TX_OPS) {
        Some(V::Ref(ops)) => match vm.heap.get(ops) {
            Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) => items.clone(),
            _ => vec![],
        },
        _ => vec![],
    };
    // FragmentManager commits normally run after the current lifecycle
    // batch. If the content frame is not in the decor yet, leave every op
    // queued and let the posted transaction retry rather than dropping it.
    for op in &ops {
        let V::Ref(op_h) = op else { continue };
        let fields = match vm.heap.get(*op_h) {
            Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) => items.clone(),
            _ => vec![],
        };
        if fields.len() < 3 {
            continue;
        }
        let op_name = sv(vm, fields[0]).unwrap_or_default();
        if op_name == "remove" {
            continue;
        }
        let container_id = i32v(fields[1]);
        if legacy_fragment_container(vm, activity, container_id).is_none() {
            return false;
        }
    }
    for op in ops {
        let V::Ref(op_h) = op else { continue };
        let fields = match vm.heap.get(op_h) {
            Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) => items.clone(),
            _ => vec![],
        };
        if fields.len() < 3 {
            continue;
        }
        let op_name = sv(vm, fields[0]).unwrap_or_default();
        let container_id = i32v(fields[1]);
        let V::Ref(fragment) = fields[2] else {
            continue;
        };
        let Some(container) = legacy_fragment_container(vm, activity, container_id) else {
            continue;
        };
        if op_name == "replace" || op_name == "add" {
            if op_name == "replace" {
                for child in view::children(vm, container) {
                    if let V::Ref(ch) = child {
                        if pseudo_get(vm, ch, P_LEGACY_FRAGMENT_ROOT) == Some(V::I32(1)) {
                            view::detach(vm, container, child, false);
                        }
                    }
                }
            }
            legacy_fragment_start(vm, activity, fragment, container);
        } else if op_name == "remove" || op_name == "detach" {
            if let Some(view @ V::Ref(_)) = pseudo_get(vm, fragment, P_LEGACY_FRAGMENT_VIEW) {
                view::detach(vm, container, view, false);
            }
        } else if op_name == "attach" {
            if let Some(view @ V::Ref(vh)) = pseudo_get(vm, fragment, P_LEGACY_FRAGMENT_VIEW) {
                if vh != 0 && view::children(vm, container).iter().all(|c| *c != view) {
                    view::attach(vm, container, view);
                }
            } else {
                legacy_fragment_start(vm, activity, fragment, container);
            }
        }
    }
    if let Some(V::Ref(ops_h)) = pseudo_get(vm, tx, P_LEGACY_TX_OPS) {
        if let Some(Obj::Host {
            state: HostState::List(items),
            ..
        }) = vm.heap.get_mut(ops_h)
        {
            items.clear();
        }
    }
    true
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

fn jsonreader_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let this = match args.first().copied() {
        Some(V::Ref(h)) => h,
        _ => return Some(None),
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
        return Some(None);
    }
    let mut st = match vm.heap.get(this) {
        Some(Obj::Host {
            state: HostState::JsonReader(st),
            ..
        }) => st.as_ref().clone(),
        _ => return Some(None),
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
        "nextDouble" => Some(V::F64(match json_take(&mut st) {
            Some(JsonValue::Num(n)) => n,
            Some(JsonValue::Str(s)) => s.parse().unwrap_or(0.0),
            _ => 0.0,
        })),
        "nextLong" => Some(V::I64(match json_take(&mut st) {
            Some(JsonValue::Num(n)) => n as i64,
            Some(JsonValue::Str(s)) => s.parse().unwrap_or(0),
            _ => 0,
        })),
        "nextInt" => Some(V::I32(match json_take(&mut st) {
            Some(JsonValue::Num(n)) => n as i32,
            Some(JsonValue::Str(s)) => s.parse().unwrap_or(0),
            _ => 0,
        })),
        "nextBoolean" => Some(V::I32(json_boolish(json_take(&mut st)) as i32)),
        "nextNull" | "skipValue" => {
            let _ = json_take(&mut st);
            None
        }
        "peek" => {
            let tok = json_peek(&st).0;
            return Some(Some(lang::enum_const(vm, "Landroid/util/JsonToken;", &tok)));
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
    Some(out)
}

fn mint_package_info(vm: &mut Vm, pkg: &str) -> V {
    let installed = vm
        .installed_apk_paths
        .get(pkg)
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| ovelo_apk::inspect_apk(&b).ok());
    let h = vm.alloc_host("Landroid/content/pm/PackageInfo;", HostState::Empty);
    let pv = jstr(vm, pkg);
    pseudo_set(vm, h, P_ACTION, pv);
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
    if let Some(fidx) = vm
        .field_index_of("Landroid/content/pm/PackageInfo;", "applicationInfo")
        .map(|g| vm.canon_field(g))
    {
        let ai = host(vm, "Landroid/content/pm/ApplicationInfo;", HostState::Empty);
        if let V::Ref(ah) = ai {
            pseudo_set(vm, ah, P_COMPONENT, pv);
        }
        pseudo_set(vm, h, fidx, ai);
    }
    if let Some(fidx) = vm
        .field_index_of("Landroid/content/pm/PackageInfo;", "signingInfo")
        .map(|g| vm.canon_field(g))
    {
        let si = host(vm, "Landroid/content/pm/SigningInfo;", HostState::Empty);
        pseudo_set(vm, h, fidx, si);
    }
    // firstInstallTime/lastUpdateTime: epoch zero makes trial-period logic
    // (felicity computes days-since-install) expire instantly. Use the
    // installed apk's mtime — stable across launches and monotonic with
    // the actual install.
    let install_ms = vm
        .installed_apk_paths
        .get(pkg)
        .and_then(|p| std::fs::metadata(p).ok())
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0)
        });
    for field in ["firstInstallTime", "lastUpdateTime"] {
        if let Some(fidx) = vm
            .field_index_of("Landroid/content/pm/PackageInfo;", field)
            .map(|g| vm.canon_field(g))
        {
            pseudo_set(vm, h, fidx, V::I64(install_ms));
        }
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
    vm.installed_apk_paths
        .insert(info.manifest.package.clone(), rec.apk_path);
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

/// Deliver a service/broadcast PendingIntent. Notification actions use
/// service senders heavily; returning false leaves activity senders for a
/// future task switch implementation.
pub(crate) fn deliver_pending_intent(vm: &mut Vm, pending: V) -> bool {
    let V::Ref(ph) = pending else { return false };
    let kind = pseudo_get(vm, ph, P_ACTION)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default();
    let intent = pseudo_get(vm, ph, P_DATA).unwrap_or(V::Ref(0));
    if kind == "broadcast" {
        deliver_pending_broadcast(vm, ph);
        return true;
    }
    if !matches!(kind.as_str(), "service" | "foregroundservice") {
        return false;
    }
    let V::Ref(ih) = intent else { return false };
    let desc = match pseudo_get(vm, ih, P_COMPONENT) {
        Some(V::Ref(ch)) if ch != 0 => vm
            .class_descriptor_of(ch)
            .or_else(|| sv(vm, V::Ref(ch)))
            .or_else(|| pseudo_get(vm, ch, P_DATA).and_then(|v| sv(vm, v)))
            .map(|d| {
                if d.starts_with('L') {
                    d
                } else {
                    format!("L{};", d.replace('.', "/"))
                }
            }),
        _ => resolve_implicit_service(vm, ih),
    };
    let Some(desc) = desc else { return false };
    let sh = match vm.services.get(&desc).copied() {
        Some(h) => h,
        None => {
            let Ok(h) = vm.instantiate(&desc) else {
                return false;
            };
            let _ = vm.call_virtual(h, "onCreate", &[]);
            if vm.service_stop_pending.remove(&h) {
                return false;
            }
            vm.services.insert(desc, h);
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
    true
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

fn preference_set_default_values(vm: &mut Vm, res_id: u32) {
    let Some(doc) = vm.apk_res.as_ref().and_then(|r| r.document(res_id)) else {
        return;
    };
    let file = default_prefs_name(vm);
    let prefs = prefs_file(vm, &file);
    let V::Ref(ph) = prefs else { return };
    let mut changed = false;
    for el in doc.iter() {
        if !el.name.ends_with("Preference") {
            continue;
        }
        let Some(key) = el.android("key").and_then(|v| pref_text_value(vm, v)) else {
            continue;
        };
        if key.is_empty() {
            continue;
        }
        let key_v = jstr(vm, &key);
        if map_get(vm, ph, key_v).is_some() {
            continue;
        }
        let Some(def) = el
            .android("defaultValue")
            .and_then(|v| pref_text_value(vm, v))
        else {
            continue;
        };
        let value = if matches!(el.name.as_str(), "SwitchPreference" | "CheckBoxPreference") {
            V::I32((def != "false" && def != "0") as i32)
        } else {
            jstr(vm, &def)
        };
        map_put(vm, ph, key_v, value);
        changed = true;
    }
    if changed {
        save_prefs(vm, &file, ph);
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
        }
    }
    if class == SENSOR_RUNNER && name == "run" {
        return Ok(sensor_runner_run(vm, args));
    }
    Ok(if class == "Landroid/hardware/SensorManager;" {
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
    } else if class == "Landroid/util/JsonReader;" {
        jsonreader_call(vm, name, args)
    } else if class == "Landroid/os/StatFs;" {
        match name {
            "<init>" | "restat" => Some(None),
            "getAvailableBlocksLong" | "getFreeBlocksLong" => Some(Some(V::I64(262_144))),
            "getAvailableBlocks" | "getFreeBlocks" => Some(Some(V::I32(262_144))),
            "getBlockSizeLong" => Some(Some(V::I64(4_096))),
            "getBlockSize" => Some(Some(V::I32(4_096))),
            "getAvailableBytes" | "getFreeBytes" => Some(Some(V::I64(1_i64 << 30))),
            "getTotalBytes" | "getBlockCountLong" => Some(Some(V::I64(16_i64 << 30))),
            "getBlockCount" => Some(Some(V::I32(4_194_304))),
            _ => None,
        }
    } else if class == "Landroid/util/Size;" {
        // Size's width/height are private final fields in the framework;
        // keep them as pseudo state because the constructor receiver can
        // be either a host object or a classless dex instance.
        const P_SIZE_WIDTH: u32 = u32::MAX - 335;
        const P_SIZE_HEIGHT: u32 = u32::MAX - 336;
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
                let (y, mo, d, hh, mi, _, _) = time::ms_fields(ms);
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
    } else if class == "Landroid/media/MediaRecorder;"
        || class == "Landroid/media/MediaPlayer;"
        || class.starts_with("Landroid/media/Audio")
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
            "setPlaybackState" | "setPlaybackToLocal" | "sendCustomAction" => Some(None),
            "getTransportControls" => Some(Some(host(
                vm,
                "Landroid/media/session/MediaController$TransportControls;",
                HostState::Empty,
            ))),
            _ => None,
        }
    } else if class == "Landroid/app/Notification;"
        || class == "Landroid/app/Notification$Builder;"
        || class == "Landroid/app/Notification$MediaStyle;"
    {
        notification_call(vm, class, name, args)
    } else if class == "Landroid/app/LocaleManager;" {
        match name {
            "getApplicationLocales" => {
                let v = args
                    .first()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, *h, u32::MAX - 961),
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
                        u32::MAX - 961,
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
            "getLargeMemoryClass" => Some(Some(V::I32(384))),
            "isLowRamDevice" => Some(Some(V::I32(0))),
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
    } else if class == "Landroid/view/inputmethod/InputMethodManager;" {
        match name {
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
            "hideSoftInputFromWindow"
            | "hideSoftInputFromInputMethod"
            | "toggleSoftInput"
            | "showInputMethodPicker"
            | "showInputMethodPickerFromSystem" => Some(None),
            _ => None,
        }
    } else if class.starts_with("Landroid/app/job/") {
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
    } else if class == "Landroid/content/IntentFilter;" {
        match name {
            "<init>" => {
                if let (Some(V::Ref(h)), Some(action)) =
                    (args.first().copied(), args.get(1).copied())
                {
                    if sv(vm, action).is_some() {
                        pseudo_set(vm, h, P_DATA, action);
                    }
                }
                Some(None)
            }
            "addAction" => {
                if let (Some(V::Ref(h)), Some(action)) =
                    (args.first().copied(), args.get(1).copied())
                {
                    if pseudo_get(vm, h, P_DATA).is_none() {
                        pseudo_set(vm, h, P_DATA, action);
                    }
                }
                Some(None)
            }
            "addCategory" | "addDataScheme" | "addDataType" | "addDataAuthority"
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
            "matchAction" | "hasAction" | "hasCategory" => Some(Some(V::I32(1))),
            "match" => Some(Some(V::I32(0))),
            "countActions" | "countCategories" => Some(Some(V::I32(0))),
            "create" => Some(Some(host(vm, class, HostState::Empty))),
            "describeContents" | "writeToParcel" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/database/Observable;"
        || vm.assignable_desc(class, "Landroid/database/Observable;")
    {
        // `AdapterDataObservable` and legacy app classes extend this framework
        // class that ships no dex — without the ctor `mObservers` stays
        // null and every notify NPEs inside `add`. Calls compiled against the
        // concrete subclass still arrive here with that subclass as `class`.
        match name {
            "<init>" => {
                let list = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
                if let V::Ref(this) = args[0] {
                    // The observer field reference may be keyed by either the
                    // concrete subclass or android.database.Observable.
                    observable_m_observers_set(vm, this, class, list);
                }
                Some(None)
            }
            "registerObserver" => {
                if let V::Ref(this) = args[0] {
                    let obs = args.get(1).copied().unwrap_or(V::Ref(0));
                    if let Some(V::Ref(lh)) = observable_m_observers_get(vm, this, class) {
                        if let Some(Obj::Host {
                            state: HostState::List(l),
                            ..
                        }) = vm.heap.get_mut(lh)
                        {
                            if !l.contains(&obs) {
                                l.push(obs);
                            }
                        }
                    }
                }
                Some(None)
            }
            "unregisterObserver" => {
                if let V::Ref(this) = args[0] {
                    let obs = args.get(1).copied().unwrap_or(V::Ref(0));
                    if let Some(V::Ref(lh)) = observable_m_observers_get(vm, this, class) {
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
                    if let Some(V::Ref(lh)) = observable_m_observers_get(vm, this, class) {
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
    } else if class == "Landroid/preference/PreferenceActivity;"
        || vm.assignable_desc(class, "Landroid/preference/PreferenceActivity;")
    {
        match name {
            "<init>" => Some(None),
            "addPreferencesFromResource" => {
                if let V::Ref(this) = args[0] {
                    pseudo_set(
                        vm,
                        this,
                        P_LEGACY_PREF_XML,
                        args.get(1).copied().unwrap_or(V::I32(0)),
                    );
                    // Legacy PreferenceActivity inflates the XML into its
                    // ListActivity content itself. Reuse the legacy
                    // preference-row materializer and install it as the
                    // activity content so settings screens remain usable.
                    let content = preference_fragment_view(vm, this);
                    if !is_null(content) {
                        view::set_content_view(vm, this, content);
                    }
                }
                Some(None)
            }
            "getPreferenceScreen" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let screen = match pseudo_get(vm, this, P_LEGACY_PREF_SCREEN) {
                    Some(v @ V::Ref(h)) if h != 0 => v,
                    _ => {
                        let h = vm
                            .alloc_host("Landroid/preference/PreferenceScreen;", HostState::Empty);
                        pseudo_set(vm, this, P_LEGACY_PREF_SCREEN, V::Ref(h));
                        V::Ref(h)
                    }
                };
                Some(Some(screen))
            }
            "findPreference" => {
                let key = args.get(1).copied().unwrap_or(V::Ref(0));
                let key_s = sv(vm, key).unwrap_or_default();
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let row = view::content_root(vm, this)
                    .map(|root| preference_row_by_key(vm, root, &key_s))
                    .unwrap_or(0);
                if row != 0 {
                    if let Some(v @ V::Ref(h)) = pseudo_get(vm, row, view::P_PREFERENCE_OBJECT) {
                        if h != 0 {
                            return Ok(Some(Some(v)));
                        }
                    }
                    let kind = pseudo_get(vm, row, view::P_PREFERENCE_KIND)
                        .and_then(|v| sv(vm, v))
                        .unwrap_or_else(|| "Preference".into());
                    let desc = match kind.as_str() {
                        "CheckBoxPreference" => "Landroid/preference/CheckBoxPreference;",
                        "SwitchPreference" => "Landroid/preference/SwitchPreference;",
                        "EditTextPreference" => "Landroid/preference/EditTextPreference;",
                        "ListPreference" => "Landroid/preference/ListPreference;",
                        "PreferenceScreen" => "Landroid/preference/PreferenceScreen;",
                        _ => "Landroid/preference/Preference;",
                    };
                    let pref = vm.alloc_host(desc, HostState::Empty);
                    pseudo_set(vm, pref, view::P_PREFERENCE_KEY, key);
                    pseudo_set(vm, pref, P_PREFERENCE_ROW, V::Ref(row));
                    pseudo_set(vm, row, view::P_PREFERENCE_OBJECT, V::Ref(pref));
                    Some(Some(V::Ref(pref)))
                } else {
                    let pref = vm.alloc_host("Landroid/preference/Preference;", HostState::Empty);
                    pseudo_set(vm, pref, view::P_PREFERENCE_KEY, key);
                    Some(Some(V::Ref(pref)))
                }
            }
            "getPreferenceManager" => Some(Some(host(
                vm,
                "Landroid/preference/PreferenceManager;",
                HostState::Empty,
            ))),
            _ => context_call(vm, class, name, sig, args)?,
        }
    } else if class == "Landroid/preference/PreferenceScreen;"
        || class == "Landroid/preference/Preference;"
        || class == "Landroid/preference/CheckBoxPreference;"
        || class == "Landroid/preference/SwitchPreference;"
        || class == "Landroid/preference/ListPreference;"
        || class == "Landroid/preference/EditTextPreference;"
    {
        match name {
            "<init>" => Some(None),
            "getSharedPreferences" => Some(Some(prefs_file(
                vm,
                &format!(
                    "{}_preferences",
                    vm.guest_package.as_deref().unwrap_or("app")
                ),
            ))),
            "onItemClick" => Some(None),
            "setSummary" | "setTitle" => {
                if let V::Ref(this) = args[0] {
                    let text = args.get(1).copied().unwrap_or(V::Ref(0));
                    pseudo_set(vm, this, view::P_TEXT, text);
                    if name == "setSummary" {
                        if let Some(V::Ref(row)) = pseudo_get(vm, this, P_PREFERENCE_ROW) {
                            if let Some(V::Ref(summary)) =
                                pseudo_get(vm, row, view::P_PREFERENCE_SUMMARY_VIEW)
                            {
                                pseudo_set(vm, summary, view::P_TEXT, text);
                                if sv(vm, text).is_some_and(|t| !t.is_empty()) {
                                    pseudo_set(vm, summary, view::P_PAD_T, V::I32(2));
                                }
                                view::mark_layout_requested(vm, summary);
                            }
                        }
                    }
                }
                Some(None)
            }
            "setOnPreferenceClickListener" => {
                if let V::Ref(this) = args[0] {
                    pseudo_set(
                        vm,
                        this,
                        crate::jdk::P_DATA,
                        args.get(1).copied().unwrap_or(V::Ref(0)),
                    );
                }
                Some(None)
            }
            "getDialog" => {
                let dialog = vm.alloc_host("Landroid/app/Dialog;", HostState::Empty);
                view::dialog_window(vm, dialog);
                Some(Some(V::Ref(dialog)))
            }
            "getKey" => Some(Some(
                args.first()
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, h, view::P_PREFERENCE_KEY),
                        _ => None,
                    })
                    .unwrap_or(V::Ref(0)),
            )),
            _ => None,
        }
    } else if class == "Landroid/app/FragmentManager;" {
        match name {
            "<init>" => Some(None),
            "beginTransaction" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                Some(Some(legacy_fragment_transaction(vm, this)))
            }
            "executePendingTransactions" => {
                let mgr = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let activity = pseudo_get(vm, mgr, P_LEGACY_FM_ACTIVITY);
                let mut i = 0;
                while i < vm.pending_runnables.len() {
                    let task = vm.pending_runnables[i].0;
                    let tx = pseudo_get(vm, task, crate::jdk::P_LEGACY_FRAGMENT_TX);
                    let same = match (tx, activity) {
                        (Some(V::Ref(tx)), Some(V::Ref(act))) => {
                            pseudo_get(vm, tx, P_LEGACY_FM_ACTIVITY) == Some(V::Ref(act))
                        }
                        _ => false,
                    };
                    if same {
                        let (task, _) = vm.pending_runnables.remove(i).unwrap();
                        if let Some(V::Ref(tx)) =
                            pseudo_get(vm, task, crate::jdk::P_LEGACY_FRAGMENT_TX)
                        {
                            legacy_fragment_commit(vm, tx);
                        }
                    } else {
                        i += 1;
                    }
                }
                Some(Some(V::I32(1)))
            }
            "findFragmentById" | "findFragmentByTag" => {
                let mgr = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let activity = match pseudo_get(vm, mgr, P_LEGACY_FM_ACTIVITY) {
                    Some(V::Ref(a)) => a,
                    _ => 0,
                };
                let out = if name == "findFragmentById" {
                    legacy_fragment_find(
                        vm,
                        activity,
                        i32v(args.get(1).copied().unwrap_or(V::I32(0))),
                        "",
                    )
                } else {
                    let tag = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                    legacy_fragment_find(vm, activity, 0, &tag)
                };
                Some(Some(out))
            }
            "popBackStack" | "popBackStackImmediate" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/app/FragmentTransaction;" {
        match name {
            "<init>" => Some(None),
            "add" | "replace" => {
                if let V::Ref(tx) = args[0] {
                    // Overloads are add(id, fragment[, tag]) and
                    // add(fragment, tag). The tag-first form previously
                    // mistook the fragment for the container id and the
                    // tag for the fragment, so no fragment ever started.
                    let (id, fragment, tag) = if matches!(args.get(1), Some(V::Ref(_))) {
                        (
                            0,
                            args.get(1).copied().unwrap_or(V::Ref(0)),
                            args.get(2).copied().unwrap_or(V::Ref(0)),
                        )
                    } else {
                        (
                            args.get(1).copied().map(i32v).unwrap_or(0),
                            args.get(2).copied().unwrap_or(V::Ref(0)),
                            args.get(3).copied().unwrap_or(V::Ref(0)),
                        )
                    };
                    if let V::Ref(fh) = fragment {
                        if fh != 0 {
                            pseudo_set(vm, fh, P_LEGACY_FRAGMENT_ID, V::I32(id));
                            if !is_null(tag) {
                                pseudo_set(vm, fh, P_LEGACY_FRAGMENT_TAG, tag);
                            }
                        }
                    }
                    legacy_tx_record(vm, tx, name, id, fragment);
                }
                Some(Some(args[0]))
            }
            "remove" | "attach" | "detach" => {
                if let V::Ref(tx) = args[0] {
                    legacy_tx_record(
                        vm,
                        tx,
                        name,
                        16_908_290,
                        args.get(1).copied().unwrap_or(V::Ref(0)),
                    );
                }
                Some(Some(args[0]))
            }
            "addToBackStack" | "setTransition" | "setTransitionStyle" | "setCustomAnimations" => {
                Some(Some(args[0]))
            }
            "commit" | "commitAllowingStateLoss" => {
                if let V::Ref(tx) = args[0] {
                    let task = vm.alloc_host("Ljava/lang/Runnable;", HostState::Empty);
                    pseudo_set(vm, task, crate::jdk::P_LEGACY_FRAGMENT_TX, V::Ref(tx));
                    vm.enqueue_runnable(task, true);
                }
                Some(Some(V::I32(0)))
            }
            "commitNow" | "commitNowAllowingStateLoss" => {
                if let V::Ref(tx) = args[0] {
                    legacy_fragment_commit(vm, tx);
                }
                Some(None)
            }
            "isEmpty" => Some(Some(V::I32(0))),
            _ => None,
        }
    } else if class == "Landroid/app/Fragment;"
        || class == "Landroid/app/DialogFragment;"
        || class == "Landroid/preference/PreferenceFragment;"
        || vm.assignable_desc(class, "Landroid/app/Fragment;")
        || vm.assignable_desc(class, "Landroid/app/DialogFragment;")
    {
        match name {
            "show"
                if vm.assignable_desc(class, "Landroid/app/DialogFragment;")
                    || class == "Landroid/app/DialogFragment;" =>
            {
                let fragment = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let manager = match args.get(1) {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let activity = pseudo_get(vm, manager, P_LEGACY_FM_ACTIVITY)
                    .and_then(|v| match v {
                        V::Ref(h) if h != 0 => Some(h),
                        _ => None,
                    })
                    .or_else(|| match pseudo_get(vm, fragment, P_LEGACY_FRAGMENT_ACT) {
                        Some(V::Ref(h)) if h != 0 => Some(h),
                        _ => None,
                    })
                    .unwrap_or(vm.cur_activity);
                if fragment != 0 && activity != 0 {
                    pseudo_set(vm, fragment, P_LEGACY_FRAGMENT_ACT, V::Ref(activity));
                    let _ = vm.call_virtual(fragment, "onAttach", &[V::Ref(activity)]);
                    let _ = vm.call_virtual(fragment, "onCreate", &[V::Ref(0)]);
                    let dialog = vm
                        .call_virtual(fragment, "onCreateDialog", &[V::Ref(0)])
                        .ok()
                        .flatten()
                        .unwrap_or(V::Ref(0));
                    if let V::Ref(dialog_h) = dialog {
                        if dialog_h != 0 {
                            let _ = vm.call_virtual(dialog_h, "show", &[]);
                        }
                    }
                }
                Some(None)
            }
            "onCreateDialog" => {
                let fragment = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let ctx = pseudo_get(vm, fragment, P_LEGACY_FRAGMENT_ACT).unwrap_or(V::Ref(0));
                let dialog = vm.alloc_host("Landroid/app/Dialog;", HostState::Empty);
                view::dialog_window(vm, dialog);
                view::set_dialog_ctx(vm, dialog, ctx);
                Some(Some(V::Ref(dialog)))
            }
            "setArguments" => {
                if let V::Ref(this) = args[0] {
                    pseudo_set(
                        vm,
                        this,
                        P_FRAGMENT_ARGUMENTS,
                        args.get(1).copied().unwrap_or(V::Ref(0)),
                    );
                }
                Some(None)
            }
            "getArguments" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                Some(Some(
                    pseudo_get(vm, this, P_FRAGMENT_ARGUMENTS).unwrap_or(V::Ref(0)),
                ))
            }
            "instantiate" => {
                let fname = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let desc = if fname.starts_with('L') {
                    fname.clone()
                } else {
                    format!("L{};", fname.replace('.', "/"))
                };
                Some(Some(vm.instantiate(&desc).map(V::Ref).unwrap_or(V::Ref(0))))
            }
            "setHasOptionsMenu" => {
                if let V::Ref(this) = args[0] {
                    pseudo_set(
                        vm,
                        this,
                        P_FRAGMENT_HAS_MENU,
                        V::I32(i32v(args.get(1).copied().unwrap_or(V::I32(0)))),
                    );
                }
                Some(None)
            }
            "hasOptionsMenu" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                Some(Some(V::I32(
                    (pseudo_get(vm, this, P_FRAGMENT_HAS_MENU) == Some(V::I32(1))) as i32,
                )))
            }
            "<init>"
            | "onAttach"
            | "onCreate"
            | "onActivityCreated"
            | "onStart"
            | "onResume"
            | "onPause"
            | "onStop"
            | "onDestroy"
            | "onDetach"
            | "onSaveInstanceState"
            | "onViewCreated" => Some(None),
            "onCreateView" => Some(Some(V::Ref(0))),
            "getActivity" | "getContext" => Some(Some(
                args.first()
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, h, P_LEGACY_FRAGMENT_ACT),
                        _ => None,
                    })
                    .unwrap_or(V::Ref(0)),
            )),
            "getView" => Some(Some(
                args.first()
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, h, P_LEGACY_FRAGMENT_VIEW),
                        _ => None,
                    })
                    .unwrap_or(V::Ref(0)),
            )),
            "getFragmentManager" => {
                let activity = args
                    .first()
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, h, P_LEGACY_FRAGMENT_ACT),
                        _ => None,
                    })
                    .and_then(|v| match v {
                        V::Ref(h) if h != 0 => Some(h),
                        _ => None,
                    })
                    .unwrap_or(vm.cur_activity);
                Some(Some(legacy_fragment_manager(vm, activity)))
            }
            "getLoaderManager" => {
                let activity = args
                    .first()
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, h, P_LEGACY_FRAGMENT_ACT),
                        _ => None,
                    })
                    .and_then(|v| match v {
                        V::Ref(h) if h != 0 => Some(h),
                        _ => None,
                    })
                    .unwrap_or(vm.cur_activity);
                Some(Some(legacy_loader_manager(vm, activity)))
            }
            "startActivity" | "startActivityForResult" => {
                let activity = args
                    .first()
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, h, P_LEGACY_FRAGMENT_ACT),
                        _ => None,
                    })
                    .and_then(|v| match v {
                        V::Ref(h) if h != 0 => Some(h),
                        _ => None,
                    })
                    .unwrap_or(vm.cur_activity);
                if activity != 0 {
                    if let Some(intent) = args.get(1).copied() {
                        let _ = vm.call_virtual(activity, "startActivity", &[intent]);
                    }
                }
                Some(None)
            }
            "addPreferencesFromResource" => {
                if let V::Ref(this) = args[0] {
                    pseudo_set(
                        vm,
                        this,
                        P_LEGACY_PREF_XML,
                        args.get(1).copied().unwrap_or(V::I32(0)),
                    );
                }
                Some(None)
            }
            _ => None,
        }
    } else if class == "Landroid/database/ContentObserver;"
        || vm.assignable_desc(class, "Landroid/database/ContentObserver;")
    {
        match name {
            "<init>" => Some(None),
            "deliverSelfNotifications" => Some(Some(V::I32(0))),
            "onChange" => Some(None),
            "dispatchChange" => {
                // Framework ContentObserver observers are commonly subclassed
                // only for onChange(boolean). Deliver the notification directly
                // to that dex override; the URI-aware overload defaults to it.
                if let V::Ref(this) = args[0] {
                    let self_change = args.get(1).copied().unwrap_or(V::I32(0));
                    if vm.has_dex_virtual(this, "onChange", &["Z"]) {
                        let _ = vm.call_virtual(this, "onChange", &[self_change]);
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
                let name = default_prefs_name(vm);
                Some(Some(prefs_file(vm, &name)))
            }
            "setDefaultValues" => {
                if let Some(V::I32(id)) = args.get(1).copied() {
                    if id > 0 {
                        preference_set_default_values(vm, id as u32);
                    }
                }
                Some(None)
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
    } else if desc_is_a(class, "Landroid/app/Dialog;")
        || vm.assignable_desc(class, "Landroid/app/Dialog;")
    {
        dialog_call(vm, name, args)?
    } else if desc_is_a(class, "Landroid/content/Context;")
        || class.ends_with("Context;")
        || class.ends_with("ContextThemeWrapper;")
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
    } else if class.contains("PackageManager") {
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
    } else if class == "Landroid/app/LoaderManager;" {
        match name {
            "<init>" => Some(None),
            "initLoader" | "restartLoader" => {
                let id = args.get(1).copied().unwrap_or(V::I32(0));
                let bundle = args.get(2).copied().unwrap_or(V::Ref(0));
                let callbacks = args.get(3).copied().unwrap_or(V::Ref(0));
                let loader = match callbacks {
                    V::Ref(cb) if cb != 0 => vm
                        .call_virtual(cb, "onCreateLoader", &[id, bundle])
                        .ok()
                        .flatten()
                        .unwrap_or(V::Ref(0)),
                    _ => V::Ref(0),
                };
                if let V::Ref(lh) = loader {
                    if lh != 0 {
                        pseudo_set(vm, lh, P_LEGACY_LOADER_CALLBACK, callbacks);
                        if let V::Ref(mgr) = args.first().copied().unwrap_or(V::Ref(0)) {
                            pseudo_set(vm, mgr, P_LEGACY_LOADER, V::Ref(lh));
                        }
                        let _ = vm.call_virtual(lh, "forceLoad", &[]);
                    }
                }
                Some(Some(loader))
            }
            "getLoader" => {
                let mgr = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                Some(Some(
                    pseudo_get(vm, mgr, P_LEGACY_LOADER).unwrap_or(V::Ref(0)),
                ))
            }
            "destroyLoader" => Some(None),
            _ => None,
        }
    } else if class == "Landroid/content/CursorLoader;" || class == "Landroid/content/Loader;" {
        match name {
            "<init>" => {
                if let V::Ref(this) = args.first().copied().unwrap_or(V::Ref(0)) {
                    for (idx, key) in [
                        P_CURSORLOADER_CTX,
                        P_CURSORLOADER_URI,
                        P_CURSORLOADER_PROJECTION,
                        P_CURSORLOADER_SELECTION,
                        P_CURSORLOADER_ARGS,
                        P_CURSORLOADER_SORT,
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if let Some(v) = args.get(idx + 1).copied() {
                            pseudo_set(vm, this, key, v);
                        }
                    }
                }
                Some(None)
            }
            "forceLoad" | "loadInBackground" => {
                let this = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let cursor = cursor_loader_load(vm, this);
                if name == "loadInBackground" {
                    Some(Some(cursor))
                } else {
                    if let Some(V::Ref(cb)) = pseudo_get(vm, this, P_LEGACY_LOADER_CALLBACK) {
                        if cb != 0 {
                            let _ = vm.call_virtual(cb, "onLoadFinished", &[V::Ref(this), cursor]);
                        }
                    }
                    Some(None)
                }
            }
            _ => None,
        }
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
                } else if uri.starts_with("content://media/") {
                    Some(Some(db::media_cursor(vm, &uri, &projection)))
                } else if uri.contains("externalstorage.documents") {
                    Some(Some(db::saf_cursor(vm, &uri, &projection)))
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
            "insert" | "update" | "delete" => {
                let uri_v = args.get(1).copied().unwrap_or(V::Ref(0));
                let uri = sv(vm, uri_v).unwrap_or_default();
                let authority = content_authority(&uri);
                if let Some(ph) = vm.provider_authorities.get(authority).copied() {
                    let end = match name {
                        "insert" => 3,
                        "delete" => 4,
                        "call" => 5,
                        _ => 5,
                    };
                    let provider_args: Vec<V> = (1..end)
                        .map(|i| args.get(i).copied().unwrap_or(V::Ref(0)))
                        .collect();
                    let out = vm.call_virtual_rt(ph, name, &provider_args)?;
                    Some(Some(out.unwrap_or(V::Ref(0))))
                } else {
                    match name {
                        "delete" | "update" => Some(Some(V::I32(0))),
                        _ => Some(Some(V::Ref(0))),
                    }
                }
            }
            "openFile" | "getStreamTypes" | "loadThumbnail" => Some(Some(V::Ref(0))),
            "bulkInsert"
            | "getOutgoingPersistedUriPermissions"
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
                Some(Some(host(
                    vm,
                    "Ljava/io/FileOutputStream;",
                    HostState::Empty,
                )))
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
        || class.starts_with("Lorg/xml/sax/")
        || class.starts_with("Lorg/w3c/dom/")
    {
        xml::sax_call(vm, class, name, args)?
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
    } else if class == "Landroid/os/CountDownTimer;"
        || vm.assignable_desc(class, "Landroid/os/CountDownTimer;")
    {
        match name {
            "<init>" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                // Dex invoke sites pass wide high halves as separate zero
                // registers, while host-side calls pass one compact V per
                // parameter. For ordinary millisecond values the nonzero
                // slots are therefore exactly (total, interval).
                let nums: Vec<i64> = args
                    .iter()
                    .skip(1)
                    .map(|v| i64v(*v))
                    .filter(|v| *v != 0)
                    .collect();
                let total = nums.first().copied().unwrap_or(0);
                let interval = nums.get(1).copied().unwrap_or(1000).max(1);
                pseudo_set(vm, this, P_COUNTDOWN_TOTAL, V::I64(total));
                pseudo_set(vm, this, P_COUNTDOWN_INTERVAL, V::I64(interval));
                Some(None)
            }
            "start" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                if this != 0 && pseudo_get(vm, this, P_COUNTDOWN_ACTIVE) != Some(V::I32(1)) {
                    let total = pseudo_get(vm, this, P_COUNTDOWN_TOTAL)
                        .map(i64v)
                        .unwrap_or(0);
                    let interval = pseudo_get(vm, this, P_COUNTDOWN_INTERVAL)
                        .map(i64v)
                        .unwrap_or(1000)
                        .max(1);
                    let runner = vm.alloc_host("Ljava/lang/Runnable;", HostState::Empty);
                    let deadline = now_ms().saturating_add(total.max(0));
                    pseudo_set(vm, runner, P_COUNTDOWN_TIMER, V::Ref(this));
                    pseudo_set(vm, runner, P_COUNTDOWN_DEADLINE, V::I64(deadline));
                    pseudo_set(vm, runner, P_COUNTDOWN_INTERVAL, V::I64(interval));
                    pseudo_set(vm, this, P_COUNTDOWN_RUNNER, V::Ref(runner));
                    pseudo_set(vm, this, P_COUNTDOWN_ACTIVE, V::I32(1));
                    vm.enqueue_runnable_delayed(runner, true, interval.min(total.max(1)));
                }
                Some(Some(args.first().copied().unwrap_or(V::Ref(0))))
            }
            "cancel" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                pseudo_set(vm, this, P_COUNTDOWN_ACTIVE, V::I32(0));
                if let Some(V::Ref(runner)) = pseudo_get(vm, this, P_COUNTDOWN_RUNNER) {
                    if runner != 0 {
                        vm.remove_runnable(runner);
                    }
                }
                Some(None)
            }
            _ => None,
        }
    } else if class == "Landroid/os/Handler;" || class.ends_with("Handler;") {
        handler_call(vm, name, args)?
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
    } else if class == "Landroid/view/animation/AnimationUtils;" {
        match name {
            "currentAnimationTimeMillis" => Some(Some(V::I64(crate::jdk::now_mono_ms()))),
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
    } else if class == "Landroid/provider/Settings$Secure;"
        || class == "Landroid/provider/Settings$System;"
        || class == "Landroid/provider/Settings$Global;"
    {
        // Device settings store: values persist for the process (real
        // android shares them system-wide). `android_id` must never be
        // null — DI factories (myexpenses) null-check it reflectively
        // and die in attachBaseContext when it is.
        fn settings_store(
        ) -> &'static std::sync::Mutex<std::collections::HashMap<(String, String), String>>
        {
            static STORE: std::sync::OnceLock<
                std::sync::Mutex<std::collections::HashMap<(String, String), String>>,
            > = std::sync::OnceLock::new();
            STORE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        }
        let key = sv(vm, *args.get(1).unwrap_or(&V::Ref(0))).unwrap_or_default();
        let read = |deflt: Option<String>| -> Option<String> {
            if let Some(v) = settings_store()
                .lock()
                .ok()
                .and_then(|m| m.get(&(class.to_string(), key.clone())).cloned())
            {
                return Some(v);
            }
            if key == "android_id" {
                return Some("ovelo0000000000".into());
            }
            deflt
        };
        match name {
            "getUriFor" => {
                // content://settings/<table>/<key> — compose's
                // animator-duration observer registers its content
                // observer against this URI at startup and dies on the
                // void fallthrough when it is missing.
                let table = if class.ends_with("$Global;") {
                    "global"
                } else if class.ends_with("$Secure;") {
                    "secure"
                } else {
                    "system"
                };
                let key = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
                Some(Some(host(
                    vm,
                    "Landroid/net/Uri;",
                    HostState::StrBuf(format!("content://settings/{table}/{key}")),
                )))
            }
            "getString" => match read(None) {
                Some(v) => Some(Some(jstr(vm, &v))),
                None => Some(Some(V::Ref(0))),
            },
            "getInt" => {
                let dflt = match args.get(2) {
                    Some(v) => i32v(*v),
                    None => 0,
                };
                Some(Some(V::I32(
                    read(None).and_then(|v| v.parse().ok()).unwrap_or(dflt),
                )))
            }
            "getLong" => {
                let dflt = match args.get(2) {
                    Some(V::I64(x)) => *x,
                    _ => 0,
                };
                Some(Some(V::I64(
                    read(None).and_then(|v| v.parse().ok()).unwrap_or(dflt),
                )))
            }
            "getFloat" => {
                let dflt = match args.get(2) {
                    Some(V::F32(x)) => *x,
                    _ => 0.0,
                };
                Some(Some(V::F32(
                    read(None).and_then(|v| v.parse().ok()).unwrap_or(dflt),
                )))
            }
            "putString" | "putInt" | "putLong" | "putFloat" => {
                let val = match args.get(2) {
                    Some(V::Ref(h)) => sv(vm, V::Ref(*h)).unwrap_or_default(),
                    Some(V::I32(x)) => x.to_string(),
                    Some(V::I64(x)) => x.to_string(),
                    Some(V::F32(x)) => x.to_string(),
                    _ => String::new(),
                };
                if let Ok(mut m) = settings_store().lock() {
                    m.insert((class.to_string(), key), val);
                }
                Some(Some(V::I32(1)))
            }
            _ => Some(None),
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
            // API 30 singular lookup: the sandbox has exactly one
            // volume, so any path inside the emulated tree resolves to
            // it and everything else reports no volume (null).
            "getStorageVolume" => {
                let path = io::stream_arg_path(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                    .unwrap_or_default();
                if path.starts_with("/storage/emulated/0") || path.starts_with("/sdcard") {
                    Some(Some(host(
                        vm,
                        "Landroid/os/storage/StorageVolume;",
                        HostState::Empty,
                    )))
                } else {
                    Some(Some(V::Ref(0)))
                }
            }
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
    } else if desc_is_a(class, "Landroid/os/AsyncTask;") {
        match name {
            "execute" | "executeOnExecutor" => {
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
            "getStartOffset" => Some(Some(V::I64(0))),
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
            "clearCallingIdentity" | "restoreCallingIdentity" | "obtain" => Some(Some(V::I64(0))),
            "flushPendingCommands" | "isBinderAlive" | "pingBinder" => Some(Some(V::I32(1))),
            "writeInt" | "writeLong" | "writeString" | "writeByte" | "writeFloat"
            | "writeDouble" | "writeByteArray" | "writeValue" | "writeStrongBinder"
            | "writeParcelable" | "writeBundle" | "writeStringArray" | "writeIntArray"
            | "readInt" | "readLong" | "readString" | "readByte" | "readFloat" | "readDouble"
            | "readByteArray" | "readValue" | "readStrongBinder" | "readParcelable"
            | "readBundle" | "recycle" | "dataSize" | "dataPosition" | "setDataPosition"
            | "marshall" | "unmarshall" | "transact" | "linkToDeath" | "unlinkToDeath" => {
                if name.starts_with("read") && !name.contains("Array") {
                    Some(Some(V::I64(0)))
                } else if name.starts_with("data") {
                    Some(Some(V::I32(0)))
                } else if name == "transact" || name == "unlinkToDeath" {
                    Some(Some(V::I32(1)))
                } else if name == "marshall" {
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
            "mySessions" => Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::List(vec![]),
            ))),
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
                    // Static factory args are (context, requestCode,
                    // intent, flags); unlike instance calls there is no
                    // receiver occupying args[0].
                    if let Some(intent) = args.get(2).copied() {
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
                if let Some(pending) = args.first().copied() {
                    deliver_pending_intent(vm, pending);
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
                Some(Some(super::boxed_integer(vm, 10)))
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
            "<init>"
            | "set"
            | "setExact"
            | "setAndAllowWhileIdle"
            | "setExactAndAllowWhileIdle"
            | "setAlarmClock"
            | "setWindow"
            | "cancel" => Some(None),
            "getTriggerTime" => Some(Some(V::I64(0))),
            _ => Some(Some(V::Ref(0))),
        }
    } else if class == "Landroid/app/NotificationChannel;"
        || class == "Landroid/app/NotificationChannelGroup;"
    {
        match name {
            "<init>"
            | "setDescription"
            | "setVibrationPattern"
            | "enableVibration"
            | "setSound"
            | "setLightColor"
            | "enableLights"
            | "setLockscreenVisibility"
            | "setImportance"
            | "setName"
            | "setBypassDnd"
            | "setShowBadge" => Some(None),
            "getId" | "getName" | "getDescription" => Some(Some(jstr(vm, ""))),
            "getImportance" => Some(Some(V::I32(3))),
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
            "areNotificationsEnabled" | "canUseFullScreenIntent" => Some(Some(V::I32(1))),
            // Android never returns null here — an empty list when no
            // channels exist. Apps iterate the result unconditionally in
            // Application.onCreate and NPE on a null stub.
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
    } else if class == "Landroid/view/accessibility/AccessibilityManager;" {
        // Accessibility is never active in the runtime; answering false
        // keeps compose's accessibility branches on the cheap path.
        match name {
            "isEnabled" | "isTouchExplorationEnabled" => Some(Some(V::I32(0))),
            // Compose's AndroidComposeView constructor chains through
            // this for its accessibility delegate — a dispatch hole here
            // unwinds the whole view creation and the app composes
            // nothing (jotdown). No services are ever enabled.
            "getEnabledAccessibilityServiceList"
            | "getInstalledAccessibilityServiceList"
            | "getAccessibilityServiceList" => Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::List(vec![]),
            ))),
            _ => Some(None),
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
    } else if class == "Landroid/view/ViewConfiguration;" || class == "Landroid/view/Gravity;" {
        viewconfig_call(vm, class, name, args)?
    } else if class.ends_with("LayoutParams;")
        || class.starts_with("Landroid/widget/TabHost")
        || view::is_viewish(vm, class, args)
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

fn audio_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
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
                        Err(crate::E::Vm(e)) if e.cause() == "ovelo.park" => {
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

fn mime_accepts_path(mime: &str, path: &std::path::Path) -> bool {
    if mime.is_empty() || mime == "*/*" {
        return true;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if let Some(cat) = mime.strip_suffix("/*") {
        return match cat {
            "audio" => matches!(
                ext.as_str(),
                "mp3" | "wav" | "ogg" | "oga" | "m4a" | "aac" | "flac" | "opus" | "mid" | "amr"
            ),
            "image" => matches!(
                ext.as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "heic"
            ),
            "video" => matches!(
                ext.as_str(),
                "mp4" | "mkv" | "webm" | "mov" | "avi" | "3gp" | "m4v"
            ),
            "text" => matches!(
                ext.as_str(),
                "txt" | "md" | "log" | "csv" | "json" | "xml" | "html"
            ),
            _ => true,
        };
    }
    match mime {
        "audio/mpeg" | "audio/mp3" => ext == "mp3",
        "audio/wav" | "audio/x-wav" | "audio/vnd.wave" => ext == "wav",
        "audio/ogg" | "application/ogg" => matches!(ext.as_str(), "ogg" | "oga"),
        "audio/flac" => ext == "flac",
        "image/png" => ext == "png",
        "image/jpeg" => matches!(ext.as_str(), "jpg" | "jpeg"),
        "application/pdf" => ext == "pdf",
        _ => true,
    }
}

/// First regular shared-storage file matching an intent MIME filter.
/// macOS has no Android document picker, so `GET_CONTENT`/`OPEN_DOCUMENT`
/// complete against this deterministic host-backed choice.
fn first_external_file_for_mime(vm: &Vm, mime: &str) -> Option<String> {
    fn walk(dir: &std::path::Path, depth: usize, out: &mut Vec<std::path::PathBuf>) {
        if depth > 5 || out.len() >= 4096 {
            return;
        }
        let mut entries: Vec<_> = match std::fs::read_dir(dir) {
            Ok(rd) => rd.flatten().collect(),
            Err(_) => return,
        };
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            if path.is_dir() {
                walk(&path, depth + 1, out);
            } else if path.is_file() {
                out.push(path);
                if out.len() >= 4096 {
                    return;
                }
            }
        }
    }
    let mut files = Vec::new();
    walk(&vm.external_root, 0, &mut files);
    files.into_iter().find_map(|path| {
        if !mime_accepts_path(mime, &path) {
            return None;
        }
        let rel = path.strip_prefix(&vm.external_root).ok()?;
        let rel = rel
            .components()
            .filter_map(|c| c.as_os_str().to_str())
            .filter(|c| !c.is_empty() && *c != "." && *c != "..")
            .collect::<Vec<_>>()
            .join("/");
        (!rel.is_empty()).then_some(rel)
    })
}

fn document_picker_result(vm: &mut Vm, ih: u32) -> Option<(V, V)> {
    let mime = pseudo_get(vm, ih, P_TYPE)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default();
    let rel = first_external_file_for_mime(vm, &mime)?;
    let doc_id = format!("primary:{rel}");
    let uri = format!(
        "content://com.android.externalstorage.documents/document/{}",
        db::pct_enc(&doc_id)
    );
    let uh = host(vm, "Landroid/net/Uri;", HostState::StrBuf(uri));
    let data = host(vm, "Landroid/content/Intent;", HostState::Map(vec![]));
    if let V::Ref(dh) = data {
        pseudo_set(vm, dh, P_DATA, uh);
    }
    Some((data, V::I32(-1)))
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
            }
            Some(None)
        }
        "build" => {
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
                if let (V::Ref(lh), Some(title)) = (list, args.get(2).copied()) {
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap.get_mut(lh)
                    {
                        items.push(title);
                    }
                }
                let pis = match pseudo_get(vm, nh, view::P_NOTIF_ACTION_PIS) {
                    Some(V::Ref(h)) if h != 0 => V::Ref(h),
                    _ => {
                        let h = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
                        pseudo_set(vm, nh, view::P_NOTIF_ACTION_PIS, h);
                        h
                    }
                };
                if let (V::Ref(lh), Some(pi)) = (pis, args.get(3).copied()) {
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap.get_mut(lh)
                    {
                        items.push(pi);
                    }
                }
            }
            Some(Some(args[0]))
        }
        "setMediaSession"
        | "setShowActionsInCompactView"
        | "setStyle"
        | "setContentInfo"
        | "setTicker"
        | "setSmallIcon"
        | "setLargeIcon"
        | "setContentIntent"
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
            let eq = sv(vm, args[0]) == sv(vm, args[3]);
            Some(Some(V::I32(eq as i32)))
        }
        "replace" | "formatSimple" => Some(args.first().copied()),
        "getLayoutDirectionFromLocale" => {
            // RTL for Arabic/Hebrew/Persian/Urdu-script locales, else LTR.
            let loc = sv(vm, args.first().copied().unwrap_or(V::Ref(0)))
                .unwrap_or_default()
                .to_lowercase();
            let rtl = loc.starts_with("ar")
                || loc.starts_with("he")
                || loc.starts_with("iw")
                || loc.starts_with("fa")
                || loc.starts_with("ur");
            Some(Some(V::I32(rtl as i32)))
        }
        "expandTemplate" => {
            // AOSP semantics: scan for '^' — '^^' collapses to one
            // caret, '^N' (digit 1-9) substitutes the vararg values[N-1].
            let tpl = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let vals: Vec<String> = match args.get(1).copied() {
                Some(V::Ref(ah)) => match vm.heap.get(ah) {
                    Some(Obj::Array { data, .. }) => data
                        .iter()
                        .map(|v| sv(vm, *v).unwrap_or_default())
                        .collect(),
                    _ => vec![],
                },
                _ => vec![],
            };
            let chars: Vec<char> = tpl.chars().collect();
            let mut out = String::new();
            let mut i = 0;
            while i < chars.len() {
                if chars[i] == '^' && i + 1 < chars.len() {
                    let next = chars[i + 1];
                    if next == '^' {
                        out.push('^');
                        i += 2;
                        continue;
                    }
                    if next.is_ascii_digit() {
                        let which = next as usize - '1' as usize;
                        if let Some(v) = vals.get(which) {
                            out.push_str(v);
                            i += 2;
                            continue;
                        }
                    }
                }
                out.push(chars[i]);
                i += 1;
            }
            Some(Some(jstr(vm, &out)))
        }
        "writeToParcel" => Some(None),
        "getTrimmedLength" => {
            let len = sv(vm, args.first().copied().unwrap_or(V::Ref(0)))
                .map(|t| t.trim().chars().count() as i32)
                .unwrap_or(0);
            Some(Some(V::I32(len)))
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
                "getLastPathSegment" => db::pct_dec(text.rsplit('/').next().unwrap_or("")),
                "getPath" | "getEncodedPath" => {
                    let after_scheme = text.split("://").nth(1).unwrap_or(&text);
                    let path = after_scheme
                        .split(['?', '#'])
                        .next()
                        .and_then(|x| x.split_once('/'))
                        .map(|(_, p)| format!("/{p}"))
                        .unwrap_or_default();
                    if name == "getPath" {
                        db::pct_dec(&path)
                    } else {
                        path
                    }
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
                // ?k=v&k2=v2 lookup
                let key = sv(vm, args[1]).unwrap_or_default();
                let q = text.split('?').nth(1).unwrap_or("");
                let v = q
                    .split('&')
                    .find_map(|kv| {
                        let (k, v) = kv.split_once('=')?;
                        if k == key {
                            Some(v.to_string())
                        } else {
                            None
                        }
                    })
                    .unwrap_or_default();
                Some(Some(jstr(vm, &v)))
            } else if name == "getPathSegments" {
                let segs: Vec<V> = text
                    .split('/')
                    .filter(|s| !s.is_empty() && !s.contains(':'))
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
        "equals" | "hashCode" | "compareTo" => {
            let other = match args.get(1).copied() {
                Some(V::Ref(h)) if h != 0 => s(vm, h).unwrap_or_default(),
                _ => String::new(),
            };
            Some(Some(V::I32(match name {
                "equals" => (!other.is_empty() && text == other) as i32,
                "hashCode" => text
                    .chars()
                    .fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32)),
                _ => match text.cmp(&other) {
                    std::cmp::Ordering::Less => -1,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => 1,
                },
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
                // The copy constructor has exactly one payload argument.
                // Preserve component/data/extras rather than mistaking the
                // source Intent object for a target Class.
                if args.len() == 2 {
                    if let V::Ref(src) = *a {
                        if src != 0
                            && matches!(
                                vm.heap.get(src),
                                Some(Obj::Host {
                                    state: HostState::Map(_),
                                    ..
                                }) | Some(Obj::Instance { .. })
                            )
                        {
                            for (k, v) in intent_map_pairs(vm, src) {
                                intent_map_put(vm, h, k, v);
                            }
                            for k in [P_ACTION, P_DATA, P_TYPE, P_PACKAGE, P_FLAGS, P_COMPONENT] {
                                if let Some(v) = pseudo_get(vm, src, k) {
                                    pseudo_set(vm, h, k, v);
                                }
                            }
                            return Ok(Some(None));
                        }
                    }
                }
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
        "setClass" | "setClassName" => {
            // (Context|package, Class|name): the target is the second
            // arg, not the context in args[1].
            pseudo_set(vm, h, P_COMPONENT, args.get(2).copied().unwrap_or(args[1]));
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
            intent_map_put(vm, h, args[1], args[2]);
            Some(Some(args[0]))
        }
        "getStringExtra"
        | "getCharSequenceExtra"
        | "getSerializableExtra"
        | "getParcelableExtra"
        | "getBundleExtra" => Some(Some(intent_map_get(vm, h, args[1]).unwrap_or(V::Ref(0)))),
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
        "replaceExtras" => Some(Some(args[0])),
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
                view::dialog_set_content(vm, this, args.get(1).copied().unwrap_or(V::Ref(0)));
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
        // Compose dialogs query the back dispatcher while attaching;
        // a null here NPEs the dialog setup before content composes.
        "getOnBackInvokedDispatcher" => Some(host(
            vm,
            "Landroid/window/OnBackInvokedDispatcher;",
            HostState::Empty,
        )),
        "getButton" => {
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let which = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            Some(V::Ref(view::dialog_button_ref(vm, this, which)))
        }
        "show" => {
            // Static ProgressDialog.show(Context, title, message, ...)
            // has no dialog receiver: mint the dialog and return it. The
            // instance overload has one receiver-only argument.
            if args.len() >= 3 {
                let d = vm.alloc_host("Landroid/app/ProgressDialog;", HostState::Empty);
                view::dialog_window(vm, d);
                view::set_dialog_ctx(vm, d, args[0]);
                view::dialog_show(vm, d);
                return Ok(Some(Some(V::Ref(d))));
            }
            if let Some(V::Ref(this)) = args.first().copied() {
                view::dialog_show(vm, this);
            }
            None
        }
        "dismiss" | "cancel" | "hide" => {
            if let Some(V::Ref(this)) = args.first().copied() {
                view::dialog_dismiss(vm, this);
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
        | "setOnShowListener"
        | "setOnKeyListener"
        | "setOwnerActivity"
        | "setFeatureDrawableResource"
        | "setFeatureDrawable"
        | "requestWindowFeature"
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
    for k in [P_COMPONENT, P_DATA, P_FLAGS, P_JOB_CONTENT_TRIGGER] {
        if let Some(v) = pseudo_get(vm, from, k) {
            pseudo_set(vm, to, k, v);
        }
    }
    // P_META lives above the u32 pseudo-key namespace; copying it through
    // the legacy keys as `as u32` truncates the key and drops the value.
    if let Some(v) = pseudo_get(vm, from, P_META) {
        pseudo_set(vm, to, P_META, v);
    }
}

const P_JOB_WORK_QUEUE: u64 = 0xFFFD_D300;

fn job_work_queue(vm: &mut Vm, owner: u32) -> u32 {
    if let Some(V::Ref(q)) = pseudo_get(vm, owner, P_JOB_WORK_QUEUE) {
        if q != 0 {
            return q;
        }
    }
    let q = vm.alloc_host("Ljava/util/ArrayList;", HostState::List(Vec::new()));
    pseudo_set(vm, owner, P_JOB_WORK_QUEUE, V::Ref(q));
    q
}

fn accept_job(vm: &mut Vm, jh: u32) {
    if jh == 0 {
        return;
    }
    let Some(V::Ref(ch)) = pseudo_get(vm, jh, P_COMPONENT) else {
        return;
    };
    if ch == 0 {
        return;
    }
    // JobScheduler.replace semantics: another schedule for the same job id
    // supersedes the still-pending request.
    let id = pseudo_get(vm, jh, P_FLAGS).unwrap_or(V::I32(0));
    let keep: Vec<_> = vm
        .pending_jobs
        .iter()
        .filter(|(pj, _, _)| pseudo_get(vm, *pj, P_FLAGS).unwrap_or(V::I32(0)) != id)
        .copied()
        .collect();
    vm.pending_jobs = keep;
    let latency = pseudo_get(vm, jh, P_META).map(i64v).unwrap_or(0);
    if crate::dbg_flag("OVELO_JOBDBG") {
        eprintln!("[job] schedule id={id:?} latency={latency}");
    }
    vm.pending_jobs.push((jh, ch, now_ms() + latency.max(0)));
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
        ("Landroid/app/job/JobParameters;", "getExtras") => {
            Some(Some(pseudo_get(vm, this, P_DATA).unwrap_or(V::Ref(0))))
        }
        ("Landroid/app/job/JobParameters;", "getJobId") => {
            Some(Some(pseudo_get(vm, this, P_FLAGS).unwrap_or(V::I32(0))))
        }
        ("Landroid/app/job/JobParameters;", "getTriggeredContentUris")
        | ("Landroid/app/job/JobParameters;", "getTriggeredContentAuthorities")
        | ("Landroid/app/job/JobParameters;", "getNetwork") => Some(Some(V::Ref(0))),
        ("Landroid/app/job/JobParameters;", "dequeueWork") => {
            let item = match pseudo_get(vm, this, P_JOB_WORK_QUEUE) {
                Some(V::Ref(q)) if q != 0 => match vm.heap.get_mut(q) {
                    Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) if !items.is_empty() => items.remove(0),
                    _ => V::Ref(0),
                },
                _ => V::Ref(0),
            };
            Some(Some(item))
        }
        ("Landroid/app/job/JobParameters;", "completeWork") => Some(None),
        ("Landroid/app/job/JobWorkItem;", "<init>") => {
            pseudo_set(vm, this, P_DATA, args.get(1).copied().unwrap_or(V::Ref(0)));
            Some(None)
        }
        ("Landroid/app/job/JobWorkItem;", "getIntent") => {
            Some(Some(pseudo_get(vm, this, P_DATA).unwrap_or(V::Ref(0))))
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
            if let V::Ref(jh) = args.get(1).copied().unwrap_or(V::Ref(0)) {
                accept_job(vm, jh);
            }
            Some(Some(V::I32(1)))
        }
        ("Landroid/app/job/JobScheduler;", "enqueue") => {
            if let (V::Ref(jh), V::Ref(work)) = (
                args.get(1).copied().unwrap_or(V::Ref(0)),
                args.get(2).copied().unwrap_or(V::Ref(0)),
            ) {
                if jh != 0 && work != 0 {
                    let q = job_work_queue(vm, jh);
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap.get_mut(q)
                    {
                        items.push(V::Ref(work));
                    }
                    accept_job(vm, jh);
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
        _ => None,
    })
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
                eprintln!("[job] no service descriptor for component {ch}");
            }
            continue;
        };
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
        if let Some(q) = pseudo_get(vm, jh, P_JOB_WORK_QUEUE) {
            pseudo_set(vm, ph, P_JOB_WORK_QUEUE, q);
        }
        vm.last_job_runs.insert(desc.clone(), now_ms());
        if crate::dbg_flag("OVELO_JOBDBG") {
            eprintln!("[job] start {desc}");
        }
        // androidx JobIntentService is not itself a JobService on API 26+:
        // its onCreate constructs a JobServiceEngineImpl in mJobImpl, and
        // the system invokes onStartJob on that engine. WorkManager-style
        // JobService subclasses receive the callback directly instead.
        let target = if vm.assignable_desc(&desc, "Landroidx/core/app/JobIntentService;") {
            match vm.get_object_field(sh, "Landroidx/core/app/JobIntentService;", "mJobImpl") {
                Some(V::Ref(engine)) if engine != 0 => engine,
                _ => sh,
            }
        } else {
            sh
        };
        let r = vm.call_virtual(target, "onStartJob", &[V::Ref(ph)]);
        if crate::dbg_flag("OVELO_JOBDBG") {
            eprintln!("[job] started {desc}: {:?}", r.is_ok());
        }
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
                vm.set_object_field(this, "Landroid/content/ComponentName;", "mPackage", v);
            }
            if let Some(c) = cls.filter(|c| !c.is_empty()) {
                let v = jstr(vm, &c);
                pseudo_set(vm, this, P_DATA, v);
                vm.set_object_field(this, "Landroid/content/ComponentName;", "mClass", v);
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
                data = ev
                    .string
                    .as_deref()
                    .and_then(vector::parse_color)
                    .or_else(|| {
                        vector::drawable_flat_color(
                            vector::RCtx {
                                res,
                                theme: vm.theme_id,
                                depth: 0,
                            },
                            id,
                        )
                    })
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
                        if handler_form {
                            let task = host(vm, "Ljava/lang/Runnable;", HostState::Empty);
                            if let V::Ref(task_h) = task {
                                pseudo_set(vm, task_h, crate::jdk::P_NETCB_CALLBACK, V::Ref(cb));
                                pseudo_set(vm, task_h, crate::jdk::P_NETCB_NETWORK, network);
                                pseudo_set(vm, task_h, crate::jdk::P_NETCB_CAPS, caps);
                                vm.enqueue_runnable(task_h, true);
                            }
                        } else {
                            let _ = vm.call_virtual(cb, "onAvailable", &[network]);
                            let _ = vm.call_virtual(cb, "onCapabilitiesChanged", &[network, caps]);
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
                map_put(vm, h, args[1], args[2]);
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
                    for (key, value) in pending {
                        if class_of(vm, value)
                            == "Landroid/content/SharedPreferences$Editor$Remove;"
                        {
                            map_remove(vm, ph, key);
                        } else {
                            map_put(vm, ph, key, value);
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
                Some(Some(match name {
                    "getLong" => V::I64(i64v(v)),
                    "getFloat" => V::F32(f64v(v) as f32),
                    "getBoolean" => V::I32((i32v(v) != 0) as i32),
                    _ => V::I32(i32v(v)),
                }))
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
            "registerOnSharedPreferenceChangeListener"
            | "unregisterOnSharedPreferenceChangeListener" => Some(None),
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
        if let V::Ref(h) = V::Ref(hit) {
            pseudo_set(vm, h, view::P_LIST_ACTIVITY_OWNER, V::Ref(activity));
        }
        return V::Ref(hit);
    }
    let list = host(vm, "Landroid/widget/ListView;", HostState::Empty);
    if let V::Ref(h) = list {
        pseudo_set(vm, h, view::P_IS_VIEW, V::I32(1));
        pseudo_set(vm, h, view::P_IS_GROUP, V::I32(1));
        pseudo_set(vm, h, view::P_VIEW_ID, V::I32(ANDROID_ID_LIST));
        pseudo_set(vm, h, view::P_LIST_ACTIVITY_OWNER, V::Ref(activity));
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
        "getPackageName" | "getOpPackageName" | "getAttributionTag" | "getProcessName" => {
            let p = vm.guest_package.clone().unwrap_or_else(|| "app".into());
            Some(Some(jstr(vm, &p)))
        }
        "getPackageManager" => Some(Some(host(
            vm,
            "Landroid/content/pm/PackageManager;",
            HostState::Empty,
        ))),
        "getPackageCodePath" | "getPackageResourcePath" => {
            Some(Some(jstr(vm, "/data/app/base.apk")))
        }
        "<init>" => {
            // ContextWrapper(Context base): the framework class itself is
            // absent from app dexes, so its field never initializes unless
            // the builtin constructor records it. Hilt's
            // FragmentContextWrapper depends on getBaseContext delegating
            // to the fragment host context rather than to itself.
            // ContextWrapper and subclasses (ContextThemeWrapper in
            // particular — compose dialogs wrap their content context
            // in one) must all record the base or delegation breaks.
            if class == "Landroid/content/ContextWrapper;"
                || class.ends_with("ContextThemeWrapper;")
            {
                if let (Some(V::Ref(this)), Some(base)) =
                    (args.first().copied(), args.get(1).copied())
                {
                    pseudo_set(vm, this, view::P_CONTEXT, base);
                }
                // ContextThemeWrapper(Context, int themeResId): the
                // theme applies to everything inflated below it.
                if let Some(theme) = args.get(2).copied() {
                    if let Some(V::Ref(this)) = args.first().copied() {
                        pseudo_set(vm, this, view::P_THEME_ID, V::I32(i32v(theme)));
                    }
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
        "getApplicationInfo" | "getActivityInfo" => Some(Some(app_info(vm))),
        "getContentResolver" => Some(Some(host(
            vm,
            "Landroid/content/ContentResolver;",
            HostState::Empty,
        ))),
        "getMainLooper" | "getLooper" => Some(Some(main_looper(vm))),
        "getMainExecutor" | "getMainHandler" => {
            Some(Some(host(vm, "Landroid/os/Handler;", HostState::Empty)))
        }
        "getResources" => Some(Some(host(
            vm,
            "Landroid/content/res/Resources;",
            HostState::Empty,
        ))),
        "obtainStyledAttributes" | "obtainAttributes" => Some(Some(view::typed_array(vm, args))),
        "getTheme" => Some(Some(host(
            vm,
            "Landroid/content/res/Resources$Theme;",
            HostState::Empty,
        ))),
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
                pseudo_set(vm, cx, view::P_THEME_ID, V::I32(i32v(v)));
            }
            Some(None)
        }
        "getThemeResId" => {
            // Hidden API reachable only via reflection (Material Files
            // reads it reflectively to re-resolve its theme) — boxing the
            // int is what the reflective caller expects.
            Some(Some(boxed_integer(vm, vm.theme_id as i32)))
        }
        "getAssets" => Some(Some(host(
            vm,
            "Landroid/content/res/AssetManager;",
            HostState::Empty,
        ))),
        "getSharedPreferences" => {
            let file = sv(vm, args[1]).unwrap_or_default();
            Some(Some(prefs_file(vm, &file)))
        }
        "getString" | "getText" => {
            // Context.getString resolves through resources, not to "" —
            // apps read defaults this way (NewPipe's saved_tabs JSON
            // default comes from a string resource).
            let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
            Some(Some(
                match vm
                    .apk_res
                    .as_ref()
                    .and_then(|r| r.string_of(id).map(|s| s.to_string()))
                {
                    Some(s) => {
                        let formatted = format_resource_string(vm, s, args, 2);
                        jstr(vm, &formatted)
                    }
                    None => jstr(vm, ""),
                },
            ))
        }
        "getColor" => Some(Some(V::I32(resolve_color_id(
            vm,
            i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32,
        ) as i32))),
        "getDrawable" => {
            let res_id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
            let is_appcompat_vector_probe = vm
                .apk_res
                .as_ref()
                .and_then(|rsrc| rsrc.entry_name(res_id))
                .is_some_and(|n| n == "abc_vector_test");
            let r = if is_appcompat_vector_probe {
                host(
                    vm,
                    "Landroid/graphics/drawable/VectorDrawable;",
                    HostState::Empty,
                )
            } else if res_id > 0
                && super::vector::rctx(vm)
                    .and_then(|r| super::vector::drawable_bitmap(r, res_id))
                    .is_some()
            {
                super::vector::framework_drawable_for_res(vm, res_id)
            } else {
                [
                    "Landroidx/vectordrawable/graphics/drawable/VectorDrawableCompat;".to_string(),
                    "Landroid/support/graphics/drawable/VectorDrawableCompat;".to_string(),
                ]
                .into_iter()
                .chain(vm.vector_compat_class())
                .find_map(|c| vm.instantiate(&c).ok().map(V::Ref))
                .unwrap_or_else(|| {
                    host(
                        vm,
                        "Landroid/graphics/drawable/VectorDrawable;",
                        HostState::Empty,
                    )
                })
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
            let color = resolve_color_id(vm, id) as i32;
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
            let service = sv(vm, args[1]).or_else(|| match args[1] {
                V::Ref(ch) => class_desc_of(vm, ch),
                _ => None,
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
        "getSystemServiceName" => Some(Some(jstr(vm, "java.lang.Object"))),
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
        "getDir" => Some(Some(host(
            vm,
            "Ljava/io/File;",
            HostState::Path("/data/local/ovelo/dir".into()),
        ))),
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
            if let Some(V::Ref(ih)) = args.get(1).copied() {
                // `startActivities(Intent[], ...)` supplies an object array.
                // Ovelo's single-task runner cannot materialize a whole back
                // stack atomically, but the topmost Intent is the Activity the
                // user must land on; TaskStackBuilder has already ordered the
                // array parent-first.
                let ih = match vm.heap.get(ih) {
                    Some(Obj::Array { data, .. }) => data
                        .iter()
                        .rev()
                        .find_map(|v| match v {
                            V::Ref(h) if *h != 0 => Some(*h),
                            _ => None,
                        })
                        .unwrap_or(0),
                    _ => ih,
                };
                let action = pseudo_get(vm, ih, P_ACTION).and_then(|v| sv(vm, v));
                if name == "startActivityForResult"
                    && matches!(
                        action.as_deref(),
                        Some("android.intent.action.GET_CONTENT")
                            | Some("android.intent.action.OPEN_DOCUMENT")
                            | Some("android.intent.action.PICK")
                    )
                {
                    if let Some((data, result)) = document_picker_result(vm, ih) {
                        let request = args.get(2).map(|v| i32v(*v)).unwrap_or(-1);
                        if let (V::Ref(caller), true) = (args[0], request >= 0) {
                            let _ = vm.call_virtual(
                                caller,
                                "onActivityResult",
                                &[V::I32(request), result, data],
                            );
                        }
                        return Ok(Some(Some(V::I32(0))));
                    }
                }
                if name == "startActivityForResult"
                    && action.as_deref()
                        == Some("androidx.activity.result.contract.action.REQUEST_PERMISSIONS")
                {
                    // Modern androidx permission contract: there is no system
                    // permission dialog here, so grant everything asked and
                    // deliver the result synchronously — same shape as the
                    // document-picker completions below.
                    let key = jstr(vm, "androidx.activity.result.contract.extra.PERMISSIONS");
                    let mut names: Vec<String> = Vec::new();
                    if let Some(V::Ref(ah)) = intent_map_get(vm, ih, key) {
                        if let Some(Obj::Array { data, .. }) = vm.heap.get(ah) {
                            names = data.iter().filter_map(|v| sv(vm, *v)).collect();
                        }
                    }
                    for p in &names {
                        vm.granted_permissions.insert(p.clone());
                    }
                    let results = vm.heap.alloc(Obj::Array {
                        elem: "I".to_string(),
                        data: vec![V::I32(0); names.len()],
                    });
                    let data = host(vm, "Landroid/content/Intent;", HostState::Map(vec![]));
                    if let V::Ref(dh) = data {
                        let gk = jstr(
                            vm,
                            "androidx.activity.result.contract.extra.PERMISSION_GRANT_RESULTS",
                        );
                        intent_map_put(vm, dh, gk, V::Ref(results));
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
                if let Some(d) = desc {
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
                    vm.pending_activity = Some((d, clone_intent(vm, ih), target_package));
                } else if action
                    .as_deref()
                    .is_some_and(|a| a.starts_with("android.settings."))
                {
                    // A real device always resolves system settings intents.
                    // Ovelo has no separate Settings activity, so treat the
                    // handoff as accepted instead of crashing the caller for
                    // a host-integration surface it cannot meaningfully show.
                } else if action.as_deref() == Some("android.intent.action.VIEW")
                    && host_open_file_intent(vm, ih)
                {
                    // Desktop integration: when no guest activity can view
                    // shared-storage content, hand the resolved file to the
                    // host OS rather than reporting a spurious missing app.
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
        "startForeground" => {
            let id = args.get(1).map(|v| i32v(*v)).unwrap_or(0);
            if let Some(V::Ref(nh)) = args.get(2).copied() {
                if nh != 0 {
                    view::notification_show(vm, nh, id);
                }
            }
            Some(None)
        }
        "startService" | "startForegroundService" => {
            // Launch the named Service for real — apps like NewPipe do
            // their feed fetch in `FeedLoadService.onStartCommand`, so a
            // stub here means the whole feature never runs. The Intent's
            // P_COMPONENT holds a ComponentName (class name in P_DATA),
            // a Class mirror or a bare class-name string.
            let mut component = V::Ref(0);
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
            Some(Some(if svc.is_some() { component } else { V::Ref(0) }))
        }
        "stopSelf" | "stopSelfResult" => {
            // AOSP: stopSelf marks the service stopped — without
            // dropping the cached instance the next startService would
            // reuse a service that already finished its work (NewPipe's
            // FeedLoadService calls stopSelf when the fetch is done;
            // the next refresh then got no onStartCommand work cycle).
            let this = match args[0] {
                V::Ref(h) => h,
                _ => 0,
            };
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
                if std::env::var("OVELO_PERMDBG").is_ok() {
                    eprintln!(
                        "[permdbg] checkSelf {} arg={:?} granted={}",
                        name,
                        perm_arg(vm, args),
                        g
                    );
                }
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
                let actions = args
                    .get(2)
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, h, P_DATA).and_then(|a| sv(vm, a)),
                        _ => None,
                    })
                    .into_iter()
                    .collect();
                if let (Some(V::Ref(ctx)), Some(r)) = (args.first().copied(), receiver) {
                    vm.broadcast_receivers.retain(|(old, _, _)| *old != r);
                    vm.broadcast_receivers.push((r, ctx, actions));
                }
                Some(Some(V::Ref(0)))
            } else if name == "unregisterReceiver" {
                if let Some(V::Ref(r)) = args.get(1).copied() {
                    vm.broadcast_receivers.retain(|(old, _, _)| *old != r);
                }
                Some(None)
            } else if name == "getDisplay" {
                // Context.getDisplay() legitimately returns the display the
                // context runs on — handing back null NPEs downstream callers
                // (jotdown crashed in onCreate chaining into getSupportedModes).
                Some(Some(host(vm, "Landroid/view/Display;", HostState::Empty)))
            } else if name.starts_with("create") {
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
            if std::env::var("OVELO_PERMDA").is_ok() || std::env::var("OVELO_PERMDBG").is_ok() {
                eprintln!("[permdbg] requestPermissions fired");
            }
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
                    let r = vm.call_virtual(
                        this,
                        "onRequestPermissionsResult",
                        &[V::I32(code), perms_v, V::Ref(results)],
                    );
                    if std::env::var("OVELO_PERMDA").is_ok()
                        || std::env::var("OVELO_PERMDBG").is_ok()
                    {
                        eprintln!("[permdbg] onRequestPermissionsResult result: {}", r.is_ok());
                    }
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
        "registerForContextMenu" => {
            let activity = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let view = match args.get(1) {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            view::register_context_menu(vm, activity, view);
            Some(None)
        }
        "unregisterForContextMenu" => {
            if let Some(V::Ref(view)) = args.get(1).copied() {
                view::unregister_context_menu(vm, view);
            }
            Some(None)
        }
        "openContextMenu" => {
            let activity = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let view = match args.get(1) {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            if activity != 0 && view != 0 {
                view::open_context_menu(vm, activity, view);
            }
            Some(None)
        }
        "showDialog" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let id = args.get(1).copied().map(i32v).unwrap_or(0);
            let key = 0xFFFD_D100u64 + id.max(0) as u64;
            let mut dialog = pseudo_get(vm, act, key).unwrap_or(V::Ref(0));
            if is_null(dialog) && act != 0 {
                dialog = vm
                    .call_virtual(act, "onCreateDialog", &[V::I32(id)])
                    .ok()
                    .flatten()
                    .unwrap_or(V::Ref(0));
                if !is_null(dialog) {
                    pseudo_set(vm, act, key, dialog);
                }
            }
            if let V::Ref(dialog_h) = dialog {
                if dialog_h != 0 {
                    let _ =
                        vm.call_virtual(act, "onPrepareDialog", &[V::I32(id), V::Ref(dialog_h)]);
                    let _ = vm.call_virtual(dialog_h, "show", &[]);
                }
            }
            Some(None)
        }
        "dismissDialog" | "removeDialog" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let id = args.get(1).copied().map(i32v).unwrap_or(0);
            let key = 0xFFFD_D100u64 + id.max(0) as u64;
            if let Some(V::Ref(dialog_h)) = pseudo_get(vm, act, key) {
                if dialog_h != 0 {
                    let _ = vm.call_virtual(dialog_h, "dismiss", &[]);
                }
            }
            if name == "removeDialog" {
                pseudo_set(vm, act, key, V::Ref(0));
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
        | "closeContextMenu"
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
        | "setImmersive"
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
        "findViewById" | "requireViewById" => {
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
            if crate::dbg_flag("OVELO_VIEWDBG") {
                if hit == 0 {
                    eprintln!(
                        "[viewdbg] actFindViewById {id:#x} miss roots={:?}",
                        vm.view_roots
                    );
                } else if id == 0x7f090140 {
                    eprintln!("[viewdbg] actFindViewById {id:#x} HIT h{hit}");
                }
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
        "getLayoutInflater" | "getMenuInflater" => {
            Some(Some(view::inflater(vm, args.first().copied())))
        }
        "getTabHost" => {
            let act = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let root = view::activity_content(vm, act).unwrap_or(0);
            let hit = if root != 0 {
                view::find_in_tree(vm, root, 0x0102_0012).unwrap_or(0)
            } else {
                0
            };
            Some(Some(V::Ref(hit)))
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
            let activity = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(legacy_fragment_manager(vm, activity)))
        }
        "getLoaderManager" => {
            let activity = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            Some(Some(legacy_loader_manager(vm, activity)))
        }
        "getWindowManager"
        | "getMediaController"
        | "getSearchEvent"
        | "getCallingActivity"
        | "getCallingPackage"
        | "getReferrer"
        | "getTaskId"
        | "getMaxNumPictureInPictureActions"
        | "getParentActivityIntent"
        | "getLocalClassName"
        | "getLaunchedFromUid"
        | "getTitle"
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
        | "isImmersive"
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
                "getComponentName" => {
                    let cn = host(vm, "Landroid/content/ComponentName;", HostState::Empty);
                    if let V::Ref(ch) = cn {
                        let pkg = jstr(vm, &vm.guest_package.clone().unwrap_or_default());
                        let cls = jstr(vm, &dotted(&class_of(vm, args[0])));
                        pseudo_set(vm, ch, P_COMPONENT, pkg);
                        pseudo_set(vm, ch, P_DATA, cls);
                        vm.set_object_field(ch, "Landroid/content/ComponentName;", "mPackage", pkg);
                        vm.set_object_field(ch, "Landroid/content/ComponentName;", "mClass", cls);
                    }
                    Some(Some(cn))
                }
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
            // Android runs the pause/save half of the lifecycle before
            // constructing the replacement activity. Apps commonly persist
            // configuration such as the chosen theme in `onPause`; calling
            // `onCreate` directly would immediately reload the stale
            // preference and undo the change that requested recreation.
            let _ = vm.call_virtual(this, "onPause", &[]);
            let _ = vm.call_virtual(this, "onStop", &[]);
            let _ = vm.call_virtual(this, "onCreate", &[V::Ref(0)]);
            let _ = vm.call_virtual(this, "onStart", &[]);
            let _ = vm.call_virtual(this, "onResume", &[]);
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
            let mut handled = if feature == 0 || feature == 8 {
                matches!(
                    vm.call_virtual_rt(this, "onOptionsItemSelected", &[item])?,
                    Some(V::I32(v)) if v != 0
                )
            } else {
                false
            };
            if !handled && (feature == 0 || feature == 8) {
                let fragments = match pseudo_get(vm, this, P_LEGACY_FRAGMENTS) {
                    Some(V::Ref(list)) => match vm.heap.get(list) {
                        Some(Obj::Host {
                            state: HostState::List(items),
                            ..
                        }) => items.clone(),
                        _ => vec![],
                    },
                    _ => vec![],
                };
                for fragment_v in fragments {
                    let V::Ref(fragment) = fragment_v else {
                        continue;
                    };
                    if pseudo_get(vm, fragment, P_FRAGMENT_HAS_MENU) != Some(V::I32(1)) {
                        continue;
                    }
                    if matches!(
                        vm.call_virtual_rt(fragment, "onOptionsItemSelected", &[item])?,
                        Some(V::I32(v)) if v != 0
                    ) {
                        handled = true;
                        break;
                    }
                }
            }
            Some(Some(V::I32(handled as i32)))
        }
        // Minimal legacy tab object. Old activities chain
        // `getActionBar().newTab().setText(...)` during onCreate, so a
        // null tab aborts the whole content setup. Keep the label/state
        // even though the host action bar does not render tab strips yet.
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
                if let Some(V::Ref(activity)) = pseudo_get(vm, bar, view::P_ACTIONBAR_ACTIVITY) {
                    view::sync_legacy_action_bar(vm, activity);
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
        // Legacy ActionBar chrome is host-rendered; most configuration
        // calls are compatibility no-ops, but they must not look like
        // unimplemented framework methods to legacy activities.
        "setDisplayHomeAsUpEnabled"
        | "setDisplayShowHomeEnabled"
        | "setDisplayUseLogoEnabled"
        | "setDisplayShowTitleEnabled"
        | "setDisplayShowCustomEnabled"
        | "setDisplayOptions"
        | "setHomeButtonEnabled"
        | "setHomeAsUpIndicator"
        | "setHomeActionContentDescription"
        | "setIcon"
        | "setLogo"
        | "setBackgroundDrawable"
        | "setStackedBackgroundDrawable"
        | "setSplitBackgroundDrawable"
        | "setNavigationMode"
        | "setListNavigationCallbacks"
        | "removeTab"
        | "removeTabAt"
        | "removeAllTabs"
        | "setElevation"
        | "show"
        | "hide" => Some(None),
        "isShowing" | "isTitleTruncated" | "isShowingOverflowMenu" => Some(Some(V::I32(0))),
        "getHeight" | "getNavigationMode" | "getNavigationItemCount" | "getDisplayOptions" => {
            Some(Some(V::I32(0)))
        }
        "getThemedContext" => Some(Some(V::Ref(0))),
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
        // These Activity callbacks are boolean even when their default
        // implementation is otherwise empty. Returning the void sentinel
        // here makes a guest that inherits the framework implementation
        // fail verification with a result-type mismatch.
        "onCreateOptionsMenu" | "onPrepareOptionsMenu" => Some(Some(V::I32(1))),
        "onOptionsItemSelected" | "onContextItemSelected" | "onMenuOpened" => Some(Some(V::I32(0))),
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

/// `PackageItemInfo` family (ResolveInfo, *Info, AppWidgetProviderInfo)
/// — `loadLabel`/`loadIcon` over the pseudo fields `mint_info` fills.
fn item_info_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return Ok(None);
    };
    Ok(match name {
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
            if let Some(label) = pkg
                .and_then(|p| vm.installed_apk_paths.get(&p).cloned())
                .and_then(|b| std::fs::read(b).ok())
                .and_then(|b| crate::package_label(&b))
            {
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

fn pm_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    if crate::dbg_flag("OVELO_PSEUDODBG") {
        eprintln!("[pm] {name}");
    }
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
            Some(Some(mint_package_info(vm, &pkg)))
        }
        "getApplicationInfo" => Some(Some(app_info(vm))),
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
            "getActivityInfo" => Some(Some(activity_info(
                vm,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            ))),
            "getServiceInfo" => {
                // Real android throws NameNotFoundException for components
                // the manifest does not declare — appcompat's locale probe
                // (AppLocalesMetadataHolderService) depends on that throw to
                // take its disabled path; returning a fake info NPEs it.
                let component = args.get(1).copied().unwrap_or(V::Ref(0));
                let cls = match component {
                    V::Ref(ch) if ch != 0 => pseudo_get(vm, ch, P_DATA)
                        .and_then(|v| sv(vm, v))
                        .or_else(|| s(vm, ch))
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                let pkg = vm.guest_package.clone().unwrap_or_else(|| "app".into());
                let qualify = |name: &str| {
                    if name.starts_with('.') {
                        format!("{pkg}{name}")
                    } else if name.contains('.') {
                        name.to_string()
                    } else {
                        format!("{pkg}.{name}")
                    }
                };
                let declared = vm
                    .apk_res
                    .as_ref()
                    .and_then(|r| r.read("AndroidManifest.xml"))
                    .and_then(|xml| ovelo_apk::manifest::parse_axml(&xml).ok())
                    .map(|elems| {
                        elems.iter().any(|e| {
                            e.name == "service"
                                && qualify(e.android_str("name").unwrap_or("")) == cls
                        })
                    })
                    .unwrap_or(false);
                if crate::dbg_flag("OVELO_PSEUDODBG") {
                    eprintln!("[svcinfo] cls={cls} declared={declared}");
                }
                if !declared {
                    return Err(vm.throw_builtin(
                        "Landroid/content/pm/PackageManager$NameNotFoundException;",
                        &format!("Component not found: {cls}"),
                    ));
                }
                let h = vm.alloc_host("Landroid/content/pm/ServiceInfo;", HostState::Empty);
                // Manifest meta-data travels inside the ServiceInfo
                // bundle exactly like activities — appcompat's
                // autoStoreLocales flag rides here.
                let mut entries = Vec::new();
                if let Some(xml) = vm
                    .apk_res
                    .as_ref()
                    .and_then(|r| r.read("AndroidManifest.xml"))
                {
                    if let Ok(elems) = ovelo_apk::manifest::parse_axml(&xml) {
                        let mut in_target: Option<usize> = None;
                        for e in elems {
                            if e.name == "service" {
                                in_target = (qualify(e.android_str("name").unwrap_or("")) == cls)
                                    .then_some(e.depth);
                                continue;
                            }
                            if let Some(depth) = in_target {
                                if e.depth <= depth {
                                    in_target = None;
                                } else if e.name == "meta-data" {
                                    if let Some(key) = e.android_str("name") {
                                        let value = match e.android("value") {
                                            Some(ovelo_apk::manifest::Value::Str(v)) => jstr(vm, v),
                                            Some(ovelo_apk::manifest::Value::Int(v)) => {
                                                V::I32(*v as i32)
                                            }
                                            Some(ovelo_apk::manifest::Value::Bool(v)) => {
                                                V::I32(*v as i32)
                                            }
                                            Some(ovelo_apk::manifest::Value::Reference(v)) => {
                                                V::I32(*v as i32)
                                            }
                                            Some(ovelo_apk::manifest::Value::Float(v)) => {
                                                V::F32(*v)
                                            }
                                            _ => V::Ref(0),
                                        };
                                        entries.push((jstr(vm, key), value));
                                    }
                                }
                            }
                        }
                    }
                }
                let bundle = vm.alloc_host("Landroid/os/Bundle;", HostState::Map(entries));
                pseudo_set(vm, h, crate::P_META, V::Ref(bundle));
                if let Some(fidx) = vm
                    .field_index_of("Landroid/content/pm/ServiceInfo;", "metaData")
                    .map(|g| vm.canon_field(g))
                {
                    pseudo_set(vm, h, fidx, V::Ref(bundle));
                }
                if let Some(fidx) = vm
                    .field_index_of("Landroid/content/pm/ComponentInfo;", "metaData")
                    .map(|g| vm.canon_field(g))
                {
                    pseudo_set(vm, h, fidx, V::Ref(bundle));
                }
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
            "getInstallerPackageName"
            | "getDrawable"
            | "getActivityIcon"
            | "getDefaultActivityIcon"
            | "getActivityBanner"
            | "getApplicationBanner"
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
                let vals = vm
                    .installed_apk_paths
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>()
                    .into_iter()
                    .map(|pkg| mint_package_info(vm, &pkg))
                    .collect();
                Some(Some(host(vm, "Ljava/util/List;", HostState::List(vals))))
            }
            "queryIntentActivities"
            | "queryIntentActivityOptions"
            | "queryIntentServices"
            | "queryIntentContentProviders"
            | "queryBroadcastReceivers"
            | "getInstalledApplications"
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
        "getString" | "getText" => Some(Some(
            match vm
                .apk_res
                .as_ref()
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
            let text = vm
                .apk_res
                .as_ref()
                .and_then(|r| r.plural_string(id, qty))
                .map(|v| {
                    v.string
                        .clone()
                        .or_else(|| {
                            if v.data_type == 0x03 || v.data_type == 0x01 {
                                // Inline string or a reference to
                                // another resource (`@string/…`).
                                vm.apk_res
                                    .as_ref()
                                    .and_then(|r| r.string_of(v.data).map(|s| s.to_string()))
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
            let mut fmt_args: Vec<String> = Vec::new();
            if let Some(V::Ref(a)) = args.get(3) {
                let items = match vm.heap().get(*a) {
                    Some(Obj::Array { data, .. }) => data.clone(),
                    _ => Vec::new(),
                };
                for it in items {
                    fmt_args.push(v_to_s(vm, it));
                }
            }
            let mut out = String::with_capacity(text.len() + 8);
            let mut next = 0usize;
            let mut chars = text.chars().peekable();
            while let Some(c) = chars.next() {
                if c != '%' {
                    out.push(c);
                    continue;
                }
                // `%N$` pins the arg index without advancing the
                // sequential cursor; `%%` consumes no arg.
                let mut conv = chars.next().unwrap_or('%');
                let arg = if conv.is_ascii_digit() {
                    let idx = conv.to_digit(10).unwrap_or(0) as usize;
                    let _ = chars.next(); // '$'
                    conv = chars.next().unwrap_or('%');
                    fmt_args.get(idx.saturating_sub(1)).cloned()
                } else {
                    fmt_args.get(next).cloned()
                };
                match conv {
                    'd' | 'i' | 's' => {
                        out.push_str(&arg.unwrap_or_default());
                        next += 1;
                    }
                    '%' => out.push('%'),
                    _ => {
                        out.push('%');
                        out.push(conv);
                        next += 1;
                    }
                }
            }
            Some(Some(jstr(vm, &out)))
        }
        "getStringArray" | "getTextArray" => {
            let items = vm
                .apk_res
                .as_ref()
                .map(|r| r.array_items(res_id()))
                .unwrap_or_default();
            let vals: Vec<V> = items
                .iter()
                .map(|it| match it.data_type {
                    0x03 => it
                        .string
                        .as_deref()
                        .map(|s| jstr(vm, s))
                        .unwrap_or(V::Ref(0)),
                    0x01 => {
                        let s = vm
                            .apk_res
                            .as_ref()
                            .and_then(|r| r.string_of(it.data))
                            .map(|s| s.to_string());
                        s.map(|s| jstr(vm, &s)).unwrap_or(V::Ref(0))
                    }
                    _ => V::Ref(0),
                })
                .collect();
            Some(Some(arr(vm, STRING, vals)))
        }
        "getIntArray" => {
            if crate::dbg_flag("OVELO_VIEWDBG") {
                let rid = res_id();
                let n = vm
                    .apk_res
                    .as_ref()
                    .map(|r| r.array_items(rid).len())
                    .unwrap_or(0);
                let name = vm
                    .apk_res
                    .as_ref()
                    .and_then(|r| r.resource_name(rid))
                    .unwrap_or_default();
                eprintln!("[viewdbg] getIntArray rid={rid:#x} name={name:?} items={n}");
            }
            let vals: Vec<V> = vm
                .apk_res
                .as_ref()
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
            vm.apk_res
                .as_ref()
                .and_then(|r| r.entry_value(res_id()))
                .map(|v| v.data as i32)
                .unwrap_or(0),
        ))),
        "getColor" => Some(Some(V::I32(resolve_color_id(vm, res_id()) as i32))),
        "getDimension" | "getFraction" => Some(Some(V::F32(
            vm.apk_res
                .as_ref()
                .and_then(|r| r.dimen(res_id()))
                .unwrap_or(0.0),
        ))),
        "getDimensionPixelSize" | "getDimensionPixelOffset" => Some(Some(V::I32(
            vm.apk_res
                .as_ref()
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
                vm.apk_res
                    .as_ref()
                    .and_then(|r| {
                        r.entry_named(&name_s, &def_type).or_else(|| {
                            (def_type.is_empty() || def_type == "id")
                                .then(|| r.id_named(&name_s))
                                .flatten()
                        })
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
            let is_appcompat_vector_probe = vm
                .apk_res
                .as_ref()
                .and_then(|r| r.entry_name(res_id))
                .is_some_and(|n| n == "abc_vector_test");
            let d = if is_appcompat_vector_probe {
                // Legacy AppCompat probes this exact resource and requires
                // the literal platform class name; newer AndroidX callers
                // instead need a guest VectorDrawableCompat instance below.
                host(
                    vm,
                    "Landroid/graphics/drawable/VectorDrawable;",
                    HostState::Empty,
                )
            } else if res_id > 0
                && super::vector::rctx(vm)
                    .and_then(|rsrc| super::vector::drawable_bitmap(rsrc, res_id))
                    .is_some()
            {
                super::vector::framework_drawable_for_res(vm, res_id)
            } else {
                [
                    "Landroidx/vectordrawable/graphics/drawable/VectorDrawableCompat;".to_string(),
                    "Landroid/support/graphics/drawable/VectorDrawableCompat;".to_string(),
                ]
                .into_iter()
                .chain(vm.vector_compat_class())
                .find_map(|c| vm.instantiate(&c).ok().map(V::Ref))
                .unwrap_or_else(|| {
                    host(
                        vm,
                        "Landroid/graphics/drawable/VectorDrawable;",
                        HostState::Empty,
                    )
                })
            };
            Some(Some(d))
        }
        "getColorStateList" => {
            // A color resource is often a selector XML. Until stateful
            // resolution exists, carry its default/flat color in the
            // slot so getDefaultColor does not collapse text to black.
            let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
            let color = resolve_color_id(vm, id) as i32;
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
            "getLayout" => Some(Some(xml::parser_or_throw(
                vm,
                i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32,
            )?)),
            "openRawResource" | "getRawResource" => {
                let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
                let bytes = vm
                    .apk_res
                    .as_ref()
                    .and_then(|r| r.file_path(id).map(str::to_string))
                    .and_then(|p| vm.apk_res.as_ref().and_then(|r| r.read(&p)));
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
            "getDisplayMetrics" => Some(Some(host(
                vm,
                "Landroid/util/DisplayMetrics;",
                HostState::Empty,
            ))),
            "getConfiguration" => {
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
                    let night = match lum {
                        Some(l) => l < 0.5,
                        None => true, // no resolvable theme: default dark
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
                Some(Some(h))
            }
            "getAssets" => Some(Some(host(
                vm,
                "Landroid/content/res/AssetManager;",
                HostState::Empty,
            ))),
            "getSystem" | "newTheme" => Some(Some(host(
                vm,
                "Landroid/content/res/Resources;",
                HostState::Empty,
            ))),
            "obtainTypedArray" => {
                let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
                let vals: Vec<V> = vm
                    .apk_res
                    .as_ref()
                    .map(|r| r.array_items(id))
                    .unwrap_or_default()
                    .iter()
                    .map(|ev| view::entry_v(vm, ev))
                    .collect();
                let items = arr(vm, "Ljava/lang/Object;", vals);
                let h = vm.alloc_host("Landroid/content/res/TypedArray;", HostState::Empty);
                pseudo_set(vm, h, view::P_TA_ITEMS, items);
                Some(Some(V::Ref(h)))
            }
            "obtainAttributes" => {
                let ta = view::typed_array(vm, args);
                if let V::Ref(h) = ta {
                    pseudo_set(vm, h, view::P_TA_XML_ONLY, V::I32(1));
                }
                Some(Some(ta))
            }
            "getResourceName" => Some(Some(
                match vm.apk_res.as_ref().and_then(|r| {
                    r.resource_name(i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32)
                }) {
                    Some(n) => jstr(vm, &n),
                    None => jstr(vm, ""),
                },
            )),
            "getResourceEntryName" => {
                let n = vm
                    .apk_res
                    .as_ref()
                    .and_then(|r| {
                        r.entry_name(i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32)
                    })
                    .map(str::to_string);
                if crate::dbg_flag("OVELO_VIEWDBG") {
                    eprintln!("[viewdbg] getResourceEntryName({:?}) -> {n:?}", args.get(1));
                }
                Some(Some(jstr(vm, n.as_deref().unwrap_or(""))))
            }
            "getResourceTypeName" => {
                let n = vm
                    .apk_res
                    .as_ref()
                    .and_then(|r| {
                        r.type_name(i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32)
                    })
                    .map(str::to_string);
                Some(Some(jstr(vm, n.as_deref().unwrap_or(""))))
            }
            "getResourcePackageName" => {
                let n = vm
                    .apk_res
                    .as_ref()
                    .and_then(|r| r.package_name())
                    .map(str::to_string);
                Some(Some(jstr(vm, n.as_deref().unwrap_or(""))))
            }
            "getXml" => Some(Some(xml::parser_or_throw(
                vm,
                i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32,
            )?)),
            "getValue" | "getValueForDensity" => {
                // Fill the caller's TypedValue from the arsc entry —
                // callers (ColorStateListInflaterCompat, …) branch on
                // `tv.type`, so an unfilled value misroutes them.
                let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
                // getValueForDensity(id, density, outValue, resolveRefs)
                // has an extra density arg before the out TypedValue.
                let tv_idx = if name == "getValueForDensity" { 3 } else { 2 };
                if let Some(tv) = args.get(tv_idx).copied() {
                    if let Some(ev) = vm.apk_res.as_ref().and_then(|r| r.entry_value(id)) {
                        let ev = ev.clone();
                        fill_typed_value_ev(vm, tv, &ev, id);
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
        // scaledDensity = density × fontScale; fontScale is 1.0 without
        // accessibility scaling, so sp units scale exactly like dp at
        // xhdpi — a hardcoded 1.0 shrinks every sp dimension to half.
        ("Landroid/util/DisplayMetrics;", "scaledDensity") => Some(Some(V::F32(4.0))),
        ("Landroid/util/DisplayMetrics;", _) => None,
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
                                vm.apk_res
                                    .as_ref()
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
                            vm.apk_res
                                .as_ref()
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
                .and_then(|id| vm.apk_res.as_ref().map(|r| r.array_items(id)))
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
                            let resolved = vm
                                .apk_res
                                .as_ref()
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
                Some(V::I32(res)) if res > 0 => super::vector::drawable_for_res(vm, res as u32),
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
                        vm.apk_res
                            .as_ref()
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
                            "Landroid/graphics/drawable/ColorDrawable;",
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
            if crate::dbg_flag("OVELO_FABDBG") {
                if let Some((h, i)) = ta_index(vm, args) {
                    let attrs = view::ta_attrs(vm, h);
                    if attrs
                        .get(i)
                        .map(|a| (*a as u32) == 0x7f040053)
                        .unwrap_or(false)
                    {
                        let raw = view::ta_lookup(vm, h, i);
                        let tc = typed_array_color(vm, h, i as i32);
                        eprintln!("[fabdbg] getColorStateList backgroundTint idx={i} h={h} ta_lookup={raw:?} typed_color={tc:?}");
                    }
                }
            }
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
        ("Landroid/content/res/TypedArray;", "recycle") => Some(None),
        ("Landroid/content/res/TypedArray;", "extractThemeAttrs") => Some(Some(V::Ref(0))),
        ("Landroid/content/res/TypedArray;", "getChangingConfigurations") => Some(Some(V::I32(0))),
        ("Landroid/util/TypedValue;", "applyDimension") => {
            // (unit, value, metrics) — scale by the metrics density per
            // AOSP TypedValue: dp×density, sp×scaledDensity, pt/in/mm off
            // xdpi. The metrics object's fields read back the real 4x
            // density (640dpi) constants, so constants here stay consistent.
            let unit = i32v(args.first().copied().unwrap_or(V::I32(0)));
            let value = f64v(args.get(1).copied().unwrap_or(V::F32(0.0))) as f32;
            let scaled = match unit {
                1 => value * 4.0,          // COMPLEX_UNIT_DIP
                2 => value * 4.0,          // COMPLEX_UNIT_SP
                3 => value * 640.0 / 72.0, // COMPLEX_UNIT_PT
                4 => value * 640.0,        // COMPLEX_UNIT_IN
                5 => value * 640.0 / 25.4, // COMPLEX_UNIT_MM
                _ => value,                // COMPLEX_UNIT_PX
            };
            Some(Some(V::F32(scaled)))
        }
        (
            "Landroid/util/TypedValue;",
            "complexToDimension" | "complexToDimensionPixelSize" | "complexToDimensionPixelOffset",
        ) => {
            // (complexInt, metrics): unpack mantissa/radix/unit per AOSP,
            // scale by density, pixel variants round/floor to whole px.
            let data = i32v(args.first().copied().unwrap_or(V::I32(0)));
            let mantissa = (data >> 8) as f32; // sign-extended 24-bit via i32 shift
            let radix = ((data >> 4) & 0x3) as usize;
            let mult = [1.0f32, 1.0 / 128.0, 1.0 / 32768.0, 1.0 / 8388608.0][radix];
            let unit = data & 0xf;
            let value = mantissa * mult;
            let scaled = match unit {
                1 | 2 => value * 4.0,
                3 => value * 640.0 / 72.0,
                4 => value * 640.0,
                5 => value * 640.0 / 25.4,
                _ => value,
            };
            let out = if name == "complexToDimensionPixelSize" {
                scaled.round()
            } else if name == "complexToDimensionPixelOffset" {
                scaled.trunc()
            } else {
                scaled
            };
            Some(Some(V::F32(out)))
        }
        ("Landroid/util/TypedValue;", "complexToFloat") => {
            let data = i32v(args.first().copied().unwrap_or(V::I32(0)));
            let mantissa = (data >> 8) as f32;
            let radix = ((data >> 4) & 0x3) as usize;
            let mult = [1.0f32, 1.0 / 128.0, 1.0 / 32768.0, 1.0 / 8388608.0][radix];
            Some(Some(V::F32(mantissa * mult)))
        }
        ("Landroid/util/TypedValue;", "complexToFraction") => {
            // (data, base, pbase): fraction units scale of the base.
            let data = i32v(args.first().copied().unwrap_or(V::I32(0)));
            let mantissa = (data >> 8) as f32;
            let radix = ((data >> 4) & 0x3) as usize;
            let mult = [1.0f32, 1.0 / 128.0, 1.0 / 32768.0, 1.0 / 8388608.0][radix];
            let base = f64v(args.get(1).copied().unwrap_or(V::F32(0.0))) as f32;
            Some(Some(V::F32(mantissa * mult * base)))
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
                return Ok(Some(Some(arr(vm, STRING, vec![]))));
            }
            // Asset reads serve real bytes out of the APK's assets/ dir.
            let fname = sv(vm, args.get(1).copied().unwrap_or(V::I32(0))).unwrap_or_default();
            let bytes = vm.apk_res.as_ref().and_then(|r| {
                r.read(&format!("assets/{fname}"))
                    .or_else(|| r.read(&fname))
            });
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
                let (desc, label) = if matches!(name, "openFd" | "openNonAssetFd") {
                    ("Landroid/content/res/AssetFileDescriptor;", "fd")
                } else {
                    ("Ljava/io/ByteArrayInputStream;", "stream")
                };
                let h = vm.alloc_host(desc, HostState::Bytes(std::rc::Rc::new(b), 0));
                if crate::dbg_flag("OVELO_ASSETDBG") {
                    eprintln!("[asset] {name} '{fname}' -> {label} #{h}");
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
            "getLocales" => Some(Some(host(vm, "Landroid/os/LocaleList;", HostState::Empty))),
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
                        if !resolve_refs || ev.data_type != 0x01 {
                            break;
                        }
                        res_id = ev.data;
                        match vm.apk_res.as_ref().and_then(|r| r.entry_value(ev.data)) {
                            Some(next) => ev = next.clone(),
                            None => break,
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
            let night = match args.first() {
                Some(V::Ref(ch)) => match pseudo_get(vm, *ch, crate::P_META) {
                    Some(V::I32(m)) => m & 0x30 == 0x20,
                    _ => true,
                },
                _ => true,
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
            "getLocales" => Some(Some(host(vm, "Landroid/os/LocaleList;", HostState::Empty))),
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
            if crate::dbg_flag("OVELO_POSTDBG") {
                eprintln!(
                    "[postdbg] {name} argc={} a0ref={} a1ref={} cls={}",
                    args.len(),
                    matches!(args.first(), Some(V::Ref(_))),
                    matches!(args.get(1), Some(V::Ref(_))),
                    match args.get(1) {
                        Some(V::Ref(r)) => crate::jdk::class_of(vm, V::Ref(*r)),
                        _ => String::new(),
                    }
                );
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
            if vm.cur_thread != 0 && vm.cur_thread != vm.main_thread_h {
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
                "green" => Some(0xff00ff00),
                "blue" => Some(0xff0000ff),
                "yellow" => Some(0xffffff00),
                "cyan" => Some(0xff00ffff),
                "magenta" => Some(0xffff00ff),
                "transparent" => Some(0x00000000),
                _ => None,
            };
            let t = raw.trim_start_matches('#');
            let v = named.unwrap_or_else(|| {
                let parsed = u32::from_str_radix(t, 16).unwrap_or(0xFF000000);
                if t.len() == 6 {
                    parsed | 0xFF000000
                } else {
                    parsed
                }
            });
            Some(Some(V::I32(v as i32)))
        }
        ("Landroid/graphics/Color;", "HSVToColor") => {
            let (alpha, arr) = if args.len() >= 2 {
                (i32v(args[0]), args[1])
            } else {
                (255, args.first().copied().unwrap_or(V::Ref(0)))
            };
            let hsv: Vec<f32> = match arr {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => data.iter().map(|v| flt32(*v)).collect(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            if hsv.len() < 3 {
                Some(Some(V::I32(0)))
            } else {
                let h = (hsv[0] % 360.0 + 360.0) % 360.0;
                let sat = hsv[1].clamp(0.0, 1.0);
                let val = hsv[2].clamp(0.0, 1.0);
                let c = val * sat;
                let hp = h / 60.0;
                let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
                let (r1, g1, b1) = if hp < 1.0 {
                    (c, x, 0.0)
                } else if hp < 2.0 {
                    (x, c, 0.0)
                } else if hp < 3.0 {
                    (0.0, c, x)
                } else if hp < 4.0 {
                    (0.0, x, c)
                } else if hp < 5.0 {
                    (x, 0.0, c)
                } else {
                    (c, 0.0, x)
                };
                let m = val - c;
                let r = ((r1 + m) * 255.0).round() as i32;
                let g = ((g1 + m) * 255.0).round() as i32;
                let b = ((b1 + m) * 255.0).round() as i32;
                Some(Some(V::I32(
                    (alpha & 0xff) << 24 | (r & 0xff) << 16 | (g & 0xff) << 8 | (b & 0xff),
                )))
            }
        }
        ("Landroid/graphics/Color;", "colorToHSV" | "valueOf" | "luminance") => {
            Some(Some(V::I32(0)))
        }
        (
            "Landroid/graphics/Rect;",
            "set" | "offset" | "offsetTo" | "contains" | "width" | "height" | "isEmpty" | "centerX"
            | "centerY" | "exactCenterX" | "exactCenterY" | "equals" | "setEmpty" | "<init>",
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
            | "setTint" | "setTintList",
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
                "setFillColor" => {
                    // MaterialShapeDrawable's fill — the FAB/chip surface
                    // color. Without this arm the material constructor's
                    // resolved backgroundTint never reaches the shape and
                    // every material FAB renders the fill default grey
                    // instead of the theme color.
                    let color = match args.get(1).copied().unwrap_or(V::I32(0)) {
                        V::Ref(csl) if csl != 0 => {
                            color_state_list_resting_color(vm, csl).unwrap_or(V::Ref(csl))
                        }
                        v => v,
                    };
                    if crate::dbg_flag("OVELO_TINTDBG") {
                        eprintln!("[tintdbg] setFillColor h{h} color={color:?}");
                    }
                    pseudo_set(vm, h, P_DRAW_COLOR, color);
                    invalidate_drawable(vm, h)?;
                    Some(None)
                }
                "setTint" | "setTintList" => {
                    // Material widgets (FAB, chips) tint a white/transparent
                    // mask shape — the visible fill becomes the tint color,
                    // so model it as the draw color. setTint takes a packed
                    // int; setTintList a ColorStateList.
                    if crate::dbg_flag("OVELO_TINTDBG") {
                        eprintln!("[tintdbg] drawable {name} h{h} a1={:?}", args.get(1));
                    }
                    let color = match args.get(1).copied().unwrap_or(V::I32(0)) {
                        V::Ref(csl) if csl != 0 => {
                            color_state_list_resting_color(vm, csl).unwrap_or(V::Ref(csl))
                        }
                        v => v,
                    };
                    pseudo_set(vm, h, P_DRAW_COLOR, color);
                    // If this drawable is the content layer of a ripple,
                    // mirror the color onto the ripple too — some render
                    // resolutions read the outermost background drawable.
                    if let Some(V::Ref(w)) = pseudo_get(vm, h, P_TARGET) {
                        if w != 0 {
                            pseudo_set(vm, w, P_DRAW_COLOR, color);
                        }
                    }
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
                    let inside = if args.len() >= 5 {
                        let (x0, y0, x1, y1) = (
                            flt32(args[1]),
                            flt32(args[2]),
                            flt32(args[3]),
                            flt32(args[4]),
                        );
                        l < r && t < b && l <= x0 && t <= y0 && r >= x1 && b >= y1
                    } else if args.len() >= 3 {
                        let (x, y) = (flt32(args[1]), flt32(args[2]));
                        l < r && t < b && x >= l && x < r && y >= t && y < b
                    } else {
                        false
                    };
                    Some(Some(V::I32(inside as i32)))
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
        ("Lcom/badlogic/gdx/graphics/g2d/Gdx2DPixmap;", "load") => {
            // Old libgdx decodes PNG/JPEG in native code. Decode on the
            // host instead and return the same shape: a direct RGBA
            // buffer plus [base,width,height,format] in nativeData.
            let bytes = match args.get(1).copied() {
                Some(V::Ref(h)) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => {
                        data.iter().map(|v| i32v(*v) as u8).collect::<Vec<u8>>()
                    }
                    _ => vec![],
                },
                _ => vec![],
            };
            let off = i32v(args.get(2).copied().unwrap_or(V::I32(0))).max(0) as usize;
            let len =
                i32v(args.get(3).copied().unwrap_or(V::I32(bytes.len() as i32))).max(0) as usize;
            let bytes = &bytes[off.min(bytes.len())..(off + len).min(bytes.len())];
            let Some(out) = image::load_from_memory(bytes).ok().map(|img| {
                let img = img.to_rgba8();
                let (w, h) = (img.width() as i64, img.height() as i64);
                let mut px = img.into_raw();
                let cap = px.len();
                let addr = px.as_mut_ptr() as usize;
                std::mem::forget(px);
                let buf = host(vm, "Ljava/nio/ByteBuffer;", HostState::Empty);
                if let V::Ref(bh) = buf {
                    pseudo_set(vm, bh, P_DATA, V::I64(addr as i64));
                    pseudo_set(vm, bh, P_FLAGS, V::I64(cap as i64));
                }
                (buf, addr as i64, w, h)
            }) else {
                return Ok(Some(Some(V::Ref(0))));
            };
            if let Some(V::Ref(ah)) = args.first().copied() {
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
                    for (slot, val) in data.iter_mut().zip([out.1, out.2, out.3, 4]) {
                        *slot = V::I64(val);
                    }
                }
            }
            Some(Some(out.0))
        }
        ("Lcom/badlogic/gdx/graphics/g2d/Gdx2DPixmap;", "newPixmap") => {
            let (w, h) = (
                i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize,
                i32v(args.get(2).copied().unwrap_or(V::I32(0))).max(0) as usize,
            );
            let cap = w.saturating_mul(h).saturating_mul(4).max(1);
            let mut px = vec![0u8; cap];
            let addr = px.as_mut_ptr() as usize;
            std::mem::forget(px);
            let buf = host(vm, "Ljava/nio/ByteBuffer;", HostState::Empty);
            if let V::Ref(bh) = buf {
                pseudo_set(vm, bh, P_DATA, V::I64(addr as i64));
                pseudo_set(vm, bh, P_FLAGS, V::I64(cap as i64));
            }
            if let Some(V::Ref(ah)) = args.first().copied() {
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
                    for (slot, val) in data.iter_mut().zip([addr as i64, w as i64, h as i64, 4]) {
                        *slot = V::I64(val);
                    }
                }
            }
            Some(Some(buf))
        }
        ("Lcom/badlogic/gdx/graphics/g2d/Gdx2DPixmap;", "getFailureReason") => {
            Some(Some(V::Ref(vm.intern_str(""))))
        }
        ("Lcom/badlogic/gdx/graphics/g2d/Gdx2DPixmap;", "free") => Some(None),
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
            Some(
                match super::vector::rctx(vm)
                    .and_then(|r| super::vector::drawable_bitmap(r, res_id))
                {
                    Some((w, h, rgba)) => Some(V::Ref(vm.alloc_host(
                        "Landroid/graphics/Bitmap;",
                        HostState::Bitmap { w, h, rgba },
                    ))),
                    None => {
                        let bytes = vm
                            .apk_res
                            .as_ref()
                            .and_then(|r| r.file_path(res_id).and_then(|p| r.read(p)))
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
        // prepareToDraw is a no-op hint on real hardware (it forces the
        // pixel memory to be allocated); ovelo bitmaps are always resident.
        ("Landroid/graphics/Bitmap;", "prepareToDraw") => Some(None),
        ("Landroid/graphics/Bitmap;", "getConfig") => {
            // All ovelo bitmaps are ARGB_8888. A typed stub of the enum
            // class is enough — callers compare identity, and any value
            // they would branch on other than ARGB_8888 is wrong here.
            Some(Some(host(
                vm,
                "Landroid/graphics/Bitmap$Config;",
                HostState::Empty,
            )))
        }
        // ColorDrawable's color int is the whole object — the dex ctor
        // must store it in the slot the rendering path reads, or every
        // programmatic color drawable renders transparent.
        ("Landroid/graphics/drawable/ColorDrawable;", "<init>") => {
            if let V::Ref(h) = args[0] {
                if let Some(c) = args.get(1).copied() {
                    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                        *state = HostState::Slot(c);
                    }
                }
            }
            Some(None)
        }
        // RippleDrawable/Drawable base mutations ovelo does not model —
        // the constructor arguments (content/mask/ripple color) matter
        // for rendering only, and setState on the base class never
        // changes state (real Android returns false when nothing changed).
        ("Landroid/graphics/drawable/RippleDrawable;", "<init>") => {
            // (ColorStateList rippleColor, Drawable content, Drawable mask)
            // — the content layer is what renders at rest, so keep the
            // link: material widgets (FAB, buttons) build their background
            // exactly this way and then tint the content shape.
            if let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) {
                if let Some(content @ V::Ref(ch)) = args.get(2).copied() {
                    pseudo_set(vm, h, P_DATA, content);
                    // Backlink so a later tint on the content shape can
                    // propagate onto the ripple the view actually wears —
                    // material tints AFTER wrapping (setBackgroundTintList
                    // forwards into the already-built ripple's content).
                    if ch != 0 {
                        pseudo_set(vm, ch, P_TARGET, V::Ref(h));
                    }
                }
            }
            Some(None)
        }
        ("Landroid/graphics/drawable/Drawable;", "setState") => Some(Some(V::I32(0))),
        // Outline is a pure data holder in real Android; ovelo never
        // consumes it, so construction and mutation are silent no-ops.
        ("Landroid/graphics/Outline;", "<init>") => Some(None),
        // Typeface objects are lightweight style carriers in ovelo (the
        // font set is fixed); they must exist and remember their style so
        // `getStyle`/`isBold` queries answer truthfully — compose and
        // widgets branch on them for fake-bold and measurement.
        (
            "Landroid/graphics/Typeface;",
            "create" | "createFromAsset" | "createFromFile" | "createFromResources",
        ) => {
            let h = host(vm, "Landroid/graphics/Typeface;", HostState::Empty);
            if let V::Ref(hh) = h {
                // Last int-ish arg is the style in the (Typeface, style)
                // and (String, style) overloads; the weight/italic
                // overload folds to bold-ish at weight >= 600.
                let style = args
                    .iter()
                    .rev()
                    .find_map(|v| match v {
                        V::I32(i) => Some(*i),
                        _ => None,
                    })
                    .unwrap_or(0);
                pseudo_set(vm, hh, crate::jdk::P_FLAGS, V::I32(style));
            }
            Some(Some(h))
        }
        ("Landroid/graphics/Typeface;", "getStyle") => Some(Some(
            pseudo_get(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
                crate::jdk::P_FLAGS,
            )
            .unwrap_or(V::I32(0)),
        )),
        ("Landroid/graphics/Typeface;", "isBold") => Some(Some(V::I32(
            (i32v(
                pseudo_get(
                    vm,
                    match args[0] {
                        V::Ref(h) => h,
                        _ => 0,
                    },
                    crate::jdk::P_FLAGS,
                )
                .unwrap_or(V::I32(0)),
            ) & 1) as i32,
        ))),
        ("Landroid/graphics/Typeface;", "isItalic") => Some(Some(V::I32(
            ((i32v(
                pseudo_get(
                    vm,
                    match args[0] {
                        V::Ref(h) => h,
                        _ => 0,
                    },
                    crate::jdk::P_FLAGS,
                )
                .unwrap_or(V::I32(0)),
            ) >> 1)
                & 1) as i32,
        ))),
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
        // Fluent builder setters return the receiver: answering a fresh
        // typed-stub instead breaks the chain — the next setter lands on
        // the stub and every configuration is dropped before build().
        (_, n)
            if n.starts_with("set") && sig.split_once(')').is_some_and(|(_, ret)| ret == class) =>
        {
            Some(Some(args.first().copied().unwrap_or(V::Ref(0))))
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

/// Manifest-backed `ActivityInfo`, including the activity-scoped
/// `<meta-data>` bundle. Several small Veldmobile-style apps store their
/// splash timeout and redirect activity there and silently never navigate
/// when the bundle is missing.
fn activity_info(vm: &mut Vm, component: V) -> V {
    let h = vm.alloc_host("Landroid/content/pm/ActivityInfo;", HostState::Empty);
    let cls = match component {
        V::Ref(ch) if ch != 0 => pseudo_get(vm, ch, P_DATA)
            .and_then(|v| sv(vm, v))
            .or_else(|| s(vm, ch))
            .unwrap_or_default(),
        _ => String::new(),
    };
    let pkg = vm.guest_package.clone().unwrap_or_else(|| "app".into());
    let cv = jstr(vm, &cls);
    let pv = jstr(vm, &pkg);
    pseudo_set(vm, h, P_DATA, cv);
    pseudo_set(vm, h, P_COMPONENT, pv);
    let mut entries = Vec::new();
    if let Some(xml) = vm
        .apk_res
        .as_ref()
        .and_then(|r| r.read("AndroidManifest.xml"))
    {
        if let Ok(elems) = ovelo_apk::manifest::parse_axml(&xml) {
            let qualify = |name: &str| {
                if name.starts_with('.') {
                    format!("{pkg}{name}")
                } else if name.contains('.') {
                    name.to_string()
                } else {
                    format!("{pkg}.{name}")
                }
            };
            let mut in_target: Option<usize> = None;
            for e in elems {
                if e.name == "activity" {
                    in_target =
                        (qualify(e.android_str("name").unwrap_or("")) == cls).then_some(e.depth);
                    continue;
                }
                if let Some(depth) = in_target {
                    if e.depth <= depth {
                        in_target = None;
                    } else if e.name == "meta-data" {
                        if let Some(key) = e.android_str("name") {
                            let value = match e.android("value") {
                                Some(ovelo_apk::manifest::Value::Str(v)) => jstr(vm, v),
                                Some(ovelo_apk::manifest::Value::Int(v)) => V::I32(*v as i32),
                                Some(ovelo_apk::manifest::Value::Bool(v)) => V::I32(*v as i32),
                                Some(ovelo_apk::manifest::Value::Reference(v)) => V::I32(*v as i32),
                                Some(ovelo_apk::manifest::Value::Float(v)) => V::F32(*v),
                                _ => V::Ref(0),
                            };
                            entries.push((jstr(vm, key), value));
                        }
                    }
                }
            }
        }
    }
    let bundle = vm.alloc_host("Landroid/os/Bundle;", HostState::Map(entries));

    pseudo_set(vm, h, crate::P_META, V::Ref(bundle));
    if let Some(fidx) = vm
        .field_index_of("Landroid/content/pm/ActivityInfo;", "metaData")
        .map(|g| vm.canon_field(g))
    {
        pseudo_set(vm, h, fidx, V::Ref(bundle));
    }
    V::Ref(h)
}

/// `ApplicationInfo` with the path fields populated — guests read
/// `dataDir`/`sourceDir`/`nativeLibraryDir` directly (Korgw seeds its
/// VFS root from `dataDir`) and null paths poison downstream caches.
fn app_info(vm: &mut Vm) -> V {
    let h = match host(vm, "Landroid/content/pm/ApplicationInfo;", HostState::Empty) {
        V::Ref(h) => h,
        _ => unreachable!(),
    };
    let pkg = vm.guest_package.clone().unwrap_or_else(|| "app".into());
    let data = jstr(vm, &format!("/data/data/{pkg}"));
    let src = jstr(vm, &format!("/data/app/{pkg}/base.apk"));
    let libs = jstr(vm, &format!("/data/app/{pkg}/lib/arm64"));
    let pkg_v = jstr(vm, &pkg);
    pseudo_set(vm, h, P_COMPONENT, pkg_v);
    pseudo_set(vm, h, P_PROCESS, pkg_v);
    pseudo_set(vm, h, P_DATA, data);
    pseudo_set(vm, h, P_META, src);
    pseudo_set(vm, h, P_FLAGS, libs);
    // ApplicationInfo.name is the Application subclass from the
    // manifest (null when undeclared) — NOT the package name; guests
    // Class.forName it to reach their app class.
    if let Some(cls) = vm.guest_app_class.clone() {
        let cv = jstr(vm, &cls);
        pseudo_set(vm, h, crate::jdk::P_APPCLASS, cv);
    }
    V::Ref(h)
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
    if let Ok(xml) = std::fs::read_to_string(&path) {
        for line in xml.lines().map(str::trim_start) {
            let Some(name) = pref_name(line) else {
                continue;
            };
            let key = jstr(vm, &name);
            let v = if line.starts_with("<boolean") {
                line.contains("value=\"true\"")
                    .then_some(V::I32(1))
                    .or(Some(V::I32(0)))
            } else if line.starts_with("<int") {
                line.split("value=\"")
                    .nth(1)
                    .and_then(|x| x.split('\"').next())
                    .and_then(|x| x.parse::<i32>().ok())
                    .map(V::I32)
            } else if line.starts_with("<long") {
                line.split("value=\"")
                    .nth(1)
                    .and_then(|x| x.split('\"').next())
                    .and_then(|x| x.parse::<i64>().ok())
                    .map(V::I64)
            } else if line.starts_with("<float") {
                line.split("value=\"")
                    .nth(1)
                    .and_then(|x| x.split('\"').next())
                    .and_then(|x| x.parse::<f32>().ok())
                    .map(V::F32)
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
    vm.prefs_files.insert(file.to_string(), h);
    V::Ref(h)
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
