//! JDK + Android framework builtin methods.
//!
//! `call` answers a method on a class with no DEX code with real host
//! behavior: `Ok(Some(Some(v)))` produced a value, `Ok(Some(None))`
//! handled-void, `Ok(None)` not covered (caller stubs or reports
//! `dexrt.invoke.unresolved`).

pub(crate) mod android;
pub(crate) mod collect;
pub(crate) mod db;
pub(crate) mod gfx;
pub(crate) mod glue;
pub(crate) mod gofeed;
pub(crate) mod gl;
pub(crate) mod http;
pub(crate) mod io;
pub(crate) mod kser;
pub(crate) mod lang;
pub(crate) mod math;
pub(crate) mod rx;
pub(crate) mod text;
pub(crate) mod time;
pub(crate) mod util;
pub(crate) mod vector;
pub(crate) mod view;
pub(crate) mod xml;

use crate::value::{HostState, Obj, V};
use crate::{Rt, Vm};
use hashbrown::HashMap;

pub(crate) const OBJ: &str = "Ljava/lang/Object;";
pub(crate) const THROWABLE: &str = "Ljava/lang/Throwable;";
pub(crate) const STRING: &str = "Ljava/lang/String;";

// Pseudo field-idx keys for state a guest can't address via a real field
// reference (Intent action/data, Runnable target, SharedPreferences link).
/// The `P_ACTION` pseudo key (Intent action string).
pub const P_ACTION: u32 = u32::MAX - 1;
/// AccessibilityAction's constructor id — read back by getId.
pub const P_A11Y_ACTION_ID: u32 = u32::MAX - 40;
pub(crate) const P_A11Y_ACTION_LABEL: u32 = u32::MAX - 5097;
/// TabSpec's indicator label / content res-id, and TabHost bookkeeping.
pub const P_TAB_LABEL: u32 = u32::MAX - 41;
pub const P_TAB_CONTENT_ID: u32 = u32::MAX - 42;
pub const P_CURRENT_TAB: u32 = u32::MAX - 45;
/// The `P_DATA` pseudo key (Intent data, `*Info` name, ...).
pub const P_DATA: u32 = u32::MAX - 2;
pub(crate) const P_FS_FILE: u32 = u32::MAX - 5149;
pub(crate) const P_FS_OTHER: u32 = u32::MAX - 5150;
pub(crate) const P_FS_REASON: u32 = u32::MAX - 5151;
pub(crate) const P_FLAGS: u32 = u32::MAX - 3;
pub(crate) const P_LENIENT: u32 = u32::MAX - 4;
pub(crate) const P_GROUPING: u32 = u32::MAX - 903;
pub(crate) const P_FIRST_DOW: u32 = u32::MAX - 5;
pub(crate) const P_MIN_DAYS: u32 = u32::MAX - 6;
/// The `P_TYPE` pseudo key (Intent MIME type).
pub(crate) const P_TYPE: u32 = u32::MAX - 75;
/// The `P_PACKAGE` pseudo key (Intent package restriction).
pub const P_PACKAGE: u32 = u32::MAX - 76;
pub(crate) const P_BINDER_INTERFACE: u32 = u32::MAX - 77;
pub(crate) const P_BINDER_DESCRIPTOR: u32 = u32::MAX - 78;
/// The `P_COMPONENT` pseudo key (Intent component, `*Info` package).
pub const P_COMPONENT: u32 = u32::MAX - 5000;
/// Resolved `GIdx` of the `<init>` a `Constructor` mirror stands for.
pub(crate) const P_CTOR: u32 = u32::MAX - 5017;
/// Resolved `GIdx` of the method a `Method` mirror stands for.
pub(crate) const P_METH: u32 = u32::MAX - 44;
pub(crate) const P_RETDESC: u32 = u32::MAX - 5152;
/// A `Drawable`'s cached `Paint` host (ShapeDrawable.getPaint).
pub(crate) const P_PAINT: u32 = u32::MAX - 37;
/// The `P_TARGET` pseudo key (ResolveInfo's `*Info` member, ...).
pub const P_TARGET: u32 = u32::MAX - 5001;
/// Throwable cause-initialized flag — java permits exactly one cause
/// initialization; a second initCause throws IllegalStateException.
pub(crate) const P_CAUSE_INIT: u32 = u32::MAX - 342;
pub(crate) const P_MONITOR_GEN: u32 = u32::MAX - 401;
pub(crate) const P_EDIT_PARENT: u32 = u32::MAX - 5002;
// Rect pseudo-fields (left/top/right/bottom ints) + a Drawable's
// cached bounds Rect handle.
pub(crate) const P_RECT_L: u32 = u32::MAX - 7;
pub(crate) const P_RECT_T: u32 = u32::MAX - 8;
pub(crate) const P_RECT_R: u32 = u32::MAX - 9;
pub(crate) const P_RECT_B: u32 = u32::MAX - 10;
pub(crate) const P_POINT_X: u32 = u32::MAX - 333;
pub(crate) const P_POINT_Y: u32 = u32::MAX - 334;
pub(crate) const P_POINTF_X: u32 = u32::MAX - 335;
pub(crate) const P_POINTF_Y: u32 = u32::MAX - 336;
pub(crate) const P_RECTF_L: u32 = u32::MAX - 337;
pub(crate) const P_RECTF_T: u32 = u32::MAX - 338;
pub(crate) const P_RECTF_R: u32 = u32::MAX - 339;
pub(crate) const P_RECTF_B: u32 = u32::MAX - 340;
pub(crate) const P_DRAWABLE_CALLBACK: u64 = 0xFFFD_FE41;
pub(crate) const P_DRAWABLE_STATE: u64 = 0xFFFD_FE42;
pub(crate) const P_INTERP_A: u32 = u32::MAX - 450;
pub(crate) const P_INTERP_B: u32 = u32::MAX - 451;
pub(crate) const P_INTERP_C: u32 = u32::MAX - 452;
pub(crate) const P_INTERP_D: u32 = u32::MAX - 453;
/// InvocationHandler ref of a `Proxy.newProxyInstance` object.
pub(crate) const P_PROXY_HANDLER: u32 = u32::MAX - 462;
/// Synthetic Class mirror of a proxy instance (carries the proxied
/// interface set, like the JDK's generated `$ProxyN` classes).
pub(crate) const P_PROXY_CLASS: u32 = u32::MAX - 463;
/// Array of the proxied interface Class objects, hung on the synthetic
/// proxy Class mirror.
pub(crate) const P_PROXY_IFACES: u32 = u32::MAX - 464;
pub(crate) const P_EI_INPUT_TYPE: u32 = u32::MAX - 631;
pub(crate) const P_EI_IME_OPTIONS: u32 = u32::MAX - 632;
pub(crate) const P_EI_INITIAL_SEL_START: u32 = u32::MAX - 633;
pub(crate) const P_EI_INITIAL_SEL_END: u32 = u32::MAX - 634;
pub(crate) const P_EI_INITIAL_CAPS_MODE: u32 = u32::MAX - 635;
pub(crate) const P_EI_HINT_TEXT: u32 = u32::MAX - 636;
pub(crate) const P_EI_PACKAGE_NAME: u32 = u32::MAX - 637;
pub(crate) const P_EI_FIELD_ID: u32 = u32::MAX - 638;
pub(crate) const P_EDITABLE_TARGET: u32 = u32::MAX - 641;

pub(crate) fn point_write(vm: &mut Vm, h: u32, x: i32, y: i32) {
    pseudo_set(vm, h, P_POINT_X, V::I32(x));
    pseudo_set(vm, h, P_POINT_Y, V::I32(y));
    for (name, v) in [("x", x), ("y", y)] {
        if let Some(f) = vm
            .field_index_of("Landroid/graphics/Point;", name)
            .map(|g| vm.canon_field(g))
        {
            vm.write_instance_field(h, f, V::I32(v));
        }
    }
}

pub(crate) fn point_xy(vm: &Vm, h: u32) -> (i32, i32) {
    let read = |name: &str, key: u32| -> i32 {
        if let Some(f) = vm
            .field_index_of("Landroid/graphics/Point;", name)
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
    (read("x", P_POINT_X), read("y", P_POINT_Y))
}

pub(crate) fn pointf_write(vm: &mut Vm, h: u32, x: f32, y: f32) {
    pseudo_set(vm, h, P_POINTF_X, V::F32(x));
    pseudo_set(vm, h, P_POINTF_Y, V::F32(y));
    for (name, v) in [("x", x), ("y", y)] {
        if let Some(f) = vm
            .field_index_of("Landroid/graphics/PointF;", name)
            .map(|g| vm.canon_field(g))
        {
            vm.write_instance_field(h, f, V::F32(v));
        }
    }
}

pub(crate) fn pointf_xy(vm: &Vm, h: u32) -> (f32, f32) {
    let read = |name: &str, key: u32| -> f32 {
        if let Some(f) = vm
            .field_index_of("Landroid/graphics/PointF;", name)
            .map(|g| vm.canon_field(g))
        {
            if let Some(Obj::Instance { fields, .. } | Obj::Host { fields, .. }) = vm.heap.get(h) {
                if let Some(v) = fields.get(&f) {
                    return flt_bits(*v);
                }
            }
        }
        f64v(pseudo_get(vm, h, key).unwrap_or(V::F32(0.0))) as f32
    };
    (read("x", P_POINTF_X), read("y", P_POINTF_Y))
}

pub(crate) fn rectf_write(vm: &mut Vm, h: u32, l: f32, t: f32, r: f32, b: f32) {
    for (name, key, v) in [
        ("left", P_RECTF_L, l),
        ("top", P_RECTF_T, t),
        ("right", P_RECTF_R, r),
        ("bottom", P_RECTF_B, b),
    ] {
        pseudo_set(vm, h, key, V::F32(v));
        if let Some(f) = vm
            .field_index_of("Landroid/graphics/RectF;", name)
            .map(|g| vm.canon_field(g))
        {
            vm.write_instance_field(h, f, V::F32(v));
        }
    }
}

pub(crate) fn rectf_edges(vm: &Vm, h: u32) -> (f32, f32, f32, f32) {
    let read = |name: &str, key: u32| -> f32 {
        if let Some(f) = vm
            .field_index_of("Landroid/graphics/RectF;", name)
            .map(|g| vm.canon_field(g))
        {
            if let Some(Obj::Instance { fields, .. } | Obj::Host { fields, .. }) = vm.heap.get(h) {
                if let Some(v) = fields.get(&f) {
                    return flt_bits(*v);
                }
            }
        }
        f64v(pseudo_get(vm, h, key).unwrap_or(V::F32(0.0))) as f32
    };
    (
        read("left", P_RECTF_L),
        read("top", P_RECTF_T),
        read("right", P_RECTF_R),
        read("bottom", P_RECTF_B),
    )
}
pub(crate) const P_BOUNDS: u32 = u32::MAX - 11;
/// Thread was `start()`ed once — JVM forbids a second start.
pub(crate) const P_STARTED: u32 = u32::MAX - 12;
/// ApplicationInfo.processName (the package name for the default process).
pub(crate) const P_PROCESS: u32 = u32::MAX - 5027;
/// ApplicationInfo.name — the manifest's `android:name` Application
/// subclass; null when the manifest declares none.
pub(crate) const P_APPCLASS: u32 = u32::MAX - 54;
/// A `BitmapDrawable`'s wrapped Bitmap — kept as a fields entry so the
/// renderer's bitmap field-walk (and `getBitmap`) find it.
pub(crate) const P_BITMAP_SLOT: u64 = 0xFFFD_FEE0;
/// A `ColorDrawable`'s fill ARGB — `Drawable.draw` emits a rect fill.
pub const P_DRAW_COLOR: u64 = 0xFFFD_FEE1;
/// Set on a drawable when its draw() emitted into a capture canvas —
/// the host image transfer must not double-paint the same content
/// (cont.1245 dual-lane double-draw).
pub(crate) const P_EMITTED_DRAW: u64 = 0xFFFD_FF70;
/// A Drawable's `setColorFilter(color, Mode.MULTIPLY)` tint — applied
/// per-channel against the base color at resolution time. Legacy apps
/// tint stock button/background drawables this way (gmdice's pastel
/// dice buttons); dropping it silently renders them untinted.
pub(crate) const P_DRAW_CFILTER: u64 = 0xFFFD_FEEC;
/// A Drawable's cached ConstantState mirror object.
pub(crate) const P_CONST_STATE: u64 = 0xFFFD_FF41;
/// `ByteBuffer` write/read cursor and endianness (1 = little) — the
/// backing bytes live in `HostState::Slot`.
pub(crate) const P_BBUF_POS: u64 = 0xFFFD_FEE2;
pub(crate) const P_BBUF_ORD: u64 = 0xFFFD_FEE3;
/// Element width (bytes) for a typed buffer view (`asIntBuffer`…):
/// cursor positions are element indices, capacity is backing/esz.
/// Absent or 1 = plain `ByteBuffer` (positions are bytes).
pub(crate) const P_BBUF_ESZ: u64 = 0xFFFD_FEEF;
/// Atomic-slot value on a dex `Obj::Instance` subclassing a host
/// atomic (`AtomicReference`, `AtomicInteger`, `Optional`, …) — RxJava
/// R8-merges subscribers into atomic subclasses, so the slot can't
/// live only on `Obj::Host`.
pub(crate) const P_SLOT: u64 = 0xFFFD_FEF0;
/// Byte offset into the backing array where a typed view's content
/// starts — `asIntBuffer` on a positioned ByteBuffer views it from its
/// position, not from the array base. Absent/0 = no offset.
pub(crate) const P_BBUF_BASE: u64 = 0xFFFD_FF00;
/// Set on `ByteBuffer.wrap(byte[])`: the bytes arrived whole from an
/// outside source, so without a declared `order()` they are in the
/// source's order — native little-endian — not Java's BE default that
/// applies to buffers filled through typed `put*` calls.
pub(crate) const P_BBUF_RAW: u64 = 0xFFFD_FF01;
/// Buffer limit in element units — `flip` stores the old position here
/// so `remaining`/`hasRemaining`/`decode` stop at the written content
/// instead of reporting full capacity.
pub(crate) const P_BBUF_LIM: u64 = 0xFFFD_FF02;
/// `mark()`'s saved position for `reset()`.
pub(crate) const P_BBUF_MARK: u64 = 0xFFFD_FF03;
/// View-buffer capacity in element units — a `slice()`'s capacity is
/// the parent's remaining at slice time, not `backing.len - base`;
/// without this `clear()` would widen the window past the sliced
/// range into the parent's tail.
pub(crate) const P_BBUF_CAP: u64 = 0xFFFD_FF04;
/// Read-only view marker — `asReadOnlyBuffer` sets it, put paths check it.
pub(crate) const P_BBUF_RO: u64 = 0xFFFD_FF05;
/// Direct-buffer marker — direct buffers have no accessible backing array.
pub(crate) const P_BBUF_DIRECT: u64 = 0xFFFD_FF06;
// Buffer backing exists but is NOT guest-accessible (CharSequence-backed
// wraps): array()/arrayOffset() throw UnsupportedOperationException rather
// than the read-only variant — a distinct contract from read-only heap
// buffers, which DO have arrays.
pub(crate) const P_BBUF_NOARRAY: u64 = 0xFFFD_FF24;
/// Absolute alignment phase of backing index zero. This is deliberately
/// separate from P_BBUF_BASE: BASE selects bytes inside the backing array,
/// while ALIGN_BASE carries external memory context such as a file
/// mapping's positional offset and participates only in alignment math.
pub(crate) const P_BBUF_ALIGN_BASE: u64 = 0xFFFD_FF25;
/// `Message` routing: target `Handler`, payload `obj`, `callback`
/// `Runnable` — and a `Handler`'s own `Handler.Callback` — so
/// `obtainMessage(...).sendToTarget()`/`sendMessage` actually deliver
/// (Glide's `EngineJob` drives `onResourceReady` through this path).
pub(crate) const P_MSG_TARGET: u64 = 0xFFFD_FEE4;
pub(crate) const P_MSG_OBJ: u64 = 0xFFFD_FEE5;
pub(crate) const P_MSG_CALLBACK: u64 = 0xFFFD_FEE6;
pub(crate) const P_HANDLER_CB: u64 = 0xFFFD_FEE7;
/// `Handler`'s bound looper — kotlinx's real dex `HandlerContext`
/// compares `Looper.myLooper()` with `handler.getLooper()` to decide
/// whether a main-dispatch can run inline.
pub(crate) const P_HANDLER_LOOPER: u64 = 0xFFFD_FEED;
pub(crate) const P_MSG_WHAT: u64 = 0xFFFD_FEE8;
/// A `LayerDrawable`/`TransitionDrawable`'s `Drawable[]` layers — kept as
/// a fields entry so the renderer's bitmap field-walk reaches the
/// wrapped drawables (Glide's TransitionDrawable).
pub(crate) const P_LAYERS: u64 = 0xFFFD_FEE9;
/// A `DrawableWrapper`/`InsetDrawable`'s wrapped drawable.
pub(crate) const P_WRAPPED_DRAWABLE: u64 = 0xFFFD_FF31;
/// Marks a drawable used as a RippleDrawable mask. Masks constrain the
/// ripple effect but are not content and must not be bitmap-walked as
/// the drawable's rendered image.
pub(crate) const P_RIPPLE_MASK: u64 = 0xFFFD_FF32;
pub(crate) const P_RENDER_TARGET: u64 = 0xFFFD_FF33;
/// Tint color applied to a drawable via setTint/setTintList (ARGB).
pub(crate) const P_TINT_COLOR: u64 = 0xFFFD_FF5A;
/// ImageView-level tint list color (setImageTintList) resting-state ARGB.
pub(crate) const P_IMAGE_TINT: u64 = 0xFFFD_FF5B;
pub(crate) const P_DRAWABLE_RESID: u64 = 0xFFFD_FF5C;
/// XML-declared intrinsic width/height override (shape <size>) in px.
pub(crate) const P_INTRINSIC_W: u64 = 0xFFFD_FF34;
pub(crate) const P_INTRINSIC_H: u64 = 0xFFFD_FF35;
/// `Message.arg1`/`arg2` int payloads — separate keys so they don't
/// alias `what`.
pub(crate) const P_MSG_ARG1: u64 = 0xFFFD_FEEA;
pub(crate) const P_MSG_ARG2: u64 = 0xFFFD_FEEB;
/// `Message` asynchronous flag — setAsynchronous/isAsynchronous pair.
pub(crate) const P_MSG_ASYNC: u64 = 0xFFFD_FF44;
/// `Message` data `Bundle` — setData stores, getData lazy-creates
/// per the AOSP contract (never null through getData).
pub(crate) const P_MSG_DATA: u64 = 0xFFFD_FF90;
/// `InputStreamReader` lazy socket decode: pending low surrogate of a
/// supplementary-plane char split across two `read()` calls.
pub(crate) const P_ISR_LOW: u64 = 0xFFFD_FF91;
/// Marks a `TreeMap` view created by `descendingMap()` — key navigation
/// (`firstKey`, `ceilingKey`, `subMap` bounds, …) inverts.
pub(crate) const P_NAV_DESC: u64 = 0xFFFD_FF43;
/// ProviderInfo.metaData — a Bundle handle carrying the manifest's
/// provider meta-data (androidx.startup's initializer list).
pub const P_META: u64 = 0xFFFD_FEEE;
/// Base pseudo key for the location-Criteria bean — slots are
/// P_CRITERIA0 - n for n in 1..=10, spanning the u32::MAX-(5241..=5250)
/// range, which is free (dense allocations reach 5221 as of writing).
pub const P_CRITERIA0: u32 = u32::MAX - 5240;
/// Backing element stores lazily minted for dex subclasses of host
/// collections — nanojson's `JsonArray extends ArrayList` and
/// `JsonObject extends HashMap` allocate as `Obj::Instance` with no
/// `HostState`, so their `add`/`put` ops back onto a host `List`/`Map`
/// whose handle lives under these keys.
pub(crate) const P_LIST_BACKING: u64 = 0xFFFD_FEF1;
pub(crate) const P_MAP_BACKING: u64 = 0xFFFD_FEF2;
/// `ComponentInfo.applicationInfo` — links a manifest-backed *Info to
/// its ApplicationInfo. Separate from `P_META`: that slot is also the
/// ProviderInfo `metaData` Bundle, so one key can't carry both.
pub const P_APPINFO: u64 = 0xFFFD_FEF3;
pub(crate) const P_PKG_ACTIVITIES: u64 = 0xFFFD_FF50;
pub(crate) const P_PKG_SERVICES: u64 = 0xFFFD_FF51;
pub(crate) const P_PKG_RECEIVERS: u64 = 0xFFFD_FF52;
pub(crate) const P_PKG_PROVIDERS: u64 = 0xFFFD_FF53;
pub(crate) const P_PKG_REQ_PERMS: u64 = 0xFFFD_FF54;
pub(crate) const P_PKG_REQ_PERM_FLAGS: u64 = 0xFFFD_FF55;
pub(crate) const P_PKG_PERMISSIONS: u64 = 0xFFFD_FF56;
pub(crate) const P_PKG_FEATURES: u64 = 0xFFFD_FF57;
pub(crate) const P_PKG_CONFIGS: u64 = 0xFFFD_FF58;
pub(crate) const P_PKG_SIGNATURES: u64 = 0xFFFD_FF59;
/// A `ThreadLocal`'s per-thread value table — a `HostState::Map` host
/// keyed by `V::Ref(thread)`, minted on first access. One slot per
/// ThreadLocal object would leak values across threads (Room's
/// `suspendingTransactionId` must read unset on every thread that
/// isn't the transaction executor).
pub(crate) const P_TLS: u64 = 0xFFFD_FF4A;
/// `List.subList` snapshot views remember their backing list and range.
/// Java sublists are live views; Compose's gap-buffer writer moves groups by
/// copying anchors into their destination and clearing the source sublist.
/// Treating that view as a copy leaves the original anchors in place with
/// updated locations, so binary-search ownership lookups miss valid scopes.
pub(crate) const P_SUBLIST_PARENT: u64 = 0xFFFD_FF4B;
pub(crate) const P_SUBLIST_START: u64 = 0xFFFD_FF4C;
pub(crate) const P_SUBLIST_END: u64 = 0xFFFD_FF4D;
/// ColorStateList constructor state-array argument.
pub(crate) const P_CSL_STATES: u64 = 0xFFFD_FEF8;
/// ColorStateList constructor color-array argument.
pub(crate) const P_CSL_COLORS: u64 = 0xFFFD_FEF9;
/// Resting enabled/unchecked color chosen from a ColorStateList.
pub(crate) const P_CSL_RESTING: u64 = 0xFFFD_FEFA;
/// Host future-completion bookkeeping for ExecutorService.submit.
pub(crate) const P_FUTURE_TARGET: u64 = 0xFFFD_FEFB;
pub(crate) const P_FUTURE: u64 = 0xFFFD_FEFC;
pub(crate) const P_FUTURE_CALLABLE: u64 = 0xFFFD_FEFD;
pub(crate) const P_FUTURE_DONE: u64 = 0xFFFD_FEFE;
pub(crate) const P_FUTURE_LISTENERS: u64 = 0xFFFD_FEFF;
pub(crate) const P_FT_TASK: u64 = 0xFFFD_FE20;
pub(crate) const P_NETCB_CALLBACK: u64 = 0xFFFD_FE21;
/// Pseudo-runnable payload: the PendingIntent an AlarmManager schedule fires.
pub(crate) const P_ALARM_PI: u64 = 0xFFFD_FE22;
/// Repeating-alarm interval millis — the pump re-enqueues after each fire.
pub(crate) const P_ALARM_INTERVAL: u64 = 0xFFFD_FE23;
/// Pseudo-runnable payload for scheduled-executor tasks: the executor
/// the task belongs to, the guest runnable, and the re-arm period.
pub(crate) const P_SCHED_EXEC: u64 = 0xFFFD_FF3E;
pub(crate) const P_SCHED_DELAY_MS: u32 = u32::MAX - 7053;
pub(crate) const P_SCHED_PERIODIC: u32 = u32::MAX - 7054;
pub(crate) const P_SCHED_TASK: u64 = 0xFFFD_FF3F;
pub(crate) const P_SCHED_PERIOD: u64 = 0xFFFD_FF40;
pub(crate) const P_NETCB_NETWORK: u64 = 0xFFFD_FF39;
pub(crate) const P_NETCB_CAPS: u64 = 0xFFFD_FF3B;
pub(crate) const P_FT_RESULT: u64 = 0xFFFD_FF38;
pub(crate) const P_FT_DEFAULT: u64 = 0xFFFD_FF3A;
pub(crate) const P_FT_CALLABLE: u64 = 0xFFFD_FF3C;
pub(crate) const P_FT_CANCELLED: u64 = 0xFFFD_FE24;
/// Deferred fragment special-effect operation completion. Completion must
/// happen after FragmentManager's synchronous execute batch unwinds;
/// doing it inline re-enters `moveToExpectedState` while its re-entry
/// guard is still set.
pub(crate) const P_DEFER_COMPLETE_OP: u64 = 0xFFFD_FE25;
pub(crate) const P_DEFER_COMPLETE_CONTROLLER: u64 = 0xFFFD_FE26;
/// CountDownLatch initial/current count and cooperative waiter bookkeeping.
pub(crate) const P_LATCH_COUNT: u64 = 0xFFFD_FE27;
pub(crate) const P_LATCH_WAITERS: u64 = 0xFFFD_FE28;
pub(crate) const P_LATCH_DEADLINE: u64 = 0xFFFD_FE29;
pub(crate) const P_ASYNC_TASK: u64 = 0xFFFD_FE2A;
pub(crate) const P_ASYNC_PARAMS: u64 = 0xFFFD_FE2B;
pub(crate) const P_ASYNC_RESULT: u64 = 0xFFFD_FE2C;
pub(crate) const P_ASYNC_PROGRESS_TASK: u64 = 0xFFFD_FF3D;
pub(crate) const P_DATA2: u32 = u32::MAX - 5096;
pub(crate) const P_DATA4: u32 = u32::MAX - 7056;
pub(crate) const P_DATA5: u32 = u32::MAX - 7057;
pub(crate) const P_APP_MIN_SDK: u64 = 0xFFFD_FE2D;
pub(crate) const P_APP_TARGET_SDK: u64 = 0xFFFD_FE2E;
pub(crate) const P_APP_ICON_RES: u64 = 0xFFFD_FE2F;
pub(crate) const P_APP_LABEL_RES: u64 = 0xFFFD_FE30;
pub(crate) const P_APP_LABEL_TEXT: u64 = 0xFFFD_FE31;
pub(crate) const P_PKG_FIRST_INSTALL_MS: u64 = 0xFFFD_FE32;
pub(crate) const P_PKG_LAST_UPDATE_MS: u64 = 0xFFFD_FE33;
/// Lazy distinct thread id (java semantics: unique positive id per
/// Thread object). Main is 1; others allocate incrementally from
/// `vm.next_tid`.
pub(crate) const P_THREAD_TID: u64 = 0xFFFD_FE34;
/// TextClassifier round-trip slots: selection start/end indices carried
/// through TextSelection$Request$Builder -> Request -> TextSelection so
/// smart-selection refinement echoes the committed range instead of the
/// host-fallback zeros that collapsed selections to (0,0) (cont.758+).
pub(crate) const P_TC_START: u64 = 0xFFFD_FE35;
pub(crate) const P_TC_END: u64 = 0xFFFD_FE36;
pub(crate) const P_TC_TEXT: u64 = 0xFFFD_FE37;
/// Pseudo-runnable payload: service handle whose ordered destruction the
/// queued task performs.
pub(crate) const P_SERVICE_DESTROY: u64 = 0xFFFD_FE38;

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub(crate) fn now_mono_ms() -> i64 {
    now_nanos() / 1_000_000
}

pub(crate) fn now_nanos() -> i64 {
    // java.lang.System.nanoTime is monotonic with an arbitrary origin.
    // Keeping that origin near process start matters: Compose animation
    // math converts timestamps through narrow float/int paths, and a
    // wall-clock epoch nanosecond value is large enough to lose the
    // frame-to-frame differences entirely.
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let nanos = START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_nanos();
    // OVELO_TIMEWARP fast-forwards the monotonic clock: Compose
    // animations compute progress from frame-time deltas, so a factor of
    // N makes a 300ms transition complete in 300/N ms of wall time. Only
    // the monotonic clock is scaled — currentTimeMillis stays real so
    // date/TLS logic is unaffected. Combine with OVELO_FRAME_DELAY=1 to
    // also lift the wall-clock frame-rate floor.
    let factor = timewarp_factor();
    if factor == 1.0 {
        nanos.min(i64::MAX as u128) as i64
    } else {
        ((nanos as f64) * factor).min(i64::MAX as f64) as i64
    }
}

fn timewarp_factor() -> f64 {
    static FACTOR: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *FACTOR.get_or_init(|| {
        std::env::var("OVELO_TIMEWARP")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|f| *f > 0.0)
            .unwrap_or(1.0)
    })
}

pub(crate) fn is_null(v: V) -> bool {
    // dex registers are untyped: null written through const/4/const/16
    // stays I32(0) in the register even when it flows into object-typed
    // code, so both zero shapes mean null in object contexts.
    matches!(v, V::Ref(0) | V::I32(0))
}

pub(crate) fn i32v(v: V) -> i32 {
    match v {
        V::I32(i) => i,
        V::I64(i) => i as i32,
        V::F32(f) => f as i32,
        V::F64(f) => f as i32,
        _ => 0,
    }
}

pub(crate) fn i64v(v: V) -> i64 {
    match v {
        V::I32(i) => i as i64,
        V::I64(i) => i,
        V::F32(f) => f as i64,
        V::F64(f) => f as i64,
        _ => 0,
    }
}

pub(crate) fn f64v(v: V) -> f64 {
    match v {
        V::I32(i) => i as f64,
        V::I64(i) => i as f64,
        V::F32(f) => f as f64,
        V::F64(f) => f,
        _ => 0.0,
    }
}

/// Logical-float read of a dex value. Dalvik registers are untyped
/// 32-bit slots: a float stored through `const/high16` + aput/fput
/// arrives as raw bits in V::I32 rather than V::F32, and reading it as
/// an integer yields huge values (1065353200 for 1.0f) that silently
/// corrupt downstream math. Reinterpreting the bits is correct dalvik
/// semantics; genuinely float-typed values pass through unchanged.
pub(crate) fn flt_bits(v: V) -> f32 {
    match v {
        V::F32(f) => f,
        V::I32(bits) => f32::from_bits(bits as u32),
        V::I64(bits) => f64::from_bits(bits as u64) as f32,
        V::F64(f) => f as f32,
        _ => 0.0,
    }
}

/// Text of a CharSequence-ish handle (Str / StrBuf / Path / Regex).
pub(crate) fn s(vm: &Vm, h: u32) -> Option<String> {
    s_d(vm, h, 0)
}

/// Depth-capped: a self-referential holder (e.g. a Map.Entry whose
/// value is itself) must not walk P_DATA forever.
fn s_d(vm: &Vm, h: u32, depth: u8) -> Option<String> {
    if depth > 16 {
        return None;
    }
    match vm.heap.get(h) {
        Some(Obj::Str(t)) => Some(t.clone()),
        Some(Obj::Host {
            state: HostState::StrBuf(t) | HostState::Path(t) | HostState::Regex(t),
            ..
        }) => Some(t.clone()),
        // A CharBuffer host — its text is the remaining chars of its
        // backing `C` array, so `Charset.decode(b)` results read like
        // their content wherever a CharSequence is taken.
        Some(Obj::Host {
            desc,
            state: HostState::Slot(V::Ref(b)),
            ..
        }) if desc.contains("CharBuffer") => {
            let base = i32v(pseudo_get(vm, h, P_BBUF_BASE).unwrap_or(V::I32(0))).max(0) as usize;
            let pos = i32v(pseudo_get(vm, h, P_BBUF_POS).unwrap_or(V::I32(0))).max(0) as usize;
            let lim = pseudo_get(vm, h, P_BBUF_LIM)
                .map(|v| i32v(v).max(0) as usize)
                .unwrap_or(usize::MAX);
            match vm.heap.get(*b) {
                Some(Obj::Array { data, .. }) => {
                    // Units are UTF-16: a high+low surrogate pair encodes
                    // one astral scalar — converting each unit individually
                    // makes char::from_u32 fail on both halves and an emoji
                    // becomes two U+FFFDs. Pair them; lone units (incl. the
                    // plane-15/16 escape scheme, which are valid scalars)
                    // pass through individually.
                    // Iterate the backing units in place — collecting an
                    // intermediate Vec<u32> doubles the allocation churn on
                    // the lexer hot path (every CharBuffer string read).
                    let start = base + pos;
                    // Representation-aware: byte-backed views (asCharBuffer
                    // and their subSequences) store chars as endian-ordered
                    // byte pairs, so positions scale by the element size and
                    // each unit assembles from two slots. Wrapped arrays and
                    // allocated CharBuffers keep whole units per slot.
                    let esz = i32v(pseudo_get(vm, h, P_BBUF_ESZ).unwrap_or(V::I32(1))).clamp(1, 8) as usize;
                    let little = i32v(pseudo_get(vm, h, P_BBUF_ORD).unwrap_or(V::I32(0))) != 0;
                    // Bounded by the backing store exactly like the original
                    // skip/take iterator was — a bogus limit must not read
                    // past the data end.
                    let count = if esz == 1 {
                        lim.saturating_sub(pos).min(data.len().saturating_sub(start))
                    } else {
                        let avail = data.len().saturating_sub(base) / esz;
                        lim.saturating_sub(pos).min(avail.saturating_sub(pos))
                    };
                    let unit = |k: usize| -> u32 {
                        if esz == 1 {
                            data.get(start + k).map(|v| i32v(*v) as u32).unwrap_or(0)
                        } else {
                            let at = base + (pos + k) * esz;
                            let lo = data.get(at).map(|v| i32v(*v) as u8).unwrap_or(0);
                            let hi = data.get(at + 1).map(|v| i32v(*v) as u8).unwrap_or(0);
                            (if little {
                                u16::from_le_bytes([lo, hi])
                            } else {
                                u16::from_be_bytes([lo, hi])
                            }) as u32
                        }
                    };
                    // Cap the preallocation: limit/position pseudo values can
                    // be garbage on half-initialized buffers, and a bogus
                    // count must not capacity-overflow the String.
                    let mut out = String::with_capacity(count.min(1 << 16));
                    let mut i = 0;
                    while i < count {
                        let u = unit(i);
                        if (0xD800..0xDC00).contains(&u)
                            && i + 1 < count
                            && (0xDC00..0xE000).contains(&unit(i + 1))
                        {
                            let combined = 0x10000
                                + ((u - 0xD800) << 10)
                                + (unit(i + 1) - 0xDC00);
                            out.push(char::from_u32(combined).unwrap_or('\u{FFFD}'));
                            i += 2;
                        } else {
                            out.push(char::from_u32(u).unwrap_or('\u{FFFD}'));
                            i += 1;
                        }
                    }
                    Some(out)
                }
                _ => None,
            }
        }
        // `new String(x)` — the String.<init> arm stashes the source
        // text under P_DATA so copies read like the interned form.
        // new-instance allocates a Host for Ljava/lang/String;, so both
        // object shapes must answer it.
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
            match fields.get(&(P_DATA as u64)) {
                Some(&V::Ref(rh)) if rh != 0 => s_d(vm, rh, depth + 1),
                _ => None,
            }
        }
        _ => None,
    }
}

pub(crate) fn sv(vm: &Vm, v: V) -> Option<String> {
    match v {
        V::Ref(h) => s(vm, h),
        _ => None,
    }
}

/// Resolve a CharSequence argument for host rendering, including dex
/// objects whose text is only visible through their `toString` override.
pub(crate) fn cs_text_arg(vm: &mut Vm, v: V) -> String {
    text::cs_arg(vm, v)
}

pub(crate) fn jstr(vm: &mut Vm, t: &str) -> V {
    V::Ref(vm.heap.intern_str(t))
}

pub(crate) fn file_system_exception_family(desc: &str) -> bool {
    let canon;
    let desc = if desc.starts_with("Lj$/") {
        canon = desc.replacen("Lj$/", "Ljava/", 1);
        canon.as_str()
    } else {
        desc
    };
    matches!(
        desc,
        "Ljava/nio/file/FileSystemException;"
            | "Ljava/nio/file/AccessDeniedException;"
            | "Ljava/nio/file/AtomicMoveNotSupportedException;"
            | "Ljava/nio/file/DirectoryNotEmptyException;"
            | "Ljava/nio/file/FileAlreadyExistsException;"
            | "Ljava/nio/file/FileSystemLoopException;"
            | "Ljava/nio/file/NoSuchFileException;"
            | "Ljava/nio/file/NotDirectoryException;"
            | "Ljava/nio/file/NotLinkException;"
    )
}

pub(crate) fn file_system_exception_message(
    file: Option<&str>,
    other: Option<&str>,
    reason: Option<&str>,
) -> Option<String> {
    if file.is_none() && other.is_none() {
        return reason.map(str::to_string);
    }
    let mut out = String::new();
    if let Some(file) = file {
        out.push_str(file);
    }
    if let Some(other) = other {
        out.push_str(" -> ");
        out.push_str(other);
    }
    if let Some(reason) = reason {
        out.push_str(": ");
        out.push_str(reason);
    }
    Some(out)
}

pub(crate) fn seed_file_system_exception(
    vm: &mut Vm,
    h: u32,
    file: Option<V>,
    other: Option<V>,
    reason: Option<V>,
) {
    let file_text = file.and_then(|v| sv(vm, v));
    let other_text = other.and_then(|v| sv(vm, v));
    let reason_text = reason.and_then(|v| sv(vm, v));
    let message = file_system_exception_message(
        file_text.as_deref(),
        other_text.as_deref(),
        reason_text.as_deref(),
    );
    for (key, value) in [
        (P_FS_FILE, file),
        (P_FS_OTHER, other),
        (P_FS_REASON, reason),
    ] {
        if let Some(v) = value {
            pseudo_set(vm, h, key, v);
        }
    }
    if let Some(message) = message {
        let v = jdynstr(vm, &message);
        pseudo_set(vm, h, P_DATA, v);
    }
}

/// Runtime-produced string result — unlike literals, these are not
/// canonicalized or retained by the intern table.
pub(crate) fn jdynstr(vm: &mut Vm, t: &str) -> V {
    V::Ref(vm.heap.alloc_str(t))
}

/// Mint the IntStream backing CharSequence.chars()/codePoints(). Units
/// are unsigned UTF-16 values; codepoint mode combines valid surrogate
/// pairs while passing isolated surrogate units through unchanged, which
/// is exactly java's CharSequence contract.
pub(crate) fn utf16_stream(vm: &mut Vm, units: &[i32], codepoints: bool) -> V {
    let mut items = Vec::with_capacity(units.len());
    if codepoints {
        let mut i = 0;
        while i < units.len() {
            let u = units[i] as u32;
            if (0xD800..0xDC00).contains(&u) {
                if let Some(&lo) = units.get(i + 1) {
                    let lo = lo as u32;
                    if (0xDC00..0xE000).contains(&lo) {
                        items.push(V::I32(
                            (0x10000 + ((u - 0xD800) << 10) + (lo - 0xDC00)) as i32,
                        ));
                        i += 2;
                        continue;
                    }
                }
            }
            items.push(V::I32(u as i32));
            i += 1;
        }
    } else {
        items.extend(units.iter().map(|u| V::I32(*u)));
    }
    host(vm, "Ljava/util/stream/IntStream;", HostState::List(items))
}

pub(crate) fn arr(vm: &mut Vm, elem: &str, data: Vec<V>) -> V {
    V::Ref(vm.heap.alloc(Obj::Array {
        elem: elem.to_string(),
        data,
    }))
}

pub(crate) fn boxed_boolean(vm: &mut Vm, value: bool) -> V {
    let idx = value as usize;
    if vm.bool_cache[idx] != 0 {
        return V::Ref(vm.bool_cache[idx]);
    }
    let v = host(
        vm,
        "Ljava/lang/Boolean;",
        HostState::Slot(V::I32(value as i32)),
    );
    if let V::Ref(h) = v {
        vm.bool_cache[idx] = h;
    }
    v
}

/// JVM-mandated identity caching for the small box types. Byte covers
/// its entire domain; short/long cache -128..=127 and character 0..=127
/// (spec minimums — reference equality on valueOf results within these
/// ranges is observable guest semantics, and the allocation avoidance
/// matters under GC starvation).
pub(crate) fn boxed_byte(vm: &mut Vm, value: i32) -> V {
    let idx = (value as u8) as usize;
    if vm.byte_cache[idx] != 0 {
        return V::Ref(vm.byte_cache[idx]);
    }
    let v = host(vm, "Ljava/lang/Byte;", HostState::Slot(V::I32(value)));
    if let V::Ref(h) = v {
        vm.byte_cache[idx] = h;
    }
    v
}

pub(crate) fn boxed_short(vm: &mut Vm, value: i32) -> V {
    if !(-128..=127).contains(&value) {
        return host(vm, "Ljava/lang/Short;", HostState::Slot(V::I32(value)));
    }
    let idx = (value + 128) as usize;
    if vm.short_cache[idx] != 0 {
        return V::Ref(vm.short_cache[idx]);
    }
    let v = host(vm, "Ljava/lang/Short;", HostState::Slot(V::I32(value)));
    if let V::Ref(h) = v {
        vm.short_cache[idx] = h;
    }
    v
}

pub(crate) fn boxed_character(vm: &mut Vm, value: i32) -> V {
    if !(0..=127).contains(&value) {
        return host(
            vm,
            "Ljava/lang/Character;",
            HostState::Slot(V::I32(value)),
        );
    }
    let idx = value as usize;
    if vm.char_cache[idx] != 0 {
        return V::Ref(vm.char_cache[idx]);
    }
    let v = host(
        vm,
        "Ljava/lang/Character;",
        HostState::Slot(V::I32(value)),
    );
    if let V::Ref(h) = v {
        vm.char_cache[idx] = h;
    }
    v
}

pub(crate) fn boxed_long(vm: &mut Vm, value: i64) -> V {
    if !(-128..=127).contains(&value) {
        return host(vm, "Ljava/lang/Long;", HostState::Slot(V::I64(value)));
    }
    let idx = (value + 128) as usize;
    if vm.long_cache[idx] != 0 {
        return V::Ref(vm.long_cache[idx]);
    }
    let v = host(vm, "Ljava/lang/Long;", HostState::Slot(V::I64(value)));
    if let V::Ref(h) = v {
        vm.long_cache[idx] = h;
    }
    v
}

/// Extract the primitive slot of a boxed primitive host object
/// (Integer/Boolean/Long/…). Returns None for anything else — callers
/// treat that as "not a boxed value" and keep the original.
pub(crate) fn unbox_slot(vm: &Vm, v: V) -> Option<V> {
    if let V::Ref(h) = v {
        if let Some(Obj::Host {
            state: HostState::Slot(inner),
            ..
        }) = vm.heap.get(h)
        {
            return Some(*inner);
        }
    }
    None
}

pub(crate) fn boxed_integer(vm: &mut Vm, value: i32) -> V {
    // Cache range extended past the JVM minimum (-128..=127) to 1024:
    // small-value boxing dominates UI dimension/index math, identity
    // stays consistent (handles are rooted for the VM lifetime), and
    // with the GC-starvation architecture (see compat.md) allocation
    // rate is the only memory lever the runtime controls.
    if (-128..=1024).contains(&value) {
        let idx = (value + 128) as usize;
        if vm.int_cache[idx] != 0 {
            return V::Ref(vm.int_cache[idx]);
        }
        let v = host(vm, "Ljava/lang/Integer;", HostState::Slot(V::I32(value)));
        if let V::Ref(h) = v {
            vm.int_cache[idx] = h;
        }
        v
    } else if let Some(&h) = vm.int_intern.get(&value) {
        V::Ref(h)
    } else {
        let v = host(vm, "Ljava/lang/Integer;", HostState::Slot(V::I32(value)));
        if let V::Ref(h) = v {
            vm.int_intern.insert(value, h);
        }
        v
    }
}

/// Identity-stable framework singleton: reflective callers compare
/// these across calls (`ActivityThread.currentActivityThread()`).
pub(crate) fn fw_singleton(vm: &mut Vm, desc: &str) -> V {
    if let Some(&h) = vm.fw_singletons.get(desc) {
        return V::Ref(h);
    }
    let v = host(vm, desc, HostState::Empty);
    if let V::Ref(h) = v {
        vm.fw_singletons.insert(desc.to_string(), h);
    }
    v
}

pub(crate) const UNICODE_BLOCK_CLASS: &str = "Ljava/lang/Character$UnicodeBlock;";

pub(crate) static ANDROID15_BLOCKS: &[(u32, Option<&str>)] = &[
    (0x0000, Some("BASIC_LATIN")),
    (0x0080, Some("LATIN_1_SUPPLEMENT")),
    (0x0100, Some("LATIN_EXTENDED_A")),
    (0x0180, Some("LATIN_EXTENDED_B")),
    (0x0250, Some("IPA_EXTENSIONS")),
    (0x02B0, Some("SPACING_MODIFIER_LETTERS")),
    (0x0300, Some("COMBINING_DIACRITICAL_MARKS")),
    (0x0370, Some("GREEK")),
    (0x0400, Some("CYRILLIC")),
    (0x0500, Some("CYRILLIC_SUPPLEMENTARY")),
    (0x0530, Some("ARMENIAN")),
    (0x0590, Some("HEBREW")),
    (0x0600, Some("ARABIC")),
    (0x0700, Some("SYRIAC")),
    (0x0750, Some("ARABIC_SUPPLEMENT")),
    (0x0780, Some("THAANA")),
    (0x07C0, Some("NKO")),
    (0x0800, Some("SAMARITAN")),
    (0x0840, Some("MANDAIC")),
    (0x0860, Some("SYRIAC_SUPPLEMENT")),
    (0x0870, None),
    (0x08A0, Some("ARABIC_EXTENDED_A")),
    (0x0900, Some("DEVANAGARI")),
    (0x0980, Some("BENGALI")),
    (0x0A00, Some("GURMUKHI")),
    (0x0A80, Some("GUJARATI")),
    (0x0B00, Some("ORIYA")),
    (0x0B80, Some("TAMIL")),
    (0x0C00, Some("TELUGU")),
    (0x0C80, Some("KANNADA")),
    (0x0D00, Some("MALAYALAM")),
    (0x0D80, Some("SINHALA")),
    (0x0E00, Some("THAI")),
    (0x0E80, Some("LAO")),
    (0x0F00, Some("TIBETAN")),
    (0x1000, Some("MYANMAR")),
    (0x10A0, Some("GEORGIAN")),
    (0x1100, Some("HANGUL_JAMO")),
    (0x1200, Some("ETHIOPIC")),
    (0x1380, Some("ETHIOPIC_SUPPLEMENT")),
    (0x13A0, Some("CHEROKEE")),
    (0x1400, Some("UNIFIED_CANADIAN_ABORIGINAL_SYLLABICS")),
    (0x1680, Some("OGHAM")),
    (0x16A0, Some("RUNIC")),
    (0x1700, Some("TAGALOG")),
    (0x1720, Some("HANUNOO")),
    (0x1740, Some("BUHID")),
    (0x1760, Some("TAGBANWA")),
    (0x1780, Some("KHMER")),
    (0x1800, Some("MONGOLIAN")),
    (0x18B0, Some("UNIFIED_CANADIAN_ABORIGINAL_SYLLABICS_EXTENDED")),
    (0x1900, Some("LIMBU")),
    (0x1950, Some("TAI_LE")),
    (0x1980, Some("NEW_TAI_LUE")),
    (0x19E0, Some("KHMER_SYMBOLS")),
    (0x1A00, Some("BUGINESE")),
    (0x1A20, Some("TAI_THAM")),
    (0x1AB0, Some("COMBINING_DIACRITICAL_MARKS_EXTENDED")),
    (0x1B00, Some("BALINESE")),
    (0x1B80, Some("SUNDANESE")),
    (0x1BC0, Some("BATAK")),
    (0x1C00, Some("LEPCHA")),
    (0x1C50, Some("OL_CHIKI")),
    (0x1C80, Some("CYRILLIC_EXTENDED_C")),
    (0x1C90, Some("GEORGIAN_EXTENDED")),
    (0x1CC0, Some("SUNDANESE_SUPPLEMENT")),
    (0x1CD0, Some("VEDIC_EXTENSIONS")),
    (0x1D00, Some("PHONETIC_EXTENSIONS")),
    (0x1D80, Some("PHONETIC_EXTENSIONS_SUPPLEMENT")),
    (0x1DC0, Some("COMBINING_DIACRITICAL_MARKS_SUPPLEMENT")),
    (0x1E00, Some("LATIN_EXTENDED_ADDITIONAL")),
    (0x1F00, Some("GREEK_EXTENDED")),
    (0x2000, Some("GENERAL_PUNCTUATION")),
    (0x2070, Some("SUPERSCRIPTS_AND_SUBSCRIPTS")),
    (0x20A0, Some("CURRENCY_SYMBOLS")),
    (0x20D0, Some("COMBINING_MARKS_FOR_SYMBOLS")),
    (0x2100, Some("LETTERLIKE_SYMBOLS")),
    (0x2150, Some("NUMBER_FORMS")),
    (0x2190, Some("ARROWS")),
    (0x2200, Some("MATHEMATICAL_OPERATORS")),
    (0x2300, Some("MISCELLANEOUS_TECHNICAL")),
    (0x2400, Some("CONTROL_PICTURES")),
    (0x2440, Some("OPTICAL_CHARACTER_RECOGNITION")),
    (0x2460, Some("ENCLOSED_ALPHANUMERICS")),
    (0x2500, Some("BOX_DRAWING")),
    (0x2580, Some("BLOCK_ELEMENTS")),
    (0x25A0, Some("GEOMETRIC_SHAPES")),
    (0x2600, Some("MISCELLANEOUS_SYMBOLS")),
    (0x2700, Some("DINGBATS")),
    (0x27C0, Some("MISCELLANEOUS_MATHEMATICAL_SYMBOLS_A")),
    (0x27F0, Some("SUPPLEMENTAL_ARROWS_A")),
    (0x2800, Some("BRAILLE_PATTERNS")),
    (0x2900, Some("SUPPLEMENTAL_ARROWS_B")),
    (0x2980, Some("MISCELLANEOUS_MATHEMATICAL_SYMBOLS_B")),
    (0x2A00, Some("SUPPLEMENTAL_MATHEMATICAL_OPERATORS")),
    (0x2B00, Some("MISCELLANEOUS_SYMBOLS_AND_ARROWS")),
    (0x2C00, Some("GLAGOLITIC")),
    (0x2C60, Some("LATIN_EXTENDED_C")),
    (0x2C80, Some("COPTIC")),
    (0x2D00, Some("GEORGIAN_SUPPLEMENT")),
    (0x2D30, Some("TIFINAGH")),
    (0x2D80, Some("ETHIOPIC_EXTENDED")),
    (0x2DE0, Some("CYRILLIC_EXTENDED_A")),
    (0x2E00, Some("SUPPLEMENTAL_PUNCTUATION")),
    (0x2E80, Some("CJK_RADICALS_SUPPLEMENT")),
    (0x2F00, Some("KANGXI_RADICALS")),
    (0x2FE0, None),
    (0x2FF0, Some("IDEOGRAPHIC_DESCRIPTION_CHARACTERS")),
    (0x3000, Some("CJK_SYMBOLS_AND_PUNCTUATION")),
    (0x3040, Some("HIRAGANA")),
    (0x30A0, Some("KATAKANA")),
    (0x3100, Some("BOPOMOFO")),
    (0x3130, Some("HANGUL_COMPATIBILITY_JAMO")),
    (0x3190, Some("KANBUN")),
    (0x31A0, Some("BOPOMOFO_EXTENDED")),
    (0x31C0, Some("CJK_STROKES")),
    (0x31F0, Some("KATAKANA_PHONETIC_EXTENSIONS")),
    (0x3200, Some("ENCLOSED_CJK_LETTERS_AND_MONTHS")),
    (0x3300, Some("CJK_COMPATIBILITY")),
    (0x3400, Some("CJK_UNIFIED_IDEOGRAPHS_EXTENSION_A")),
    (0x4DC0, Some("YIJING_HEXAGRAM_SYMBOLS")),
    (0x4E00, Some("CJK_UNIFIED_IDEOGRAPHS")),
    (0xA000, Some("YI_SYLLABLES")),
    (0xA490, Some("YI_RADICALS")),
    (0xA4D0, Some("LISU")),
    (0xA500, Some("VAI")),
    (0xA640, Some("CYRILLIC_EXTENDED_B")),
    (0xA6A0, Some("BAMUM")),
    (0xA700, Some("MODIFIER_TONE_LETTERS")),
    (0xA720, Some("LATIN_EXTENDED_D")),
    (0xA800, Some("SYLOTI_NAGRI")),
    (0xA830, Some("COMMON_INDIC_NUMBER_FORMS")),
    (0xA840, Some("PHAGS_PA")),
    (0xA880, Some("SAURASHTRA")),
    (0xA8E0, Some("DEVANAGARI_EXTENDED")),
    (0xA900, Some("KAYAH_LI")),
    (0xA930, Some("REJANG")),
    (0xA960, Some("HANGUL_JAMO_EXTENDED_A")),
    (0xA980, Some("JAVANESE")),
    (0xA9E0, Some("MYANMAR_EXTENDED_B")),
    (0xAA00, Some("CHAM")),
    (0xAA60, Some("MYANMAR_EXTENDED_A")),
    (0xAA80, Some("TAI_VIET")),
    (0xAAE0, Some("MEETEI_MAYEK_EXTENSIONS")),
    (0xAB00, Some("ETHIOPIC_EXTENDED_A")),
    (0xAB30, Some("LATIN_EXTENDED_E")),
    (0xAB70, Some("CHEROKEE_SUPPLEMENT")),
    (0xABC0, Some("MEETEI_MAYEK")),
    (0xAC00, Some("HANGUL_SYLLABLES")),
    (0xD7B0, Some("HANGUL_JAMO_EXTENDED_B")),
    (0xD800, Some("HIGH_SURROGATES")),
    (0xDB80, Some("HIGH_PRIVATE_USE_SURROGATES")),
    (0xDC00, Some("LOW_SURROGATES")),
    (0xE000, Some("PRIVATE_USE_AREA")),
    (0xF900, Some("CJK_COMPATIBILITY_IDEOGRAPHS")),
    (0xFB00, Some("ALPHABETIC_PRESENTATION_FORMS")),
    (0xFB50, Some("ARABIC_PRESENTATION_FORMS_A")),
    (0xFE00, Some("VARIATION_SELECTORS")),
    (0xFE10, Some("VERTICAL_FORMS")),
    (0xFE20, Some("COMBINING_HALF_MARKS")),
    (0xFE30, Some("CJK_COMPATIBILITY_FORMS")),
    (0xFE50, Some("SMALL_FORM_VARIANTS")),
    (0xFE70, Some("ARABIC_PRESENTATION_FORMS_B")),
    (0xFF00, Some("HALFWIDTH_AND_FULLWIDTH_FORMS")),
    (0xFFF0, Some("SPECIALS")),
    (0x10000, Some("LINEAR_B_SYLLABARY")),
    (0x10080, Some("LINEAR_B_IDEOGRAMS")),
    (0x10100, Some("AEGEAN_NUMBERS")),
    (0x10140, Some("ANCIENT_GREEK_NUMBERS")),
    (0x10190, Some("ANCIENT_SYMBOLS")),
    (0x101D0, Some("PHAISTOS_DISC")),
    (0x10200, None),
    (0x10280, Some("LYCIAN")),
    (0x102A0, Some("CARIAN")),
    (0x102E0, Some("COPTIC_EPACT_NUMBERS")),
    (0x10300, Some("OLD_ITALIC")),
    (0x10330, Some("GOTHIC")),
    (0x10350, Some("OLD_PERMIC")),
    (0x10380, Some("UGARITIC")),
    (0x103A0, Some("OLD_PERSIAN")),
    (0x103E0, None),
    (0x10400, Some("DESERET")),
    (0x10450, Some("SHAVIAN")),
    (0x10480, Some("OSMANYA")),
    (0x104B0, Some("OSAGE")),
    (0x10500, Some("ELBASAN")),
    (0x10530, Some("CAUCASIAN_ALBANIAN")),
    (0x10570, None),
    (0x10600, Some("LINEAR_A")),
    (0x10780, None),
    (0x10800, Some("CYPRIOT_SYLLABARY")),
    (0x10840, Some("IMPERIAL_ARAMAIC")),
    (0x10860, Some("PALMYRENE")),
    (0x10880, Some("NABATAEAN")),
    (0x108B0, None),
    (0x108E0, Some("HATRAN")),
    (0x10900, Some("PHOENICIAN")),
    (0x10920, Some("LYDIAN")),
    (0x10940, None),
    (0x10980, Some("MEROITIC_HIEROGLYPHS")),
    (0x109A0, Some("MEROITIC_CURSIVE")),
    (0x10A00, Some("KHAROSHTHI")),
    (0x10A60, Some("OLD_SOUTH_ARABIAN")),
    (0x10A80, Some("OLD_NORTH_ARABIAN")),
    (0x10AA0, None),
    (0x10AC0, Some("MANICHAEAN")),
    (0x10B00, Some("AVESTAN")),
    (0x10B40, Some("INSCRIPTIONAL_PARTHIAN")),
    (0x10B60, Some("INSCRIPTIONAL_PAHLAVI")),
    (0x10B80, Some("PSALTER_PAHLAVI")),
    (0x10BB0, None),
    (0x10C00, Some("OLD_TURKIC")),
    (0x10C50, None),
    (0x10C80, Some("OLD_HUNGARIAN")),
    (0x10D00, Some("HANIFI_ROHINGYA")),
    (0x10D40, None),
    (0x10E60, Some("RUMI_NUMERAL_SYMBOLS")),
    (0x10E80, Some("YEZIDI")),
    (0x10EC0, None),
    (0x10F00, Some("OLD_SOGDIAN")),
    (0x10F30, Some("SOGDIAN")),
    (0x10F70, None),
    (0x10FB0, Some("CHORASMIAN")),
    (0x10FE0, Some("ELYMAIC")),
    (0x11000, Some("BRAHMI")),
    (0x11080, Some("KAITHI")),
    (0x110D0, Some("SORA_SOMPENG")),
    (0x11100, Some("CHAKMA")),
    (0x11150, Some("MAHAJANI")),
    (0x11180, Some("SHARADA")),
    (0x111E0, Some("SINHALA_ARCHAIC_NUMBERS")),
    (0x11200, Some("KHOJKI")),
    (0x11250, None),
    (0x11280, Some("MULTANI")),
    (0x112B0, Some("KHUDAWADI")),
    (0x11300, Some("GRANTHA")),
    (0x11380, None),
    (0x11400, Some("NEWA")),
    (0x11480, Some("TIRHUTA")),
    (0x114E0, None),
    (0x11580, Some("SIDDHAM")),
    (0x11600, Some("MODI")),
    (0x11660, Some("MONGOLIAN_SUPPLEMENT")),
    (0x11680, Some("TAKRI")),
    (0x116D0, None),
    (0x11700, Some("AHOM")),
    (0x11740, None),
    (0x11800, Some("DOGRA")),
    (0x11850, None),
    (0x118A0, Some("WARANG_CITI")),
    (0x11900, Some("DIVES_AKURU")),
    (0x11960, None),
    (0x119A0, Some("NANDINAGARI")),
    (0x11A00, Some("ZANABAZAR_SQUARE")),
    (0x11A50, Some("SOYOMBO")),
    (0x11AB0, None),
    (0x11AC0, Some("PAU_CIN_HAU")),
    (0x11B00, None),
    (0x11C00, Some("BHAIKSUKI")),
    (0x11C70, Some("MARCHEN")),
    (0x11CC0, None),
    (0x11D00, Some("MASARAM_GONDI")),
    (0x11D60, Some("GUNJALA_GONDI")),
    (0x11DB0, None),
    (0x11EE0, Some("MAKASAR")),
    (0x11F00, None),
    (0x11FB0, Some("LISU_SUPPLEMENT")),
    (0x11FC0, Some("TAMIL_SUPPLEMENT")),
    (0x12000, Some("CUNEIFORM")),
    (0x12400, Some("CUNEIFORM_NUMBERS_AND_PUNCTUATION")),
    (0x12480, Some("EARLY_DYNASTIC_CUNEIFORM")),
    (0x12550, None),
    (0x13000, Some("EGYPTIAN_HIEROGLYPHS")),
    (0x13430, Some("EGYPTIAN_HIEROGLYPH_FORMAT_CONTROLS")),
    (0x13440, None),
    (0x14400, Some("ANATOLIAN_HIEROGLYPHS")),
    (0x14680, None),
    (0x16800, Some("BAMUM_SUPPLEMENT")),
    (0x16A40, Some("MRO")),
    (0x16A70, None),
    (0x16AD0, Some("BASSA_VAH")),
    (0x16B00, Some("PAHAWH_HMONG")),
    (0x16B90, None),
    (0x16E40, Some("MEDEFAIDRIN")),
    (0x16EA0, None),
    (0x16F00, Some("MIAO")),
    (0x16FA0, None),
    (0x16FE0, Some("IDEOGRAPHIC_SYMBOLS_AND_PUNCTUATION")),
    (0x17000, Some("TANGUT")),
    (0x18800, Some("TANGUT_COMPONENTS")),
    (0x18B00, Some("KHITAN_SMALL_SCRIPT")),
    (0x18D00, Some("TANGUT_SUPPLEMENT")),
    (0x18D90, None),
    (0x1B000, Some("KANA_SUPPLEMENT")),
    (0x1B100, Some("KANA_EXTENDED_A")),
    (0x1B130, Some("SMALL_KANA_EXTENSION")),
    (0x1B170, Some("NUSHU")),
    (0x1B300, None),
    (0x1BC00, Some("DUPLOYAN")),
    (0x1BCA0, Some("SHORTHAND_FORMAT_CONTROLS")),
    (0x1BCB0, None),
    (0x1D000, Some("BYZANTINE_MUSICAL_SYMBOLS")),
    (0x1D100, Some("MUSICAL_SYMBOLS")),
    (0x1D200, Some("ANCIENT_GREEK_MUSICAL_NOTATION")),
    (0x1D250, None),
    (0x1D2E0, Some("MAYAN_NUMERALS")),
    (0x1D300, Some("TAI_XUAN_JING_SYMBOLS")),
    (0x1D360, Some("COUNTING_ROD_NUMERALS")),
    (0x1D380, None),
    (0x1D400, Some("MATHEMATICAL_ALPHANUMERIC_SYMBOLS")),
    (0x1D800, Some("SUTTON_SIGNWRITING")),
    (0x1DAB0, None),
    (0x1E000, Some("GLAGOLITIC_SUPPLEMENT")),
    (0x1E030, None),
    (0x1E100, Some("NYIAKENG_PUACHUE_HMONG")),
    (0x1E150, None),
    (0x1E2C0, Some("WANCHO")),
    (0x1E300, None),
    (0x1E800, Some("MENDE_KIKAKUI")),
    (0x1E8E0, None),
    (0x1E900, Some("ADLAM")),
    (0x1E960, None),
    (0x1EC70, Some("INDIC_SIYAQ_NUMBERS")),
    (0x1ECC0, None),
    (0x1ED00, Some("OTTOMAN_SIYAQ_NUMBERS")),
    (0x1ED50, None),
    (0x1EE00, Some("ARABIC_MATHEMATICAL_ALPHABETIC_SYMBOLS")),
    (0x1EF00, None),
    (0x1F000, Some("MAHJONG_TILES")),
    (0x1F030, Some("DOMINO_TILES")),
    (0x1F0A0, Some("PLAYING_CARDS")),
    (0x1F100, Some("ENCLOSED_ALPHANUMERIC_SUPPLEMENT")),
    (0x1F200, Some("ENCLOSED_IDEOGRAPHIC_SUPPLEMENT")),
    (0x1F300, Some("MISCELLANEOUS_SYMBOLS_AND_PICTOGRAPHS")),
    (0x1F600, Some("EMOTICONS")),
    (0x1F650, Some("ORNAMENTAL_DINGBATS")),
    (0x1F680, Some("TRANSPORT_AND_MAP_SYMBOLS")),
    (0x1F700, Some("ALCHEMICAL_SYMBOLS")),
    (0x1F780, Some("GEOMETRIC_SHAPES_EXTENDED")),
    (0x1F800, Some("SUPPLEMENTAL_ARROWS_C")),
    (0x1F900, Some("SUPPLEMENTAL_SYMBOLS_AND_PICTOGRAPHS")),
    (0x1FA00, Some("CHESS_SYMBOLS")),
    (0x1FA70, Some("SYMBOLS_AND_PICTOGRAPHS_EXTENDED_A")),
    (0x1FB00, Some("SYMBOLS_FOR_LEGACY_COMPUTING")),
    (0x1FC00, None),
    (0x20000, Some("CJK_UNIFIED_IDEOGRAPHS_EXTENSION_B")),
    (0x2A6E0, None),
    (0x2A700, Some("CJK_UNIFIED_IDEOGRAPHS_EXTENSION_C")),
    (0x2B740, Some("CJK_UNIFIED_IDEOGRAPHS_EXTENSION_D")),
    (0x2B820, Some("CJK_UNIFIED_IDEOGRAPHS_EXTENSION_E")),
    (0x2CEB0, Some("CJK_UNIFIED_IDEOGRAPHS_EXTENSION_F")),
    (0x2EBF0, None),
    (0x2F800, Some("CJK_COMPATIBILITY_IDEOGRAPHS_SUPPLEMENT")),
    (0x2FA20, None),
    (0x30000, Some("CJK_UNIFIED_IDEOGRAPHS_EXTENSION_G")),
    (0x31350, None),
    (0xE0000, Some("TAGS")),
    (0xE0080, None),
    (0xE0100, Some("VARIATION_SELECTORS_SUPPLEMENT")),
    (0xE01F0, None),
    (0xF0000, Some("SUPPLEMENTARY_PRIVATE_USE_AREA_A")),
    (0x100000, Some("SUPPLEMENTARY_PRIVATE_USE_AREA_B")),
];

/// Android 15 `Character.UnicodeBlock` name containing `cp`, or None
/// when the code point is outside every defined Unicode block. The table
/// intentionally mirrors API 35 rather than latest Unicode: newer Unicode
/// versions re-divide ranges such as Tangut Supplement and fill formerly
/// unassigned gaps, which breaks identity comparisons against the API-35
/// constants guests are running against.
pub(crate) fn unicode_block_name_for_cp(cp: u32) -> Option<&'static str> {
    let idx = ANDROID15_BLOCKS.partition_point(|(start, _)| *start <= cp);
    ANDROID15_BLOCKS.get(idx.checked_sub(1)?)?.1
}

/// Identity-stable UnicodeBlock singleton. Static constants and every
/// `of` result must compare by identity because `Subset.equals` is the
/// inherited object identity operation.
pub(crate) fn unicode_block_obj(vm: &mut Vm, name: &str) -> V {
    let key = format!("{UNICODE_BLOCK_CLASS}:{name}");
    if let Some(&h) = vm.fw_singletons.get(&key) {
        return V::Ref(h);
    }
    let v = host(
        vm,
        UNICODE_BLOCK_CLASS,
        HostState::StrBuf(name.to_string()),
    );
    if let V::Ref(h) = v {
        vm.fw_singletons.insert(key, h);
    }
    v
}

pub(crate) fn host(vm: &mut Vm, desc: &str, state: HostState) -> V {
    V::Ref(vm.alloc_host(desc, state))
}

/// Distinct per-object thread ids. Compose's snapshot thread-local
/// machinery keys per-thread slots by `Thread.currentThread().getId()`
/// (through `currentThreadId()`); the constant-1 id collapsed every
/// logical thread into one slot, so snapshot read-observer registrations
/// were clobbered whenever logical threads interleaved — a candidate
/// root of the compose composition starvation (compat.md cont.452).
pub(crate) fn thread_tid(vm: &mut Vm, obj: u32) -> i64 {
    if obj == 0 {
        return 0;
    }
    if let Some(V::I64(t)) = pseudo_get(vm, obj, P_THREAD_TID) {
        return t;
    }
    let t = if obj == vm.main_thread_h {
        1
    } else {
        let t = vm.next_tid;
        vm.next_tid += 1;
        t
    };
    pseudo_set(vm, obj, P_THREAD_TID, V::I64(t));
    t
}

/// The one main-thread object — androidx checks
/// `Looper.getMainLooper().getThread() == Thread.currentThread()` by
/// identity, so both must return the same handle.
pub(crate) fn main_thread(vm: &mut Vm) -> V {
    if vm.main_thread_h == 0 {
        let V::Ref(h) = host(vm, "Ljava/lang/Thread;", HostState::StrBuf("main".into())) else {
            unreachable!()
        };
        vm.main_thread_h = h;
    }
    V::Ref(vm.main_thread_h)
}

/// The one main looper — androidx compares
/// `Looper.myLooper() == hostHandler.getLooper()` by identity, so every
/// source must hand back the same handle.
pub(crate) fn main_looper(vm: &mut Vm) -> V {
    if vm.main_looper_h == 0 {
        let V::Ref(h) = host(vm, "Landroid/os/Looper;", HostState::Empty) else {
            unreachable!()
        };
        vm.main_looper_h = h;
    }
    V::Ref(vm.main_looper_h)
}

/// A background thread handle — distinct from `main_thread` so
/// `assertNotMainThread`-style checks pass inside executor work.
pub(crate) fn worker_thread(vm: &mut Vm) -> V {
    if vm.worker_thread_h == 0 {
        let V::Ref(h) = host(vm, "Ljava/lang/Thread;", HostState::StrBuf("worker".into())) else {
            unreachable!()
        };
        vm.worker_thread_h = h;
    }
    V::Ref(vm.worker_thread_h)
}

/// Run a `Runnable` on the virtual worker thread — executor jobs
/// (Room, WorkManager, kotlinx dispatchers) assert they are NOT on
/// the main thread, so `Thread.currentThread()` must differ while
/// they execute. Nested calls restore the previous context.
/// A queued `Message` isn't a `Runnable` — `drain_runnables` must
/// deliver it to its target `Handler` (callback → `handleMessage`)
/// rather than call `run()` on it.
fn dispatch_message(
    vm: &mut Vm,
    msg: u32,
) -> std::result::Result<Option<V>, ovelo_error::OveloError> {
    if let Some(V::Ref(h)) = pseudo_get(vm, msg, P_MSG_CALLBACK) {
        if h != 0 {
            return vm.call_virtual(h, "run", &[]);
        }
    }
    if let Some(V::Ref(h)) = pseudo_get(vm, msg, P_MSG_TARGET) {
        if h != 0 {
            if let Some(V::Ref(cbh)) = pseudo_get(vm, h, P_HANDLER_CB) {
                if cbh != 0 {
                    // Handler.Callback.handleMessage returning false means
                    // "not handled" — the Handler's own handleMessage must
                    // still see the message.
                    match vm.call_virtual(cbh, "handleMessage", &[V::Ref(msg)]) {
                        Ok(Some(v)) if i32v(v) != 0 => return Ok(Some(v)),
                        Err(e) => return Err(e),
                        _ => {}
                    }
                }
            }
            // Host Handler with no callback: `call_virtual` resolves a
            // dex override if present, else falls back to the builtin
            // `handler_call` arm which no-ops cleanly.
            return vm.call_virtual(h, "handleMessage", &[V::Ref(msg)]);
        }
    }
    Ok(None)
}

/// `true` when `h` is a host `Message` needing `dispatch_message`.
fn is_message(vm: &Vm, h: u32) -> bool {
    matches!(
        vm.heap.get(h),
        Some(Obj::Host { desc, .. }) if desc == "Landroid/os/Message;"
    )
}

/// Run a queued task body: `run()` when the object defines it in dex,
/// else `call()` — Callable-only tasks (RxJava `ScheduledDirectTask`)
/// have no `run`, and the builtin `Runnable` fallback would sink the
/// call into a silent no-op, dropping the real work.
pub(crate) fn complete_host_future(vm: &mut Vm, future: u32, value: V) {
    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(future) {
        *state = HostState::Slot(value);
    }
    pseudo_set(vm, future, P_FUTURE_DONE, V::I32(1));
    let listeners = pseudo_get(vm, future, P_FUTURE_LISTENERS)
        .and_then(|v| if let V::Ref(h) = v { Some(h) } else { None })
        .and_then(|h| match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) => Some(items.clone()),
            _ => None,
        })
        .unwrap_or_default();
    for listener in listeners {
        if let V::Ref(l) = listener {
            let _ = vm.call_virtual_rt(l, "run", &[]);
        }
    }
}

fn future_task_run(vm: &mut Vm, r: u32) -> std::result::Result<Option<V>, ovelo_error::OveloError> {
    if matches!(pseudo_get(vm, r, P_FUTURE_DONE), Some(V::I32(1)))
        || matches!(pseudo_get(vm, r, P_FT_CANCELLED), Some(V::I32(1)))
    {
        return Ok(None);
    }
    let task = pseudo_get(vm, r, P_FT_TASK).unwrap_or(V::Ref(0));
    let callable = matches!(pseudo_get(vm, r, P_FT_CALLABLE), Some(V::I32(1)));
    let result = if callable {
        match task {
            V::Ref(t) if t != 0 => vm.call_virtual(t, "call", &[])?,
            _ => None,
        }
    } else {
        if let V::Ref(t) = task {
            if t != 0 {
                vm.call_virtual(t, "run", &[])?;
            }
        }
        Some(pseudo_get(vm, r, P_FT_DEFAULT).unwrap_or(V::Ref(0)))
    };
    pseudo_set(
        vm,
        r,
        P_FT_RESULT,
        result.unwrap_or(pseudo_get(vm, r, P_FT_DEFAULT).unwrap_or(V::Ref(0))),
    );
    pseudo_set(vm, r, P_FUTURE_DONE, V::I32(1));
    let _ = vm.call_virtual(r, "done", &[])?;
    Ok(None)
}

fn restore_fragment_special_effect_alpha(vm: &mut Vm, operation: u32) {
    let opdesc = "Landroidx/fragment/app/SpecialEffectsController$Operation;";
    let smdesc = "Landroidx/fragment/app/SpecialEffectsController$FragmentStateManagerOperation;";
    let fragment = match vm
        .get_object_field(operation, smdesc, "fragment")
        .or_else(|| vm.get_object_field(operation, opdesc, "fragment"))
        .or_else(|| {
            vm.get_object_field_typed(operation, opdesc, "Landroidx/fragment/app/Fragment;")
        }) {
        Some(V::Ref(fragment)) if fragment != 0 => fragment,
        _ => return,
    };
    let view = match vm
        .get_object_field(fragment, "Landroidx/fragment/app/Fragment;", "mView")
        .or_else(|| {
            vm.get_object_field_typed(
                fragment,
                "Landroidx/fragment/app/Fragment;",
                "Landroid/view/View;",
            )
        }) {
        Some(V::Ref(view)) if view != 0 => view,
        _ => return,
    };
    // FragmentStateManager records the post-creation alpha and then hides
    // entering fragment views by setting alpha to 0. SpecialEffectsController
    // normally restores the recorded alpha from Operation.onStart. The
    // runtime's deferred completion path bypasses the unfinished animation
    // machinery, so perform that restoration explicitly before completing.
    let alpha = vm
        .call_virtual(fragment, "getPostOnViewCreatedAlpha", &[])
        .ok()
        .flatten()
        .map(|v| match v {
            V::F32(f) => f,
            V::I32(bits) => f32::from_bits(bits as u32),
            V::F64(f) => f as f32,
            _ => 1.0,
        })
        .unwrap_or(1.0);
    let _ = vm.call_virtual(view, "setAlpha", &[V::F32(alpha)]);
}

fn rt_out<T>(vm: &mut Vm, r: Rt<T>) -> std::result::Result<T, ovelo_error::OveloError> {
    r.map_err(|e| match e {
        crate::E::Vm(v) => v,
        crate::E::Throw(t) => {
            let d = vm.describe_throw(t);
            crate::errd("dexrt.exception.uncaught", d)
        }
    })
}

fn dispatch_task(vm: &mut Vm, r: u32) -> std::result::Result<Option<V>, ovelo_error::OveloError> {
    if let Some(V::Ref(service)) = pseudo_get(vm, r, P_SERVICE_DESTROY) {
        // A start/rebind that wins the main-queue race removes the pending
        // entry; the already queued teardown envelope then becomes a no-op,
        // matching ActivityManager's service-state arbitration.
        if let Some(pos) = vm.pending_destroy.iter().position(|h| *h == service) {
            vm.pending_destroy.remove(pos);
            vm.services.retain(|_, live| *live != service);
            let out = vm.call_virtual_rt(service, "onDestroy", &[]);
            rt_out(vm, out)?;
        }
        return Ok(None);
    }
    if let Some(V::Ref(task)) = pseudo_get(vm, r, P_ASYNC_PROGRESS_TASK) {
        let params = pseudo_get(vm, r, P_ASYNC_PARAMS).unwrap_or(V::Ref(0));
        let out = vm.call_virtual_rt(task, "onProgressUpdate", &[params]);
        rt_out(vm, out)?;
        return Ok(None);
    }
    if let Some(V::Ref(task)) = pseudo_get(vm, r, P_ASYNC_TASK) {
        if let Some(result) = pseudo_get(vm, r, P_ASYNC_RESULT) {
            if crate::jdk::android::async_task_cancelled(vm, task) {
                let out = crate::jdk::android::call_async_task_cancelled(vm, task, result);
                rt_out(vm, out)?;
            } else {
                let out = vm.call_virtual_rt(task, "onPostExecute", &[result]);
                rt_out(vm, out)?;
            }
            return Ok(None);
        }
        if crate::jdk::android::async_task_cancelled(vm, task) {
            let done = vm.alloc_host("Ljava/lang/Runnable;", HostState::Empty);
            pseudo_set(vm, done, P_ASYNC_TASK, V::Ref(task));
            pseudo_set(vm, done, P_ASYNC_RESULT, V::Ref(0));
            vm.enqueue_runnable(done, true);
            return Ok(None);
        }
        let params = pseudo_get(vm, r, P_ASYNC_PARAMS).unwrap_or(V::Ref(0));
        let out = vm.call_virtual_rt(task, "doInBackground", &[params]);
        if let Some(result) = rt_out(vm, out)? {
            let done = vm.alloc_host("Ljava/lang/Runnable;", HostState::Empty);
            pseudo_set(vm, done, P_ASYNC_TASK, V::Ref(task));
            pseudo_set(vm, done, P_ASYNC_RESULT, result);
            vm.enqueue_runnable(done, true);
        }
        return Ok(None);
    }
    if let Some(V::Ref(operation)) = pseudo_get(vm, r, P_DEFER_COMPLETE_OP) {
        if let Some(V::Ref(controller)) = pseudo_get(vm, r, P_DEFER_COMPLETE_CONTROLLER) {
            view::prepare_special_effect_operation(vm, controller, operation);
        }
        restore_fragment_special_effect_alpha(vm, operation);
        let complete_name = if vm.has_dex_virtual(operation, "complete$fragment_release", &[]) {
            "complete$fragment_release"
        } else {
            "complete$fragment"
        };
        let out = vm.call_exact_direct(
            operation,
            "Landroidx/fragment/app/SpecialEffectsController$FragmentStateManagerOperation;",
            complete_name,
            "()V",
            &[],
        );
        // Completion is what releases FragmentStateManager's re-entry
        // cap; the entering fragment often creates its view inside that
        // call. Container state/alpha therefore has to be applied again
        // after completion, not only before it.
        if let Some(V::Ref(controller)) = pseudo_get(vm, r, P_DEFER_COMPLETE_CONTROLLER) {
            view::prepare_special_effect_operation(vm, controller, operation);
        }
        restore_fragment_special_effect_alpha(vm, operation);
        if crate::dbg_flag("OVELO_FRAGDBG") {
            let fragment = match vm.get_object_field(
                operation,
                "Landroidx/fragment/app/SpecialEffectsController$FragmentStateManagerOperation;",
                "fragment",
            ) {
                Some(V::Ref(fragment)) => fragment,
                _ => 0,
            };
            let state = if fragment != 0 {
                vm.get_object_field(fragment, "Landroidx/fragment/app/Fragment;", "mState")
                    .map(|v| i64v(v) as i32)
                    .unwrap_or(-1)
            } else {
                -1
            };
            let transitioning = if fragment != 0 {
                vm.get_object_field(
                    fragment,
                    "Landroidx/fragment/app/Fragment;",
                    "mTransitioning",
                )
                .map(i64v)
                .unwrap_or(-1)
            } else {
                -1
            };
            let max_state = if fragment != 0 {
                match vm.get_object_field(fragment, "Landroidx/fragment/app/Fragment;", "mMaxState")
                {
                    Some(V::Ref(max)) if max != 0 => vm
                        .call_virtual(max, "toString", &[])
                        .ok()
                        .flatten()
                        .and_then(|v| sv(vm, v))
                        .unwrap_or_else(|| format!("h{max}")),
                    other => format!("{other:?}"),
                }
            } else {
                "?".into()
            };
            eprintln!(
                "[fragdbg] deferred complete h{operation}: {out:?} fragment h{fragment} state={state} transitioning={transitioning} max={max_state}"
            );
        }
        out?;
        return Ok(None);
    }
    if view::is_animator_task(vm, r) {
        return view::animator_task_run(vm, r);
    }
    if pseudo_get(vm, r, P_FT_TASK).is_some() {
        return future_task_run(vm, r);
    }
    if let Some(V::Ref(pi)) = pseudo_get(vm, r, P_ALARM_PI) {
        // Alarm fire: deliver the pending intent exactly like pi.send(),
        // then re-arm repeating alarms for their next interval.
        crate::jdk::android::fire_pending_intent(vm, pi);
        if let Some(iv) = pseudo_get(vm, r, P_ALARM_INTERVAL) {
            let interval = i64v(iv);
            if interval > 0 {
                vm.enqueue_runnable_delayed(r, true, interval);
            }
        }
        return Ok(None);
    }
    if let Some(V::Ref(task)) = pseudo_get(vm, r, P_SCHED_TASK) {
        // Scheduled-executor fire: the delay elapsed — hand the task to
        // its executor's real queue (single-thread serialization and
        // worker attribution apply there), then re-arm periodic tasks.
        let ex = match pseudo_get(vm, r, P_SCHED_EXEC) {
            Some(V::Ref(e)) => e,
            _ => 0,
        };
        if ex != 0 && task != 0 {
            collect::enqueue_executor_task_pub(vm, ex, task);
        }
        if let Some(pv) = pseudo_get(vm, r, P_SCHED_PERIOD) {
            let period = i64v(pv);
            if period > 0 {
                vm.enqueue_runnable_delayed(r, false, period);
            }
        }
        return Ok(None);
    }
    if let Some(V::Ref(cb)) = pseudo_get(vm, r, P_NETCB_CALLBACK) {
        let network = pseudo_get(vm, r, P_NETCB_NETWORK).unwrap_or(V::Ref(0));
        let caps = pseudo_get(vm, r, P_NETCB_CAPS).unwrap_or(V::Ref(0));
        let _ = vm.call_virtual(cb, "onAvailable", &[network]);
        let _ = vm.call_virtual(cb, "onCapabilitiesChanged", &[network, caps]);
        // Real Android completes the initial callback state with
        // onBlockedStatusChanged — androidx.work's SharedNetworkCallback
        // refuses to dispatch ANY constraint state while isBlocked is
        // still null ("Not dispatching constraint state yet"), so the
        // 1000ms fallback synthesized ConstraintsNotMet and every
        // network-constrained work item churned in a cancel/reschedule
        // loop. The host is never metered/blocked: always false.
        let _ = vm.call_virtual(cb, "onBlockedStatusChanged", &[network, V::I32(0)]);
        return Ok(None);
    }
    if let Some(V::Ref(target)) = pseudo_get(vm, r, P_FUTURE_TARGET) {
        // z265: a pending wrapper can already be complete when get() ran
        // its task inline — running the target a second time would
        // double-fire the callable's side effects.
        let already_done = matches!(
            pseudo_get(vm, r, P_FUTURE),
            Some(V::Ref(f)) if matches!(pseudo_get(vm, f, P_FUTURE_DONE), Some(V::I32(1)))
        );
        if already_done {
            return Ok(None);
        }
        let callable = matches!(pseudo_get(vm, r, P_FUTURE_CALLABLE), Some(V::I32(1)));
        let result = if callable {
            vm.call_virtual(target, "call", &[])
        } else {
            vm.call_virtual(target, "run", &[]).map(|_| None)
        };
        if let Some(V::Ref(future)) = pseudo_get(vm, r, P_FUTURE) {
            let value = match &result {
                Ok(v) => v.unwrap_or(V::Ref(0)),
                Err(_) => V::Ref(0),
            };
            complete_host_future(vm, future, value);
        }
        result?;
        return Ok(None);
    }
    if let Some(ci) = vm.heap.class_of(r) {
        let has_run = vm
            .find_method_on_chain(ci, "run", 0, Some(&[]))
            .ok()
            .flatten()
            .is_some();
        if !has_run {
            let has_call = vm
                .find_method_on_chain(ci, "call", 0, Some(&[]))
                .ok()
                .flatten()
                .is_some();
            if has_call {
                return vm.call_virtual(r, "call", &[]);
            }
        }
    }
    vm.call_virtual(r, "run", &[])
}

/// Construct the real kotlinx-coroutines-android main dispatcher.
/// ServiceLoader metadata is not available to the guest runtime, so
/// `MainDispatcherLoader` otherwise falls into its missing-dispatcher
/// path. The APK does ship `HandlerContext`; instantiate it with the
/// runtime main handler and let its dex implementation provide the
/// coroutine-context behavior (`plus`/`fold`/`getKey`) that a host
/// placeholder cannot reproduce faithfully.
pub(crate) fn main_dispatcher(vm: &mut Vm) -> V {
    if vm.main_dispatcher_h != 0 {
        return V::Ref(vm.main_dispatcher_h);
    }
    let looper = main_looper(vm);
    let hh = vm.alloc_host("Landroid/os/Handler;", HostState::Empty);
    pseudo_set(vm, hh, P_HANDLER_LOOPER, looper);
    // invokeImmediately must be FALSE here: this is the base
    // Dispatchers.Main, which always posts — Main.immediate is a
    // separate object the dex side derives via getImmediate(). Minting
    // the base dispatcher with invokeImmediately=true makes every Main
    // dispatch inline-resume, a reentrancy regression that breaks K-9
    // onboarding navigation (compat.md cont.443: typing-verify exit 2,
    // stuck on the add-account screen). The keepassdx immediate-
    // resumption experiment (investigating.md cont.441-442) can opt in
    // with OVELO_MAIN_IMMEDIATE=1.
    let immediate = if crate::dbg_flag("OVELO_MAIN_IMMEDIATE") {
        1
    } else {
        0
    };
    // kotlinx-coroutines-android changed the public constructor across
    // versions: older releases expose (Handler, String, boolean) while
    // newer ones (R8-merged, coroutines 1.7+) only keep (Handler,
    // boolean). instantiate_with silently skips construction when no
    // overload matches the argument slot count — it still returns the
    // uninitialized object — so passing the wrong arity yields a
    // HandlerContext whose `immediate` field is null, and the first
    // `Dispatchers.Main.immediate + ctx` in app code NPEs inside the
    // Kotlin null-check intrinsic (felicity/jotdown white screens).
    // Pick the arity from the constructors the dex actually declares.
    let nparams = vm
        .ctor_list("Lkotlinx/coroutines/android/HandlerContext;")
        .iter()
        .map(|(_, p)| p.len())
        .max()
        .unwrap_or(0);
    let attempt = if nparams >= 3 {
        vm.instantiate_with(
            "Lkotlinx/coroutines/android/HandlerContext;",
            &[V::Ref(hh), V::Ref(0), V::I32(immediate)],
        )
    } else {
        vm.instantiate_with(
            "Lkotlinx/coroutines/android/HandlerContext;",
            &[V::Ref(hh), V::I32(immediate)],
        )
    };
    if crate::dbg_flag("OVELO_MAINDBG") {
        eprintln!("[maindbg] nparams={nparams} attempt={}", match &attempt { Ok(h) => format!("ok h={h}"), Err(e) => format!("err {e}") });
    }
    match attempt {
        Ok(h) => {
            vm.main_dispatcher_h = h;
            return V::Ref(h);
        }
        Err(e) => {
            if crate::dbg_flag("OVELO_STUBDBG") {
                eprintln!("[maindisp] HandlerContext failed: {e}");
            }
        }
    }
    let V::Ref(h) = host(
        vm,
        "Lkotlinx/coroutines/MainCoroutineDispatcher;",
        HostState::Empty,
    ) else {
        unreachable!()
    };
    vm.main_dispatcher_h = h;
    V::Ref(h)
}

#[allow(unsafe_code)]
pub(crate) fn run_on_worker(
    vm: &mut Vm,
    r: u32,
) -> std::result::Result<Option<V>, ovelo_error::OveloError> {
    // Reentrant activation of a mid-execution runnable must not create a
    // second coroutine (see worker_active): defer the repost a few
    // milliseconds — by then the running activation has completed or
    // parked, and the retry either dispatches fresh or resumes the parked
    // coroutine, matching Android's serialized run() ordering.
    if vm.worker_active.contains(&r) {
        let due = crate::jdk::now_ms() as u64 + 4;
        vm.delayed_runnables.push((r, false, due));
        return Ok(None);
    }
    vm.worker_active.insert(r);
    let out = run_on_worker_inner(vm, r);
    vm.worker_active.remove(&r);
    out
}

#[allow(unsafe_code)]
fn run_on_worker_inner(
    vm: &mut Vm,
    r: u32,
) -> std::result::Result<Option<V>, ovelo_error::OveloError> {
    let prev = vm.cur_thread;
    let prev_r = vm.cur_runnable;
    // Thread.start created a distinct guest Thread object for this
    // runnable. currentThread() must expose that object — kotlinx's
    // scheduler workers compare it with their own Worker identity and
    // LockSupport.unpark targets it. The shared worker placeholder is
    // only a fallback for executor runnables without a Thread owner.
    worker_thread(vm);
    vm.cur_thread = vm.runnable_thread.get(&r).copied().unwrap_or_else(|| {
        // Executor/dispatcher tasks have no Thread.start owner, but
        // code can capture Thread.currentThread() while the task runs
        // and later unpark exactly that object. A single-thread
        // executor reuses one long-lived worker identity across tasks
        // (ThreadLocal semantics); other dispatcher tasks get their
        // own worker object rather than aliasing the shared fallback.
        let owner = vm.runnable_executor.get(&r).copied();
        if let Some(t) = owner.and_then(|ex| vm.executor_thread.get(&ex).copied()) {
            vm.runnable_thread.insert(r, t);
            return t;
        }
        let V::Ref(t) = host(
            vm,
            "Ljava/lang/Thread;",
            HostState::StrBuf("worker-task".into()),
        ) else {
            unreachable!()
        };
        if let Some(ex) = owner {
            vm.executor_thread.insert(ex, t);
        }
        vm.runnable_thread.insert(r, t);
        t
    });
    vm.cur_runnable = r;
    if !vm.stable_worker_vm {
        let v = if is_message(vm, r) {
            dispatch_message(vm, r)
        } else {
            dispatch_task(vm, r)
        };
        vm.cur_thread = prev;
        vm.cur_runnable = prev_r;
        return v;
    }
    if !vm.worker_coroutines.contains_key(&r) {
        // The interpreter is recursive — a deep guest call chain
        // (measure/layout passes, initializer plumbing) nests host frames
        // kilobytes at a time, and the 1 MiB coroutine default overflows
        // long before the thread stack it replaced did. Virtual memory is
        // cheap; the pages commit only as the stack actually grows.
        let stack = crate::GcScanStack::new(64 * 1024 * 1024);
        vm.worker_stack_ranges.insert(r, stack.range());
        let co = crate::WorkerCoroutine::with_stack(stack, |yielder, (ptr, r)| {
            let vm = unsafe { &mut *ptr };
            vm.worker_yielders
                .insert(r, yielder as *const crate::WorkerYielder as usize);
            let out = if is_message(vm, r) {
                dispatch_message(vm, r)
            } else {
                dispatch_task(vm, r)
            };
            vm.worker_yielders.remove(&r);
            out
        });
        vm.worker_coroutines.insert(r, co);
    }
    let mut co = vm.worker_coroutines.remove(&r).expect("worker coroutine");
    vm.quantum_anchor = vm.total_steps;
    // Release the dispatcher's own vm_lock levels across the resume:
    // levels still held when the coroutine later suspends would be
    // unlocked by `without_vm_lock` along with the coroutine's own and
    // then RELOCKED on whichever thread next resumes it — the pthread
    // recursive mutex's ownership migrates away from this dispatcher's
    // host stack while its guards stay alive, and every guard drop from
    // then on EPERMs, leaking the recursion count to the 65535 EAGAIN
    // ceiling (cont.7860). With the dispatcher at zero levels here, the
    // suspend-time release covers exactly the coroutine's own levels,
    // which travel with it — migration stops leaking.
    let resumed = crate::jni::without_vm_lock(|| co.resume((vm as *mut Vm, r)));
    // The coroutine executed — invalidate its cached scan roots.
    *vm.worker_resume_gen.entry(r).or_insert(0) += 1;
    let v = match resumed {
        corosensei::CoroutineResult::Yield(()) => {
            let due = vm.sleep_until.get(&r).copied().unwrap_or(0);
            let now = crate::jdk::now_ms() as u64;
            if crate::dbg_flag("OVELO_SLEEPCENSUS") {
                eprintln!("[sleepcensus] h{r} dur={}ms at={}", due.saturating_sub(now), now);
            }
            if due <= now {
                // Quantum preemption passes `now` as its deadline: it is a
                // yield, not a timed sleep. Parking that continuation in
                // `coroutine_sleepers` makes it wait for the next drain pass
                // (the display tick), so a compute-bound worker receives only
                // one quantum per frame even when the queue is otherwise idle.
                // Requeue it as runnable work instead; the scheduler's
                // main/worker alternation still decides its next slot. Keep
                // the continuation ahead of duplicate posts of the same
                // object without jumping unrelated queued work.
                let at = vm
                    .pending_runnables
                    .iter()
                    .position(|(h, _)| *h == r)
                    .unwrap_or(vm.pending_runnables.len());
                vm.pending_runnables.insert(at, (r, false));
            } else {
                vm.coroutine_sleepers.insert(r, due);
            }
            vm.worker_coroutines.insert(r, co);
            Err(crate::err("ovelo.park@mod"))
        }
        corosensei::CoroutineResult::Return(out) => {
            vm.worker_stack_ranges.remove(&r);
            vm.worker_stack_sp.remove(&r);
            vm.worker_resume_gen.remove(&r);
            vm.worker_scan_cache.remove(&r);
            if let Some(waiting) = vm.worker_waiters.remove(&r) {
                for on_main in waiting {
                    vm.pending_runnables.push_back((r, on_main));
                }
            }
            out
        }
    };
    vm.cur_thread = prev;
    vm.cur_runnable = prev_r;
    v
}

/// Owning thread handle of an object's monitor (0 = free), and the
/// owner's recursion count. Real monitor semantics replace the
/// historical single-threaded no-op: under cooperative preemption a
/// quantum suspension or park inside a `synchronized` block interleaves
/// other threads into the critical section — kotlin's
/// SynchronizedLazyImpl double-check then double-initializes and the
/// corrupted lazy/state-machine state wedges deterministic boot chains
/// (AnkiDroid backend-init deadlock evidence chain, cont.1703+).
pub(crate) const P_MON_OWNER: u32 = u32::MAX - 6100;
pub(crate) const P_MON_COUNT: u32 = u32::MAX - 6101;

pub(crate) fn mon_owner(vm: &Vm, h: u32) -> i64 {
    match pseudo_get(vm, h, P_MON_OWNER) {
        Some(V::I64(x)) => x,
        Some(V::I32(x)) => x as i64,
        _ => 0,
    }
}

fn mon_count(vm: &Vm, h: u32) -> i64 {
    match pseudo_get(vm, h, P_MON_COUNT) {
        Some(V::I64(x)) => x,
        Some(V::I32(x)) => x as i64,
        _ => 0,
    }
}

pub(crate) fn mon_attribute_thread(vm: &mut Vm) {
    // Bootstrap execution (Application/Activity onCreate before any
    // Thread object exists) runs with cur_thread == 0 — that code IS
    // the main thread; pin the identity or its enters/exits never pair
    // (same trick as wait() and the unpark-permit fix).
    if vm.cur_thread == 0 {
        if let V::Ref(mh) = main_thread(vm) {
            vm.cur_thread = mh;
        }
    }
}

/// Lock-ownership identity for the current logical execution
/// (cont.7135). On device a blocked thread cannot run other work, so
/// java thread identity suffices for monitor/ReentrantLock ownership.
/// In ovelo a suspended worker task lets its worker run OTHER tasks —
/// and those tasks share the worker's thread identity through the
/// executor-thread cache, making foreign work appear as a reentrant
/// self-acquisition: mutual exclusion silently collapses wherever
/// tasks interleave (kotlin-reflect's LockBasedStorageManager family).
/// Keying ownership by the RUNNABLE — the logical execution — restores
/// exclusion: a nested task blocks exactly as another device's thread
/// would. Main-thread work is exempt: its drain interleaving is the
/// sequential-thread model, so it keeps thread keying — nested drained
/// slices must see the outer execution's locks as their own. The high
/// bit tags runnable keys so they never collide with thread handles.
pub(crate) fn exec_lock_key(vm: &mut Vm) -> i64 {
    mon_attribute_thread(vm);
    if vm.cur_runnable != 0 && vm.cur_thread != vm.main_thread_h {
        (1i64 << 40) | vm.cur_runnable as i64
    } else {
        vm.cur_thread as i64
    }
}

/// JVMS monitor-enter: acquire, re-enter if already owned, and
/// cooperatively block while another thread owns the monitor. Worker
/// coroutines suspend mid-instruction (resuming into the retry loop);
/// the main thread cannot park-unwind (its activation IS the drain
/// loop) so it interleaves drained work in short slices — exactly the
/// wait() pattern. Slice-based re-checking makes correctness
/// independent of wakeups, so no waiter registry is needed.
pub(crate) fn monitor_enter_blocking(vm: &mut Vm, h: u32) -> crate::Rt<()> {
    mon_attribute_thread(vm);
    let cur = vm.cur_thread;
    let key = exec_lock_key(vm);
    if cur == 0 {
        // cont.1951: census of unattributed monitor entry — if input or
        // frame dispatch paths run unattributed, every synchronized
        // block in their callees is a silent no-op (no mutual exclusion).
        if crate::hotflags().mondbg {
            eprintln!("[mondbg] unattributed monitor enter h{h}");
        }
        return Ok(());
    }
    loop {
        let owner = mon_owner(vm, h);
        if owner == 0 || owner == key {
            pseudo_set(vm, h, P_MON_OWNER, V::I64(key));
            pseudo_set(vm, h, P_MON_COUNT, V::I64(mon_count(vm, h) + 1));
            return Ok(());
        }
        if cur != vm.main_thread_h && suspend_worker_until(vm, now_ms().saturating_add(5) as u64) {
            continue;
        }
        match vm.park_drain_within(4) {
            Ok(()) => {}
            Err(crate::E::Vm(e)) if e.cause().starts_with("ovelo.park") => {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            Err(e) => return Err(e),
        }
    }
}

/// JVMS monitor-exit: drop one recursion level, releasing ownership at
/// zero. Mismatched exits (ownership lost through degraded shim paths)
/// degrade silently, matching the historical no-op leniency.
pub(crate) fn monitor_exit(vm: &mut Vm, h: u32) {
    mon_attribute_thread(vm);
    let cur = vm.cur_thread;
    let key = exec_lock_key(vm);
    if cur != 0 && mon_owner(vm, h) == key {
        let count = mon_count(vm, h);
        if count <= 1 {
            pseudo_set(vm, h, P_MON_OWNER, V::I64(0));
            pseudo_set(vm, h, P_MON_COUNT, V::I64(0));
        } else {
            pseudo_set(vm, h, P_MON_COUNT, V::I64(count - 1));
        }
    }
}

/// Release a held monitor for `Object.wait` and return the recursion
/// count to restore afterwards (0 when not held). wait() must release:
/// with real monitor semantics, holding the monitor through the wait
/// slices deadlocks every producer that needs the same monitor to
/// produce — the historical no-op monitors masked this by never
/// excluding anyone (the HandlerThread handshake family, cont.1476).
pub(crate) fn monitor_release_for_wait(vm: &mut Vm, h: u32) -> i64 {
    mon_attribute_thread(vm);
    let cur = vm.cur_thread;
    let key = exec_lock_key(vm);
    if cur != 0 && mon_owner(vm, h) == key {
        let count = mon_count(vm, h).max(1);
        pseudo_set(vm, h, P_MON_OWNER, V::I64(0));
        pseudo_set(vm, h, P_MON_COUNT, V::I64(0));
        return count;
    }
    0
}

/// Re-acquire after wait() and restore the recursion count.
pub(crate) fn monitor_reacquire_after_wait(vm: &mut Vm, h: u32, count: i64) -> crate::Rt<()> {
    monitor_enter_blocking(vm, h)?;
    pseudo_set(vm, h, P_MON_COUNT, V::I64(count));
    Ok(())
}

/// Suspend the currently executing worker coroutine until `due` (wall
/// clock milliseconds). Returns false outside a coroutine activation.
#[allow(unsafe_code)]
pub(crate) fn suspend_worker_until(vm: &mut Vm, due: u64) -> bool {
    if crate::dbg_flag("OVELO_SUSPENDDBG") {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n < 30 || n.is_multiple_of(200) {
            eprintln!("[suspenddbg] n={} due={}", n, due);
        }
    }
    let r = vm.cur_runnable;
    if r == 0 {
        #[cfg(test)]
        eprintln!("[susdiag] r=0 bail");
        return false;
    }
    let Some(yp) = vm.worker_yielders.get(&r).copied() else {
        #[cfg(test)]
        eprintln!("[susdiag] no yielder for h{r}");
        return false;
    };
    // Record the approximate stack pointer at the yield point: coroutine
    // frames grow downward, so every live frame sits ABOVE this address
    // and the GC conservative scan can skip everything below it (the
    // scan of a full 64MiB stack cost ~69ms per collection).
    let sp = &yp as *const usize as usize;
    vm.worker_stack_sp.insert(r, sp);
    vm.sleep_until.insert(r, due);
    let yielder = unsafe { &*(yp as *const crate::WorkerYielder) };
    // Memory-safety invariant: a suspension must execute INSIDE the
    // coroutine it parks — the live sp and the yielder (a slot on the
    // coroutine's own stack) both belong inside its recorded stack range.
    // cur_runnable can diverge from the coroutine actually executing: a
    // nested-activation restore leak leaves it set while the MAIN native
    // stack keeps running interpreter steps for that runnable, and a
    // suspend in that state would switch into the coroutine's parent-link
    // context from a foreign stack — corosensei then saves/restores
    // context records against the wrong memory and the next resume jumps
    // wild through data (the SIGBUS lane: pc = lr = page-aligned high
    // memory, callee-saved registers full of ASCII frame contents;
    // paired A/B: baseline 3/3 SIGBUS vs guarded 3/3 survival, cont.6132).
    // Refusing falls back to the legacy budget-exceeded outcome, which is
    // the intended behavior for a synchronous main-stack activation.
    if let Some(&(lo, hi)) = vm.worker_stack_ranges.get(&r) {
        let sp_in = sp >= lo && sp < hi;
        let yp_in = yp >= lo && yp < hi;
        if !sp_in || !yp_in {
            if crate::dbg_flag("OVELO_CORODBG") {
                eprintln!(
                    "[coro] suspend-context-violation r{r} sp={sp:#x}(in={sp_in}) yp={yp:#x}(in={yp_in}) — suspend refused"
                );
            }
            vm.worker_stack_sp.remove(&r);
            vm.sleep_until.remove(&r);
            return false;
        }
    }
    // Release every VM lock level across the suspension: the frozen
    // coroutine keeps its invoke-chain guards alive, so without this the
    // recursive mutex stays owned by the interpreter thread forever —
    // invisible while the interpreter is the only user, but a hard
    // deadlock for any JNI-offloaded native's env callbacks (kp479 —
    // the worker blocks in fairshare mutexwait while the interpreter
    // churns at 100% cpu, re-entering freely because the mutex is
    // recursive). Releasing here makes the lock exactly reflect the
    // RUNNING coroutine's levels, which the cooperative discipline
    // already assumes.
    let _ = crate::jni::without_vm_lock(|| yielder.suspend(()));
    // AOT_VM is thread-local, but the frozen activation is coroutine-local:
    // while this coroutine slept, the host thread may have run other native
    // frames (or the coroutine may resume on a different dispatcher thread).
    // Republish the VM context before control can return into JIT code, or
    // the next compiled runtime service would read a stale/null AOT_VM.
    crate::AOT_VM.with(|c| c.set(vm as *mut Vm as usize));
    true
}

/// Run a `Runnable` on the main thread — a `Handler` bound to the main
/// looper delivers its callbacks there even when `post` is called from
/// inside executor work (LiveData/RecyclerView rely on this).
pub(crate) fn run_on_main(
    vm: &mut Vm,
    r: u32,
) -> std::result::Result<Option<V>, ovelo_error::OveloError> {
    if vm.worker_active.contains(&r) {
        let due = crate::jdk::now_ms() as u64 + 4;
        vm.delayed_runnables.push((r, true, due));
        return Ok(None);
    }
    // cont.10549z97 addendum 8: scan for newly-created FragmentManagerImpls
    // before EVERY runnable — the z97 census proved the crashing manager is
    // created and crashed-within between drain-top scans (h5588 lane): the
    // transaction batch creates the child manager and a coroutine in the
    // same drain performs the view creation that reads its mNonConfig.
    if std::env::var_os("OVELO_RUNNABLE_BF").is_some() {
        crate::jdk::view::scan_new_fragment_managers(vm);
    }
    // z120: periodic state-machine re-drive — navigation destinations are
    // created after the boot cascade, so a one-shot scan never sees them.
    crate::jdk::view::rescan_fragment_state_machines(vm);
    vm.worker_active.insert(r);
    let out = run_on_main_inner(vm, r);
    vm.worker_active.remove(&r);
    out
}

#[allow(unsafe_code)]
fn run_on_main_inner(
    vm: &mut Vm,
    r: u32,
) -> std::result::Result<Option<V>, ovelo_error::OveloError> {
    // Livelock probe: count executions per runnable class and dump the
    // top offenders periodically — a perpetually self-reposting
    // callback (orgzly post-ServiceLoader) dominates the histogram.
    if crate::dbg_flag("OVELO_DRAINDBG") {
        use std::cell::RefCell;
        thread_local! {
            static HIST: RefCell<(usize, std::collections::HashMap<String, usize>)> =
                RefCell::new((0, std::collections::HashMap::new()));
        }
        let desc = class_of(vm, V::Ref(r));
        HIST.with(|h| {
            let mut h = h.borrow_mut();
            h.0 += 1;
            *h.1.entry(desc).or_insert(0) += 1;
            if h.0 % 5000 == 0 {
                let mut v: Vec<_> = h.1.iter().collect();
                v.sort_by_key(|(_, c)| std::cmp::Reverse(**c));
                eprintln!("[draindbg] {} runs — top: {:?}", h.0, &v[..v.len().min(5)]);
            }
        });
    }
    let prev = vm.cur_thread;
    let prev_r = vm.cur_runnable;
    main_thread(vm);
    vm.cur_thread = vm.main_thread_h;
    vm.cur_runnable = r;
    vm.quantum_anchor = vm.total_steps;
    #[cfg(test)]
    {
        *crate::main_run_entries().entry(r).or_insert(0) += 1;
    }
    // cont.1804: opt-in coroutine backing for main-queue activations.
    // Without it a single long main-posted execution (a heavy
    // continuation resuming on Dispatchers.Main — KeePassDX's Nbvcxz
    // dictionary build) owns the cooperative scheduler for its entire
    // duration: the quantum timeslice keys on worker_yielders
    // registration, which only run_on_worker performs. With the gate on,
    // main runnables get the identical coroutine treatment — quantum
    // suspensions requeue through the generic park path in the drain —
    // and the frame loop interleaves. Off by default while the
    // semantics are validated; lifecycle chains that must complete
    // atomically are unaffected because their individual steps are
    // short.
    let v = if vm.maincoro && vm.stable_worker_vm {
        if !vm.worker_coroutines.contains_key(&r) {
            #[cfg(test)]
            {
                *crate::main_run_entries().entry(u32::MAX - 1).or_insert(0) += 1;
            }
            let stack = crate::GcScanStack::new(64 * 1024 * 1024);
            vm.worker_stack_ranges.insert(r, stack.range());
            let co = crate::WorkerCoroutine::with_stack(stack, |yielder, (ptr, r)| {
                let vm = unsafe { &mut *ptr };
                vm.worker_yielders
                    .insert(r, yielder as *const crate::WorkerYielder as usize);
                let out = if is_message(vm, r) {
                    dispatch_message(vm, r)
                } else {
                    dispatch_task(vm, r)
                };
                vm.worker_yielders.remove(&r);
                out
            });
            vm.worker_coroutines.insert(r, co);
        }
        let mut co = vm.worker_coroutines.remove(&r).expect("main coroutine");
        // See the worker-resume site: the dispatcher's levels must not
        // be held across the resume, or they migrate with the coroutine
        // and leak the pthread recursion count.
        let resumed = crate::jni::without_vm_lock(|| co.resume((vm as *mut Vm, r)));
        *vm.worker_resume_gen.entry(r).or_insert(0) += 1;
        match resumed {
            corosensei::CoroutineResult::Yield(()) => {
                let due = vm.sleep_until.get(&r).copied().unwrap_or(0);
                if crate::dbg_flag("OVELO_SLEEPCENSUS") {
                    let _now = crate::jdk::now_ms() as u64;
                eprintln!("[sleepcensus] h{r} dur={}ms at={}", due.saturating_sub(_now), _now);
                }
                vm.coroutine_sleepers.insert(r, due);
                vm.worker_coroutines.insert(r, co);
                Err(crate::err("ovelo.park@main"))
            }
            corosensei::CoroutineResult::Return(out) => {
                vm.worker_stack_ranges.remove(&r);
                vm.worker_stack_sp.remove(&r);
                vm.worker_resume_gen.remove(&r);
                vm.worker_scan_cache.remove(&r);
                if let Some(waiting) = vm.worker_waiters.remove(&r) {
                    for on_main in waiting {
                        vm.pending_runnables.push_back((r, on_main));
                    }
                }
                out
            }
        }
    } else if is_message(vm, r) {
        dispatch_message(vm, r)
    } else {
        dispatch_task(vm, r)
    };
    vm.cur_thread = prev;
    vm.cur_runnable = prev_r;
    v
}

/// The one `Application` — `Context.getApplication[Context]` callers
/// `check-cast` the result (e.g. Glide's `RequestManagerRetriever`),
/// so it must be Application-typed, not the Activity receiver.
pub(crate) fn app_object(vm: &mut Vm) -> V {
    if vm.app_h == 0 {
        let V::Ref(h) = host(vm, "Landroid/app/Application;", HostState::Empty) else {
            unreachable!()
        };
        vm.app_h = h;
    }
    V::Ref(vm.app_h)
}

/// Default return for an uncovered method, by its signature —
/// object/array types get a typed placeholder (never null, so chained
/// framework calls keep flowing), String gets "", primitives 0.
/// stub_ret with the caller's method context — the census names the
/// exact unimplemented method instead of only the fabricated type.
#[allow(dead_code)]
pub(crate) fn stub_ret_named(vm: &mut Vm, sig: &str, class: &str, name: &str) -> V {
    if crate::dbg_flag("OVELO_STUBDBG") {
        eprintln!("[stub-shell-named] {class}.{name}{sig}");
    }
    stub_ret(vm, sig)
}

pub(crate) fn stub_ret(vm: &mut Vm, sig: &str) -> V {
    // Reference-typed shells are user-visible when guests bind them into
    // UI text (the cont.520 identity-leak class) — surface every
    // fabrication in the census instead of letting it pass silently.
    if crate::dbg_flag("OVELO_STUBDBG") {
        let r = ret(sig);
        if r.starts_with('L') {
            let bt = std::backtrace::Backtrace::force_capture().to_string();
            let caller = bt
                .lines().find(|l| l.contains("ovelo_dexrt::jdk") && !l.contains("stub_ret") && !l.contains("::host"))
                .map(str::trim)
                .unwrap_or("?");
            eprintln!("[stub-shell] {sig} <- {caller}");
        }
    }
    match ret(sig) {
        "V" => V::I32(0),
        "Ljava/lang/String;" => jstr(vm, ""),
        r if r.starts_with('[') => V::Ref(vm.heap.alloc(Obj::Array {
            elem: r[1..].to_string(),
            data: Vec::new(),
        })),
        r if r.starts_with('L') => host(vm, r, HostState::Empty),
        _ => V::I32(0),
    }
}

/// `Class` mirror object carrying the named descriptor.
pub(crate) fn class_obj(vm: &mut Vm, desc: String) -> V {
    // Prefer the interned `Obj::Class` mirror so `getParameterTypes()[i]
    // == Foo.class` (and Class equality generally) compares by identity.
    // Non-DEX types keep the string-backed host form.
    if let Some(ci) = vm.type_index_of(&desc) {
        return V::Ref(vm.class_mirror(ci));
    }
    if crate::dbg_flag("OVELO_CLSKEYDBG") {
        eprintln!("[clskey] hostform-mint desc={desc:?}");
    }
    // Intern the host form too — non-dex types (every java.* class,
    // since apps don't redefine them) otherwise mint a FRESH Class
    // object per call and `a.getClass() == String.class` fails
    // everywhere (identity-semantics defect family).
    let key = format!("class_obj#{desc}");
    if let Some(&h) = vm.fw_singletons.get(&key) {
        if vm.heap.get(h).is_some() {
            return V::Ref(h);
        }
    }
    let v = host(vm, "Ljava/lang/Class;", HostState::StrBuf(desc));
    if let V::Ref(h) = v {
        vm.fw_singletons.insert(key, h);
    }
    v
}

/// The descriptor a `java.lang.Class` handle names, from either mirror
/// form: `Obj::Class` (`SomeType.class` literal) or a `class_obj` Host.
pub(crate) fn class_desc_of(vm: &Vm, h: u32) -> Option<String> {
    match vm.heap.get(h) {
        Some(Obj::Class { type_idx }) => vm.type_desc_of(*type_idx).ok(),
        // Host-minted class mirrors carry the descriptor in a StrBuf —
        // Class.forName/parameter-type mirrors take this path, and
        // reflection receivers minted through them resolved to an empty
        // owner string, silently breaking getConstructors lookups
        // (ormlite's DaoManager chain in manman, cont.1390). The desc
        // guard matters: StrBuf is a generic string carrier (regex,
        // paths, StringBuilder) — only `java.lang.Class` hosts are
        // mirrors. Mirrors Vm::class_descriptor_of modulo that guard.
        Some(Obj::Host {
            desc,
            state: HostState::StrBuf(d),
            ..
        }) if desc == "Ljava/lang/Class;" => Some(d.clone()),
        _ => s(vm, h),
    }
}

/// Java `Double.toString` shape: decimal notation for magnitudes in
/// [1e-3, 1e7), scientific `d.dddE±x` outside — shortest round-trip
/// digits either way. Rust's `{:e}` supplies the shortest digits; the
/// reshape handles point placement.
pub(crate) fn fmt_f64(f: f64) -> String {
    if f.is_nan() {
        return "NaN".to_string();
    }
    if f.is_infinite() {
        return if f < 0.0 { "-Infinity".to_string() } else { "Infinity".to_string() };
    }
    if f == 0.0 {
        return if f.is_sign_negative() { "-0.0".to_string() } else { "0.0".to_string() };
    }
    // rust scientific: `[-]d[.ddd]e[-]x` with shortest-round-trip digits
    let sci = format!("{f:e}");
    let (mant, exp) = sci.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap_or(0);
    let neg = mant.starts_with('-');
    let digits: String = mant.trim_start_matches('-').replace('.', "");
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let sign = if neg { "-" } else { "" };
    if (-3..=6).contains(&exp) {
        // decimal notation — point sits after exp+1 digits
        let point = exp + 1;
        let body = if point <= 0 {
            format!("0.{}{}", "0".repeat((-point) as usize), digits)
        } else if (point as usize) >= digits.len() {
            format!("{}{}", digits, "0".repeat(point as usize - digits.len()))
        } else {
            format!("{}.{}", &digits[..point as usize], &digits[point as usize..])
        };
        // java always carries at least one fractional digit
        if body.contains('.') {
            format!("{sign}{body}")
        } else {
            format!("{sign}{body}.0")
        }
    } else {
        let frac = if digits.len() > 1 { &digits[1..] } else { "0" };
        format!("{sign}{}.{frac}E{exp}", &digits[..1])
    }
}

/// Java `Float.toString`: shortest decimal round-tripping the f32,
/// not the exact binary value widened to f64 (`1.07`, not
/// `1.0700000524520874`).
pub(crate) fn fmt_f32(f: f32) -> String {
    if f.is_nan() || f.is_infinite() || f == 0.0 {
        return fmt_f64(f as f64);
    }
    // same reshape as fmt_f64 but seeded from the f32's own shortest
    // digits — widening first would expose binary noise.
    let sci = format!("{f:e}");
    let (mant, exp) = sci.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap_or(0);
    let neg = mant.starts_with('-');
    let digits: String = mant.trim_start_matches('-').replace('.', "");
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let sign = if neg { "-" } else { "" };
    if (-3..=6).contains(&exp) {
        let point = exp + 1;
        let body = if point <= 0 {
            format!("0.{}{}", "0".repeat((-point) as usize), digits)
        } else if (point as usize) >= digits.len() {
            format!("{}{}", digits, "0".repeat(point as usize - digits.len()))
        } else {
            format!("{}.{}", &digits[..point as usize], &digits[point as usize..])
        };
        if body.contains('.') {
            format!("{sign}{body}")
        } else {
            format!("{sign}{body}.0")
        }
    } else {
        let frac = if digits.len() > 1 { &digits[1..] } else { "0" };
        format!("{sign}{}.{frac}E{exp}", &digits[..1])
    }
}

/// Java toString semantics for any value; guest Instances run their own
/// `toString` when one exists.
pub(crate) fn v_to_s(vm: &mut Vm, v: V) -> String {
    match v {
        V::Ref(0) => "null".to_string(),
        V::I32(i) => i.to_string(),
        V::I64(i) => i.to_string(),
        V::F32(f) => fmt_f32(f),
        V::F64(f) => fmt_f64(f),
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Str(t)) => t.clone(),
            Some(Obj::Array { elem, .. }) => {
                // java array identity string — `[Ljava.lang.String;@hex`
                // for reference arrays, `[I@hex` / `[B@hex` style for
                // primitives. Never element contents: logging an array
                // must look like the JDK's diagnostic form.
                let typepart = if elem.len() == 1 {
                    elem.clone()
                } else {
                    elem.replace('/', ".")
                };
                format!("[{typepart}@{h:x}")
            }
            Some(Obj::Host { desc, state, .. }) => {
                if desc == "Ljava/math/BigInteger;" {
                    return math::big_integer_to_string(vm, h, 10);
                }
                // Collections unmodifiable/synchronized views delegate
                // toString to the backing collection in the JDK — without
                // it every wrapper renders as bare identity, which is how
                // okhttp's TLS diagnostics printed 'modes=Collections$
                // UnmodifiableList@hash' instead of the version list.
                // P_UNMOD_BACKING lives in collect.rs as u32::MAX - 5333.
                if desc.contains("Collections$") {
                    if let Some(backing @ V::Ref(bh)) =
                        pseudo_get(vm, h, u32::MAX - 5333)
                    {
                        if bh != 0 && bh != h {
                            return v_to_s(vm, backing);
                        }
                    }
                }
                match state {
                    // ByteArrayOutputStream.toString serializes the buffer
                    // in the real JDK — without this the identity fallback
                    // leaked `java/io/ByteArrayOutputStream@…` into every
                    // String.valueOf/concatenation path even where the
                    // universal dispatch exemption let io.rs handle the
                    // direct virtual call (LoanPro changelog, cont.5805).
                    HostState::Bytes(d, _) if desc == "Ljava/io/ByteArrayOutputStream;" => {
                        String::from_utf8_lossy(d).into_owned()
                    }
                    HostState::StrBuf(t) | HostState::Path(t) | HostState::Regex(t) => t.clone(),
                    HostState::Slot(inner) => {
                        if desc == "Ljava/lang/Character;" {
                            // String.valueOf(Character) — the character
                            // itself, not its codepoint integer.
                            let cp = match inner {
                                V::I32(i) => *i as u32,
                                V::I64(i) => *i as u32,
                                _ => 0,
                            };
                            return char::from_u32(cp).map(|c| c.to_string()).unwrap_or_default();
                        }
                        if desc == "Ljava/lang/Boolean;" {
                            // String.valueOf(Boolean) — "true"/"false", not 0/1.
                            if matches!(inner, V::I32(0)) {
                                "false".to_string()
                            } else {
                                "true".to_string()
                            }
                        } else if desc == "Ljava/math/BigDecimal;" {
                            math::fmt_bd(match inner {
                                V::F64(f) => *f,
                                V::F32(f) => *f as f64,
                                V::I64(i) => *i as f64,
                                V::I32(i) => *i as f64,
                                _ => 0.0,
                            })
                        } else {
                            v_to_s(vm, *inner)
                        }
                    }
                    HostState::Millis(ms) => {
                        // java.time temporals render ISO-8601 (their
                        // toString contract — Room round-trips depend on
                        // it: feeder writes pubDate with toString and
                        // re-parses with ZonedDateTime.parse, cont.7502).
                        // Everything else keeps the legacy wall format.
                        if desc == "Ljava/time/ZonedDateTime;" {
                            let off = pseudo_get(vm, h, time::P_ZONED_OFF)
                                .map(|v| match v {
                                    V::I64(x) => x,
                                    V::I32(x) => x as i64,
                                    _ => 0,
                                })
                                .unwrap_or(0);
                            let (y, mo, d, hh, mi, sec, _) = time::ms_fields(*ms);
                            let zone = if off == 0 {
                                "Z".to_string()
                            } else {
                                let sign = if off < 0 { '-' } else { '+' };
                                let a = off.abs();
                                format!("{sign}{:02}:{:02}", a / 3_600_000, (a / 60_000) % 60)
                            };
                            format!("{y:04}-{mo:02}-{d:02}T{hh:02}:{mi:02}:{sec:02}{zone}")
                        } else if desc == "Ljava/time/Instant;" {
                            let (y, mo, d, hh, mi, sec, _) = time::ms_fields(*ms);
                            format!("{y:04}-{mo:02}-{d:02}T{hh:02}:{mi:02}:{sec:02}Z")
                        } else if desc == "Ljava/time/ZoneOffset;" {
                            // ISO-8601 offset id — the millis-shaped host
                            // otherwise fell into the legacy wall format
                            // and rendered a zone as a fake 1970 date.
                            let sec = *ms / 1000;
                            if sec == 0 {
                                "Z".to_string()
                            } else {
                                let a = sec.unsigned_abs();
                                let base = format!(
                                    "{}{:02}:{:02}",
                                    if sec < 0 { "-" } else { "+" },
                                    a / 3600,
                                    (a % 3600) / 60
                                );
                                if !a.is_multiple_of(60) {
                                    format!("{base}:{:02}", a % 60)
                                } else {
                                    base
                                }
                            }
                        } else {
                            time::date_to_string(*ms)
                        }
                    }
                    HostState::List(l) => {
                        let parts: Vec<String> = l.iter().map(|e| shallow_s(vm, *e)).collect();
                        format!("[{}]", parts.join(", "))
                    }
                    HostState::Map(m) => {
                        let parts: Vec<String> = m
                            .iter()
                            .map(|(k, v)| format!("{}={}", shallow_s(vm, *k), shallow_s(vm, *v)))
                            .collect();
                        format!("{{{}}}", parts.join(", "))
                    }
                    _ => {
                        // `new String(x)` and other P_DATA-backed mirrors
                        // keep their real text in the field table — s()
                        // reads it; the identity string is the last resort.
                        // A java.lang.Class object never renders as bare
                        // identity — JNA-style `"x " + cls` diagnostics
                        // must name the represented type (the translator
                        // lane's "Unsupported type" was unidentifiable
                        // until this landed, cont.5463).
                        if desc == "Ljava/lang/Class;" {
                            if let Some(td) = class_desc_of(vm, h) {
                                return format!(
                                    "class {}",
                                    td.trim_start_matches('L').trim_end_matches(';')
                                );
                            }
                        }
                        s(vm, h).unwrap_or_else(|| {
                            let d = desc.trim_start_matches('L').trim_end_matches(';');
                            if crate::dbg_flag("OVELO_SHALLOWDBG") {
                                let state = vm.heap.get(h).map(|o| match o {
                                    Obj::Host { state, .. } => format!("{state:?}").chars().take(80).collect::<String>(),
                                    _ => "nonhost".into(),
                                }).unwrap_or_else(|| "gone".into());
                                eprintln!("[shallowdbg] identity-render h={h} desc={desc} state={state}");
                            }
                            format!("{d}@{h:x}")
                        })
                    }
                }
            }
            Some(Obj::Instance { class_idx, .. }) => {
                // The Object.toString contract is `getClass().getName() + "@"
                // + Integer.toHexString(identityHashCode)` — when virtual
                // dispatch cannot produce a string the identity form must
                // still name the class, or every diagnostic and label that
                // concatenates an unimplemented object degrades to a useless
                // `object@N` (the farrelltonsolar tab-title leak, cont.5875).
                let d = vm
                    .type_desc_of(*class_idx)
                    .unwrap_or_else(|_| "java.lang.Object".into());
                let identity =
                    format!("{}@{h:x}", d.trim_start_matches('L').trim_end_matches(';'));
                match vm.call_virtual(h, "toString", &[]) {
                    Ok(Some(r)) => match sv(vm, r) {
                        Some(text) => text,
                        None => identity,
                    },
                    _ => identity,
                }
            }
            Some(Obj::Throwable { descriptor, detail, .. }) => {
                let d = dotted(descriptor);
                let message = throwable_detail_message(detail);
                if message.is_empty() {
                    d
                } else {
                    format!("{d}: {message}")
                }
            }
            Some(Obj::Class { type_idx }) => {
                let d = vm.type_desc_of(*type_idx).unwrap_or_else(|_| "?".into());
                format!("class {}", d.trim_start_matches('L').trim_end_matches(';'))
            }
            None => format!("ref@{h:x}"),
        },
    }
}

/// Cheap toString without re-entering guest code.
fn shallow_s(vm: &Vm, v: V) -> String {
    match v {
        V::Ref(h) => s(vm, h).unwrap_or_else(|| format!("@{h:x}")),
        x => crate::jdk::fmt_v(x),
    }
}

pub(crate) fn fmt_v(v: V) -> String {
    match v {
        V::I32(i) => i.to_string(),
        V::I64(i) => i.to_string(),
        V::F32(f) => fmt_f64(f as f64),
        V::F64(f) => fmt_f64(f),
        V::Ref(h) => format!("@{h:x}"),
    }
}

pub(crate) fn value_eq(vm: &Vm, a: V, b: V) -> bool {
    match (a, b) {
        (V::Ref(x), V::Ref(y)) => {
            if x == y {
                return true;
            }
            match (vm.heap.get(x), vm.heap.get(y)) {
                (Some(Obj::Str(p)), Some(Obj::Str(q))) => p == q,
                // Class mirrors are singletons per class in the JVM —
                // compare by type index so `set.contains(Foo.class)`
                // holds across separate const-class literals.
                (Some(Obj::Class { type_idx: a }), Some(Obj::Class { type_idx: b })) => {
                    // Same descriptor may index differently per dex —
                    // compare resolved descriptors, not raw indices.
                    a == b
                        || match (vm.type_desc_of(*a), vm.type_desc_of(*b)) {
                            (Ok(sa), Ok(sb)) => sa == sb,
                            _ => false,
                        }
                }
                // Boxed primitives (Integer/Long/Double/...) are host
                // Slot objects — `equals` compares the wrapped value,
                // not the box identity, or `list.contains(Long.valueOf(x))`
                // never matches (MediaStore id joins drop every row).
                // Other Slot carriers (AtomicReference, Optional, …)
                // inherit Object.equals — identity — so limit this to
                // the value types, and only same-class boxes match
                // (`Integer(5).equals(Long(5))` is false in Java).
                (
                    Some(Obj::Host {
                        desc: da,
                        state: HostState::Slot(a),
                        ..
                    }),
                    Some(Obj::Host {
                        desc: db,
                        state: HostState::Slot(b),
                        ..
                    }),
                ) => {
                    da == db
                        && matches!(
                            da.as_str(),
                            "Ljava/lang/Boolean;"
                                | "Ljava/lang/Byte;"
                                | "Ljava/lang/Character;"
                                | "Ljava/lang/Short;"
                                | "Ljava/lang/Integer;"
                                | "Ljava/lang/Long;"
                                | "Ljava/lang/Float;"
                                | "Ljava/lang/Double;"
                        )
                        && match (da.as_str(), *a, *b) {
                            ("Ljava/lang/Float;", V::F32(x), V::F32(y)) => {
                                x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan())
                            }
                            ("Ljava/lang/Double;", V::F64(x), V::F64(y)) => {
                                x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan())
                            }
                            _ => value_eq(vm, *a, *b),
                        }
                }
                // `new String(x)` mirrors its text under P_DATA on a
                // Host object instead of carrying an interned `Str`
                // payload — `Map.get(key)` / `equals` against interned
                // strings must compare that mirrored content, or
                // every name-table lookup built from `new String` keys
                // misses (kotlinx serial-name indices).
                (Some(Obj::Str(p)), Some(Obj::Host { desc, fields, .. }))
                | (Some(Obj::Host { desc, fields, .. }), Some(Obj::Str(p)))
                    if desc == "Ljava/lang/String;" =>
                {
                    match fields.get(&(P_DATA as u64)) {
                        Some(&V::Ref(rh)) => match vm.heap.get(rh) {
                            Some(Obj::Str(q)) => p == q,
                            _ => false,
                        },
                        _ => false,
                    }
                }
                // java.io.File / java.nio.file.Path are HostState::Path
                // carriers — the universal Object.equals must compare
                // path content, not box identity. kotlin's `areEqual`
                // and the stdlib path algebra (`startsWith`, list
                // `equals` on segment Files) compile to invoke-virtual
                // Object.equals, which for dex-absent platform classes
                // resolves to the declared Object method and lands here
                // — identity comparison made every equal pair of File
                // segments unequal and broke all kotlin path logic.
                (
                    Some(Obj::Host {
                        desc: da,
                        state: HostState::Path(pa),
                        ..
                    }),
                    Some(Obj::Host {
                        desc: db,
                        state: HostState::Path(pb),
                        ..
                    }),
                ) => {
                    if crate::dbg_flag("OVELO_FILEDBG") {
                        eprintln!(
                            "[filedbg] objeq {pa:?} vs {pb:?} -> {}",
                            da == db && pa == pb
                        );
                    }
                    da == db && pa == pb
                }
                // A `java.lang.Class` object exists in two forms: the
                // interned `Obj::Class` mirror (dex types via `class_obj`)
                // and the StrBuf host form (minted when the type-index
                // lookup misses — ordering across dex loads). Java makes
                // the class object a singleton per type: cross-form pairs
                // of the same type must compare equal or KClass-keyed
                // caches (Koin module index) fracture when both forms
                // circulate (cont.306 census unit).
                (
                    Some(Obj::Class { type_idx: ti }),
                    Some(Obj::Host {
                        desc: hd,
                        state: HostState::StrBuf(sd),
                        ..
                    }),
                )
                | (
                    Some(Obj::Host {
                        desc: hd,
                        state: HostState::StrBuf(sd),
                        ..
                    }),
                    Some(Obj::Class { type_idx: ti }),
                ) if hd == "Ljava/lang/Class;" => {
                    match vm.type_desc_of(*ti) {
                        Ok(td) => td == *sd,
                        _ => false,
                    }
                }
                // Value-typed host objects carrying their payload in a
                // StrBuf (Locale tags, type-specific string state) compare
                // by content in the JDK, and `lang::hashcode` already
                // hashes them by content — identity equality here makes
                // freshly resolved equal instances (compose-resources
                // locale lookups per recomposition) perpetually unequal,
                // so snapshot state writes never dedupe and recomposition
                // loops forever.
                (
                    Some(Obj::Host {
                        desc: da,
                        state: HostState::StrBuf(sa),
                        ..
                    }),
                    Some(Obj::Host {
                        desc: db,
                        state: HostState::StrBuf(sb),
                        ..
                    }),
                ) if da == db => sa == sb,

                (
                    Some(Obj::Host {
                        desc: da,
                        fields: fa,
                        ..
                    }),
                    Some(Obj::Host {
                        desc: db,
                        fields: fb,
                        ..
                    }),
                ) if da == "Ljava/lang/String;" && db == "Ljava/lang/String;" => {
                    match (fa.get(&(P_DATA as u64)), fb.get(&(P_DATA as u64))) {
                        (Some(&V::Ref(ra)), Some(&V::Ref(rb))) => {
                            match (vm.heap.get(ra), vm.heap.get(rb)) {
                                (Some(Obj::Str(pa)), Some(Obj::Str(pb))) => pa == pb,
                                _ => false,
                            }
                        }
                        _ => false,
                    }
                }
                _ => false,
            }
        }
        _ => a == b,
    }
}

pub(crate) fn desc_is_a(sub: &str, sup: &str) -> bool {
    // Both hierarchy tables: host_supers drives jdk routing while
    // Vm::builtin_supers carries the standard java exception tree — the
    // constructor of e.g. UnsupportedOperationException only reaches
    // throwable_call (and stores its message) when this sees the union.
    sub == sup || host_supers(sub).contains(&sup) || crate::Vm::builtin_supers(sub).contains(&sup)
}

pub(crate) fn dotted(desc: &str) -> String {
    desc.trim_start_matches('L')
        .trim_end_matches(';')
        .replace('/', ".")
}

/// User-visible Throwable detail with interpreter propagation frames
/// stripped. Runtime errors propagate by appending ` in Lpkg/Cls;.m`
/// diagnostics to the stored detail; Java callers must still see only
/// the original exception message.
pub(crate) fn throwable_detail_message(detail: &str) -> &str {
    if let Some((head, tail)) = detail.split_once(" in L") {
        if tail.contains(";.") {
            return head;
        }
    }
    detail
}

pub(crate) fn fields_mut(vm: &mut Vm, h: u32) -> Option<&mut HashMap<u64, V>> {
    match vm.heap.get_mut(h) {
        Some(Obj::Instance { fields, .. })
        | Some(Obj::Host { fields, .. })
        | Some(Obj::Throwable { fields, .. }) => Some(fields),
        _ => None,
    }
}

pub(crate) fn field_get(vm: &Vm, h: u32, owner: &str, name: &str) -> Option<V> {
    let idx = vm.field_index_of(owner, name).map(|g| vm.canon_field(g))?;
    match vm.heap.get(h) {
        Some(Obj::Instance { fields, .. })
        | Some(Obj::Host { fields, .. })
        | Some(Obj::Throwable { fields, .. }) => fields.get(&idx).copied(),
        _ => None,
    }
}

pub(crate) fn field_set(vm: &mut Vm, h: u32, owner: &str, name: &str, v: V) {
    if let Some(idx) = vm.field_index_of(owner, name).map(|g| vm.canon_field(g)) {
        if let Some(f) = fields_mut(vm, h) {
            f.insert(idx, v);
        }
    }
}

/// Read a pseudo field (`P_*` key) off a host/instance object.
pub fn pseudo_get(vm: &Vm, h: u32, key: impl Into<u64>) -> Option<V> {
    let key = key.into();
    // Experiment: force every view alpha read to fully opaque — decisive
    // test for whether stuck-alpha is what blanks a window family.
    if key == crate::jdk::view::P_ALPHA as u64 && crate::dbg_flag("OVELO_ALPHAALL1") {
        return Some(V::F32(1.0));
    }
    match vm.heap.get(h) {
        Some(Obj::Instance { fields, .. })
        | Some(Obj::Host { fields, .. })
        | Some(Obj::Throwable { fields, .. }) => fields.get(&key).copied(),
        // Strings carry no field map, but framework semantics attach
        // marker state to CharSequence objects (Selection spans on an
        // editable's text) — side-table backed (cont.8254 pin).
        Some(Obj::Str(_)) => vm.heap.str_pseudo_get(h, key),
        _ => None,
    }
}

/// Write a pseudo field (`P_*` key) on a host/instance object.
pub fn pseudo_set(vm: &mut Vm, h: u32, key: impl Into<u64>, v: V) {
    let key = key.into();
    if key == view::P_TCOLOR as u64 && crate::dbg_flag("OVELO_TCDBG") {
        let frames: Vec<String> = vm.describe_stack().into_iter().rev().take(10).collect();
        let loc = std::panic::Location::caller();
        eprintln!(
            "[tcin] P_TCOLOR-write h{h} <- {v:?} at {}:{} {}",
            loc.file().rsplit('/').next().unwrap_or(""),
            loc.line(),
            frames.join(" <- ")
        );
    }
    if key == view::P_VIEW_ID as u64 && crate::dbg_flag("OVELO_VIEWDBG") {
        eprintln!("[viewdbg] P_VIEW_ID h{h} <- {v:?}");
    }
    if key == view::P_POPUP_ROOT as u64 && crate::dbg_flag("OVELO_VIEWDBG") {
        let loc = std::panic::Location::caller();
        eprintln!("[viewdbg] POPUP_ROOT h{h} <- {v:?} at {}:{}", loc.file().rsplit('/').next().unwrap_or(""), loc.line());
    }
    if key == view::P_MEAS_W as u64 && crate::dbg_flag("OVELO_WDIST") {
        if let V::I32(wv) = v {
            let cls = crate::jdk::class_of(vm, V::Ref(h));
            if cls.contains("LinearLayout") || cls.contains("TextView") {
                static MWSEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let n = MWSEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                eprintln!("[wdist] measw#{n} h{h} {} <- {wv}", &cls[1..cls.len().min(40)]);
            }
        }
    }
    if matches!(vm.heap.get(h), Some(Obj::Str(_))) {
        vm.heap.str_pseudo_set(h, key, v);
        return;
    }
    if let Some(f) = fields_mut(vm, h) {
        // Re-writing the same value (deterministic layout passes do this
        // every pass) must not dirty the tree — the render/layout
        // drivers key their "did anything change" check off view_gen.
        if f.get(&key) == Some(&v) {
            return;
        }
        if crate::dbg_flag("OVELO_PSEUDODBG") {
            eprintln!("[pseudo] h{h} key={key:#x} v={v:?}");
        }
        // Most pseudo state belongs to non-view infrastructure objects
        // (intents, buffers, drawables, reflection mirrors). Treating all
        // of it as a view-tree change makes every coroutine/IO mutation
        // re-materialize the whole UI tree each frame.
        // cont.1953: layout OUTPUT bookkeeping must not dirty the tree
        // either — frame edges, measured dims, measure-spec echoes and
        // layout-request flags are written BY the layout/measure passes
        // themselves every sweep. Counting them flooded view_gen at
        // ~7700 bumps/sec (probe76 GENDBG census: 3.2M/probe), so every
        // generation-keyed skip disarmed constantly. Generation now
        // tracks layout INPUTS only (structure, text, padding,
        // visibility); outputs are re-produced by the pass they feed.
        // cont.1953: two generations with distinct semantics.
        // view_gen keeps the legacy contract — ANY view-state write
        // counts — because the popup-rescue scan re-arms off frame
        // corruption written through layout output keys. structural_gen
        // is the quiet layout-INPUT generation: frame edges, measured
        // dims, spec echoes, layout-request flags and pins are outputs
        // produced BY the measure/layout passes themselves, and counting
        // them flooded the input signal at ~7700 bumps/sec (probe76
        // GENDBG: 3.2M/probe), disarming every generation-keyed settled
        // skip within milliseconds. Consumers that only need "did the
        // tree's layout inputs change" key off structural_gen.
        const OUTPUT_KEYS: [u64; 10] = [
            view::P_LEFT as u64,
            view::P_TOP as u64,
            view::P_RIGHT as u64,
            view::P_BOTTOM as u64,
            view::P_MEAS_W as u64,
            view::P_MEAS_H as u64,
            view::P_MEAS_WSPEC as u64,
            view::P_MEAS_HSPEC as u64,
            view::P_LAYOUT_REQ as u64,
            view::P_PINNED_FRAME as u64,
        ];
        let affects_view = key != view::P_INVALID_SEQ as u64
            && (key == view::P_IS_VIEW as u64 || f.contains_key(&(view::P_IS_VIEW as u64)));
        let structural = affects_view && !OUTPUT_KEYS.contains(&key);
        f.insert(key, v);
        if affects_view {
            vm.view_gen = vm.view_gen.wrapping_add(1);
            if structural {
                vm.structural_gen = vm.structural_gen.wrapping_add(1);
            }
        }
    }
}

/// Remove a pseudo field. Background setters replace rather than
/// accumulate state, so stale keys must actually disappear.
pub fn pseudo_remove(vm: &mut Vm, h: u32, key: impl Into<u64>) {
    let key = key.into();
    if let Some(f) = fields_mut(vm, h) {
        if f.remove(&key).is_some() && f.contains_key(&(view::P_IS_VIEW as u64)) {
            vm.view_gen = vm.view_gen.wrapping_add(1);
        }
    }
}

pub(crate) fn list_mut(vm: &mut Vm, h: u32) -> Option<&mut Vec<V>> {
    match vm.heap.get(h) {
        Some(Obj::Instance { .. }) => {
            // Dex subclasses of host collections (nanojson `JsonArray
            // extends ArrayList`, …) mutate a lazily-minted backing
            // store — delegate fields win when the guest holds one.
            let bh = backing_handle(vm, h, false)?;
            match vm.heap.get_mut(bh) {
                Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) => Some(l),
                _ => None,
            }
        }
        _ => match vm.heap.get_mut(h) {
            Some(Obj::Host {
                state: HostState::List(l),
                ..
            }) => Some(l),
            _ => None,
        },
    }
}

/// Resolve host `Collections$Unmodifiable*`/`Checked*` wrapper chains to
/// the backing collection handle. The wrappers carry their backing in the
/// P_UNMOD_BACKING pseudo key (collect.rs, u32::MAX - 5333); read paths
/// must see through them exactly like the JDK delegates — without this a
/// `new ArrayList<>(unmodifiableList)` copy constructor silently seeds
/// nothing (feeder's jsoup `children()` leaf, cont.7873).
fn unmod_resolved(vm: &Vm, mut h: u32) -> u32 {
    for _ in 0..4 {
        let next = match vm.heap.get(h) {
            Some(Obj::Host { desc, .. }) if desc.contains("Collections$") => {
                match pseudo_get(vm, h, u32::MAX - 5333) {
                    Some(V::Ref(bh)) if bh != 0 && bh != h => Some(bh),
                    _ => None,
                }
            }
            _ => None,
        };
        match next {
            Some(bh) => h = bh,
            None => break,
        }
    }
    h
}

pub(crate) fn list_ref(vm: &Vm, h: u32) -> Option<&Vec<V>> {
    let h = unmod_resolved(vm, h);
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) => Some(l),
        // Guest List implementations (desugared `unmodifiableList`/
        // `Arrays$ArrayList`/`ImmutableCollections` — all R8-renamable,
        // so matching is structural, not by name): resolve the backing
        // store they delegate element access to.
        Some(Obj::Instance { .. }) => match guest_list_backing(vm, h, 8) {
            Some((x, ..)) => match vm.heap.get(x) {
                Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) => Some(l),
                _ => None,
            },
            None => None,
        },
        _ => None,
    }
}

/// Element snapshot of any List-typed value — host lists, arrays, and
/// guest List implementations whose backing store is reachable. Read
/// sites that copy the source (`addAll`, `copyOf`, constructors…) use
/// this instead of `list_ref`, which borrows and so cannot expose an
/// array-backed guest list.
pub(crate) fn list_snapshot(vm: &Vm, h: u32) -> Option<Vec<V>> {
    let h = unmod_resolved(vm, h);
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) => Some(l.clone()),
        Some(Obj::Array { data, .. }) => Some(data.clone()),
        Some(Obj::Instance { .. }) => {
            if crate::dbg_flag("OVELO_ITERDBG") && guest_list_backing(vm, h, 8).is_none() {
                let cn = vm.dbg_class_of(h);
                if cn.contains("j$/util") {
                    let gc = vm.is_guest_collection(h);
                    let fs = match vm.heap.get(h) {
                        Some(Obj::Instance { fields, .. }) => fields
                            .iter()
                            .map(|(g, v)| format!("{}={v:?}", vm.dbg_field_name(*g)))
                            .collect::<Vec<_>>()
                            .join(","),
                        _ => String::new(),
                    };
                    eprintln!("[iterdbg] REJECT h{h} {cn} guestcoll={gc} fields={fs}");
                }
            }
            let (x, off, size, ring) = guest_list_backing(vm, h, 8)?;
            if crate::dbg_flag("OVELO_ITERDBG") {
                let fs = match vm.heap.get(h) {
                    Some(Obj::Instance { fields, .. }) => fields
                        .iter()
                        .map(|(g, v)| format!("{}={v:?}", vm.dbg_field_name(*g)))
                        .collect::<Vec<_>>()
                        .join(","),
                    _ => String::new(),
                };
                eprintln!(
                    "[iterdbg] list_snapshot h{h} {} store=h{x} off={off} size={size:?} fields={fs}",
                    vm.dbg_class_of(h)
                );
            }
            match vm.heap.get(x) {
                Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) => Some(
                    l.iter()
                        .skip(off)
                        .take(size.unwrap_or(usize::MAX))
                        .cloned()
                        .collect(),
                ),
                Some(Obj::Array { data, .. }) => {
                    // `elementData` capacity can exceed the collection's
                    // logical size — the tail is unused null slots, not
                    // elements — and a SubList window sits partway in.
                    // Apply the (offset, size) window when found. A
                    // `head`-offset ring (kotlin ArrayDeque) may wrap:
                    // read it mod capacity.
                    if ring && !data.is_empty() {
                        let len = data.len();
                        // Capacity bounds a ring's element count — a
                        // guest-claimed `size` beyond it would
                        // duplicate elements and can exhaust host
                        // memory building the snapshot.
                        let n = size.unwrap_or(len).min(len);
                        return Some((0..n).map(|i| data[(off + i) % len]).collect::<Vec<_>>());
                    }
                    Some(
                        data.iter()
                            .skip(off)
                            .take(size.unwrap_or(usize::MAX))
                            .cloned()
                            .collect(),
                    )
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// One element of any List-typed value, sharing `list_snapshot`'s
/// backing resolution without cloning — `get`/bounds-checked reads
/// stay O(1) instead of O(n) per call (indexed scans were O(n²)).
pub(crate) fn list_get(vm: &Vm, h: u32, i: usize) -> Option<V> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) => l.get(i).copied(),
        Some(Obj::Array { data, .. }) => data.get(i).copied(),
        Some(Obj::Instance { .. }) => {
            let (x, off, size, ring) = guest_list_backing(vm, h, 8)?;
            match vm.heap.get(x) {
                Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) => {
                    if let Some(s) = size {
                        if i >= s {
                            return None;
                        }
                    }
                    l.get(off + i).copied()
                }
                Some(Obj::Array { data, .. }) => {
                    if ring {
                        let len = data.len();
                        if len == 0 || i >= size.unwrap_or(len).min(len) {
                            return None;
                        }
                        data.get((off + i) % len).copied()
                    } else {
                        if let Some(s) = size {
                            if i >= s {
                                return None;
                            }
                        }
                        data.get(off + i).copied()
                    }
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Logical element count of any List-typed value, without cloning.
pub(crate) fn list_len(vm: &Vm, h: u32) -> Option<usize> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) => Some(l.len()),
        Some(Obj::Array { data, .. }) => Some(data.len()),
        Some(Obj::Instance { .. }) => {
            let (x, off, size, ring) = guest_list_backing(vm, h, 8)?;
            let cap = match vm.heap.get(x) {
                Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) => l.len(),
                Some(Obj::Array { data, .. }) => data.len(),
                _ => return None,
            };
            let n = size.unwrap_or_else(|| cap.saturating_sub(off));
            Some(if ring { n.min(cap) } else { n })
        }
        _ => None,
    }
}

/// The `HostState::List` or `Obj::Array` a guest Collection
/// implementation delegates to, as `(store, offset, size, ring)` — a
/// `SubList` narrows its parent's window (`offset`/`fromIndex` and
/// `size`/`_size` int fields), a `head` offset marks a ring buffer
/// (kotlin ArrayDeque) whose window may wrap mod capacity, and both
/// compose through each delegation level. Verified `instanceof
/// Collection` so arbitrary guest objects holding collection fields
/// are not misread; direct backing fields are preferred over nested
/// delegates, and the depth budget ends reference cycles.
pub(crate) fn guest_list_backing(
    vm: &Vm,
    h: u32,
    depth: u8,
) -> Option<(u32, usize, Option<usize>, bool)> {
    if depth == 0 || (!vm.is_guest_collection(h) && !json_container_subclass(vm, h, "Lorg/json/JSONArray;")) {
        return None;
    }
    // Converting wrappers are not transparent backing views: kotlin
    // stdlib's DelegatingMutableSet & co carry the converter lambdas as
    // instance fields, and their whole point is transforming elements as
    // iteration passes through (ktor's CaseInsensitiveMap entries unwrap
    // CaseInsensitiveString keys to plain strings this way). Serving the
    // backing snapshot directly bypasses the conversion — iteration must
    // fall to the dex iterator. A transparent view never carries behavior
    // lambdas, so their presence is the exact discriminator.
    if let Some(Obj::Instance { fields, .. }) = vm.heap.get(h) {
        let has_lambda = fields.iter().any(|(_, v)| {
            matches!(v, V::Ref(fh) if *fh != 0 && matches!(vm.heap.get(*fh), Some(Obj::Instance { .. })) && {
                let desc = crate::jdk::class_of(vm, V::Ref(*fh));
                // kotlin lambdas compile to synthetic classes extending
                // kotlin.jvm.internal.Lambda (or FunctionReference for
                // callable references) — a concrete superclass chain is a
                // reliable walk where interface resolution is not.
                desc.starts_with("Lkotlin/jvm/functions/")
                    || vm.assignable_desc(&desc, "Lkotlin/jvm/internal/Lambda;")
                    || vm.assignable_desc(&desc, "Lkotlin/jvm/functions/Function1;")
                    || vm.assignable_desc(&desc, "Lkotlin/jvm/functions/Function2;")
            })
        });
        if has_lambda {
            return None;
        }
    }
    // A lazily-minted mutation store (see `backing_handle`) takes
    // priority — delegate fields only describe reads.
    if let Some(V::Ref(bh)) = pseudo_get(vm, h, P_LIST_BACKING) {
        if matches!(
            vm.heap.get(bh),
            Some(Obj::Host {
                state: HostState::List(_),
                ..
            }) | Some(Obj::Array { .. })
        ) {
            return Some((bh, 0, None, false));
        }
    }
    let Some(Obj::Instance { fields, .. }) = vm.heap.get(h) else {
        return None;
    };
    // Int fields pinning the logical window: the element count (`size`
    // on ArrayList-likes, `length`/`_size` on kotlin ListBuilder/SubList)
    // and, for sublists, the start index (`offset`, `fromIndex`).
    let mut size_field = None;
    let mut off_field = 0usize;
    let mut ring = false;
    for (g, v) in fields.iter() {
        let V::I32(n) = v else { continue };
        if *n < 0 {
            continue;
        }
        match vm.dbg_field_name(*g).rsplit('.').next().unwrap_or_default() {
            "size" | "length" | "_size" => size_field = Some(*n as usize),
            "offset" | "fromIndex" => off_field = *n as usize,
            // kotlin ArrayDeque is a ring — elements live at
            // [head, head+size) mod capacity, so an un-offset snapshot
            // reads the stale null slots at index 0 (navigation
            // backQueue), and a wrapped ring needs rotation.
            "head" => {
                off_field = *n as usize;
                ring = true;
            }
            _ => {}
        }
    }
    let mut cands: Vec<u32> = fields
        .values()
        .filter_map(|v| match v {
            V::Ref(x) if *x != 0 && *x != h => Some(*x),
            _ => None,
        })
        .collect();
    // Collection elements are always references, so a primitive array
    // can never be a guest collection's element store. androidx ArraySet
    // carries its int[] hashes array next to the Object[] element array —
    // picking the hashes array read element slots as raw ints and the
    // downstream check-cast died on primitives like I32(30538) (feeder
    // EmojiCompat flush kill chain, cont.7405). Obfuscation renames the
    // size field, so the hole-scoring discriminator never engages and the
    // pick order was hashmap-order luck — matching the flaky reproduction.
    cands.retain(|x| !matches!(
        vm.heap.get(*x),
        Some(Obj::Array { elem, .. }) if !elem.starts_with('L') && !elem.starts_with('[')
    ));
    // A guest collection never keeps its element store inside a sibling
    // host collection object: guest element stores are dex arrays (or
    // the minted mutation store handled above). Host collections in
    // instance fields are sibling containers (PieLauncher's MenuItems
    // carries storedOrder/unavailable/visibleSlots next to its own
    // ArrayList element data — picking one cross-contaminated keys and
    // icons across every cast) — unless the instance carries window
    // fields marking the sublist/delegate shape, where the host list
    // can legitimately be the parent backing.
    if size_field.is_none() && off_field == 0 {
        // Delegate wrappers (desugared j$.util UnmodifiableList and
        // friends) carry exactly one host-collection field and no dex
        // element array of their own — the host object IS the backing.
        // Guest collection subclasses with sibling host containers
        // (PieLauncher's MenuItems) instead keep their element store in
        // a dex array: arrays must win, and when several host siblings
        // crowd the field set none of them can be trusted as backing.
        let is_host_coll = |x: u32| {
            matches!(
                vm.heap.get(x),
                Some(Obj::Host {
                    state: HostState::List(_) | HostState::Map(_),
                    ..
                })
            )
        };
        // Desugar wrappers duplicate the same delegate object across
        // inherited fields (j$.util.v carries the wrapped list in both
        // `n.a` and `p.b`) — dedupe before shape-counting or a single
        // legitimate delegate looks like sibling crowding.
        let mut seen = std::collections::HashSet::new();
        cands.retain(|x| seen.insert(*x));
        let n_arrays = cands
            .iter()
            .filter(|x| matches!(vm.heap.get(**x), Some(Obj::Array { .. })))
            .count();
        let n_hosts = cands.iter().filter(|x| is_host_coll(**x)).count();
        if n_arrays > 0 || n_hosts != 1 {
            cands.retain(|x| !is_host_coll(*x));
        }
        // Arrays sort before host delegates so a guest collection's own
        // element store always beats a wrapped delegate object.
        cands.sort_by_key(|x| usize::from(!matches!(vm.heap.get(*x), Some(Obj::Array { .. }))));
    }
    // Immutable hash collections keep both the dense element array and
    // a sparse hash-table array in sibling fields. Obfuscation can hide
    // every window-int name (Guava's RegularImmutableSet carries size,
    // mask and hash as one-letter ints), so the size-based scorer below
    // never engages. Density itself still separates the candidates:
    // the iteration array is full while the open-addressed hash table
    // is mostly null. Order multiple array candidates by that density
    // before falling back to capacity — otherwise HashMap field order
    // randomly picks the sparse table and copy constructors import its
    // holes as null elements (AntennaPod/Media3 SessionCommands).
    if size_field.is_none() && off_field == 0 && !ring {
        let array_count = cands
            .iter()
            .filter(|x| matches!(vm.heap.get(**x), Some(Obj::Array { .. })))
            .count();
        if array_count > 1 {
            let density_key = |x: u32| -> (usize, usize) {
                let (len, non_null) = match vm.heap.get(x) {
                    Some(Obj::Array { data, .. }) => (
                        data.len(),
                        data.iter()
                            .filter(|v| !matches!(v, V::Ref(0) | V::I32(0)))
                            .count(),
                    ),
                    Some(Obj::Host {
                        state: HostState::List(l),
                        ..
                    }) => (
                        l.len(),
                        l.iter()
                            .filter(|v| !matches!(v, V::Ref(0) | V::I32(0)))
                            .count(),
                    ),
                    _ => (0, 0),
                };
                let density = (non_null * 1000).checked_div(len).unwrap_or(0);
                (usize::MAX - density, len)
            };
            cands.sort_by_key(|&x| density_key(x));
        }
    }
    // Immutable hash collections keep both the dense element array and
    // a sparse hash-table array in sibling fields. HashMap iteration order
    // must not decide which one is the backing store: when a logical size
    // is known, prefer the candidate whose first window is densest.
    if let Some(n) = size_field {
        let backing_score = |x: u32| -> (usize, usize) {
            let (len, holes) = match vm.heap.get(x) {
                Some(Obj::Array { data, .. }) => (
                    data.len(),
                    data.iter()
                        .take(n)
                        .filter(|v| matches!(v, V::Ref(0) | V::I32(0)))
                        .count(),
                ),
                Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) => (
                    l.len(),
                    l.iter()
                        .take(n)
                        .filter(|v| matches!(v, V::Ref(0) | V::I32(0)))
                        .count(),
                ),
                _ => (0, usize::MAX),
            };
            if len < n || holes == usize::MAX {
                (usize::MAX, usize::MAX)
            } else {
                // Densest first; on a tie the tightest window is more
                // likely the element store than a sparse hash table or
                // oversized auxiliary buffer. Stores shorter than the
                // logical size can never back the collection.
                (holes, len)
            }
        };
        cands.sort_by_key(|&x| backing_score(x));
    }
    for &x in &cands {
        let len = match vm.heap.get(x) {
            Some(Obj::Host {
                state: HostState::List(l),
                ..
            }) => Some(l.len()),
            Some(Obj::Array { data, .. }) => Some(data.len()),
            _ => None,
        };
        if let Some(len) = len {
            let mut off_field = off_field;
            let mut size_field = size_field;
            let mut ring = ring;
            if size_field.is_none() && off_field == 0 && !ring {
                // R8-obfuscated container: window ints carry no names.
                // With exactly two candidates, score each (off, size)
                // assignment by how many null slots its window reads —
                // a live ring/queue window is dense, the stale prefix
                // isn't. `modCount` keeps its real name even under R8.
                let mut ints: Vec<usize> = fields
                    .iter()
                    .filter_map(|(g, v)| match v {
                        V::I32(n)
                            if *n >= 0
                                && vm.dbg_field_name(*g).rsplit('.').next() != Some("modCount")
                                // Fixed array-backed collections carry a
                                // boolean "trusted/exact" flag beside the
                                // array; it is not a one-element window.
                                && vm.field_type_desc(*g).as_deref() != Some("Z") =>
                        {
                            Some(*n as usize)
                        }
                        _ => None,
                    })
                    .collect();
                // Zero-valued primitive fields are absent from the sparse
                // instance map. Obfuscated ring buffers therefore expose
                // only one of (head, size) when the other is zero; include
                // that implicit zero before scoring the two assignments.
                if ints.len() == 1 {
                    ints.push(0);
                }
                if ints.len() == 2 {
                    let nulls = |off: usize, n: usize| -> usize {
                        let n = n.min(len);
                        match vm.heap.get(x) {
                            Some(Obj::Host {
                                state: HostState::List(l),
                                ..
                            }) => (0..n)
                                .filter(|&i| {
                                    matches!(
                                        l.get((off + i) % len.max(1)),
                                        Some(V::Ref(0)) | Some(V::I32(0)) | None
                                    )
                                })
                                .count(),
                            Some(Obj::Array { data, .. }) => (0..n)
                                .filter(|&i| {
                                    matches!(
                                        data.get((off + i) % len.max(1)),
                                        Some(V::Ref(0)) | Some(V::I32(0)) | None
                                    )
                                })
                                .count(),
                            _ => len,
                        }
                    };
                    let (a, b) = (ints[0], ints[1]);
                    // Fewer nulls wins; on a tie (e.g. a dense window
                    // starting at 0 vs an empty window at its end)
                    // prefer the interpretation with the larger size —
                    // the empty window is never the useful read.
                    let ab = (nulls(a.min(len), b), -(b as isize));
                    let ba = (nulls(b.min(len), a), -(a as isize));
                    if ab <= ba {
                        (off_field, size_field) = (a, Some(b));
                    } else {
                        (off_field, size_field) = (b, Some(a));
                    }
                    ring = off_field + size_field.unwrap_or(0) > len;
                }
            }
            let off = off_field.min(len);
            // On a wrapped ring the window folds mod `len` — clamp by
            // the logical size itself (bounded by capacity), not the
            // tail of the array.
            let size = size_field.map(|n| if ring { n.min(len) } else { n.min(len - off) });
            return Some((x, off, size, ring));
        }
    }
    for &x in &cands {
        if let Some(Obj::Instance { .. }) = vm.heap.get(x) {
            if let Some((y, inner_off, inner_size, inner_ring)) =
                guest_list_backing(vm, x, depth - 1)
            {
                // Compose windows: this level's `off` sits inside the
                // delegate window, and its `size` is clipped to the
                // delegate's remaining span.
                let bound = inner_size.map(|inner| inner.saturating_sub(off_field));
                let size = match (size_field, bound) {
                    (Some(s), Some(b)) => Some(s.min(b)),
                    (Some(s), None) => Some(s),
                    (None, b) => b,
                };
                return Some((y, inner_off.saturating_add(off_field), size, inner_ring));
            }
        }
    }
    None
}

/// Same search for a guest Map implementation (`JsonObject extends
/// HashMap`, guest `Map` wrappers delegating a field).
fn guest_map_backing(vm: &Vm, h: u32, depth: u8) -> Option<u32> {
    // org.json JSONObject subclasses are map-backed without being
    // java.util.Map implementors — without admitting them here the
    // backing created on first put is unreachable to every read.
    if depth == 0 || (!vm.is_guest_map(h) && !json_container_subclass(vm, h, "Lorg/json/JSONObject;")) {
        return None;
    }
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
    let Some(Obj::Instance { fields, .. }) = vm.heap.get(h) else {
        return None;
    };
    let cands: Vec<u32> = fields
        .values()
        .filter_map(|v| match v {
            V::Ref(x) if *x != 0 && *x != h => Some(*x),
            _ => None,
        })
        .collect();
    for &x in &cands {
        if matches!(
            vm.heap.get(x),
            Some(Obj::Host {
                state: HostState::Map(_),
                ..
            })
        ) {
            return Some(x);
        }
    }
    for &x in &cands {
        if let Some(Obj::Instance { .. }) = vm.heap.get(x) {
            if let Some(y) = guest_map_backing(vm, x, depth - 1) {
                return Some(y);
            }
        }
    }
    None
}

/// The element-store handle a guest collection/map subclass mutates
/// through: an existing delegate field's store, or a freshly minted
/// `ArrayList`/`HashMap` host object remembered under the pseudo key.
/// `obj` is a dex instance whose class chain includes the given
/// host-backed container class (org.json containers are the sole
/// host-backed containers outside the java.util hierarchy).
fn json_container_subclass(vm: &Vm, h: u32, desc: &str) -> bool {
    let Some(Obj::Instance { class_idx, .. }) = vm.heap.get(h) else {
        return false;
    };
    vm.type_index_of(desc)
        .map(|t| vm.assignable(*class_idx, t))
        .unwrap_or(false)
}

pub(crate) fn backing_handle(vm: &mut Vm, h: u32, map: bool) -> Option<u32> {
    let key = if map { P_MAP_BACKING } else { P_LIST_BACKING };
    if let Some(V::Ref(bh)) = pseudo_get(vm, h, key) {
        return Some(bh);
    }
    if !map {
        if let Some((x, off, size, ring)) = guest_list_backing(vm, h, 8) {
            match vm.heap.get(x) {
                Some(Obj::Host {
                    state: HostState::List(_),
                    ..
                }) => return Some(x),
                // Array backing is fixed-size — copy it into a
                // growable store so add/remove keep working. The copy
                // keeps only the guest's logical window: `elementData`
                // capacity beyond `size` holds unused null slots, and a
                // SubList's `offset` skips its parent's head. A `head`
                // ring may wrap — rotate mod capacity.
                Some(Obj::Array { data, .. }) => {
                    let data: Vec<V> = if ring && !data.is_empty() {
                        let len = data.len();
                        (0..size.unwrap_or(len))
                            .map(|i| data[(off + i) % len])
                            .collect()
                    } else {
                        data.iter()
                            .skip(off)
                            .take(size.unwrap_or(usize::MAX))
                            .cloned()
                            .collect()
                    };
                    let bh = vm.alloc_host("Ljava/util/ArrayList;", HostState::List(data));
                    pseudo_set(vm, h, key, V::Ref(bh));
                    return Some(bh);
                }
                _ => {}
            }
        }
        if !vm.is_guest_collection(h) && !json_container_subclass(vm, h, "Lorg/json/JSONArray;") {
            return None;
        }
        let bh = vm.alloc_host("Ljava/util/ArrayList;", HostState::List(Vec::new()));
        pseudo_set(vm, h, key, V::Ref(bh));
        return Some(bh);
    }
    if let Some(x) = guest_map_backing(vm, h, 8) {
        return Some(x);
    }
    // org.json's JSONObject is host-backed as a Map but is NOT a
    // java.util.Map — dex subclasses of it (AnkiDroid's typed deck
    // json wrappers) failed this test, so every put into them dropped
    // silently and reads back upstream threw "No value for …".
    if !vm.is_guest_map(h) && !json_container_subclass(vm, h, "Lorg/json/JSONObject;") {
        return None;
    }
    let bh = vm.alloc_host("Ljava/util/HashMap;", HostState::Map(Vec::new()));
    pseudo_set(vm, h, key, V::Ref(bh));
    Some(bh)
}

/// Resolve a map-typed handle to the host object that physically
/// owns the pairs vector — the object itself for direct host maps,
/// or the backing host object for guest Map implementations. The
/// hash index and mutation generation live on THAT object so both
/// access paths observe the same cache.
fn map_owner_handle(vm: &Vm, h: u32) -> Option<u32> {
    match vm.heap.get(h) {
        Some(Obj::Instance { .. }) => {
            let bh = guest_map_backing(vm, h, 8)?;
            match vm.heap.get(bh) {
                Some(Obj::Host {
                    state: HostState::Map(_),
                    ..
                }) => Some(bh),
                _ => None,
            }
        }
        Some(Obj::Host {
            state: HostState::Map(_),
            ..
        }) => Some(h),
        _ => None,
    }
}

/// Current mutation generation of a map owner's backing.
fn map_mutgen(vm: &Vm, owner: u32) -> u64 {
    match pseudo_get(vm, owner, P_MAP_MUTGEN) {
        Some(V::I64(n)) => n as u64,
        Some(V::I32(n)) => n as u64,
        _ => 0,
    }
}

/// Bump the mutation generation — invalidates any hash index built
/// against the backing. Conservative: callers that turn out not to
/// mutate cost a rebuild, never correctness.
pub(crate) fn map_mutgen_bump(vm: &mut Vm, owner: u32) {
    let cur = map_mutgen(vm, owner);
    pseudo_set(vm, owner, P_MAP_MUTGEN, V::I64((cur + 1) as i64));
}

pub(crate) fn map_mut(vm: &mut Vm, h: u32) -> Option<&mut Vec<(V, V)>> {
    // Every mutation of the pairs vector flows through here — bump
    // the owner's generation before handing out the mutable borrow
    // so the hash index can never certify a stale layout.
    if let Some(owner) = map_owner_handle_create(vm, h) {
        map_mutgen_bump(vm, owner);
    }
    match vm.heap.get(h) {
        Some(Obj::Instance { .. }) => {
            let bh = backing_handle(vm, h, true)?;
            match vm.heap.get_mut(bh) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => Some(m),
                _ => None,
            }
        }
        _ => match vm.heap.get_mut(h) {
            Some(Obj::Host {
                state: HostState::Map(m),
                ..
            }) => Some(m),
            _ => None,
        },
    }
}

/// Owner resolution for the mutation path: creates the backing for
/// guest instances when missing, mirroring `backing_handle(_, true)`.
pub(crate) fn map_owner_handle_create(vm: &mut Vm, h: u32) -> Option<u32> {
    match vm.heap.get(h) {
        Some(Obj::Instance { .. }) => {
            let bh = backing_handle(vm, h, true)?;
            match vm.heap.get(bh) {
                Some(Obj::Host {
                    state: HostState::Map(_),
                    ..
                }) => Some(bh),
                _ => None,
            }
        }
        Some(Obj::Host {
            state: HostState::Map(_),
            ..
        }) => Some(h),
        _ => None,
    }
}

/// Read-side pairs for any map-typed value — host maps and guest Map
/// implementations whose backing store resolves (`map_pairs` in
/// collect.rs covers the field-scanning views).
pub(crate) fn map_pairs_of(vm: &Vm, h: u32) -> Vec<(V, V)> {
    // Host `Collections$UnmodifiableMap` wrappers carry their backing in
    // the same P_UNMOD_BACKING pseudo key the list wrappers use — reads
    // must see through them exactly like the JDK delegates, or
    // `new HashMap<>(unmodifiableMap)` copies seed empty (same family as
    // the cont.7874 list leaf; Map.of output is wrapper-shaped too).
    let h = unmod_resolved(vm, h);
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Map(m),
            ..
        }) => m.clone(),
        Some(Obj::Instance { .. }) => {
            match guest_map_backing(vm, h, 8).and_then(|bh| vm.heap.get(bh)) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m.clone(),
                _ => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

fn map_key_eq(vm: &mut Vm, a: V, b: V) -> bool {
    // Strings compare by content across representations — a canonical
    // Obj::Str key and a host/dex-instance key with the same text are
    // the same key in java, regardless of how either hashes.
    if let (V::Ref(ah), V::Ref(bh)) = (a, b) {
        if ah != 0 && bh != 0 {
            if let (Some(ta), Some(tb)) = (s(vm, ah), s(vm, bh)) {
                let a_stry = matches!(
                    vm.heap.get(ah),
                    Some(Obj::Str(_))
                        | Some(Obj::Host {
                            state: HostState::StrBuf(_),
                            ..
                        })
                );
                let b_stry = matches!(
                    vm.heap.get(bh),
                    Some(Obj::Str(_))
                        | Some(Obj::Host {
                            state: HostState::StrBuf(_),
                            ..
                        })
                );
                if a_stry && b_stry {
                    return ta == tb;
                }
            }
        }
    }
    collect::elem_eq(vm, a, b).unwrap_or_else(|_| value_eq(vm, a, b))
}

pub(crate) fn map_pairs_for_lookup(vm: &Vm, h: u32) -> Vec<(V, V)> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Map(m),
            ..
        }) => m.clone(),
        Some(Obj::Instance { .. }) => {
            match guest_map_backing(vm, h, 8).and_then(|bh| vm.heap.get(bh)) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m.clone(),
                _ => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

/// Pseudo-field keys for the map hash-index accelerator. The index
/// object (`HostState::MapIndex`) hangs off the owning host object's
/// fields, so it shares the map's lifetime exactly — no Vm-side
/// table, no handle-recycle hazard. The mutation generation bumps on
/// every `map_mut` checkout; a mismatch invalidates the index.
pub const P_MAP_INDEX: u32 = u32::MAX - 6000;
/// Mutation generation counter backing the map hash index.
pub const P_MAP_MUTGEN: u32 = u32::MAX - 6001;

/// Hash used to pre-filter map scans. Java's contract makes equal
/// keys hash equal, so a mismatch proves inequality *without* the
/// structural equality walk. Strings/primitives hash exactly; guest
/// objects go through their own `hashCode` once per handle, memoized
/// on the Vm.
/// `cache_ok` must be false for LOOKUP keys: Java evaluates
/// `key.hashCode()` fresh on every lookup, and a cached value is plain
/// wrong for mutable objects. The canonical breakage is the mutated
/// prototype-key pattern (arity's symbol table): one shared key instance
/// re-mutated per lookup — the cached first-mutation hash silently
/// mismatches every later name, equals is never consulted, and every
/// lookup after the first misses (cont.1460). Entry keys stay cacheable:
/// their semantic hash is frozen at insertion time, which the lazy
/// cache approximates.
fn key_hash(vm: &mut Vm, k: V, cache_ok: bool) -> Option<i32> {
    match k {
        V::Ref(0) => Some(0),
        V::Ref(h) => {
            if cache_ok {
                if let Some(cached) = vm.key_hashes.get(&h) {
                    return Some(*cached);
                }
            }
            let exact = matches!(
                vm.heap.get(h),
                Some(Obj::Str(_))
                    | Some(Obj::Host {
                        state: HostState::Slot(_),
                        ..
                    })
            );
            if exact {
                return match collect::hash_of_pub(vm, k) {
                    V::I32(i) => Some(i),
                    _ => None,
                };
            }
            if crate::dbg_flag("OVELO_KEYHASHDBG") {
                let cn = class_of(vm, V::Ref(h));
                if cn.contains("ParserIndex") || cn.contains("SerializerIndex") {
                    eprintln!("[keyhash] h{h} class={cn} pre-call");
                }
            }
            let hashed = match vm.call_virtual_rt(h, "hashCode", &[]) {
                Ok(Some(v)) => {
                    if crate::dbg_flag("OVELO_KEYHASHDBG") {
                        let cn = class_of(vm, V::Ref(h));
                        if cn.contains("ParserIndex") || cn.contains("SerializerIndex") {
                            eprintln!("[keyhash] h{h} guest-hashCode -> {:?}", i32v(v));
                        }
                    }
                    Some(i32v(v))
                }
                _ => {
                    // A java/lang/String held as a dex Instance (rather
                    // than the canonical Obj::Str) has no dex hashCode
                    // override and the host one cannot see its content —
                    // the fallback identity hash then breaks the map
                    // pre-filter: equal keys hash differently and the
                    // scan skips them (the counter "timestamp" leaf —
                    // lookup hash 4525/5639/29485 vs content 55126294
                    // while eq was true). Content-hash whenever the
                    // string extraction succeeds.
                    match s(vm, h) {
                        Some(t) if matches!(
                            vm.heap.get(h),
                            Some(Obj::Instance { .. }) | Some(Obj::Host { .. })
                        ) =>
                        {
                            Some(t.encode_utf16()
                                .fold(0i32, |a, c| a.wrapping_mul(31).wrapping_add(c as i32)))
                        }
                        _ => match collect::hash_of_pub(vm, k) {
                            V::I32(i) => Some(i),
                            _ => None,
                        },
                    }
                }
            };
            if crate::dbg_flag("OVELO_KEYHASHDBG") {
                let cn = class_of(vm, V::Ref(h));
                if cn.contains("ParserIndex") || cn.contains("SerializerIndex") {
                    eprintln!("[keyhash] h{h} final -> {hashed:?}");
                }
            }
            if cache_ok {
                if let Some(v) = hashed {
                    vm.key_hashes.insert(h, v);
                }
            }
            hashed
        }
        V::I32(i) => Some(i),
        V::I64(i) => Some((i ^ (i >> 32)) as i32),
        _ => None,
    }
}

pub(crate) fn map_key_pos(vm: &mut Vm, h: u32, k: V) -> Option<usize> {
    // java TreeMap key equality runs EXCLUSIVELY through the comparator:
    // keys the comparator calls equal collapse into one entry regardless
    // of value-equality or hash (case-insensitive key maps, normalized
    // keys). The hash-index machinery is semantically invalid for them —
    // comparator-equal keys need not share hashes — so a comparator-
    // carrying map scans linearly with compare()==0. Key shared with
    // collect.rs's P_TREE_COMPARATOR (u32::MAX - 1507).
    let tree_cmp = pseudo_get(vm, h, u32::MAX - 1507);
    if let Some(V::Ref(cmp)) = tree_cmp {
        if cmp != 0 {
            let n = map_pairs_len(vm, h);
            for pos in 0..n {
                let Some(ek) = map_pair_key_at(vm, h, pos) else {
                    continue;
                };
                if matches!((ek, k), (V::Ref(a), V::Ref(b)) if a == b) {
                    return Some(pos);
                }
                let ordering = vm
                    .call_virtual(cmp, "compare", &[ek, k])
                    .ok()
                    .flatten()
                    .map(i32v)
                    .unwrap_or(1);
                if ordering == 0 {
                    return Some(pos);
                }
            }
            return None;
        }
    }
    let pairs_len = map_pairs_len(vm, h);
    // IdentityHashMap keys compare by REFERENCE identity only — java's
    // deliberate inversion of the Map contract for identity-keyed
    // caches. Routing it through the generic value-equality walk
    // collapsed equal-content distinct keys into one entry (defect
    // #132). Identity mode also skips the hash prefilter since
    // identityHashCode semantics differ from the content hash.
    let identity_mode = match vm.heap.get(h) {
        Some(Obj::Host { desc, .. }) => desc.contains("IdentityHashMap"),
        _ => false,
    };
    let kh = if identity_mode { None } else { key_hash(vm, k, false) };
    let dbg_ts = crate::dbg_flag("OVELO_MAPDBG")
        && matches!(k, V::Ref(kh2) if matches!(vm.heap.get(kh2), Some(Obj::Str(s)) if s == "timestamp")
            || matches!(vm.heap.get(kh2), Some(Obj::Instance{..}) | Some(Obj::Host{..}) if s(vm, kh2).as_deref() == Some("timestamp")));
    // Hash-indexed candidate selection: for backings past the small-map
    // threshold, scan only the bucket matching the lookup hash instead
    // of every entry. The candidates are verified with the exact same
    // hash+eq walk the linear scan used, so semantics are unchanged —
    // the index only chooses WHICH positions get scanned. The eq
    // callbacks can re-enter dex and even mutate the map; candidate
    // keys are captured up front so the scan itself never holds a heap
    // borrow across them (same snapshot semantics as the old clone).
    let indexed = if pairs_len >= 16 {
        map_index_candidates(vm, h, kh, pairs_len)
    } else {
        None
    };
    let scan_positions: Vec<usize> = match indexed {
        Some(cands) => cands,
        None => (0..pairs_len).collect(),
    };
    // Capture candidate keys piecewise instead of cloning the whole
    // pairs vector — the clone made every lookup O(n) even before the
    // scan. Keys are copied up front so the eq/hash callbacks below
    // (which can re-enter dex and mutate the map) never interleave
    // with a heap borrow — the same snapshot semantics the full clone
    // provided, at candidate-set cost.
    let candidates: Vec<(usize, V)> = scan_positions
        .iter()
        .filter_map(|pos| map_pair_key_at(vm, h, *pos).map(|ek| (*pos, ek)))
        .collect();
    for (i, ek) in candidates {
        // Identity always compares equal — and short-circuits before
        // any hashing or structural walk.
        let identical = matches!((ek, k), (V::Ref(a), V::Ref(b)) if a == b);
        if identical {
            return Some(i);
        }
        let ekh = key_hash(vm, ek, true);
        if dbg_ts {
            let krep = if let V::Ref(kh3) = k {
                match vm.heap.get(kh3) {
                    Some(Obj::Str(_)) => "Str",
                    Some(Obj::Instance { .. }) => "Instance",
                    Some(Obj::Host { .. }) => "Host",
                    Some(Obj::Array{..}) => "Array",
                    _ => "other",
                }
            } else {
                "prim"
            };
            let kstr = if let V::Ref(kh3) = k { s(vm, kh3) } else { None };
            eprintln!(
                "[mapdbg] pos i={i} ek={ek:?} khash={kh:?} ekhash={ekh:?} eq={} krep={krep} kstr={kstr:?}",
                map_key_eq(vm, ek, k)
            );
        }
        if let (Some(want), Some(got)) = (kh, ekh) {
            if want != got {
                continue;
            }
        }
        let eqr = if identity_mode {
            matches!((ek, k), (V::Ref(a), V::Ref(b)) if a == b)
                || matches!((ek, k), (V::Ref(0), V::Ref(0)))
        } else {
            map_key_eq(vm, ek, k)
        };
        if crate::dbg_flag("OVELO_KEYHASHDBG") {
            let cn = if let V::Ref(kh9) = k { class_of(vm, V::Ref(kh9)) } else { String::new() };
            if cn.contains("ParserIndex") {
                let ekc = if let V::Ref(eh9) = ek { class_of(vm, V::Ref(eh9)) } else { format!("{ek:?}") };
                eprintln!("[keypos] lookup h? class={cn} vs entry[{i}] class={ekc} hash want={kh:?} got={ekh:?}");
            }
        }
        if eqr {
            return Some(i);
        }
    }
    if crate::dbg_flag("OVELO_KEYHASHDBG") {
        if let V::Ref(kh9) = k {
            let cn = class_of(vm, V::Ref(kh9));
            if cn.contains("ParserIndex") {
                eprintln!("[keypos] lookup MISS class={cn} khash={kh:?}");
            }
        }
    }
    None
}

/// Pairs length of any map-typed value without cloning the vector.
fn map_pairs_len(vm: &Vm, h: u32) -> usize {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Map(m),
            ..
        }) => m.len(),
        Some(Obj::Instance { .. }) => {
            match guest_map_backing(vm, h, 8).and_then(|bh| vm.heap.get(bh)) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m.len(),
                _ => 0,
            }
        }
        _ => 0,
    }
}

/// Key at a vec position, fetched piecewise — one bounded heap access,
/// no full-vector clone.
fn map_pair_key_at(vm: &Vm, h: u32, pos: usize) -> Option<V> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Map(m),
            ..
        }) => m.get(pos).map(|(k, _)| *k),
        Some(Obj::Instance { .. }) => {
            match guest_map_backing(vm, h, 8).and_then(|bh| vm.heap.get(bh)) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m.get(pos).map(|(k, _)| *k),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Candidate positions for a lookup from the owner's hash index —
/// building or rebuilding the index when the generation or length
/// diverges. Returns None when indexing is unavailable (owner not
/// resolvable, or the lookup hash is None — which must scan all
/// entries since the None pre-filter never excludes).
fn map_index_candidates(vm: &mut Vm, h: u32, kh: Option<i32>, pairs_len: usize) -> Option<Vec<usize>> {
    let owner = map_owner_handle(vm, h)?;
    kh?;
    let want_hash = kh?;
    let gen = map_mutgen(vm, owner);
    // Validate the existing index: generation match plus length match.
    // The generation alone cannot catch remove+repush sequences that
    // restore length, which is exactly what the generation bump covers
    // — length drift covers direct pushes that skipped maintenance.
    let valid = match pseudo_get(vm, owner, P_MAP_INDEX) {
        Some(V::Ref(ih)) => match vm.heap.get(ih) {
            Some(Obj::Host {
                state: HostState::MapIndex {
                    generation,
                    pairs_len: plen,
                    ..
                },
                ..
            }) => *generation == gen && *plen as usize == pairs_len,
            _ => false,
        },
        _ => false,
    };
    if !valid {
        map_index_rebuild(vm, owner, h)?;
    }
    // Read the bucket. Positions are stored in insertion order within
    // each bucket; merging with the none-positions and sorting
    // ascending reproduces the linear scan's first-match-wins order.
    let ih = match pseudo_get(vm, owner, P_MAP_INDEX) {
        Some(V::Ref(ih)) => ih,
        _ => return None,
    };
    let (bucket, none_pos) = match vm.heap.get(ih) {
        Some(Obj::Host {
            state:
                HostState::MapIndex {
                    by_hash,
                    none_positions,
                    ..
                },
            ..
        }) => (
            by_hash.get(&want_hash).cloned().unwrap_or_default(),
            none_positions.clone(),
        ),
        _ => return None,
    };
    let mut out: Vec<usize> = bucket.iter().map(|p| *p as usize).collect();
    out.extend(none_pos.iter().map(|p| *p as usize));
    out.sort_unstable();
    Some(out)
}

/// Rebuild the owner's hash index from the live pairs vector. Dex
/// hashCode callbacks during the build can re-enter and even mutate
/// the map — the generation is captured up front and re-verified
/// before publishing, so a mutated mid-build index is simply
/// discarded and the next lookup retries.
fn map_index_rebuild(vm: &mut Vm, owner: u32, h: u32) -> Option<()> {
    let gen0 = map_mutgen(vm, owner);
    let pairs = map_pairs_for_lookup(vm, h);
    let plen = pairs.len();
    let mut by_hash: std::collections::HashMap<i32, Vec<u32>> = std::collections::HashMap::new();
    let mut none_positions: Vec<u32> = Vec::new();
    for (i, (ek, _)) in pairs.iter().enumerate() {
        match key_hash(vm, *ek, true) {
            Some(eh) => by_hash.entry(eh).or_default().push(i as u32),
            None => none_positions.push(i as u32),
        }
    }
    // Bail if mutation interleaved — the captured positions may bear
    // no relation to the current layout.
    if map_mutgen(vm, owner) != gen0 {
        return None;
    }
    if map_pairs_len_live(vm, owner) != plen {
        return None;
    }
    let ih = host(
        vm,
        "Ljava/util/HashMap;",
        HostState::MapIndex {
            by_hash,
            none_positions,
            generation: gen0,
            pairs_len: plen as u32,
        },
    );
    if let V::Ref(handle) = ih {
        pseudo_set(vm, owner, P_MAP_INDEX, V::Ref(handle));
    }
    Some(())
}

/// Live pairs length of the owner's backing without cloning.
fn map_pairs_len_live(vm: &Vm, owner: u32) -> usize {
    match vm.heap.get(owner) {
        Some(Obj::Host {
            state: HostState::Map(m),
            ..
        }) => m.len(),
        _ => 0,
    }
}

pub(crate) fn map_get(vm: &mut Vm, h: u32, k: V) -> Option<V> {
    let i = map_key_pos(vm, h, k);
    // OVELO_MAPDBG=<substring>: trace get/put for string keys containing
    // it — pinned the counter "timestamp" template substitution leaf.
    if let Some(f) = std::env::var_os("OVELO_MAPDBG") {
        let f = f.to_string_lossy().to_string();
        if !f.is_empty() {
            if let V::Ref(kh) = k {
                if let Some(Obj::Str(sk)) = vm.heap.get(kh) {
                    if sk.contains(&f) || f == "*" {
                        let pairs = map_pairs_for_lookup(vm, h);
                        let keys: Vec<String> = pairs
                            .iter()
                            .filter_map(|(ek, _)| match ek {
                                V::Ref(eh) => match vm.heap.get(*eh) {
                                    Some(Obj::Str(es)) => Some(es.clone()),
                                    _ => Some("?".into()),
                                },
                                _ => None,
                            })
                            .collect();
                        if keys.iter().any(|k| k.contains("timestamp")) || f != "*" || sk.len() < 40 {
                            let val = i.and_then(|pos| {
                                let pairs = map_pairs_for_lookup(vm, h);
                                pairs.get(pos).map(|(_, v)| *v)
                            });
                            let vdesc = match val {
                                Some(V::Ref(vh)) if vh != 0 => format!("obj h{vh} {}", crate::jdk::class_of(vm, V::Ref(vh))),
                                Some(V::Ref(_)) => "null".to_string(),
                                Some(other) => format!("{other:?}"),
                                None => "absent".to_string(),
                            };
                            eprintln!("[mapdbg] get {sk:?} hit={} val={vdesc} keys={keys:?}", i.is_some());
                        }
                    }
                }
            }
        }
    }
    if crate::hotflags().clskeydbg {
        if let V::Ref(kh9) = k {
            let iscls = matches!(vm.heap.get(kh9), Some(Obj::Class { .. }))
                || matches!(vm.heap.get(kh9), Some(Obj::Host { desc, .. }) if desc == "Ljava/lang/Class;");
            if iscls {
                let d = crate::jdk::class_desc_of(vm, kh9).unwrap_or_default();
                let form = if matches!(vm.heap.get(kh9), Some(Obj::Class { .. })) { "mirror" } else { "host" };
                eprintln!("[clskey] get h{kh9} desc={d} hit={} form={form}", i.is_some());
                if form == "host" {
                    if let Some(obj) = vm.heap.get(kh9) {
                        let st = match obj {
                            Obj::Host { state, .. } => format!("{state:?}").chars().take(100).collect::<String>(),
                            _ => "nonhost".into(),
                        };
                        let pd = crate::jdk::pseudo_get(vm, kh9, crate::jdk::P_DATA);
                        eprintln!("[clskey] hostkey-detail h{kh9} state={st} pdata={pd:?}");
                    }
                }
            }
        }
    }
    if crate::hotflags().mapdbg2 {
        if let V::Ref(kh9) = k {
            if kh9 != 0 {
                let kc = crate::jdk::class_of(vm, V::Ref(kh9));
                if kc.contains("Hct") {
                    let nkeys = map_pairs_for_lookup(vm, h).len();
                    eprintln!("[mapdbg2] get key h{kh9} class={kc} hit={} nkeys={nkeys}", i.is_some());
                }
            }
        }
    }
    let i = i?;
    map_pairs_for_lookup(vm, h).get(i).map(|(_, v)| *v)
}

pub(crate) fn map_put(vm: &mut Vm, h: u32, k: V, v: V) -> Option<V> {
    if let Some(f) = std::env::var_os("OVELO_MAPDBG") {
        let f = f.to_string_lossy().to_string();
        if !f.is_empty() {
            if let V::Ref(kh) = k {
                if let Some(Obj::Str(sk)) = vm.heap.get(kh) {
                    if sk.contains(&f) || sk.contains("timestamp") {
                        eprintln!("[mapdbg] put {sk:?}");
                    }
                }
            }
        }
    }
    let pos = map_key_pos(vm, h, k);
    if crate::dbg_flag("OVELO_KEYHASHDBG") {
        if let V::Ref(kh9) = k {
            let cn = class_of(vm, V::Ref(kh9));
            if cn.contains("ParserIndex") {
                eprintln!("[keyput] insert={} class={cn}", pos.is_none());
            }
        }
    }
    // OVELO_CLSKEYDBG: class-keyed map operations — the JNA typeInfoMap
    // byte-miss investigation needs store-vs-lookup handle identity
    // (cont.5462). Log handle + mirror descriptor + hit outcome.
    if crate::hotflags().clskeydbg {
        if let V::Ref(kh9) = k {
            let iscls = matches!(vm.heap.get(kh9), Some(Obj::Class { .. }))
                || matches!(vm.heap.get(kh9), Some(Obj::Host { desc, .. }) if desc == "Ljava/lang/Class;");
            if iscls {
                let d = crate::jdk::class_desc_of(vm, kh9).unwrap_or_default();
                let form = if matches!(vm.heap.get(kh9), Some(Obj::Class { .. })) { "mirror" } else { "host" };
                eprintln!("[clskey] put h{kh9} desc={d} fresh={} form={form}", pos.is_none());
            }
        }
    }
    // Capture pre-mutation index validity BEFORE map_mut's conservative
    // generation bump: the incremental insert maintenance below may only
    // certify the index when it was in-sync up to this put. A stale
    // index (post-remove positions shifted, generation mismatched) that
    // gets incrementally pushed into and re-certified answers lookups
    // at pre-shift positions — removes then strike the WRONG entry and
    // re-puts duplicate keys (live fuzz catch, cont.8220).
    let pre_put_index_valid = map_owner_handle(vm, h).is_some_and(|owner| {
        match pseudo_get(vm, owner, P_MAP_INDEX) {
            Some(V::Ref(ih)) => match vm.heap.get(ih) {
                Some(Obj::Host {
                    state: HostState::MapIndex { generation, pairs_len: plen, .. },
                    ..
                }) => {
                    *generation == map_mutgen(vm, owner)
                        && *plen as usize == map_pairs_len(vm, h)
                }
                _ => false,
            },
            _ => false,
        }
    });
    let m = map_mut(vm, h)?;
    if let Some(i) = pos.filter(|i| *i < m.len()) {
        return Some(std::mem::replace(&mut m[i].1, v));
    }
    m.push((k, v));
    let newpos = m.len() - 1;
    // Incremental index maintenance: a push never moves existing
    // positions, so the bucket structure survives inserts intact —
    // only removals invalidate. The hash frozen here is the lookup
    // hash computed above (fresh at insert time), exactly Java's
    // frozen-at-insert semantics. Re-syncing the generation certifies
    // the index again after map_mut's conservative bump.
    if pre_put_index_valid {
        if let Some(owner) = map_owner_handle(vm, h) {
            if let Some(V::Ref(ih)) = pseudo_get(vm, owner, P_MAP_INDEX) {
            let gen = map_mutgen(vm, owner);
            let frozen = key_hash(vm, k, true);
            if let Some(Obj::Host {
                state:
                    HostState::MapIndex {
                        by_hash,
                        none_positions,
                        generation,
                        pairs_len,
                    },
                ..
            }) = vm.heap.get_mut(ih)
            {
                match frozen {
                    Some(fh) => by_hash.entry(fh).or_default().push(newpos as u32),
                    None => none_positions.push(newpos as u32),
                }
                *generation = gen;
                *pairs_len = (newpos + 1) as u32;
            }
        }
    }
    }
    None
}

pub(crate) fn map_remove(vm: &mut Vm, h: u32, k: V) -> Option<V> {
    let i = map_key_pos(vm, h, k)?;
    let m = map_mut(vm, h)?;
    if i >= m.len() {
        return None;
    }
    Some(m.remove(i).1)
}

pub(crate) fn map_len(vm: &Vm, h: u32) -> usize {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Map(m),
            ..
        }) => m.len(),
        Some(Obj::Instance { .. }) => {
            match guest_map_backing(vm, h, 8).and_then(|bh| vm.heap.get(bh)) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m.len(),
                _ => 0,
            }
        }
        _ => 0,
    }
}

pub(crate) fn slot_of(vm: &Vm, h: u32) -> Option<V> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Slot(v),
            ..
        }) => Some(*v),
        // Exact-decimal BigDecimals carry their canonical string, not a
        // slot — numeric consumers (Number coercion, DecimalFormat)
        // read the f64 approximation exactly as they did under the old
        // representation.
        Some(Obj::Host {
            desc,
            state: HostState::StrBuf(text),
            ..
        }) if desc == "Ljava/math/BigDecimal;" => {
            crate::jdk::math::bd_dec(vm, h).map(|d| V::F64(d.to_f64()))
        }
        Some(Obj::Instance { .. }) | Some(Obj::Host { .. }) => pseudo_get(vm, h, P_SLOT),
        _ => None,
    }
}

/// Write an atomic-style slot value — `HostState::Slot` on host
/// objects, the `P_SLOT` pseudo field on dex instances and host
/// objects without a dedicated slot state (e.g. a `new-instance`
/// `BitSet` minted as `HostState::Empty`).
pub(crate) fn slot_put(vm: &mut Vm, h: u32, v: V) {
    match vm.heap.get_mut(h) {
        Some(Obj::Host {
            state: HostState::Slot(s),
            ..
        }) => *s = v,
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
            fields.insert(P_SLOT, v);
        }
        _ => {}
    }
}

/// `sig` → param descriptors.
pub(crate) fn params(sig: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let Some(end) = sig.find(')') else {
        return out;
    };
    let mut i = 1;
    let b = sig.as_bytes();
    while i < end {
        let st = i;
        while i < end && b[i] == b'[' {
            i += 1;
        }
        if i < end && b[i] == b'L' {
            while i < end && b[i] != b';' {
                i += 1;
            }
            i += 1;
        } else if i < end {
            i += 1;
        }
        out.push(&sig[st..i]);
    }
    out
}

/// `sig` → return descriptor.
pub(crate) fn ret(sig: &str) -> &str {
    sig.split_once(')').map(|(_, r)| r).unwrap_or("V")
}

/// Best-effort extraction of a dex drawable's visible fill color.
pub fn mine_dex_fill_color(vm: &mut Vm, dh: u32) {
    view::mine_dex_fill_color(vm, dh)
}

/// Return the runtime class descriptor of a guest or host object.
pub fn class_of(vm: &Vm, v: V) -> String {
    match v {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Instance { class_idx, .. }) => {
                vm.type_desc_of(*class_idx).unwrap_or_else(|_| OBJ.into())
            }
            Some(Obj::Host { desc, .. }) => desc.clone(),
            Some(Obj::Str(_)) => STRING.into(),
            Some(Obj::Class { .. }) => "Ljava/lang/Class;".into(),
            Some(Obj::Array { elem, .. }) => format!("[{elem}"),
            Some(Obj::Throwable { descriptor, .. }) => descriptor.clone(),
            None => OBJ.into(),
        },
        V::I32(_) => "I".into(),
        V::I64(_) => "J".into(),
        V::F32(_) => "F".into(),
        V::F64(_) => "D".into(),
    }
}

/// Whether a class descriptor names the compose view host. Exact match
/// on `AndroidComposeView` covers unobfuscated apps; R8-renamed classes
/// keep their package in practice (orgzly: `Landroidx/compose/ui/platform/j;`
/// style), so the widened package match keeps compose integration working
/// for obfuscated apps. Within that package the compose view host is the
/// only view-like ancestor hit-test walks encounter, so over-matching is
/// not a practical risk. See investigating.md cont.265.
pub(crate) fn is_compose_view_desc(desc: &str) -> bool {
    desc.contains("AndroidComposeView") || desc.contains("androidx/compose/ui/platform/")
}

// ---------------------------------------------------------------------
// dispatch

/// Try host behavior for a method on a class with no DEX code.
pub(crate) fn call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    if std::env::var_os("OVELO_FUTDBG").is_some() && name == "get" && class.contains("oncurrent") {
        eprintln!("[futdbg] jdk::call enter {class}.{name} sig={sig}");
    }
    let out = call_inner(vm, class, name, sig, args);
    // cont.7527 defect #32: builtin arms of the host_throw side-channel
    // (io/crypto/cert/nio/android throw paths) never converted through
    // the production invoke dispatch — the only two conversion sites
    // sat in registered-host closure paths, so cert expiry and bounds
    // failures vanished silently AND leaked into whatever unrelated
    // registered host call happened next. Convert at the builtin
    // boundary: an armed throw IS the result of this operation.
    if let Some(h) = vm.host_throw.take() {
        return Err(crate::E::Throw(h));
    }
    out
}

fn call_inner(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    // Desugared `j$.*` mirrors `java.*` — dispatch on the canonical name.
    let canon;
    let class = if class.starts_with("Lj$/") {
        canon = class.replacen("Lj$/", "Ljava/", 1);
        &canon
    } else {
        class
    };
    // androidx.sqlite bundled-driver JNI natives — Room3 bypasses the
    // android.database layer entirely, so route them before the generic
    // modules (which never see androidx owners).
    // androidx fragment lifecycle bookkeeping — internal state-tracker
    // writes whose only consumer is the state-loss guard on commit; the
    // host fragment path never recreates from saved state, so the flag
    // is unobservable. Absorbing keeps the stub census on real defects.
    if (name == "noteStateNotSaved"
        && matches!(
            class,
            "Landroidx/fragment/app/FragmentManager;"
                | "Landroidx/fragment/app/FragmentController;"
                | "Landroidx/fragment/app/Fragment;"
        ))
        || (name == "setIsStateSaved" && class == "Landroidx/fragment/app/FragmentManagerViewModel;")
    {
        return Ok(Some(None));
    }
    if class.starts_with("Landroidx/sqlite/driver/bundled/") {
        if let Some(r) = db::bundled_call(vm, name, args)? {
            return Ok(Some(r));
        }
    }
    if class.starts_with("Lorg/chromium/") {
        if let Some(r) = glue::glue_call(vm, class, name, args)? {
            return Ok(Some(r));
        }
    }
    // feeder's gomobile feed parser bridge — implemented host-side
    // because the full Go runtime cannot execute without svc
    // interposition (cont.7495). Class name is JNI-stable (binding
    // names survive R8 since the native side keys on them).
    // print/println boolean+char fidelity: the io lanes are
    // signature-blind, so print(true) printed "1" and print('a')
    // printed "97" — every debug/log line with a boolean or char was
    // wrong. The exact overload is known here: rewrite the argument to
    // its canonical text before the lanes see it.
    if matches!(name, "print" | "println")
        && (class == "Ljava/io/PrintStream;" || class == "Ljava/io/PrintWriter;")
    {
        if sig.starts_with("(Z)") && args.len() > 1 {
            let args2: Vec<V> = args
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    if i == 1 {
                        jstr(vm, if i32v(*v) != 0 { "true" } else { "false" })
                    } else {
                        *v
                    }
                })
                .collect();
            return call_inner(vm, class, name, "(Ljava/lang/Object;)V", &args2);
        } else if sig.starts_with("(C)") && args.len() > 1 {
            let args2: Vec<V> = args
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    if i == 1 {
                        let c = char::from_u32(i32v(*v) as u32).unwrap_or('\u{fffd}');
                        jstr(vm, &c.to_string())
                    } else {
                        *v
                    }
                })
                .collect();
            return call_inner(vm, class, name, "(Ljava/lang/Object;)V", &args2);
        }
    }
    if class == "Lgofeedandroid/Gofeedandroid;" {
        if let Some(r) = gofeed::gofeed_call(vm, name, args)? {
            return Ok(Some(r));
        }
    }
    // junit Assert — some release apps accidentally bundle junit
    // (asserts in shared utility code). The contract is real: throw
    // AssertionError on failure, pass silently otherwise.
    if class == "Ljunit/framework/Assert;"
        && matches!(
            name,
            "assertNotNull" | "assertNull" | "assertTrue" | "assertFalse" | "fail" | "assertSame" | "assertNotSame"
        )
    {
        let msg = args
            .first()
            .and_then(|v| sv(vm, *v))
            .unwrap_or_default();
        let failed = match name {
            // Both overloads exist: (Object) and (String, Object). With
            // one arg the object under test is args[0]; with two, args[1].
            "assertNotNull" => {
                let obj = if args.len() == 1 { args.first() } else { args.get(1) };
                matches!(obj, Some(V::Ref(0)))
            }
            "assertNull" => {
                let obj = if args.len() == 1 { args.first() } else { args.get(1) };
                matches!(obj, Some(V::Ref(h)) if *h != 0)
            }
            "assertTrue" | "assertFalse" => {
                let idx = if args.len() == 1 { 0 } else { 1 };
                let cond = args.get(idx).map(|v| i32v(*v)).unwrap_or(0) != 0;
                (name == "assertTrue") != cond
            }
            "fail" => true,
            "assertSame" | "assertNotSame" => {
                let same = match (args.get(1), args.get(2)) {
                    (Some(V::Ref(a)), Some(V::Ref(b))) => a == b,
                    _ => false,
                };
                (name == "assertSame") != same
            }
            _ => false,
        };
        return if failed {
            Err(vm.throw_builtin("Ljava/lang/AssertionError;", &msg))
        } else {
            Ok(Some(None))
        };
    }
    // Annotation mirrors are minted as host objects typed by the
    // annotation interface, their Map state carrying the declared
    // element name→value pairs. A member read (`subscribe.priority()`)
    // answers the stored element; absent elements fall to the zero/null
    // of the return type, which matches the dominant annotation
    // defaults (priority=0, sticky=false). Platform and java.util
    // classes are excluded so Map-state host collections never match.
    // org.json objects are also Host::Map-shaped but have REAL host
    // implementations in io.rs — the mirror fallback stubbed every no-arg
    // method on them (length()=0, toString()=null), which is what produced
    // countaway's empty backup writes. Exclude the org.json family.
    // JDK-owned annotation interfaces (java.lang.annotation.Retention,
    // Target, ...) are pure member surfaces — reflection-heavy libraries
    // interrogate them for meta-annotation values, and no real host
    // implementation exists to protect. Carve the family back in.
    if (!class.starts_with("Ljava/") || class.starts_with("Ljava/lang/annotation/"))
        && !class.starts_with("Landroid/")
        && !class.starts_with("Lorg/json/")
    {
        if let Some(V::Ref(h)) = args.first().copied() {
            let hit = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Map(pairs),
                    ..
                }) => pairs
                    .iter()
                    .find(|(k, _)| sv(vm, *k).as_deref() == Some(name))
                    .map(|(_, v)| *v),
                _ => None,
            };
            if let Some(v) = hit {
                return Ok(Some(Some(v)));
            }
            // Absent element: the member's real default lives in the
            // dex AnnotationDefault item, and `annotation_method_value`
            // (lib.rs bodiless path) reads exactly that. Returning the
            // return type's zero here was an approximation that shadowed
            // the genuine default — ormlite's `@DatabaseTable.daoClass`
            // (default `void.class`) answered null, breaking every
            // derived table config (manman, cont.1391). Fall through so
            // the dex-accurate path answers instead.
        }
    }
    // AccessController.doPrivileged just runs the action — there is no
    // security manager, but the wrapped classloading/crypto/IO must
    // still execute. A stubbed null here silently drops whatever the
    // action was meant to produce.
    if class == "Ljava/security/AccessController;" && name == "checkPermission" {
        // Android retired SecurityManager; AccessController is retained only
        // for source compatibility and its permission check is a no-op.
        return Ok(Some(None));
    }
    if (class == "Ljava/security/AccessController;" || class == "Ljavax/security/auth/Subject;")
        && name == "doPrivileged"
    {
        if let Some(V::Ref(action)) = args.first().copied() {
            if action != 0 {
                let r = vm.call_virtual_rt(action, "run", &[])?;
                return Ok(Some(Some(r.unwrap_or(V::Ref(0)))));
            }
        }
        return Ok(Some(Some(V::Ref(0))));
    }
    // java.util.logging — nearly every library (okhttp, smbj, BC)
    // configures loggers; returning real objects instead of stub-nulls
    // avoids NPE cascades in logging setup. Behavior stays silent.
    if class.starts_with("Ljava/util/logging/") {
        if let Some(r) = jul_call(vm, class, name, args) {
            return Ok(Some(r));
        }
    }
    if class.starts_with("Ljava/sql/") {
        if let Some(r) = sql_call(vm, class, name, sig, args)? {
            return Ok(Some(r));
        }
    }
    if let Some(r) = math::call(vm, class, name, sig, args)? {
        if crate::dbg_flag("OVELO_OBSDBG") && matches!(name, "registerObserver" | "attachViewToParent") {
            eprintln!("[obsdbg] answered-by-math class={class}");
        }
        return Ok(Some(r));
    }
    if let Some(r) = lang::call(vm, class, name, sig, args)? {
        if crate::dbg_flag("OVELO_OBSDBG") && matches!(name, "registerObserver" | "attachViewToParent") {
            eprintln!("[obsdbg] answered-by-lang class={class}");
        }
        return Ok(Some(r));
    }
    if let Some(r) = util::call(vm, class, name, sig, args)? {
        if crate::dbg_flag("OVELO_OBSDBG") && matches!(name, "registerObserver" | "attachViewToParent") {
            eprintln!("[obsdbg] answered-by-util class={class}");
        }
        return Ok(Some(r));
    }
    if let Some(r) = text::call(vm, class, name, sig, args)? {
        if crate::dbg_flag("OVELO_OBSDBG") && matches!(name, "registerObserver" | "attachViewToParent") {
            eprintln!("[obsdbg] answered-by-text class={class}");
        }
        return Ok(Some(r));
    }
    if let Some(r) = collect::call(vm, class, name, sig, args)? {
        if crate::dbg_flag("OVELO_OBSDBG") && matches!(name, "registerObserver" | "attachViewToParent") {
            eprintln!("[obsdbg] answered-by-collect class={class}");
        }
        return Ok(Some(r));
    }
    if let Some(r) = io::call(vm, class, name, sig, args)? {
        if crate::dbg_flag("OVELO_OBSDBG") && matches!(name, "registerObserver" | "attachViewToParent") {
            eprintln!("[obsdbg] answered-by-io class={class}");
        }
        return Ok(Some(r));
    }
    if let Some(r) = time::call(vm, class, name, sig, args)? {
        if crate::dbg_flag("OVELO_OBSDBG") && matches!(name, "registerObserver" | "attachViewToParent") {
            eprintln!("[obsdbg] answered-by-time class={class}");
        }
        return Ok(Some(r));
    }
    if let Some(r) = android::call(vm, class, name, sig, args)? {
        if crate::dbg_flag("OVELO_OBSDBG") && matches!(name, "registerObserver" | "attachViewToParent") {
            eprintln!("[obsdbg] answered-by-android class={class}");
        }
        return Ok(Some(r));
    }
    if let Some(r) = gfx::call(vm, class, name, sig, args)? {
        if crate::dbg_flag("OVELO_OBSDBG") && matches!(name, "registerObserver" | "attachViewToParent") {
            eprintln!("[obsdbg] answered-by-gfx class={class}");
        }
        return Ok(Some(r));
    }
    if let Some(r) = gl::call_static(vm, class, name, sig, args)? {
        return Ok(Some(r));
    }
    if let Some(r) = gl::call(vm, class, name, sig, args)? {
        return Ok(Some(r));
    }
    // Universal Object-semantics methods (toString/hashCode/equals/…)
    // are the BASE implementations — every module's class-specific
    // override must win first, so this arm runs last. Before this
    // reorder, universal shadowed content-wise implementations in
    // modules unless each was individually exempted (the growing
    // exemption list at the top of `universal` was the symptom).
    if let Some(r) = universal(vm, class, name, sig, args)? {
        return Ok(Some(r));
    }
    Ok(None)
}

/// Should `equals` on this receiver defer to dex dispatch?
/// Semantics collapse cleanly for dex-instance receivers:
/// - same handle -> identity true is correct regardless of any override
///   (Java reflexivity), so the universal fallback may answer it;
/// - distinct handles -> defer to dex: an override performs the content
///   comparison, and when no override exists resolution fails and the
///   unhandled stub yields false — which IS the correct identity answer.
///   This keeps Tink wrapper identity (same singleton registered twice)
///   working while letting protobuf schema equality reach xm2.equals.
fn dex_instance_equals_defers(vm: &mut Vm, args: &[V]) -> bool {
    let (a, b) = match (args.first(), args.get(1)) {
        (Some(V::Ref(a)), Some(V::Ref(b))) => (*a, *b),
        _ => return false,
    };
    if a == b || a == 0 {
        return false;
    }
    if !matches!(vm.heap.get(a), Some(Obj::Instance { .. })) {
        return false;
    }
    // List implementations without a dex equals override (protobuf's
    // internal repeated-field lists extend the framework AbstractList)
    // must not defer: dex resolution finds no override and the stub
    // answers false even for content-identical lists. Their equality is
    // answered content-wise in the universal arm below.
    if dex_instance_extends_abstract_coll(vm, a) {
        return false;
    }
    // Deferring only pays when the dex chain actually DECLARES an equals
    // override. When it does not (enums — java.lang.Enum.equals is final
    // and never in dex — and plain data classes), dex resolution walks
    // into host-only territory, fails, and the invoke ERRORS instead of
    // answering the correct identity false: androidx's lifecycle
    // observers compare `Lifecycle.Event` values with equals inside
    // onStateChanged, and the throw killed the whole observer catch-up —
    // the repeatOnLifecycle continuation never resumed and every
    // coroutine-collected data flow (keepassdx recents, entry values)
    // silently never populated.
    vm.has_dex_virtual(a, "equals", &["Ljava/lang/Object;"])
}

/// Does the instance's superclass chain pass through a java.util abstract
/// collection skeleton (AbstractList/AbstractSet/AbstractCollection)? Those
/// classes carry the content-comparing `equals` override in real Java, so
/// content equality is only correct for their descendants — a class that
/// implements java.util.List directly on top of java.lang.Object (compose's
/// SnapshotStateList) inherits Object.equals identity, and content-comparing
/// it reads virtual size()/get(i), which for snapshot-backed state objects
/// records a composition read inside the observation map's own key probing
/// — infinite mutual recursion (F-Droid recompose loop, depth overflow).
pub(crate) fn dex_instance_extends_abstract_coll(vm: &mut Vm, h: u32) -> bool {
    let ci = match vm.heap.get(h) {
        Some(Obj::Instance { class_idx, .. }) => *class_idx,
        _ => return false,
    };
    let desc = match vm.type_desc_of(ci) {
        Ok(d) => d,
        Err(_) => return false,
    };
    thread_local! {
        static ACOLL: std::cell::RefCell<std::collections::HashMap<String, bool>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
    }
    if let Some(hit) = ACOLL.with(|c| c.borrow().get(&desc).copied()) {
        return hit;
    }
    let mut found = false;
    let mut cur = Some(desc.clone());
    for _ in 0..40 {
        let Some(d) = cur else { break };
        if d == "Ljava/lang/Object;" {
            break;
        }
        // Only AbstractList's content-equality semantics are implemented
        // by the universal arm below; other abstract skeletons defer as
        // before rather than changing dispatch shape here.
        if d == "Ljava/util/AbstractList;" || d == "Ljava/util/AbstractSequentialList;" {
            found = true;
            break;
        }
        cur = vm.super_desc(&d);
    }
    ACOLL.with(|c| c.borrow_mut().insert(desc, found));
    found
}

/// Methods that mean the same thing on every object.
thread_local! {
    pub(crate) static INLINE_RUN_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

pub(crate) fn universal(vm: &mut Vm, class: &str, name: &str, sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    // cont.1733: fire for ANY owner class, not just the base interface —
    // dex invoke-interface sites name the concrete annotation interface
    // as the owner (ACRA: ReportsCrashes;.annotationType() — the receiver
    // is still the host annotation proxy, and the method only exists on
    // annotations, so name+sig on a host receiver IS the contract).
    if name == "annotationType" && sig == "()Ljava/lang/Class;" {
        let v = match args.first() {
            Some(V::Ref(h)) => match vm.heap.get(*h) {
                Some(Obj::Host { desc, .. }) => class_obj(vm, desc.clone()),
                _ => V::Ref(0),
            },
            _ => V::Ref(0),
        };
        return Ok(Some(Some(v)));
    }
    if crate::dbg_flag("OVELO_CTXDBG") && matches!(name, "plus" | "minusKey" | "fold") {
        let recv_host = matches!(args.first(), Some(V::Ref(h)) if matches!(
            vm.heap.get(*h), Some(Obj::Host { .. })
        ));
        if recv_host {
            eprintln!("[ctxdbg] {name} class={class} recv={}", class_of(vm, args[0]));
        }
    }
    // Static/interface dispatch through Object must still observe the
    // receiver's concrete Point implementation.
    if matches!(name, "toString" | "hashCode") {
        if let Some(V::Ref(h)) = args.first().copied() {
            if vm.dbg_class_of(h) == "Landroid/graphics/Point;" {
                let (x, y) = point_xy(vm, h);
                return Ok(Some(Some(if name == "toString" {
                    jdynstr(vm, &format!("Point({x}, {y})"))
                } else {
                    V::I32(x.wrapping_mul(31).wrapping_add(y))
                })));
            }
        }
    }
    // Framework-superclass virtual-dispatch fidelity (z153): kotlin
    // compiles `editable.toString()` as an Object-keyed invoke; the dex
    // chain walk from a dex INSTANCE (e.g. emoji2's SpannableBuilder —
    // material textfields install its editable factory) stops at the
    // framework boundary, so the override the framework superclass
    // declares (SpannableStringBuilder.toString and the CharSequence
    // reads) never ran and every text extraction degraded to the
    // identity string. AOSP resolution finds the framework override —
    // answer the CharSequence surface from the receiver's text lane.
    if matches!(name, "toString" | "length" | "charAt" | "subSequence") {
        if let Some(V::Ref(h)) = args.first().copied() {
            if h != 0 && matches!(vm.heap.get(h), Some(Obj::Instance { .. })) {
                let mut desc = class_of(vm, V::Ref(h));
                let mut spannable = false;
                for _ in 0..10 {
                    if matches!(
                        desc.as_str(),
                        "Landroid/text/SpannableStringBuilder;"
                            | "Landroid/text/SpannableString;"
                            | "Landroid/text/SpannedString;"
                    ) {
                        spannable = true;
                        break;
                    }
                    match vm.super_desc(&desc) {
                        Some(sup) => desc = sup,
                        None => break,
                    }
                }
                if spannable {
                    let t = text::cs_text(vm, h);
                    return Ok(Some(Some(match name {
                        "toString" => jdynstr(vm, &t),
                        "length" => V::I32(ovelo_dex::utf16_units(&t).len() as i32),
                        "charAt" => {
                            let ci = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                            let units = ovelo_dex::utf16_units(&t);
                            if ci < 0 || ci as usize >= units.len() {
                                V::I32(0)
                            } else {
                                V::I32(units[ci as usize] as i32)
                            }
                        }
                        _ => {
                            // subSequence(start, end) — java indexes UTF-16
                            // units; walk the scalar chars tracking unit
                            // positions so astral characters slice right.
                            let units = ovelo_dex::utf16_units(&t);
                            let bi = i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize;
                            let ei = i32v(args.get(2).copied().unwrap_or(V::I32(0))).max(0) as usize;
                            let sb = bi.min(units.len());
                            let eb = ei.min(units.len()).max(sb);
                            let mut out = String::new();
                            for w in &units[sb..eb] {
                                out.push(char::from_u32(*w as u32).unwrap_or('\u{fffd}'));
                            }
                            jdynstr(vm, &out)
                        }
                    })));
                }
            }
        }
    }
    // Framework-superclass interface dispatch (z164): androidx libraries
    // type future references as the `java.util.concurrent.Future`
    // INTERFACE and invoke through it — the dex chain walk from the
    // concrete receiver (a dex FutureTask subclass like appcompat's
    // PrecomputedTextFutureTask) stops at the framework boundary, the
    // silent lane answered the RECEIVER itself, and the consumer's
    // check-cast of the "result" detonated (it.diab z163: measure died
    // in every pass, RecyclerView step machine corrupted downstream).
    // When the receiver's chain reaches the host-emulated FutureTask,
    // forward the interface surface to that lane.
    if matches!(name, "get" | "isDone" | "isCancelled" | "cancel")
        && class.starts_with("Ljava/util/concurrent/")
    {
        if let Some(V::Ref(h)) = args.first().copied() {
            if h != 0 && matches!(vm.heap.get(h), Some(Obj::Instance { .. })) {
                let mut desc = class_of(vm, V::Ref(h));
                let mut reaches = false;
                for _ in 0..10 {
                    if desc == "Ljava/util/concurrent/FutureTask;" {
                        reaches = true;
                        break;
                    }
                    match vm.super_desc(&desc) {
                        Some(sup) => desc = sup,
                        None => break,
                    }
                }
                if reaches {
                    return collect::call(vm, "Ljava/util/concurrent/FutureTask;", name, sig, args);
                }
            }
        }
    }
    // UUID implements these object operations from its 128-bit value in
    // the collections module; the generic identity/object-id versions
    // would make equal UUIDs and serialized UUID strings unusable.
    // java.time value objects own their ISO/debug representations and
    // value equality. The universal object fallback otherwise wins before
    // the time module and serializes them as generic host dates.
    if class.starts_with("Ljava/time/") && matches!(name, "toString" | "hashCode" | "equals") {
        return Ok(None);
    }
    // CharBuffer.toString exposes its remaining character content; the
    // identity fallback would make Charset decoding produce unusable text.
    if class.contains("CharBuffer") && name == "toString" {
        return Ok(None);
    }
    // java.nio buffers compare and hash by remaining content — identity
    // equality breaks map keys, dedup logic, and test assertions.
    if class.starts_with("Ljava/nio/")
        && class.contains("Buffer;")
        && matches!(name, "equals" | "hashCode" | "compareTo")
    {
        return Ok(None);
    }
    if class == "Ljava/math/BigInteger;" && name == "toString" {
        return Ok(None);
    }
    if matches!(
        class,
        "Ljava/util/UUID;"
            | "Ljava/math/BigDecimal;"
            | "Landroid/graphics/Point;"
            | "Landroid/graphics/Insets;"
            | "Landroid/net/Uri;"
    ) && matches!(name, "toString" | "hashCode" | "equals")
    {
        return Ok(None);
    }
    // ByteArrayOutputStream.toString is a content serialization override
    // in the real JDK — the universal identity fallback shadowed io.rs's
    // implementation, so resource-loading chains that capture text
    // through a byte stream surfaced `java/io/ByteArrayOutputStream@…`
    // as their content (LoanPro's What's-New dialog body).
    if class == "Ljava/io/ByteArrayOutputStream;" && name == "toString" {
        return Ok(None);
    }
    Ok(match name {
        "toString" if ret(sig) == STRING && class != STRING && class != "Ljava/util/BitSet;" => {
            // JSON containers serialize through `json_dump_v`, not the
            // generic `[a, b]` list format — let io::call see them.
            let is_json = matches!(args[0], V::Ref(h) if matches!(
                vm.heap.get(h),
                Some(Obj::Host { desc, .. }) if desc.starts_with("Lorg/json/")
            ));
            if is_json {
                None
            } else {
                let t = v_to_s(vm, args[0]);
                Some(Some(jdynstr(vm, &t)))
            }
        }
        // Exact boxed owners implement value equality themselves below;
        // Object/Number interface dispatches still use this value-aware
        // universal path.
        "hashCode" if class != STRING && class != "Ljava/util/BitSet;" && !lang::primitive_type(class) => {
            Some(Some(lang::hashcode(vm, args)))
        }
        // `Arrays.equals` is a static deep-ish array comparison, not
        // Object.equals; let the collections module implement it. Treating
        // it as identity makes two freshly copied empty input arrays differ,
        // which breaks Compose `rememberSaveable` across recompositions.
        // Classes with content equality implemented in their own modules
        // (UUID bits, Uri string form) must fall through — the universal
        // identity fallback otherwise shadows them (the compareTo shadow
        // class of bug).
        "equals" if class != "Ljava/util/Arrays;"
            && class != "Ljava/util/UUID;"
            && class != "Ljava/util/BitSet;"
            && !desc_is_a(class, "Landroid/net/Uri;")
            && !lang::primitive_type(class)
            && !dex_instance_equals_defers(vm, args) =>
        {
            if crate::dbg_flag("OVELO_EQDBG") {
                eprintln!("[eqdbg] universal-identity-equals {class}");
            }
            // Host collections reaching this universal fallback are
            // instances whose virtual dispatch never found the platform
            // override (the class isn't in any dex) — but java.util
            // collections DO override equals with content comparison,
            // so route them there rather than identity. kotlin's path
            // algebra compares segment lists this way, and identity
            // made every equal list unequal.
            let host_kind = match args.first() {
                Some(V::Ref(h)) if *h != 0 => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::List(_),
                        ..
                    }) => Some(1),
                    Some(Obj::Host {
                        state: HostState::Map(_),
                        ..
                    }) => Some(2),
                    _ => None,
                },
                _ => None,
            };
            if host_kind.is_some() {
                let rh = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                if let Some(V::Ref(oh)) = args
                    .get(1)
                    .copied()
                    .filter(|v| matches!(v, V::Ref(x) if *x != 0))
                {
                    let eq = collect::collections_eq(vm, rh, oh, 0)?.unwrap_or(false);
                    if crate::dbg_flag("OVELO_FILEDBG") {
                        eprintln!("[filedbg] colleq kind={} -> {eq}", host_kind.unwrap_or(0));
                    }
                    return Ok(Some(Some(V::I32(eq as i32))));
                }
                return Ok(Some(Some(V::I32(0))));
            }
            // Dex-instantiated List implementations whose hierarchy has no
            // dex equals override (protobuf repeated-field lists extend the
            // framework AbstractList): content-compare elementwise through
            // virtual size()/get(i), recursing through the same equality
            // semantics for elements. Identity would make content-identical
            // keyset key lists unequal (chompass round-trip).
            if let (Some(V::Ref(rh)), Some(V::Ref(oh))) = (args.first().copied(), args.get(1).copied()) {
                if rh != 0 && oh != 0 && rh != oh
                    && matches!(vm.heap.get(rh), Some(Obj::Instance { .. }))
                    && matches!(vm.heap.get(oh), Some(Obj::Instance { .. }))
                    && dex_instance_extends_abstract_coll(vm, rh)
                    && dex_instance_extends_abstract_coll(vm, oh)
                {
                    let sz = |vm: &mut Vm, h: u32| -> Option<usize> {
                        match vm.call_virtual_rt(h, "size", &[]) {
                            Ok(Some(v)) => Some(crate::jdk::i32v(v) as usize),
                            _ => None,
                        }
                    };
                    if let (Some(sa), Some(sb)) = (sz(vm, rh), sz(vm, oh)) {
                        if sa != sb {
                            return Ok(Some(Some(V::I32(0))));
                        }
                        for i in 0..sa {
                            let ga = vm
                                .call_virtual_rt(rh, "get", &[V::I32(i as i32)])
                                .ok()
                                .flatten()
                                .unwrap_or(V::Ref(0));
                            let gb = vm
                                .call_virtual_rt(oh, "get", &[V::I32(i as i32)])
                                .ok()
                                .flatten()
                                .unwrap_or(V::Ref(0));
                            let same = match (ga, gb) {
                                (V::Ref(x), V::Ref(y)) if x == y => true,
                                (V::Ref(x), V::Ref(y)) if x != 0 && y != 0 => {
                                    // Builtin strings have no dex `equals`
                                    // override to dispatch to — compare
                                    // contents directly, or lists holding
                                    // equal strings never match.
                                    if matches!(
                                        (vm.heap.get(x), vm.heap.get(y)),
                                        (Some(Obj::Str(_)), Some(Obj::Str(_)))
                                    ) {
                                        value_eq(vm, V::Ref(x), V::Ref(y))
                                    } else {
                                        match vm.call_virtual_rt(x, "equals", &[V::Ref(y)]) {
                                            Ok(Some(v)) => crate::jdk::i32v(v) != 0,
                                            _ => false,
                                        }
                                    }
                                }
                                (a, b) => value_eq(vm, a, b),
                            };
                            if !same {
                                return Ok(Some(Some(V::I32(0))));
                            }
                        }
                        return Ok(Some(Some(V::I32(1))));
                    }
                }
            }
            Some(Some(V::I32(
                (args.len() > 1 && value_eq(vm, args[0], args[1])) as i32,
            )))
        }
        "naturalOrder" | "reverseOrder" | "comparing" | "comparingInt" | "comparingLong"
        | "comparingDouble" | "nullsFirst" | "nullsLast" if class == "Ljava/util/Comparator;" => {
            collect::comparator_static(vm, name, args).map(Some)
        }
        "reversed" if class == "Ljava/util/Comparator;" => {
            // Wrap in the reversing mode: Ref-mode comparators dispatch
            // with the operands swapped.
            let inner = args.first().copied().unwrap_or(V::Ref(0));
            Some(Some(host(vm, class, HostState::Slot(inner))))
        }
        "thenComparing" if class == "Ljava/util/Comparator;" => {
            // Copy the source comparator's mode/extractor and link the
            // next comparator as the tie-break chain.
            let c = host(vm, class, HostState::Empty);
            if let (Some(V::Ref(src)), V::Ref(ch)) = (args.first().copied(), c) {
                if let Some(m) = slot_of(vm, src) {
                    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(ch) {
                        *state = HostState::Slot(m);
                    }
                }
                if let Some(f) = pseudo_get(vm, src, collect::P_CMP_KEYFN) {
                    pseudo_set(vm, ch, collect::P_CMP_KEYFN, f);
                }
                if let Some(kcmp) = pseudo_get(vm, src, collect::P_CMP_KEYCMP) {
                    pseudo_set(vm, ch, collect::P_CMP_KEYCMP, kcmp);
                }
                if let Some(next) = args.get(1).copied() {
                    pseudo_set(vm, ch, collect::P_CMP_CHAIN, next);
                }
            }
            Some(Some(c))
        }
        "compare" if class == "Ljava/util/Comparator;" => {
            // Delegate host comparators to the shared implementation —
            // it covers natural/reverse/case-insensitive modes plus the
            // comparing() key extractor and thenComparing chains.
            let this_h = match args.first().copied() {
                Some(V::Ref(h)) => h,
                _ => 0,
            };
            if let Some(cmp) = collect::host_comparator_cmp(vm, this_h, args[1], args[2])? {
                Some(Some(V::I32(cmp)))
            } else {
                Some(Some(V::I32(collect::natural_cmp(vm, args[1], args[2]))))
            }
        }
        "getClass" => {
            let d = class_of(vm, args[0]);
            let out = class_obj(vm, d.clone());
            if crate::dbg_flag("OVELO_IFACEDBG") {
                eprintln!("[iface] getClass receiver={:?} -> {d}", args[0]);
            }
            if crate::dbg_flag("OVELO_EQDBG") && matches!(d.as_str(), "Lkr3;" | "Lwq3;" | "Llr3;") {
                eprintln!("[eqdbg] getClass {d} -> {out:?}");
            }
            Some(Some(out))
        }
        "clone" => {
            // Object.clone() is a shallow copy. Returning the receiver
            // itself lets callers mutate the source through the "clone"
            // (e.g. fossify's `getSortedDirectories`/`mDirs` lists grow
            // forever when clone aliases the input).
            let h = match args[0] {
                V::Ref(h) => h,
                _ => {
                    return Ok(Some(Some(args[0])));
                }
            };
            let copy = match vm.heap.get(h) {
                Some(Obj::Host {
                    class_idx,
                    desc,
                    state: HostState::List(l),
                    fields,
                }) => Some(Obj::Host {
                    class_idx: *class_idx,
                    desc: desc.clone(),
                    state: HostState::List(l.clone()),
                    fields: fields.clone(),
                }),
                Some(Obj::Host {
                    class_idx,
                    desc,
                    state: HostState::Map(m),
                    fields,
                }) => Some(Obj::Host {
                    class_idx: *class_idx,
                    desc: desc.clone(),
                    state: HostState::Map(m.clone()),
                    fields: fields.clone(),
                }),
                Some(Obj::Instance { class_idx, fields, ..}) => Some(Obj::Instance {
                                                                      slots: Box::default(),
                    class_idx: *class_idx,
                    fields: fields.clone(),
                }),
                Some(Obj::Array { elem, data }) => {
                    if crate::dbg_flag("OVELO_CLONEDBG") {
                        eprintln!("[clonedbg] array {elem} len={}", data.len());
                    }
                    Some(Obj::Array {
                        elem: elem.clone(),
                        data: data.clone(),
                    })
                }
                // Strings/class mirrors/other host states: immutable or
                // singleton — aliasing is correct.
                _ => None,
            };
            match copy {
                Some(o) => {
                    let nh = vm.heap.alloc(o);
                    Some(Some(V::Ref(nh)))
                }
                None => Some(Some(args[0])),
            }
        }
        // kotlinx MainCoroutineDispatcher.getImmediate() returns the
        // dispatcher itself.
        "getImmediate" => Some(Some(args[0])),
        "notify" | "notifyAll" => {
            // Generation-count the target so an in-line waiter can observe
            // the notification without unwinding its Java stack. Waking
            // sleepers remains necessary for runnables parked by older
            // scheduling paths.
            if let V::Ref(h) = args[0] {
                if h != 0 {
                    let gen = i64v(pseudo_get(vm, h, P_MONITOR_GEN).unwrap_or(V::I64(0)));
                    pseudo_set(vm, h, P_MONITOR_GEN, V::I64(gen + 1));
                }
            }
            vm.wake_parked();
            Some(None)
        }
        "finalize" => Some(None),
        "wait" => {
            // Preserve the dex stack across the wait. Parking unwinds a
            // logical Java Thread back to the top of run(); blocking users
            // such as Glide's RequestFutureTarget.get() then submit the
            // same work again every time they wake. Java permits spurious
            // wakeups, so wait out only a short slice while interleaving
            // other queued work, then let the caller re-check its condition
            // in the same activation.
            // The main thread can't park-unwind (its activation IS the
            // drain loop), but it must still interleave queued work while
            // "waiting" — producer-consumer handshakes where the consumer
            // is the application main thread (mastodon's HandlerThread
            // pattern: main waits on a monitor until the worker's run()
            // assigns the handler) otherwise complete never: the producer
            // runnable sits in the queue while the consumer's wait returns
            // instantly, and the re-check reads a still-null field. The
            // suspend path stays worker-only; the drain loop below is
            // exactly the interleaving the main thread needs.
            if crate::dbg_flag("OVELO_WAITDBG") {
                // Who waits, on what, from where — throttled per caller so
                // a spin loop prints once instead of millions of lines.
                static SEEN: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
                    std::sync::OnceLock::new();
                let caller = vm.caller_describe();
                let target_desc = match args[0] {
                    V::Ref(h) => vm.heap.get(h).map(|o| match o {
                        crate::Obj::Instance { class_idx, .. } | crate::Obj::Host { class_idx, .. } => {
                            vm.type_desc_of(*class_idx).unwrap_or_default()
                        }
                        _ => String::new(),
                    }).unwrap_or_default(),
                    _ => String::new(),
                };
                let key = format!("{caller}|{target_desc}");
                let mut g = SEEN.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
                    .lock().unwrap_or_else(|e| e.into_inner());
                if g.len() < 60 && g.insert(key.clone()) {
                    eprintln!("[waitdbg] t{} {} on {}", vm.cur_thread, caller, target_desc);
                }
            }
            // Bootstrap execution (Application/Activity onCreate before
            // any Thread object was ever requested) runs with
            // cur_thread == 0 — but that code IS the main thread, and a
            // no-op wait() here spins at full interpreter speed forever
            // (tarnhelm: 20M no-op waits in 20s inside a constructor
            // monitor). Pin the main-thread identity so the drain
            // interleaving below applies — producers queued behind the
            // waiter then actually run.
            if vm.cur_thread == 0 {
                if let V::Ref(mh) = main_thread(vm) {
                    vm.cur_thread = mh;
                }
            }
            if vm.cur_thread != 0 {
                // java contract: a negative wait timeout is
                // IllegalArgumentException — clamping to 0 converts the
                // guest's arithmetic bug into wait-forever (a hang, the
                // worst failure shape) instead of a loud fault.
                match args.get(1).copied() {
                    Some(V::I64(m)) if m < 0 => {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IllegalArgumentException;",
                            &format!("wait negative timeout {m}"),
                        ));
                    }
                    Some(V::I32(m)) if m < 0 => {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IllegalArgumentException;",
                            &format!("wait negative timeout {m}"),
                        ));
                    }
                    _ => {}
                }
                let timeout_ms = match args.get(1).copied() {
                    Some(V::I64(m)) => m.max(0),
                    Some(V::I32(m)) => (m as i64).max(0),
                    _ => 0,
                };
                let target = match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                };
                let start_gen = if target != 0 {
                    i64v(pseudo_get(vm, target, P_MONITOR_GEN).unwrap_or(V::I64(0)))
                } else {
                    0
                };
                // wait() releases the monitor for the wait's duration —
                // with real monitor semantics, holding it through the
                // slices deadlocks every producer that needs the same
                // monitor to produce (the HandlerThread handshake
                // family). The recursion count is restored on the way
                // out of both the suspend and the drain path.
                let released = if target != 0 {
                    monitor_release_for_wait(vm, target)
                } else {
                    0
                };
                // Java semantics: a bounded wait must not return before
                // its timeout unless the monitor is notified. Slicing
                // the wait into 10ms wake-and-return units is legal
                // (spurious wakeups) but breaks single-shot watchdogs
                // that wait the full timeout once and then check — the
                // cordova loadUrl TIMEOUT ERROR fired ~10ms after
                // loadUrl because wait(20000) returned after one slice
                // with the page still loading (org.example.rosary and
                // the whole cordova file:///android_asset family).
                // Loop slices inside the wait until the monitor
                // generation moves or the FULL timeout expires. Infinite
                // waits keep the legacy single-slice return so callers
                // that re-check untracked conditions still interleave.
                let full_deadline = if timeout_ms == 0 {
                    0
                } else {
                    now_ms().saturating_add(timeout_ms) as u64
                };
                loop {
                    if target != 0
                        && i64v(pseudo_get(vm, target, P_MONITOR_GEN).unwrap_or(V::I64(0)))
                            != start_gen
                    {
                        break;
                    }
                    if full_deadline != 0 && (now_ms() as u64) >= full_deadline {
                        break;
                    }
                    let slice: i64 = if timeout_ms == 0 {
                        10
                    } else {
                        let remain = full_deadline.saturating_sub(now_ms() as u64);
                        remain.min(10) as i64
                    };
                    if slice <= 0 {
                        break;
                    }
                    // A stackful worker can keep its Java frame intact
                    // and re-check the monitor after a short cooperative
                    // sleep.
                    if vm.cur_thread != vm.main_thread_h
                        && crate::jdk::suspend_worker_until(
                            vm,
                            now_ms().saturating_add(slice) as u64,
                        )
                    {
                        if timeout_ms == 0 {
                            break;
                        }
                        continue;
                    }
                    let deadline = now_ms().saturating_add(slice) as u64;
                    while (now_ms() as u64) < deadline {
                        if target != 0
                            && i64v(pseudo_get(vm, target, P_MONITOR_GEN).unwrap_or(V::I64(0)))
                                != start_gen
                        {
                            break;
                        }
                        let remain = deadline.saturating_sub(now_ms() as u64);
                        match vm.park_drain_within(remain.min(5)) {
                            Ok(()) => {}
                            Err(crate::E::Vm(e)) if e.cause().starts_with("ovelo.park") => {
                                std::thread::sleep(std::time::Duration::from_millis(1));
                            }
                            Err(e) => return Err(e),
                        }
                    }
                    if timeout_ms == 0 {
                        break;
                    }
                }
                if released > 0 {
                    monitor_reacquire_after_wait(vm, target, released)?;
                }
            }
            Some(None)
        }
        // java.math BigInteger/BigDecimal carry real arithmetic
        // ordering in `math::call` — the generic natural_cmp fallback
        // (string/slot comparison) returns garbage orderings for them
        // and, being earlier in the dispatch chain, shadowed the math
        // arm entirely (BouncyCastle's `x.compareTo(q)` in Fp field
        // validation always read 0 → `x value invalid` throw).
        "compareTo"
            if args.len() == 2
                && !desc_is_a(class, "Ljava/lang/Enum;")
                && !vm.assignable_desc(class, "Ljava/lang/Enum;")
                && !class.starts_with("Ljava/math/") =>
        {
            // Generic compareTo: boxed numbers and strings only;
            // enums compare by ordinal in `enum_call`. Dex-defined
            // enums (e.g. androidx `Lifecycle$State`) don't appear in
            // `host_supers`, so `desc_is_a` alone would steal them.
            // Host-minted enum-likes (values/valueOf patterns such as
            // Layout$Alignment) carry their ordinal in P_FLAGS and the
            // constant name in P_DATA — comparing the NAME string
            // inverts the enum order, so same-class pairs with ordinals
            // on both sides compare by ordinal.
            let ordinal_pair = match (args[0], args[1]) {
                (V::Ref(x), V::Ref(y)) if x != y => {
                    let same = class_of(vm, args[0]) == class_of(vm, args[1]);
                    let ox = pseudo_get(vm, x, P_FLAGS);
                    let oy = pseudo_get(vm, y, P_FLAGS);
                    // Both sides must also carry the constant-name
                    // string in P_DATA — enum-like minting stores the
                    // name there, while streams/readers that reuse
                    // P_FLAGS for state do not.
                    let is_name = |v: Option<V>, vm: &crate::Vm| -> bool {
                        matches!(v, Some(V::Ref(rh)) if rh != 0 && s(vm, rh).is_some())
                    };
                    let named = is_name(pseudo_get(vm, x, P_DATA), vm)
                        && is_name(pseudo_get(vm, y, P_DATA), vm);
                    if same && named {
                        match (ox, oy) {
                            (Some(a), Some(b)) => Some((i32v(a) - i32v(b)).signum()),
                            _ => None,
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            };
            let c = ordinal_pair.unwrap_or_else(|| collect::natural_cmp(vm, args[0], args[1]));
            Some(Some(V::I32(c)))
        }
        // ----- host-minted kotlinx Main dispatcher -----
        // `MainDispatcherLoader.loadMainDispatcher` is shimmed with a
        // host object (the Android factory lives behind ServiceLoader).
        // Default/IO/Unconfined are real dex schedulers, but calls on
        // this one must still honor coroutine dispatch semantics: a
        // missing boolean used to stub to false, which resumed `withContext`
        // continuations inline on the main thread (Room then failed
        // `assertNotMainThread`).
        "isDispatchNeeded"
            if args.len() >= 2
                && matches!(args.first(), Some(V::Ref(h)) if matches!(
                    vm.heap.get(*h),
                    Some(Obj::Host { desc, .. }) if desc == "Lkotlinx/coroutines/MainCoroutineDispatcher;"
                )) =>
        {
            main_thread(vm);
            let on_main = vm.cur_thread == 0 || vm.cur_thread == vm.main_thread_h;
            if crate::dbg_flag("OVELO_DDISDBG") {
                eprintln!("[ddis] isDispatchNeeded cur={} main_h={} on_main={on_main} ans={}", vm.cur_thread, vm.main_thread_h, !on_main as i32);
            }
            Some(Some(V::I32((!on_main) as i32)))
        }
        // `interceptContinuation` is what builds the DispatchedContinuation
        // wrapper kotlinx relies on for dispatch-back on resume. Without it
        // the generic stub minted a placeholder object, so every coroutine
        // launched on Main lost its dispatch-back wrapper entirely: resumes
        // executed on whatever thread completed them (the kotlinx scheduler
        // workers), lifecycle enforcement crashed, and Main-dispatched
        // chains died after their first suspension — the tasks.org row
        // query never completing is the downstream symptom. Instantiate the
        // real dex class with (dispatcher, continuation).
        "interceptContinuation"
            if args.len() >= 2
                && matches!(args.first(), Some(V::Ref(h)) if matches!(
                    vm.heap.get(*h),
                    Some(Obj::Host { desc, .. }) if desc == "Lkotlinx/coroutines/MainCoroutineDispatcher;"
                )) =>
        {
            if crate::dbg_flag("OVELO_ICDBG") {
                eprintln!("[icdbg] interceptContinuation fired class={class}");
            }
            match vm.instantiate_with(
                "Lkotlinx/coroutines/internal/DispatchedContinuation;",
                &[args[0], args[1]],
            ) {
                Ok(h2) => Some(Some(V::Ref(h2))),
                Err(e) => {
                    eprintln!("[dexrt] interceptContinuation instantiate failed: {e}");
                    Some(Some(args[1]))
                }
            }
        }
        "dispatch" | "dispatchYield"
            if args.len() >= 3
                && matches!(args.first(), Some(V::Ref(h)) if matches!(
                    vm.heap.get(*h),
                    Some(Obj::Host { desc, .. }) if desc == "Lkotlinx/coroutines/MainCoroutineDispatcher;"
                )) =>
        {
            if let Some(&V::Ref(r)) = args.get(2) {
                if r != 0 {
                    if crate::dbg_flag("OVELO_DDISDBG") {
                        eprintln!("[ddis] dispatch h{r} enqueued main=true");
                    }
                    vm.enqueue_runnable(r, true);
                }
            }
            Some(None)
        }
        // ----- kotlinx CoroutineContext on host objects -----
        // `Dispatchers.getMain()` is a host-minted dispatcher: calls
        // like `context.get(Job.Key)` on it used to fall into
        // stub_placeholder, which minted a non-null Element — so
        // `flowOn`'s `checkFlowContext` saw a phantom Job in every
        // context and aborted the composition (F-Droid, Compose 1.7).
        "get"
            if (class == "Lkotlin/coroutines/CoroutineContext;"
                || class == "Lkotlin/coroutines/CoroutineContext$Element;")
                && matches!(args.first(), Some(V::Ref(h)) if matches!(
                    vm.heap.get(*h), Some(Obj::Host { .. })
                )) =>
        {
            let kd = args.get(1).map(|v| class_of(vm, *v)).unwrap_or_default();
            // The dispatcher answers as its ContinuationInterceptor;
            // every other key (Job, Name, …) is absent.
            if kd.contains("ContinuationInterceptor") || kd.contains("Dispatcher$Key") {
                Some(Some(args[0]))
            } else {
                Some(Some(V::Ref(0)))
            }
        }
        "fold"
            if (class == "Lkotlin/coroutines/CoroutineContext;"
                || class == "Lkotlin/coroutines/CoroutineContext$Element;")
                && matches!(args.first(), Some(V::Ref(h)) if matches!(
                    vm.heap.get(*h), Some(Obj::Host { .. })
                )) =>
        {
            Some(Some(args.get(1).copied().unwrap_or(args[0])))
        }
        "plus" | "minusKey"
            if (class == "Lkotlin/coroutines/CoroutineContext;"
                || class == "Lkotlin/coroutines/CoroutineContext$Element;")
                && matches!(args.first(), Some(V::Ref(h)) if matches!(
                    vm.heap.get(*h), Some(Obj::Host { .. })
                )) =>
        {
            if crate::dbg_flag("OVELO_CTXDBG") {
                let recv = args.first().map(|v| class_of(vm, *v)).unwrap_or_default();
                let arg = args.get(1).map(|v| class_of(vm, *v)).unwrap_or_default();
                eprintln!("[ctxdbg] {name} recv={recv} arg={arg}");
            }
            Some(Some(if name == "plus" {
                args.get(1).copied().unwrap_or(args[0])
            } else {
                args[0]
            }))
        }
        _ => {
            let _ = class;
            None
        }
    })
}

// ---------------------------------------------------------------------
// static fields

/// `Locale` static constants map to fixed language tags. Language-only
/// constants (`FRENCH`, `GERMAN`, …) must NOT carry the country — Java
/// keeps `Locale.FRENCH` (`fr`) and `Locale.FRANCE` (`fr-FR`) distinct.
fn static_locale_tag(n: &str) -> Option<&'static str> {
    Some(match n {
        "ENGLISH" => "en",
        "US" => "en-US",
        "UK" => "en-GB",
        "FRENCH" => "fr",
        "FRANCE" => "fr-FR",
        "GERMAN" => "de",
        "GERMANY" => "de-DE",
        "ITALIAN" => "it",
        "ITALY" => "it-IT",
        "JAPANESE" => "ja",
        "JAPAN" => "ja-JP",
        "KOREAN" => "ko",
        "KOREA" => "ko-KR",
        "CHINESE" => "zh",
        "CHINA" | "PRC" | "SIMPLIFIED_CHINESE" => "zh-CN",
        "TAIWAN" | "TRADITIONAL_CHINESE" => "zh-TW",
        "CANADA" => "en-CA",
        "CANADA_FRENCH" => "fr-CA",
        "ROOT" => "",
        _ => return None,
    })
}

/// Static field on a host-provided class (`Build.VERSION.SDK_INT`,
/// `StandardCharsets.UTF_8`, `Boolean.TRUE`, `Color.BLACK`, …).
/// `ftype` is the field's declared type — a self-typed field
/// (`TimeUnit.SECONDS: Ljava/util/concurrent/TimeUnit;`) is an enum
/// constant and gets a stable host object carrying its name.
pub(crate) fn json_null(vm: &mut Vm) -> V {
    if vm.json_null_h == 0 {
        if let V::Ref(h) = host(vm, "Lorg/json/JSONObject$Null;", HostState::Empty) {
            vm.json_null_h = h;
        }
    }
    V::Ref(vm.json_null_h)
}

pub(crate) fn sfield(vm: &mut Vm, owner: &str, name: &str, ftype: &str) -> Option<V> {
    // Reflective static reads (`Field.get(null)`) on host classes reach
    // here by name — the dex field index never sees them.
    if (owner, name) == ("Lsun/misc/Unsafe;", "theUnsafe") {
        return Some(host(vm, "Lsun/misc/Unsafe;", HostState::Empty));
    }
    // CameraCharacteristics keys carry their value type — the statics are
    // framework-final Keys constructed with a name, so mint them with the
    // name in the host state. `get` dispatches scalar vs array answers on
    // it: phyphox check-casts REQUEST_AVAILABLE_CAPABILITIES to [I and a
    // uniform Integer answer crashed its experiment loading.
    if owner == "Landroid/hardware/camera2/CameraCharacteristics;"
        && ftype == "Landroid/hardware/camera2/CameraCharacteristics$Key;"
    {
        return Some(host(
            vm,
            "Landroid/hardware/camera2/CameraCharacteristics$Key;",
            HostState::StrBuf(name.to_string()),
        ));
    }
    // CameraCharacteristics keys carry their value type — the statics are
    // framework-final Keys constructed with a name, so mint them with the
    // name in the host state. `get` dispatches scalar vs array answers on
    // it: phyphox check-casts REQUEST_AVAILABLE_CAPABILITIES to [I and a
    // uniform Integer answer crashed its experiment loading.
    if owner == "Landroid/hardware/camera2/CameraCharacteristics;"
        && ftype == "Landroid/hardware/camera2/CameraCharacteristics$Key;"
    {
        return Some(host(
            vm,
            "Landroid/hardware/camera2/CameraCharacteristics$Key;",
            HostState::StrBuf(name.to_string()),
        ));
    }
    // CalendarContract inner-class CONTENT_URI statics — etar/AOSP
    // calendar builds every provider query uri off these
    // (`Instances.CONTENT_URI.buildUpon()`), and a null static kills the
    // entire event-loading chain with an NPE before the first query.
    // Identity-stable per (owner, name) so Uri.equals comparisons hold.
    if owner.starts_with("Landroid/provider/CalendarContract$")
        && ftype == "Landroid/net/Uri;"
        && name.contains("URI")
    {
        let inner = owner
            .trim_start_matches("Landroid/provider/CalendarContract$")
            .trim_end_matches(';')
            .to_string();
        let key = format!("calcontract:{inner}:{name}");
        if let Some(&h) = vm.fw_singletons.get(&key) {
            return Some(V::Ref(h));
        }
        let table = match inner.as_str() {
            "Calendars" => "calendars",
            "Events" => "events",
            "Instances" => "instances/when",
            "Reminders" => "reminders",
            "Attendees" => "attendees",
            "CalendarAlerts" => "calendar_alerts",
            other => &other.to_lowercase(),
        };
        let v = host(
            vm,
            "Landroid/net/Uri;",
            HostState::StrBuf(format!("content://com.android.calendar/{table}")),
        );
        if let V::Ref(h) = v {
            vm.fw_singletons.insert(key, h);
        }
        return Some(v);
    }
    // Settings.System.DEFAULT_*_URI: javac cannot inline object
    // constants, so every `DEFAULT_RINGTONE_URI.toString()` arrives as
    // a real static read — null here NPEs app startup (chess-clock).
    if owner == "Landroid/provider/Settings$System;" && ftype == "Landroid/net/Uri;" {
        let path = match name {
            "DEFAULT_NOTIFICATION_URI" => "notification_sound",
            "DEFAULT_ALARM_ALERT_URI" => "alarm_alert",
            _ => "ringtone",
        };
        return Some(host(
            vm,
            "Landroid/net/Uri;",
            HostState::StrBuf(format!("content://settings/system/{path}")),
        ));
    }
    // TextDirectionHeuristics statics — compose text layout reads
    // FIRSTSTRONG_LTR for every paragraph; identity-stable singletons
    // carrying the field name so isRtl can tell which heuristic it is.
    if owner == "Landroid/text/TextDirectionHeuristics;"
        && ftype == "Landroid/text/TextDirectionHeuristic;"
    {
        let key = format!("Landroid/text/TextDirectionHeuristic;#{name}");
        if let Some(&h) = vm.fw_singletons.get(&key) {
            return Some(V::Ref(h));
        }
        let v = host(
            vm,
            "Landroid/text/TextDirectionHeuristic;",
            HostState::StrBuf(name.to_string()),
        );
        if let V::Ref(h) = v {
            vm.fw_singletons.insert(key, h);
        }
        return Some(v);
    }
    if owner == "Landroid/graphics/Insets;" && name == "NONE" && ftype == "Landroid/graphics/Insets;" {
        return Some(android::insets_none(vm));
    }
    if owner == UNICODE_BLOCK_CLASS && ftype == UNICODE_BLOCK_CLASS {
        return Some(unicode_block_obj(vm, name));
    }
    // android.system.OsConstants: bionic uses the Linux asm-generic
    // numbers. javac/kotlinc cannot inline them when the compiling
    // android.jar stub lacks the `final` values, so they arrive as real
    // static reads — answering 0 turns F_GETFL into F_DUPFD and breaks
    // every socket/fd pipeline (Material Files' watch service crashed
    // its directory enumeration on this).
    if owner == "Landroid/system/OsConstants;" {
        let v: Option<i32> = Some(match name {
            "F_DUPFD" => 0,
            "F_GETFD" => 1,
            "F_SETFD" => 2,
            "F_GETFL" => 3,
            "F_SETFL" => 4,
            "F_GETLK" => 5,
            "F_SETLK" => 6,
            "F_SETLKW" => 7,
            "F_DUPFD_CLOEXEC" => 1030,
            "O_RDONLY" => 0,
            "O_WRONLY" => 1,
            "O_RDWR" => 2,
            "O_ACCMODE" => 3,
            "O_CREAT" => 0o100,
            "O_EXCL" => 0o200,
            "O_NOCTTY" => 0o400,
            "O_TRUNC" => 0o1000,
            "O_APPEND" => 0o2000,
            "O_NONBLOCK" => 0o4000,
            "O_DSYNC" => 0o10000,
            "O_DIRECT" => 0o40000,
            "O_LARGEFILE" => 0o100000,
            "O_DIRECTORY" => 0o200000,
            "O_NOFOLLOW" => 0o400000,
            "O_NOATIME" => 0o1000000,
            "O_CLOEXEC" => 0o2000000,
            "O_SYNC" => 0o4010000,
            "O_PATH" => 0o10000000,
            "O_TMPFILE" => 0o20200000,
            "AF_UNIX" | "AF_LOCAL" => 1,
            "AF_INET" => 2,
            "AF_INET6" => 10,
            "AF_NETLINK" => 16,
            "AF_PACKET" => 17,
            "SOCK_STREAM" => 1,
            "SOCK_DGRAM" => 2,
            "SOCK_RAW" => 3,
            "SOCK_SEQPACKET" => 5,
            "SOL_SOCKET" => 1,
            "SO_REUSEADDR" => 2,
            "SO_ERROR" => 4,
            "SO_BROADCAST" => 6,
            "SO_KEEPALIVE" => 9,
            "SO_RCVTIMEO" => 20,
            "SO_SNDTIMEO" => 21,
            "IPPROTO_TCP" => 6,
            "IPPROTO_UDP" => 17,
            "TCP_NODELAY" => 1,
            "S_IFMT" => 0o170000,
            "S_IFIFO" => 0o10000,
            "S_IFCHR" => 0o20000,
            "S_IFDIR" => 0o40000,
            "S_IFBLK" => 0o60000,
            "S_IFREG" => 0o100000,
            "S_IFLNK" => 0o120000,
            "S_IFSOCK" => 0o140000,
            "S_IRUSR" => 0o400,
            "S_IWUSR" => 0o200,
            "S_IXUSR" => 0o100,
            "S_IRGRP" => 0o040,
            "S_IWGRP" => 0o020,
            "S_IXGRP" => 0o010,
            "S_IROTH" => 0o004,
            "S_IWOTH" => 0o002,
            "S_IXOTH" => 0o001,
            "F_OK" => 0,
            "R_OK" => 4,
            "W_OK" => 2,
            "X_OK" => 1,
            "STDIN_FILENO" => 0,
            "STDOUT_FILENO" => 1,
            "STDERR_FILENO" => 2,
            "SEEK_SET" => 0,
            "SEEK_CUR" => 1,
            "SEEK_END" => 2,
            "IN_ACCESS" => 0x1,
            "IN_MODIFY" => 0x2,
            "IN_ATTRIB" => 0x4,
            "IN_CLOSE_WRITE" => 0x8,
            "IN_CLOSE_NOWRITE" => 0x10,
            "IN_OPEN" => 0x20,
            "IN_MOVED_FROM" => 0x40,
            "IN_MOVED_TO" => 0x80,
            "IN_CREATE" => 0x100,
            "IN_DELETE" => 0x200,
            "IN_DELETE_SELF" => 0x400,
            "IN_MOVE_SELF" => 0x800,
            "IN_ALL_EVENTS" => 0xfff,
            "IN_CLOEXEC" => 0o2000000,
            "IN_NONBLOCK" => 0o4000,
            "CLOCK_MONOTONIC" => 1,
            "CLOCK_REALTIME" => 0,
            _ => return None,
        });
        return v.map(V::I32);
    }
    let v: V = match (owner, name) {
        // Legacy `android.os.AsyncTask` executors are still read directly
        // by a lot of library code. SERIAL executes one task at a time;
        // THREAD_POOL admits them all — both ride the executor queue.
        ("Ljava/util/logging/Level;", "SEVERE") => {
            return Some(host(
                vm,
                "Ljava/util/logging/Level;",
                HostState::Slot(V::I32(1000)),
            ));
        }
        ("Ljava/util/logging/Level;", "WARNING") => {
            return Some(host(
                vm,
                "Ljava/util/logging/Level;",
                HostState::Slot(V::I32(900)),
            ));
        }
        ("Ljava/util/logging/Level;", "INFO") => {
            return Some(host(
                vm,
                "Ljava/util/logging/Level;",
                HostState::Slot(V::I32(800)),
            ));
        }
        ("Ljava/util/logging/Level;", "CONFIG") => {
            return Some(host(
                vm,
                "Ljava/util/logging/Level;",
                HostState::Slot(V::I32(700)),
            ));
        }
        ("Ljava/util/logging/Level;", "FINE") => {
            return Some(host(
                vm,
                "Ljava/util/logging/Level;",
                HostState::Slot(V::I32(500)),
            ));
        }
        ("Ljava/util/logging/Level;", "FINER") => {
            return Some(host(
                vm,
                "Ljava/util/logging/Level;",
                HostState::Slot(V::I32(400)),
            ));
        }
        ("Ljava/util/logging/Level;", "FINEST") => {
            return Some(host(
                vm,
                "Ljava/util/logging/Level;",
                HostState::Slot(V::I32(300)),
            ));
        }
        ("Ljava/util/logging/Level;", "ALL") => {
            return Some(host(
                vm,
                "Ljava/util/logging/Level;",
                HostState::Slot(V::I32(i32::MIN)),
            ));
        }
        ("Ljava/util/logging/Level;", "OFF") => {
            return Some(host(
                vm,
                "Ljava/util/logging/Level;",
                HostState::Slot(V::I32(i32::MAX)),
            ));
        }
        ("Landroid/os/AsyncTask;", "THREAD_POOL_EXECUTOR")
        | ("Landroid/os/AsyncTask;", "SERIAL_EXECUTOR") => {
            let v = host(
                vm,
                "Ljava/util/concurrent/ExecutorService;",
                HostState::Empty,
            );
            if name == "SERIAL_EXECUTOR" {
                if let V::Ref(h) = v {
                    vm.single_executors.insert(h);
                }
            }
            return Some(v);
        }
        ("Ljava/lang/Integer;", "MAX_VALUE") => V::I32(i32::MAX),
        ("Ljava/lang/Integer;", "MIN_VALUE") => V::I32(i32::MIN),
        ("Ljava/lang/Integer;", "SIZE") => V::I32(32),
        ("Ljava/lang/Integer;", "BYTES") => V::I32(4),
        ("Ljava/lang/Long;", "MAX_VALUE") => V::I64(i64::MAX),
        ("Ljava/lang/Long;", "MIN_VALUE") => V::I64(i64::MIN),
        ("Ljava/lang/Long;", "SIZE") => V::I32(64),
        ("Ljava/lang/Long;", "BYTES") => V::I32(8),
        ("Ljava/lang/Short;", "MAX_VALUE") => V::I32(i16::MAX as i32),
        ("Ljava/lang/Short;", "MIN_VALUE") => V::I32(i16::MIN as i32),
        ("Ljava/lang/Short;", "SIZE") => V::I32(16),
        ("Ljava/lang/Short;", "BYTES") => V::I32(2),
        ("Ljava/lang/Byte;", "MAX_VALUE") => V::I32(i8::MAX as i32),
        ("Ljava/lang/Byte;", "MIN_VALUE") => V::I32(i8::MIN as i32),
        ("Ljava/lang/Byte;", "SIZE") => V::I32(8),
        ("Ljava/lang/Byte;", "BYTES") => V::I32(1),
        ("Ljava/lang/Character;", "MAX_VALUE") => V::I32(0xFFFF),
        ("Ljava/lang/Character;", "MIN_VALUE") => V::I32(0),
        ("Ljava/lang/Character;", "SIZE") => V::I32(16),
        ("Ljava/lang/Character;", "BYTES") => V::I32(2),
        ("Ljava/lang/Double;", "MAX_VALUE") => V::F64(f64::MAX),
        ("Ljava/lang/Double;", "MIN_VALUE") => V::F64(f64::MIN_POSITIVE),
        ("Ljava/lang/Double;", "MIN_NORMAL") => V::F64(f64::MIN_POSITIVE),
        ("Ljava/lang/Double;", "POSITIVE_INFINITY") => V::F64(f64::INFINITY),
        ("Ljava/lang/Double;", "NEGATIVE_INFINITY") => V::F64(f64::NEG_INFINITY),
        ("Ljava/lang/Double;", "NaN") => V::F64(f64::NAN),
        ("Ljava/lang/Double;", "SIZE") => V::I32(64),
        ("Ljava/lang/Double;", "BYTES") => V::I32(8),
        ("Ljava/lang/Float;", "MAX_VALUE") => V::F32(f32::MAX),
        ("Ljava/lang/Float;", "MIN_VALUE") => V::F32(f32::MIN_POSITIVE),
        ("Ljava/lang/Float;", "MIN_NORMAL") => V::F32(f32::MIN_POSITIVE),
        ("Ljava/lang/Float;", "POSITIVE_INFINITY") => V::F32(f32::INFINITY),
        ("Ljava/lang/Float;", "NEGATIVE_INFINITY") => V::F32(f32::NEG_INFINITY),
        ("Ljava/lang/Float;", "NaN") => V::F32(f32::NAN),
        ("Ljava/lang/Float;", "SIZE") => V::I32(32),
        ("Ljava/lang/Float;", "BYTES") => V::I32(4),
        ("Ljava/math/BigInteger;", "ZERO") => {
            return Some(host(vm, owner, HostState::List(vec![V::I32(0)])));
        }
        ("Ljava/math/BigInteger;", "ONE") => {
            return Some(host(vm, owner, HostState::List(vec![V::I32(1), V::I32(1)])));
        }
        ("Ljava/math/BigInteger;", "TWO") => {
            return Some(host(vm, owner, HostState::List(vec![V::I32(1), V::I32(2)])));
        }
        ("Ljava/math/BigInteger;", "TEN") => {
            return Some(host(vm, owner, HostState::List(vec![V::I32(1), V::I32(10)])));
        }
        ("Ljava/math/BigDecimal;", "ZERO") => {
            return Some(host(vm, owner, HostState::Slot(V::F64(0.0))));
        }
        ("Ljava/math/BigDecimal;", "ONE") => {
            return Some(host(vm, owner, HostState::Slot(V::F64(1.0))));
        }
        ("Ljava/math/BigDecimal;", "TEN") => {
            return Some(host(vm, owner, HostState::Slot(V::F64(10.0))));
        }
        ("Ljava/math/MathContext;", "UNLIMITED") => {
            return Some(host(vm, owner, HostState::List(vec![V::I32(0), V::I32(4)])));
        }
        ("Ljava/math/MathContext;", "DECIMAL32") => {
            return Some(host(vm, owner, HostState::List(vec![V::I32(7), V::I32(6)])));
        }
        ("Ljava/math/MathContext;", "DECIMAL64") => {
            return Some(host(
                vm,
                owner,
                HostState::List(vec![V::I32(16), V::I32(6)]),
            ));
        }
        ("Ljava/math/MathContext;", "DECIMAL128") => {
            return Some(host(
                vm,
                owner,
                HostState::List(vec![V::I32(34), V::I32(6)]),
            ));
        }
        ("Ljava/math/RoundingMode;", "UP") => {
            return Some(host(vm, owner, HostState::Slot(V::I32(0))));
        }
        ("Ljava/math/RoundingMode;", "DOWN") => {
            return Some(host(vm, owner, HostState::Slot(V::I32(1))));
        }
        ("Ljava/math/RoundingMode;", "CEILING") => {
            return Some(host(vm, owner, HostState::Slot(V::I32(2))));
        }
        ("Ljava/math/RoundingMode;", "FLOOR") => {
            return Some(host(vm, owner, HostState::Slot(V::I32(3))));
        }
        ("Ljava/math/RoundingMode;", "HALF_UP") => {
            return Some(host(vm, owner, HostState::Slot(V::I32(4))));
        }
        ("Ljava/math/RoundingMode;", "HALF_DOWN") => {
            return Some(host(vm, owner, HostState::Slot(V::I32(5))));
        }
        ("Ljava/math/RoundingMode;", "HALF_EVEN") => {
            return Some(host(vm, owner, HostState::Slot(V::I32(6))));
        }
        ("Ljava/math/RoundingMode;", "UNNECESSARY") => {
            return Some(host(vm, owner, HostState::Slot(V::I32(7))));
        }
        ("Ljava/lang/Math;", "PI") => V::F64(std::f64::consts::PI),
        ("Ljava/lang/Math;", "E") => V::F64(std::f64::consts::E),
        // BreakIterator.DONE — loops compare `next()` against it; the
        // real constant is -1 and anything else misbehaves.
        ("Ljava/text/BreakIterator;", "DONE") => V::I32(-1),
        // java.time range constants — kotlinx-datetime reads
        // `LocalDate.MIN/MAX.toEpochDay()` into its own bounds fields;
        // missing them silently clamps every date arithmetic result.
        ("Ljava/time/LocalDate;", "MIN") => {
            return Some(host(
                vm,
                owner,
                HostState::Millis(-365_961_662 * 86_400_000),
            ));
        }
        ("Ljava/time/LocalDate;", "MAX") => {
            return Some(host(vm, owner, HostState::Millis(365_241_723 * 86_400_000)));
        }
        ("Ljava/time/LocalDateTime;", "MIN") => {
            return Some(host(
                vm,
                owner,
                HostState::Millis(-365_961_662 * 86_400_000),
            ));
        }
        ("Ljava/time/LocalDateTime;", "MAX") => {
            return Some(host(
                vm,
                owner,
                HostState::Millis(365_241_723 * 86_400_000 + 86_399_999),
            ));
        }
        ("Ljava/time/LocalTime;", "MIN") => {
            return Some(host(vm, owner, HostState::Millis(0)));
        }
        ("Ljava/time/LocalTime;", "MAX") => {
            return Some(host(vm, owner, HostState::Millis(86_399_999)));
        }
        ("Ljava/io/File;", "separator") => {
            return Some(jstr(vm, "/"));
        }
        ("Ljava/io/File;", "pathSeparator") => {
            return Some(jstr(vm, ":"));
        }
        ("Ljava/io/File;", "separatorChar") => V::I32('/' as i32),
        ("Ljava/io/File;", "pathSeparatorChar") => V::I32(':' as i32),
        ("Landroid/os/Environment;", "DIRECTORY_MUSIC") => {
            return Some(jstr(vm, "Music"));
        }
        ("Landroid/os/Environment;", "DIRECTORY_PODCASTS") => {
            return Some(jstr(vm, "Podcasts"));
        }
        ("Landroid/os/Environment;", "DIRECTORY_RINGTONES") => {
            return Some(jstr(vm, "Ringtones"));
        }
        ("Landroid/os/Environment;", "DIRECTORY_ALARMS") => {
            return Some(jstr(vm, "Alarms"));
        }
        ("Landroid/os/Environment;", "DIRECTORY_NOTIFICATIONS") => {
            return Some(jstr(vm, "Notifications"));
        }
        ("Landroid/os/Environment;", "DIRECTORY_PICTURES") => {
            return Some(jstr(vm, "Pictures"));
        }
        ("Landroid/os/Environment;", "DIRECTORY_DCIM") => {
            return Some(jstr(vm, "DCIM"));
        }
        ("Landroid/os/Environment;", "DIRECTORY_DOWNLOADS") => {
            return Some(jstr(vm, "Download"));
        }
        ("Landroid/os/Environment;", "DIRECTORY_MOVIES") => {
            return Some(jstr(vm, "Movies"));
        }
        ("Landroid/os/Environment;", "DIRECTORY_DOCUMENTS") => {
            return Some(jstr(vm, "Documents"));
        }
        ("Landroid/os/Environment;", "DIRECTORY_RECORDINGS") => {
            return Some(jstr(vm, "Recordings"));
        }
        ("Landroid/os/Environment;", "DIRECTORY_SCREENSHOTS") => {
            return Some(jstr(vm, "Screenshots"));
        }
        ("Landroid/os/Environment;", "DIRECTORY_AUDIOBOOKS") => {
            return Some(jstr(vm, "Audiobooks"));
        }
        ("Ljava/net/Proxy;", "NO_PROXY") => {
            // java: singleton proxy instance of type DIRECT — apps
            // compare against it by identity/equality.
            return Some(crate::jdk::fw_singleton(vm, "Ljava/net/Proxy;"));
        }
        ("Ljava/lang/Boolean;", "TRUE") => return Some(boxed_boolean(vm, true)),
        ("Ljava/lang/Boolean;", "FALSE") => return Some(boxed_boolean(vm, false)),
        (o, "TYPE") if lang::primitive_type(o) => {
            // `Integer.TYPE` is `int.class` — the primitive descriptor,
            // not the boxed class.
            let prim = match o {
                "Ljava/lang/Integer;" => "I",
                "Ljava/lang/Long;" => "J",
                "Ljava/lang/Short;" => "S",
                "Ljava/lang/Byte;" => "B",
                "Ljava/lang/Character;" => "C",
                "Ljava/lang/Boolean;" => "Z",
                "Ljava/lang/Double;" => "D",
                _ => "F",
            };
            return Some(class_obj(vm, prim.to_string()));
        }
        ("Ljava/lang/System;", "out") | ("Ljava/lang/System;", "err") => {
            // defect #171 companion: identity-stable singletons — java
            // treats System.out as one object, and setOut/setErr replace
            // exactly this registry entry. Fresh-per-sget minting broke
            // both `System.out == captured` identity and redirection.
            let key = format!("Ljava/lang/System;#{name}");
            if let Some(&h) = vm.fw_singletons.get(&key) {
                if vm.heap.get(h).is_some() {
                    return Some(V::Ref(h));
                }
            }
            let v = host(vm, "Ljava/io/PrintStream;", HostState::Empty);
            if let V::Ref(h) = v {
                vm.fw_singletons.insert(key, h);
            }
            return Some(v);
        }
        ("Ljava/lang/System;", "in") => {
            let key = "Ljava/lang/System;#in";
            if let Some(&h) = vm.fw_singletons.get(key) {
                if vm.heap.get(h).is_some() {
                    return Some(V::Ref(h));
                }
            }
            let v = host(vm, "Ljava/io/InputStream;", HostState::Empty);
            if let V::Ref(h) = v {
                vm.fw_singletons.insert(key.to_string(), h);
            }
            return Some(v);
        }
        ("Ljava/nio/ByteOrder;", "BIG_ENDIAN") => {
            let h = vm.byteorder_big_h.get();
            if h != 0 && vm.heap.get(h).is_some() {
                return Some(V::Ref(h));
            }
            let v = host(vm, "Ljava/nio/ByteOrder;", HostState::Slot(V::I32(0)));
            if let V::Ref(hh) = v {
                vm.byteorder_big_h.set(hh);
            }
            return Some(v);
        }
        ("Ljava/nio/ByteOrder;", "LITTLE_ENDIAN") => {
            let h = vm.byteorder_h.get();
            if h != 0 && vm.heap.get(h).is_some() {
                return Some(V::Ref(h));
            }
            let v = host(vm, "Ljava/nio/ByteOrder;", HostState::Slot(V::I32(1)));
            if let V::Ref(hh) = v {
                vm.byteorder_h.set(hh);
            }
            return Some(v);
        }
        ("Ljava/lang/Void;", "TYPE") => return Some(class_obj(vm, "V".into())),
        ("Ljava/lang/String;", "CASE_INSENSITIVE_ORDER") => {
            return Some(host(
                vm,
                "Ljava/util/Comparator;",
                HostState::Slot(V::I32(2)),
            ))
        }
        ("Ljava/nio/charset/StandardCharsets;", n) => {
            return Some(host(
                vm,
                "Ljava/nio/charset/Charset;",
                HostState::StrBuf(n.replace('_', "-")),
            ))
        }
        ("Ljava/util/Locale;", n) if static_locale_tag(n).is_some() => {
            return Some(host(
                vm,
                "Ljava/util/Locale;",
                HostState::StrBuf(static_locale_tag(n).unwrap().into()),
            ))
        }
        ("Ljava/util/Collections;", "EMPTY_LIST") => {
            return Some(host(
                vm,
                "Ljava/util/Collections$EmptyList;",
                HostState::List(Vec::new()),
            ))
        }
        ("Ljava/util/Collections;", "EMPTY_SET") => {
            return Some(host(
                vm,
                "Ljava/util/Collections$EmptySet;",
                HostState::List(Vec::new()),
            ))
        }
        ("Ljava/util/Collections;", "EMPTY_MAP") => {
            return Some(host(
                vm,
                "Ljava/util/Collections$EmptyMap;",
                HostState::Map(Vec::new()),
            ))
        }
        ("Ljava/util/regex/Pattern;", "CASE_INSENSITIVE") => V::I32(2),
        ("Ljava/util/regex/Pattern;", "MULTILINE") => V::I32(8),
        ("Ljava/util/regex/Pattern;", "DOTALL") => V::I32(32),
        ("Ljava/util/regex/Pattern;", "UNICODE_CASE") => V::I32(64),
        ("Ljava/util/regex/Pattern;", "CANON_EQ") => V::I32(128),
        ("Ljava/util/regex/Pattern;", "UNIX_LINES") => V::I32(1),
        ("Ljava/util/regex/Pattern;", "LITERAL") => V::I32(16),
        ("Ljava/util/regex/Pattern;", "COMMENTS") => V::I32(4),
        ("Landroid/util/Base64;", "DEFAULT") => V::I32(0),
        ("Landroid/util/Base64;", "NO_PADDING") => V::I32(1),
        ("Landroid/util/Base64;", "NO_WRAP") => V::I32(2),
        ("Landroid/util/Base64;", "CRLF") => V::I32(4),
        ("Landroid/util/Base64;", "URL_SAFE") => V::I32(8),
        ("Landroid/util/Base64;", "NO_CLOSE") => V::I32(16),
        ("Landroid/graphics/Color;", n) => V::I32(match n {
            "BLACK" => 0xFF000000u32 as i32,
            "DKGRAY" => 0xFF444444u32 as i32,
            "GRAY" => 0xFF888888u32 as i32,
            "LTGRAY" => 0xFFCCCCCCu32 as i32,
            "WHITE" => 0xFFFFFFFFu32 as i32,
            "RED" => 0xFFFF0000u32 as i32,
            // android.graphics.Color.GREEN is 0xff008800 — darker
            // than pure green, a long-standing platform quirk
            "GREEN" => 0xFF008800u32 as i32,
            "BLUE" => 0xFF0000FFu32 as i32,
            "YELLOW" => 0xFFFFFF00u32 as i32,
            "CYAN" => 0xFF00FFFFu32 as i32,
            "MAGENTA" => 0xFFFF00FFu32 as i32,
            "TRANSPARENT" => 0,
            _ => 0xFF000000u32 as i32,
        }),
        ("Landroid/os/Build$VERSION;", "SDK_INT") => V::I32(crate::sdk_int()),
        // Deprecated string mirror pre-dating SDK_INT — legacy dex
        // (compiled against API<4) still reads it and parses the int;
        // an empty/missing value kills old apps with a
        // NumberFormatException in their compat shim (nounours).
        ("Landroid/os/Build$VERSION;", "SDK") => return Some(jstr(vm, "35")),
        ("Landroid/os/Build$VERSION;", "RELEASE" | "RELEASE_OR_CODENAME") => {
            return Some(jstr(vm, "15"))
        }
        ("Landroid/os/Build$VERSION;", "CODENAME") => return Some(jstr(vm, "REL")),
        ("Landroid/os/Build$VERSION;", "INCREMENTAL") => return Some(jstr(vm, "ovelo")),
        (
            "Landroid/os/Build;",
            "DEVICE" | "MODEL" | "PRODUCT" | "HARDWARE" | "BOARD" | "DISPLAY" | "ID",
        ) => return Some(jstr(vm, "ovelo")),
        ("Landroid/os/Build;", "MANUFACTURER" | "BRAND") => return Some(jstr(vm, "ovelo")),
        (
            "Landroid/os/Build;",
            "FINGERPRINT" | "HOST" | "USER" | "TAGS" | "TYPE" | "BOOTLOADER" | "RADIO" | "SERIAL"
            | "SOC_MANUFACTURER" | "SOC_MODEL" | "ODM_SKU" | "SKU",
        ) => return Some(jstr(vm, "ovelo")),
        (
            "Landroid/os/Build;",
            "SUPPORTED_ABIS" | "SUPPORTED_32_BIT_ABIS" | "SUPPORTED_64_BIT_ABIS",
        ) => {
            let abi = jstr(vm, "arm64-v8a");
            return Some(arr(vm, STRING, vec![abi]));
        }
        ("Landroid/os/Build;", "CPU_ABI" | "CPU_ABI2") => return Some(jstr(vm, "arm64-v8a")),
        ("Landroid/os/Build$VERSION_CODES;", n) => V::I32(match n {
            "BASE" => 1,
            "DONUT" => 4,
            "ECLAIR" => 5,
            "FROYO" => 8,
            "GINGERBREAD" => 9,
            "HONEYCOMB" => 11,
            "ICE_CREAM_SANDWICH" => 14,
            "JELLY_BEAN" => 16,
            "KITKAT" => 19,
            "LOLLIPOP" => 21,
            "M" => 23,
            "N" => 24,
            "O" => 26,
            "P" => 28,
            "Q" => 29,
            "R" => 30,
            "S" => 31,
            "TIRAMISU" => 33,
            "UPSIDE_DOWN_CAKE" => 34,
            "VANILLA_ICE_CREAM" => 35,
            _ => 35,
        }),
        (o, "SDK_INT") if o.starts_with("Landroid/os/Build") => V::I32(crate::sdk_int()),
        ("Landroid/content/Context;", n) => return Some(jstr(vm, context_service_name(n))),
        ("Landroid/content/Intent;", n) if n.starts_with("ACTION_") => {
            let a = n
                .trim_start_matches("ACTION_")
                .to_lowercase()
                .replace('_', ".");
            return Some(jstr(
                vm,
                &format!(
                    "android.intent.action.{}",
                    a.to_uppercase().replace('.', "_")
                ),
            ));
        }
        ("Landroid/content/Intent;", n) if n.starts_with("CATEGORY_") => {
            let a = n
                .trim_start_matches("CATEGORY_")
                .to_lowercase()
                .replace('_', ".");
            return Some(jstr(
                vm,
                &format!(
                    "android.intent.category.{}",
                    a.to_uppercase().replace('.', "_")
                ),
            ));
        }
        ("Landroid/content/Intent;", n) if n.starts_with("EXTRA_") => {
            let a = n
                .trim_start_matches("EXTRA_")
                .to_lowercase()
                .replace('_', ".");
            return Some(jstr(
                vm,
                &format!(
                    "android.intent.extra.{}",
                    a.to_uppercase().replace('.', "_")
                ),
            ));
        }
        ("Landroid/content/Intent;", "FLAG_ACTIVITY_NEW_TASK") => V::I32(0x10000000),
        ("Landroid/content/Intent;", "FLAG_ACTIVITY_CLEAR_TOP") => V::I32(0x04000000),
        ("Landroid/content/Intent;", "FLAG_ACTIVITY_SINGLE_TOP") => V::I32(0x20000000),
        ("Landroid/content/Intent;", "FLAG_GRANT_READ_URI_PERMISSION") => V::I32(1),
        ("Landroid/content/Intent;", "FLAG_GRANT_WRITE_URI_PERMISSION") => V::I32(2),
        ("Lorg/json/JSONObject;", "NULL") => return Some(json_null(vm)),
        // MediaStore$Images$Media.EXTERNAL_CONTENT_URI & friends —
        // content-provider base URIs guests parse/query on. Null here
        // NPEs inside <clinit> (fossify gallery NewPhotoFetcher).
        (o, "EXTERNAL_CONTENT_URI" | "INTERNAL_CONTENT_URI" | "CONTENT_URI")
            if o.starts_with("Landroid/provider/MediaStore") =>
        {
            // `MediaStore$Images$Media` → "images/media",
            // `MediaStore$Images$Thumbnails` → "images/thumbnails" —
            // the real content-provider path suffixes.
            let media = o
                .trim_start_matches("Landroid/provider/MediaStore$")
                .trim_end_matches(';')
                .split('$')
                .collect::<Vec<_>>()
                .join("/")
                .to_lowercase();
            let vol = if name.starts_with("EXTERNAL") {
                "external"
            } else {
                "internal"
            };
            return Some(host(
                vm,
                "Landroid/net/Uri;",
                HostState::StrBuf(format!("content://media/{vol}/{media}")),
            ));
        }
        // Other android.provider contract *_URI statics — SMS/contacts/
        // call-log/calendar apps sget them and `checkNotNull` on the
        // value, so a null here aborts whole data paths (fossify
        // messages' getConversations died on BlockedNumberContract).
        (o, "CONTENT_URI" | "AUTHORITY_URI" | "BASE_CONTENT_URI")
            if o.starts_with("Landroid/provider/") =>
        {
            let body = o
                .trim_start_matches("Landroid/provider/")
                .trim_end_matches(';');
            let uri = match body {
                "Telephony$Sms" => "content://sms",
                "Telephony$Sms$Inbox" => "content://sms/inbox",
                "Telephony$Sms$Sent" => "content://sms/sent",
                "Telephony$Sms$Draft" => "content://sms/draft",
                "Telephony$Sms$Outbox" => "content://sms/outbox",
                "Telephony$Sms$Conversations" => "content://sms/conversations",
                "Telephony$Mms" => "content://mms",
                "Telephony$Mms$Inbox" => "content://mms/inbox",
                "Telephony$Mms$Sent" => "content://mms/sent",
                "Telephony$Mms$Draft" => "content://mms/draft",
                "Telephony$Mms$Outbox" => "content://mms/outbox",
                "Telephony$Threads" => "content://mms-sms/conversations",
                "Telephony$MmsSms" => "content://mms-sms",
                "Telephony$MmsSms$PendingMessages" => "content://mms-sms/pending",
                "Telephony$CanonicalAddresses" => "content://mms-sms/canonical-addresses",
                "Telephony$CarrierMessages" => "content://carrier_information",
                "BlockedNumberContract$BlockedNumbers" => {
                    "content://com.android.blockednumber/blocked"
                }
                "CallLog$Calls" => "content://call_log/calls",
                "ContactsContract$Contacts" => "content://com.android.contacts/contacts",
                "ContactsContract$RawContacts" => "content://com.android.contacts/raw_contacts",
                "ContactsContract$Data" => "content://com.android.contacts/data",
                "ContactsContract$CommonDataKinds$Phone" => {
                    "content://com.android.contacts/data/phones"
                }
                "ContactsContract$CommonDataKinds$Email" => {
                    "content://com.android.contacts/data/emails"
                }
                "ContactsContract$CommonDataKinds$StructuredName" => {
                    "content://com.android.contacts/data"
                }
                "ContactsContract$CommonDataKinds$Photo" => {
                    "content://com.android.contacts/data/photos"
                }
                "ContactsContract$Groups" => "content://com.android.contacts/groups",
                "ContactsContract$PhoneLookup" => "content://com.android.contacts/phone_lookup",
                "CalendarContract$Events" => "content://com.android.calendar/events",
                "CalendarContract$Calendars" => "content://com.android.calendar/calendars",
                "CalendarContract$Instances" => "content://com.android.calendar/instances/when",
                "CalendarContract$Reminders" => "content://com.android.calendar/reminders",
                "CalendarContract$Attendees" => "content://com.android.calendar/attendees",
                "UserDictionary$Words" => "content://user_dictionary/words",
                "VoicemailContract$Voicemails" => "content://com.android.voicemail/voicemails",
                "Settings$System" => "content://settings/system",
                "Settings$Secure" => "content://settings/secure",
                "Settings$Global" => "content://settings/global",
                "DocumentsContract$Document" => "content://com.android.externalstorage.documents",
                "DocumentsContract$Root" => "content://com.android.externalstorage.documents/root",
                _ => "",
            };
            // Fallback for unmapped contracts: a deterministic URI built
            // from the class name — never null, so `checkNotNull` sites
            // survive; queries on it just return the empty cursor.
            let uri = if uri.is_empty() {
                format!(
                    "content://com.android.{}",
                    body.split('$').collect::<Vec<_>>().join("/").to_lowercase()
                )
            } else {
                uri.to_string()
            };
            return Some(host(vm, "Landroid/net/Uri;", HostState::StrBuf(uri)));
        }
        _ if ftype == owner => {
            // Self-typed constant on a host class: an enum constant
            // (TimeUnit.SECONDS, TimeUnit.MILLISECONDS, …). The pseudo
            // fields give name()/ordinal() something to read; the
            // caller caches it into the class statics so reference
            // equality (`unit == TimeUnit.SECONDS`) holds.
            // Interned mint so the constant shares a handle (and
            // ordinal) with of()/values()/valueOf results and `==`
            // against the static field holds.
            return Some(lang::enum_const(vm, owner, name));
        }
        _ => return None,
    };
    Some(v)
}

fn context_service_name(n: &str) -> &'static str {
    match n {
        "LAYOUT_INFLATER_SERVICE" => "layout_inflater",
        "ACTIVITY_SERVICE" => "activity",
        "WINDOW_SERVICE" => "window",
        "NOTIFICATION_SERVICE" => "notification",
        "ALARM_SERVICE" => "alarm",
        "POWER_SERVICE" => "power",
        "KEYGUARD_SERVICE" => "keyguard",
        "INPUT_METHOD_SERVICE" => "input_method",
        "CONNECTIVITY_SERVICE" => "connectivity",
        "WIFI_SERVICE" => "wifi",
        "AUDIO_SERVICE" => "audio",
        "VIBRATOR_SERVICE" | "VIBRATOR_MANAGER_SERVICE" => "vibrator",
        "CLIPBOARD_SERVICE" => "clipboard",
        "LOCATION_SERVICE" => "location",
        "SENSOR_SERVICE" => "sensor",
        "TELEPHONY_SERVICE" => "phone",
        "STORAGE_SERVICE" => "storage",
        "ACCOUNT_SERVICE" => "account",
        "SEARCH_SERVICE" => "search",
        "DOWNLOAD_SERVICE" => "download",
        "UI_MODE_SERVICE" => "uimode",
        "APP_OPS_SERVICE" => "appops",
        "JOB_SCHEDULER_SERVICE" => "jobscheduler",
        "PACKAGE_SERVICE" => "package",
        "NSD_SERVICE" => "servicediscovery",
        "DISPLAY_SERVICE" => "display",
        "ACCESSIBILITY_SERVICE" => "accessibility",
        "TEXT_SERVICES_MANAGER_SERVICE" => "textservices",
        "INPUT_SERVICE" => "input",
        "USER_SERVICE" => "user",
        "BATTERY_SERVICE" => "batterymanager",
        "CAMERA_SERVICE" => "camera",
        "MEDIA_SESSION_SERVICE" => "media_session",
        "NFC_SERVICE" => "nfc",
        "BLUETOOTH_SERVICE" => "bluetooth",
        "DEVICE_POLICY_SERVICE" => "device_policy",
        "DROPBOX_SERVICE" => "dropbox",
        "PRINT_SERVICE" => "print",
        "USAGE_STATS_SERVICE" => "usagestats",
        "MEDIA_ROUTER_SERVICE" => "media_router",
        "SHORTCUT_SERVICE" => "shortcut",
        "WALLPAPER_SERVICE" => "wallpaper",
        "HARDWARE_PROPERTIES_SERVICE" => "hardware_properties",
        "CARRIER_CONFIG_SERVICE" => "carrier_config",
        "COMPANION_DEVICE_SERVICE" => "companiondevice",
        "SYSTEM_HEALTH_SERVICE" => "systemhealth",
        "APP_SEARCH_SERVICE" => "app_search",
        "FILE_SERVICE" => "file",
        "LOADER_CLASS" => "loader",
        _ => "unknown",
    }
}

// ---------------------------------------------------------------------
// instance fields

/// Named field of a host object read on `iget` miss — defaults for
/// fields the guest reads before writing (`PackageInfo.versionCode`,
/// `DisplayMetrics.density`, `Point.x`…).
pub(crate) fn ifield(vm: &Vm, h: u32, owner: &str, name: &str) -> Option<V> {
    // Filter stream constructors store their delegate in P_DATA, while
    // guest subclasses read the inherited protected field through refs
    // rebound to intermediate framework owners (`BufferedOutputStream.out`
    // rather than the declaring `FilterOutputStream.out`). Host framework
    // classes have no dex field declarations to canonicalize through, so
    // answer the inherited field from that constructor state instead of
    // fabricating null (media3 ReusableBufferedOutputStream.close).
    if name == "out"
        && (owner == "Ljava/io/FilterOutputStream;"
            || host_supers(owner).contains(&"Ljava/io/FilterOutputStream;"))
    {
        return Some(pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0)));
    }
    // android.view.View.mContext — the host constructor records the
    // ctor context in P_CONTEXT (view.rs), but dex subclasses read the
    // inherited protected field directly (`DayView.mContext` in etar's
    // initAccessibilityVariables → getSystemService NPE). The declaring
    // class is host-only, so no dex slot ever materializes; answer it
    // from the constructor state whenever the receiver is a view.
    if name == "mContext" {
        if let Some(v) = pseudo_get(vm, h, view::P_CONTEXT) {
            if !matches!(v, V::I32(0) | V::Ref(0)) {
                return Some(v);
            }
        }
        // Views constructed by fully-dex inflation lanes never pass the
        // host construction stamping, so P_CONTEXT is empty and the raw
        // field read NPEs every context use (etar DayView). The view's
        // context is in practice always the activity or one of its
        // wrappers — answering the activity is strictly better than the
        // null that kills the caller.
        if vm.assignable_desc(&class_of(vm, V::Ref(h)), "Landroid/view/View;")
            && vm.cur_activity != 0
        {
            return Some(V::Ref(vm.cur_activity));
        }
        if std::env::var_os("OVELO_CTXDBG").is_some() {
            eprintln!(
                "[ctxdbg] mContext miss h{h} owner={owner} cls={} pctx={:?}",
                class_of(vm, V::Ref(h)),
                pseudo_get(vm, h, view::P_CONTEXT)
            );
        }
    }
    if name == "in"
        && (owner == "Ljava/io/FilterInputStream;"
            || host_supers(owner).contains(&"Ljava/io/FilterInputStream;"))
    {
        return Some(pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0)));
    }
    // LayoutParams geometry — framework LP classes (ViewGroup$LayoutParams,
    // MarginLayoutParams, and every androidx/dex subclass) carry width/
    // height/margins/gravity in host pseudos written by lp_ctor. Dex reads
    // of the inherited fields (RecyclerView.LayoutManager.measureChild-
    // WithMargins reads lp.width/lp.height) reference owners that have no
    // dex declaration — no instance slot ever materializes, so the read
    // fell through to the type default 0: a wrap-content child's dimension
    // read 0 >= 0 and RecyclerView's getChildMeasureSpec produced
    // EXACTLY|0 for both axes, collapsing every card row to a zero frame
    // while the host mirror (which reads the pseudos) laid the content out
    // correctly — virtuosity's routine list invisible with fully correct
    // internal content. Serve the pseudo values for LP receivers.
    if matches!(
        name,
        "width" | "height" | "gravity" | "leftMargin" | "topMargin" | "rightMargin" | "bottomMargin"
    ) {
        let cls = class_of(vm, V::Ref(h));
        // Simple names keep their outer-class prefix in this VM
        // (`ViewGroup$MarginLayoutParams`), so extends_named("Layout-
        // Params") never matches — test the innermost segment instead.
        let ext = vm.ancestor_set_of(&cls).iter().any(|a| {
            a.rsplit(['/', '$']).next().unwrap_or("").trim_end_matches(';') == "LayoutParams"
                || a.rsplit(['/', '$']).next().unwrap_or("").trim_end_matches(';') == "MarginLayoutParams"
        });
        if crate::dbg_flag("OVELO_LPIFDBG") {
            eprintln!("[lpifdbg] ifield {owner}.{name} h{h} cls={cls} ext={ext}");
        }
        if ext {
            if let Some(v) = view::lp_ifield_serve(vm, h, name) {
                if crate::dbg_flag("OVELO_LPIFDBG") {
                    eprintln!("[lpifdbg] serve h{h} {name} -> {v:?}");
                }
                return Some(v);
            }
        }
    }
    // android.system.StructStat public final fields — the object carries
    // the AOSP field order in a HostState::List (minted by Os.stat/lstat).
    if owner == "Landroid/system/StructStat;" {
        let idx = match name {
            "st_dev" => 0usize,
            "st_ino" => 1,
            "st_mode" => 2,
            "st_nlink" => 3,
            "st_uid" => 4,
            "st_gid" => 5,
            "st_rdev" => 6,
            "st_size" => 7,
            "st_blksize" => 8,
            "st_blocks" => 9,
            "st_atime" => 10,
            "st_mtime" => 11,
            "st_ctime" => 12,
            _ => return None,
        };
        return match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::List(l),
                ..
            }) => Some(l.get(idx).copied().unwrap_or(V::I64(0))),
            _ => Some(V::I64(0)),
        };
    }
    // android.net.DhcpInfo public fields — positional list minted by
    // WifiManager.getDhcpInfo; dex reads them with bare iget.
    if owner == "Landroid/net/DhcpInfo;" {
        let idx = match name {
            "ipAddress" => 0usize,
            "gateway" => 1,
            "netmask" => 2,
            "dns1" => 3,
            "dns2" => 4,
            "serverAddress" => 5,
            "leaseDuration" => 6,
            _ => return None,
        };
        return match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::List(l),
                ..
            }) => Some(l.get(idx).copied().unwrap_or(V::I32(0))),
            _ => Some(V::I32(0)),
        };
    }
    match (owner, name) {
        ("Landroid/accounts/Account;", "name") => {
            Some(pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0)))
        }
        ("Landroid/accounts/Account;", "type") => {
            Some(pseudo_get(vm, h, P_TYPE).unwrap_or(V::Ref(0)))
        }
        ("Landroid/util/Pair;" | "Landroidx/core/util/Pair;", "first") => {
            Some(slot_of(vm, h).unwrap_or(V::Ref(0)))
        }
        ("Landroid/util/Pair;" | "Landroidx/core/util/Pair;", "second") => {
            Some(pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0)))
        }

        ("Landroid/view/inputmethod/EditorInfo;", "inputType") => {
            Some(pseudo_get(vm, h, P_EI_INPUT_TYPE).unwrap_or(V::I32(0)))
        }
        ("Landroid/view/inputmethod/EditorInfo;", "imeOptions") => {
            Some(pseudo_get(vm, h, P_EI_IME_OPTIONS).unwrap_or(V::I32(0)))
        }
        ("Landroid/view/inputmethod/EditorInfo;", "initialSelStart") => {
            Some(pseudo_get(vm, h, P_EI_INITIAL_SEL_START).unwrap_or(V::I32(0)))
        }
        ("Landroid/view/inputmethod/EditorInfo;", "initialSelEnd") => {
            Some(pseudo_get(vm, h, P_EI_INITIAL_SEL_END).unwrap_or(V::I32(0)))
        }
        ("Landroid/view/inputmethod/EditorInfo;", "initialCapsMode") => {
            Some(pseudo_get(vm, h, P_EI_INITIAL_CAPS_MODE).unwrap_or(V::I32(0)))
        }
        ("Landroid/view/inputmethod/EditorInfo;", "hintText") => {
            Some(pseudo_get(vm, h, P_EI_HINT_TEXT).unwrap_or(V::Ref(0)))
        }
        ("Landroid/view/inputmethod/EditorInfo;", "packageName") => {
            Some(pseudo_get(vm, h, P_EI_PACKAGE_NAME).unwrap_or(V::Ref(0)))
        }
        ("Landroid/view/inputmethod/EditorInfo;", "fieldId") => {
            Some(pseudo_get(vm, h, P_EI_FIELD_ID).unwrap_or(V::I32(0)))
        }
        // OVELO_DENSITY_OVERRIDE (diagnostic): z275b discriminator —
        // reports a non-1.0 display density so the bitmap/painter
        // intrinsic-size chain can be observed under density pressure.
        ("Landroid/util/DisplayMetrics;", "density") => Some(V::F32(
            std::env::var("OVELO_DENSITY_OVERRIDE")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(1.0),
        )),
        ("Landroid/util/DisplayMetrics;", "densityDpi") => Some(V::I32(
            (std::env::var("OVELO_DENSITY_OVERRIDE")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(1.0)
                * 160.0) as i32,
        )),
        ("Landroid/util/DisplayMetrics;", "scaledDensity") => Some(V::F32(
            std::env::var("OVELO_DENSITY_OVERRIDE")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(1.0),
        )),
        ("Landroid/util/DisplayMetrics;", "widthPixels") => Some(V::I32(vm.window_size.0)),
        ("Landroid/util/DisplayMetrics;", "heightPixels") => Some(V::I32(vm.window_size.1)),
        ("Landroid/util/DisplayMetrics;", "xdpi" | "ydpi") => Some(V::F32(160.0)),
        ("Landroid/content/res/Configuration;", "fontScale") => Some(V::F32(1.0)),
        // androidx.startup reads `getProviderInfo(...).metaData` for the
        // manifest <meta-data> bundle — the handle our CLI attaches.
        ("Landroid/content/pm/ProviderInfo;", "metaData") => {
            Some(pseudo_get(vm, h, P_META).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/ApplicationInfo;", "metaData")
        | ("Landroid/content/pm/ServiceInfo;", "metaData")
        | ("Landroid/content/pm/ActivityInfo;", "metaData") => Some(
            pseudo_get(vm, h, crate::jdk::android::P_METABUNDLE).unwrap_or(V::Ref(0)),
        ),
        ("Landroid/content/pm/FeatureInfo;", "name") => {
            Some(pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/FeatureInfo;", "version") => Some(V::I32(0)),
        ("Landroid/content/pm/PermissionInfo;", "name") => {
            Some(pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PermissionInfo;", "protectionLevel") => {
            Some(pseudo_get(vm, h, P_FLAGS).unwrap_or(V::I32(0)))
        }
        ("Landroid/content/pm/PackageInfo;", "versionCode") => Some(
            pseudo_get(vm, h, P_FLAGS)
                .map(|v| V::I32(i32v(v)))
                .unwrap_or(V::I32(1)),
        ),
        ("Landroid/content/pm/PackageInfo;", "longVersionCode") => {
            Some(pseudo_get(vm, h, P_FLAGS).unwrap_or(V::I64(1)))
        }
        ("Landroid/content/pm/PackageInfo;", "versionName") => {
            Some(pseudo_get(vm, h, P_META).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PackageInfo;", "packageName") => {
            Some(pseudo_get(vm, h, P_COMPONENT).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PackageInfo;", "applicationInfo") => {
            Some(pseudo_get(vm, h, P_APPINFO).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PackageInfo;", "activities") => {
            Some(pseudo_get(vm, h, P_PKG_ACTIVITIES).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PackageInfo;", "services") => {
            Some(pseudo_get(vm, h, P_PKG_SERVICES).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PackageInfo;", "receivers") => {
            Some(pseudo_get(vm, h, P_PKG_RECEIVERS).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PackageInfo;", "providers") => {
            Some(pseudo_get(vm, h, P_PKG_PROVIDERS).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PackageInfo;", "requestedPermissions") => {
            Some(pseudo_get(vm, h, P_PKG_REQ_PERMS).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PackageInfo;", "requestedPermissionsFlags") => {
            Some(pseudo_get(vm, h, P_PKG_REQ_PERM_FLAGS).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PackageInfo;", "permissions") => {
            Some(pseudo_get(vm, h, P_PKG_PERMISSIONS).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PackageInfo;", "reqFeatures") => {
            Some(pseudo_get(vm, h, P_PKG_FEATURES).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PackageInfo;", "configPreferences") => {
            Some(pseudo_get(vm, h, P_PKG_CONFIGS).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PackageInfo;", "signatures") => {
            Some(pseudo_get(vm, h, P_PKG_SIGNATURES).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/ActivityInfo;" | "Landroid/content/pm/ServiceInfo;" | "Landroid/content/pm/ProviderInfo;", "taskAffinity") => {
            Some(pseudo_get(vm, h, P_COMPONENT).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/ActivityInfo;" | "Landroid/content/pm/ServiceInfo;" | "Landroid/content/pm/ProviderInfo;", "exported" | "enabled") => {
            Some(V::I32(1))
        }
        ("Landroid/content/pm/ActivityInfo;" | "Landroid/content/pm/ServiceInfo;" | "Landroid/content/pm/ProviderInfo;", "flags" | "launchMode" | "softInputMode") => {
            Some(V::I32(0))
        }
        ("Landroid/content/pm/ActivityInfo;", "screenOrientation") => Some(V::I32(-1)),
        ("Landroid/content/pm/ActivityInfo;" | "Landroid/content/pm/ServiceInfo;" | "Landroid/content/pm/ProviderInfo;", "permission") => {
            Some(V::Ref(0))
        }
        ("Landroid/content/pm/PackageStats;", "packageName") => {
            Some(pseudo_get(vm, h, P_COMPONENT).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PackageStats;", "codeSize") => Some(
            pseudo_get(vm, h, crate::jdk::android::P_STATS_CODE_SIZE).unwrap_or(V::I64(0)),
        ),
        ("Landroid/content/pm/PackageStats;", "dataSize") => Some(
            pseudo_get(vm, h, crate::jdk::android::P_STATS_DATA_SIZE).unwrap_or(V::I64(0)),
        ),
        ("Landroid/content/pm/PackageStats;", "cacheSize") => Some(
            pseudo_get(vm, h, crate::jdk::android::P_STATS_CACHE_SIZE).unwrap_or(V::I64(0)),
        ),
        ("Landroid/content/pm/PackageStats;", "externalCodeSize") => Some(
            pseudo_get(vm, h, crate::jdk::android::P_STATS_EXTERNAL_CODE_SIZE)
                .unwrap_or(V::I64(0)),
        ),
        ("Landroid/content/pm/PackageStats;", "externalDataSize") => Some(
            pseudo_get(vm, h, crate::jdk::android::P_STATS_EXTERNAL_DATA_SIZE)
                .unwrap_or(V::I64(0)),
        ),
        ("Landroid/content/pm/PackageStats;", "externalCacheSize") => Some(
            pseudo_get(vm, h, crate::jdk::android::P_STATS_EXTERNAL_CACHE_SIZE)
                .unwrap_or(V::I64(0)),
        ),
        ("Landroid/content/pm/PackageStats;", "externalMediaSize") => Some(
            pseudo_get(vm, h, crate::jdk::android::P_STATS_EXTERNAL_MEDIA_SIZE)
                .unwrap_or(V::I64(0)),
        ),
        ("Landroid/content/pm/PackageStats;", "externalObbSize") => Some(
            pseudo_get(vm, h, crate::jdk::android::P_STATS_EXTERNAL_OBB_SIZE)
                .unwrap_or(V::I64(0)),
        ),
        ("Landroid/content/pm/PackageInfo;", "firstInstallTime") => Some(
            pseudo_get(vm, h, P_PKG_FIRST_INSTALL_MS).unwrap_or(V::I64(0)),
        ),
        ("Landroid/content/pm/PackageInfo;", "lastUpdateTime") => Some(
            pseudo_get(vm, h, P_PKG_LAST_UPDATE_MS).unwrap_or(V::I64(0)),
        ),
        ("Landroid/content/pm/ApplicationInfo;", "targetSdkVersion") => Some(
            pseudo_get(vm, h, P_APP_TARGET_SDK).unwrap_or(V::I32(35)),
        ),
        ("Landroid/content/pm/ApplicationInfo;", "minSdkVersion") => Some(
            pseudo_get(vm, h, P_APP_MIN_SDK).unwrap_or(V::I32(21)),
        ),
        ("Landroid/content/pm/ApplicationInfo;", "flags") => Some(V::I32(0)),
        ("Landroid/content/pm/ApplicationInfo;", "enabled") => Some(V::I32(1)),
        ("Landroid/content/pm/ApplicationInfo;", "uid") => Some(
            pseudo_get(vm, h, crate::jdk::android::P_APP_UID).unwrap_or(V::I32(0)),
        ),
        ("Landroid/content/pm/ApplicationInfo;", "icon") => Some(
            pseudo_get(vm, h, P_APP_ICON_RES).unwrap_or(V::I32(0)),
        ),
        ("Landroid/content/pm/ApplicationInfo;", "labelRes") => Some(
            pseudo_get(vm, h, P_APP_LABEL_RES).unwrap_or(V::I32(0)),
        ),
        ("Landroid/content/pm/ApplicationInfo;", "nonLocalizedLabel") => {
            Some(pseudo_get(vm, h, P_APP_LABEL_TEXT).unwrap_or(V::Ref(0)))
        }
        // Path fields populated by `app_info` at creation.
        ("Landroid/content/pm/ApplicationInfo;", "dataDir") => {
            Some(pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/ApplicationInfo;", "sourceDir")
        | ("Landroid/content/pm/ApplicationInfo;", "publicSourceDir") => {
            Some(pseudo_get(vm, h, P_META).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/ApplicationInfo;", "nativeLibraryDir") => {
            Some(pseudo_get(vm, h, P_FLAGS).unwrap_or(V::Ref(0)))
        }
        // Manifest-backed component infos the CLI mints for
        // resolveService/queryIntentServices & friends — ResolveInfo
        // links its *Info in P_TARGET; *Info carries name/packageName
        // (P_DATA/P_COMPONENT) and ProviderInfo's authority (P_FLAGS).
        ("Landroid/content/pm/ResolveInfo;", "serviceInfo")
        | ("Landroid/content/pm/ResolveInfo;", "activityInfo")
        | ("Landroid/content/pm/ResolveInfo;", "providerInfo") => {
            Some(pseudo_get(vm, h, P_TARGET).unwrap_or(V::Ref(0)))
        }
        // ComponentInfo.applicationInfo — minted alongside the *Info
        // in `mint_info` and linked through P_META; packageName lives
        // in P_COMPONENT like it does on the *Info itself.
        ("Landroid/content/pm/ActivityInfo;", "applicationInfo")
        | ("Landroid/content/pm/ServiceInfo;", "applicationInfo")
        | ("Landroid/content/pm/ProviderInfo;", "applicationInfo") => {
            Some(pseudo_get(vm, h, P_APPINFO).unwrap_or(V::Ref(0)))
        }
        // AppWidgetProviderInfo carries an ActivityInfo (the widget's
        // configuration/preview activity) — P_TARGET like ResolveInfo.
        ("Landroid/appwidget/AppWidgetProviderInfo;", "providerInfo")
        | ("Landroid/appwidget/AppWidgetProviderInfo;", "activityInfo") => {
            Some(pseudo_get(vm, h, P_TARGET).unwrap_or(V::Ref(0)))
        }
        // `packageName`/`name` are declared on PackageItemInfo, so dex
        // field references often name that owner even when the receiver
        // is an ApplicationInfo/ActivityInfo. Mirror the concrete-class
        // fallbacks below or legacy adapters read null labels/packages.
        ("Landroid/content/pm/PackageItemInfo;", "packageName") => {
            Some(pseudo_get(vm, h, P_COMPONENT).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/PackageItemInfo;", "name") => Some(
            pseudo_get(vm, h, P_DATA)
                .filter(|v| !matches!(v, V::Ref(0) | V::I32(0)))
                .or_else(|| pseudo_get(vm, h, P_APPCLASS))
                .unwrap_or(V::Ref(0)),
        ),
        ("Landroid/content/pm/PackageItemInfo;", "icon") => {
            Some(pseudo_get(vm, h, P_APP_ICON_RES).unwrap_or(V::I32(0)))
        }
        ("Landroid/content/pm/PackageItemInfo;", "labelRes") => {
            Some(pseudo_get(vm, h, P_APP_LABEL_RES).unwrap_or(V::I32(0)))
        }
        ("Landroid/content/pm/PackageItemInfo;", "nonLocalizedLabel") => {
            Some(pseudo_get(vm, h, P_APP_LABEL_TEXT).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/ApplicationInfo;", "packageName") => {
            Some(pseudo_get(vm, h, P_COMPONENT).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/ApplicationInfo;", "name") => {
            Some(pseudo_get(vm, h, P_APPCLASS).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/ApplicationInfo;", "processName") => {
            Some(pseudo_get(vm, h, P_PROCESS).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/ApplicationInfo;", "appComponentFactory") => Some(
            pseudo_get(vm, h, crate::jdk::android::P_APP_COMPONENT_FACTORY)
                .unwrap_or(V::Ref(0)),
        ),
        ("Landroid/content/pm/ServiceInfo;", "name")
        | ("Landroid/content/pm/ActivityInfo;", "name")
        | ("Landroid/content/pm/ProviderInfo;", "name") => {
            Some(pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/ServiceInfo;", "packageName")
        | ("Landroid/content/pm/ActivityInfo;", "packageName")
        | ("Landroid/content/pm/ProviderInfo;", "packageName") => {
            Some(pseudo_get(vm, h, P_COMPONENT).unwrap_or(V::Ref(0)))
        }
        ("Landroid/content/pm/ProviderInfo;", "authority") => {
            Some(pseudo_get(vm, h, P_FLAGS).unwrap_or(V::Ref(0)))
        }
        ("Landroid/app/Notification;", "extras") => {
            Some(pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0)))
        }
        ("Landroid/os/Message;", "what") => {
            Some(pseudo_get(vm, h, P_MSG_WHAT).unwrap_or(V::I32(0)))
        }
        ("Landroid/os/Message;", "arg1") => {
            Some(pseudo_get(vm, h, P_MSG_ARG1).unwrap_or(V::I32(0)))
        }
        ("Landroid/os/Message;", "arg2") => {
            Some(pseudo_get(vm, h, P_MSG_ARG2).unwrap_or(V::I32(0)))
        }
        ("Landroid/os/Message;", "obj") => Some(pseudo_get(vm, h, P_MSG_OBJ).unwrap_or(V::Ref(0))),
        ("Landroid/graphics/Point;", "x") => {
            Some(pseudo_get(vm, h, P_POINT_X).unwrap_or(V::I32(0)))
        }
        ("Landroid/graphics/Point;", "y") => {
            Some(pseudo_get(vm, h, P_POINT_Y).unwrap_or(V::I32(0)))
        }
        ("Landroid/graphics/PointF;", "x") => Some(V::F32(pointf_xy(vm, h).0)),
        ("Landroid/graphics/PointF;", "y") => Some(V::F32(pointf_xy(vm, h).1)),
        ("Landroid/graphics/RectF;", "left") => Some(V::F32(rectf_edges(vm, h).0)),
        ("Landroid/graphics/RectF;", "top") => Some(V::F32(rectf_edges(vm, h).1)),
        ("Landroid/graphics/RectF;", "right") => Some(V::F32(rectf_edges(vm, h).2)),
        ("Landroid/graphics/RectF;", "bottom") => Some(V::F32(rectf_edges(vm, h).3)),
        // Rect edges are real stored ints (set/setBounds/offset write
        // them as pseudo fields) so drawable bounds round-trip.
        ("Landroid/graphics/Rect;", "left") => {
            Some(pseudo_get(vm, h, P_RECT_L).unwrap_or(V::I32(0)))
        }
        ("Landroid/graphics/Rect;", "top") => {
            Some(pseudo_get(vm, h, P_RECT_T).unwrap_or(V::I32(0)))
        }
        ("Landroid/graphics/Rect;", "right") => {
            Some(pseudo_get(vm, h, P_RECT_R).unwrap_or(V::I32(0)))
        }
        ("Landroid/graphics/Rect;", "bottom") => {
            Some(pseudo_get(vm, h, P_RECT_B).unwrap_or(V::I32(0)))
        }
        ("Landroid/util/TypedValue;", "type" | "data" | "resourceId" | "density") => {
            Some(V::I32(0))
        }
        ("Landroid/content/res/Configuration;", "orientation") => Some(V::I32(
            if vm.window_size.0 > vm.window_size.1 { 2 } else { 1 },
        )),
        ("Landroid/content/res/Configuration;", "locale") => {
            Some(pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0)))
        }
        // `getConfiguration` stores uiMode in P_META (the class has no
        // dex field index to mint); `isSystemInDarkMode` reads it here.
        // Freshly-constructed Configuration objects carry no P_META —
        // the fallback must still honor the host appearance instead of
        // always reporting NIGHT_YES (0x21 = TYPE_NORMAL|NIGHT_YES,
        // 0x11 = TYPE_NORMAL|NIGHT_NO).
        ("Landroid/content/res/Configuration;", "uiMode") => {
            let fallback = if crate::day_mode() { 0x11 } else { 0x21 };
            Some(pseudo_get(vm, h, crate::P_META).unwrap_or(V::I32(fallback)))
        }
        ("Landroid/content/res/Configuration;", "screenWidthDp") => Some(V::I32(vm.window_size.0)),
        ("Landroid/content/res/Configuration;", "screenHeightDp") => Some(V::I32(vm.window_size.1)),
        ("Landroid/content/res/Configuration;", "smallestScreenWidthDp") => {
            Some(V::I32(vm.window_size.0.min(vm.window_size.1)))
        }
        ("Landroid/content/res/Configuration;", "densityDpi") => Some(V::I32(160)),
        _ => None,
    }
}

// ---------------------------------------------------------------------
// superclass table (transitively closed)

/// All ancestors + interfaces of a framework/JDK descriptor — direct
/// superclass first where one exists. Used by `assignable_desc` /
/// `framework_super` for host objects and guest classes extending JDK
/// types.
/// Memoized wrapper — the table below is a 745-arm string match, and
/// boot-time class resolution re-enters it for the same framework
/// descriptors thousands of times; rustc length-buckets string matches
/// but same-length buckets degrade to linear string comparisons, which
/// native profiles show dominating boot wall time (~7% str-compare self
/// time). One hashmap probe replaces the repeated match walks.
pub(crate) fn host_supers(d: &str) -> &'static [&'static str] {
    use std::cell::RefCell;
    thread_local! {
        static MEMO: RefCell<HashMap<Box<str>, &'static [&'static str]>> =
            RefCell::new(HashMap::new());
    }
    if let Some(v) = MEMO.with(|m| m.borrow().get(d).copied()) {
        return v;
    }
    let v = host_supers_table(d);
    MEMO.with(|m| m.borrow_mut().insert(d.into(), v));
    v
}

fn host_supers_table(d: &str) -> &'static [&'static str] {
    match d {
        // ----- java.lang
        "Ljava/lang/Object;" => &[],
        "Ljava/lang/String;" => &[
            "Ljava/lang/CharSequence;",
            "Ljava/lang/Comparable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/lang/CharSequence;" => &[OBJ],
        "Ljava/lang/Comparable;" => &[OBJ],
        "Ljava/io/Serializable;" => &[OBJ],
        "Ljava/lang/AbstractStringBuilder;" => {
            &["Ljava/lang/Appendable;", "Ljava/lang/CharSequence;", OBJ]
        }
        "Ljava/lang/StringBuilder;" => &[
            "Ljava/lang/AbstractStringBuilder;",
            "Ljava/lang/Appendable;",
            "Ljava/lang/CharSequence;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/lang/StringBuffer;" => &[
            "Ljava/lang/AbstractStringBuilder;",
            "Ljava/lang/Appendable;",
            "Ljava/lang/CharSequence;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/lang/Appendable;" => &[OBJ],
        "Ljava/lang/ThreadGroup;" => &[OBJ],
        "Ljava/lang/Number;" => &["Ljava/io/Serializable;", OBJ],
        "Ljava/lang/Integer;" => &["Ljava/lang/Number;", "Ljava/lang/Comparable;", OBJ],
        "Ljava/lang/Long;" => &["Ljava/lang/Number;", "Ljava/lang/Comparable;", OBJ],
        "Ljava/lang/Short;" => &["Ljava/lang/Number;", "Ljava/lang/Comparable;", OBJ],
        "Ljava/lang/Byte;" => &["Ljava/lang/Number;", "Ljava/lang/Comparable;", OBJ],
        "Ljava/lang/Double;" => &["Ljava/lang/Number;", "Ljava/lang/Comparable;", OBJ],
        "Ljava/lang/Float;" => &["Ljava/lang/Number;", "Ljava/lang/Comparable;", OBJ],
        "Ljava/math/BigInteger;" => &["Ljava/lang/Number;", "Ljava/lang/Comparable;", OBJ],
        "Ljava/math/BigDecimal;" => &["Ljava/lang/Number;", "Ljava/lang/Comparable;", OBJ],
        "Ljava/lang/Character;" => &["Ljava/lang/Comparable;", "Ljava/io/Serializable;", OBJ],
        "Ljava/lang/Boolean;" => &["Ljava/lang/Comparable;", "Ljava/io/Serializable;", OBJ],
        "Ljava/lang/Thread;" => &["Ljava/lang/Runnable;", OBJ],
        "Ljava/lang/Runnable;" => &[OBJ],
        "Ljava/lang/ThreadLocal;" => &[OBJ],
        "Ljava/lang/Class;" => &[
            "Ljava/lang/reflect/Type;",
            "Ljava/lang/reflect/GenericDeclaration;",
            "Ljava/lang/reflect/AnnotatedElement;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/lang/ClassLoader;" => &[OBJ],
        "Ljava/lang/reflect/InvocationHandler;" => &[OBJ],
        // The synthesized chromium support-lib glue (glue.rs) — dex code
        // check-casts the factory answer to InvocationHandler.
        "Lorg/chromium/support_lib_glue/GlueInvocationHandler;" => {
            &["Ljava/lang/reflect/InvocationHandler;", OBJ]
        }
        // java.lang.reflect member objects: AccessibleObject implements
        // AnnotatedElement (since Java 5); Executable adds Member +
        // GenericDeclaration; Constructor/Method/Field extend those.
        // Reflection-heavy libraries (guice, retrofit, moshi) check-cast
        // Constructor -> AnnotatedElement to read member annotations.
        "Ljava/lang/reflect/AnnotatedElement;" => &[OBJ],
        "Ljava/lang/reflect/Member;" => &[OBJ],
        "Ljava/lang/reflect/AccessibleObject;" => &["Ljava/lang/reflect/AnnotatedElement;", OBJ],
        "Ljava/lang/reflect/Executable;" => &[
            "Ljava/lang/reflect/AccessibleObject;",
            "Ljava/lang/reflect/AnnotatedElement;",
            "Ljava/lang/reflect/Member;",
            "Ljava/lang/reflect/GenericDeclaration;",
            OBJ,
        ],
        "Ljava/lang/reflect/Constructor;" => &[
            "Ljava/lang/reflect/Executable;",
            "Ljava/lang/reflect/AccessibleObject;",
            "Ljava/lang/reflect/AnnotatedElement;",
            "Ljava/lang/reflect/Member;",
            "Ljava/lang/reflect/GenericDeclaration;",
            OBJ,
        ],
        "Ljava/lang/reflect/Method;" => &[
            "Ljava/lang/reflect/Executable;",
            "Ljava/lang/reflect/AccessibleObject;",
            "Ljava/lang/reflect/AnnotatedElement;",
            "Ljava/lang/reflect/Member;",
            "Ljava/lang/reflect/GenericDeclaration;",
            OBJ,
        ],
        "Ljava/lang/reflect/Field;" => &[
            "Ljava/lang/reflect/AccessibleObject;",
            "Ljava/lang/reflect/AnnotatedElement;",
            "Ljava/lang/reflect/Member;",
            OBJ,
        ],
        "Ljava/lang/reflect/ParameterizedType;" => &["Ljava/lang/reflect/Type;", OBJ],
        "Ljava/lang/reflect/WildcardType;" => &["Ljava/lang/reflect/Type;", OBJ],
        "Ljava/lang/reflect/GenericArrayType;" => &["Ljava/lang/reflect/Type;", OBJ],
        "Ljava/lang/reflect/TypeVariable;" => &["Ljava/lang/reflect/Type;", OBJ],
        "Ljava/lang/Enum;" => &["Ljava/lang/Comparable;", "Ljava/io/Serializable;", OBJ],
        "Ljava/lang/Throwable;" => &["Ljava/io/Serializable;", OBJ],
        "Ljava/lang/StackTraceElement;" => &["Ljava/io/Serializable;", OBJ],
        "Ljava/lang/System;"
        | "Ljava/lang/Math;"
        | "Ljava/lang/StrictMath;"
        | "Ljava/lang/Runtime;"
        | "Ljava/lang/Process;"
        | "Ljava/lang/Void;" => &[OBJ],
        // ----- java.util collection tree
        "Ljava/lang/Iterable;" => &[OBJ],
        "Ljava/util/Collection;" => &["Ljava/lang/Iterable;", OBJ],
        "Ljava/util/List;" => &["Ljava/util/Collection;", "Ljava/lang/Iterable;", OBJ],
        "Ljava/util/Set;" => &["Ljava/util/Collection;", "Ljava/lang/Iterable;", OBJ],
        "Ljava/util/SortedSet;" => &[
            "Ljava/util/Set;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/NavigableSet;" => &[
            "Ljava/util/SortedSet;",
            "Ljava/util/Set;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/Queue;" => &["Ljava/util/Collection;", "Ljava/lang/Iterable;", OBJ],
        "Ljava/util/Deque;" => &[
            "Ljava/util/Queue;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/AbstractCollection;" => {
            &["Ljava/util/Collection;", "Ljava/lang/Iterable;", OBJ]
        }
        "Ljava/util/AbstractList;" => &[
            "Ljava/util/AbstractCollection;",
            "Ljava/util/List;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        // Collections.empty*/singleton*/unmodifiable*/synchronized*
        // wrappers — without these a `check-cast`/`instanceof List`
        // on Collections.emptyList() throws (Glide's empty
        // ModelLoader list failed exactly that way).
        "Ljava/util/Collections$EmptyList;" => &[
            "Ljava/util/AbstractList;",
            "Ljava/util/AbstractCollection;",
            "Ljava/util/List;",
            "Ljava/util/RandomAccess;",
            "Ljava/io/Serializable;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/Collections$EmptySet;" => &[
            "Ljava/util/AbstractSet;",
            "Ljava/util/AbstractCollection;",
            "Ljava/util/Set;",
            "Ljava/io/Serializable;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/Collections$EmptyMap;" => &[
            "Ljava/util/AbstractMap;",
            "Ljava/util/Map;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/Collections$EmptyIterator;" => &[OBJ, "Ljava/util/Iterator;"],
        // java.util.ServiceLoader implements Iterable<S> — kotlin-reflect's
        // MetadataExtensions.INSTANCES init check-casts the loader to
        // Iterable and iterated it; without the edge the cast threw and
        // EVERY kotlin-metadata read in kotlin-reflect/moshi/serialization
        // blew up (reflectrepro harness, cont.7215).
        "Ljava/util/ServiceLoader;" => &[OBJ, "Ljava/lang/Iterable;"],
        "Ljava/util/Collections$EmptyListIterator;" => {
            &[OBJ, "Ljava/util/ListIterator;", "Ljava/util/Iterator;"]
        }
        "Ljava/util/Collections$EmptyEnumeration;" => &[OBJ, "Ljava/util/Enumeration;"],
        "Ljava/util/Collections$SingletonList;" => &[
            "Ljava/util/AbstractList;",
            "Ljava/util/AbstractCollection;",
            "Ljava/util/List;",
            "Ljava/util/RandomAccess;",
            "Ljava/io/Serializable;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/Collections$SingletonSet;" => &[
            "Ljava/util/AbstractSet;",
            "Ljava/util/AbstractCollection;",
            "Ljava/util/Set;",
            "Ljava/io/Serializable;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/Collections$SingletonMap;" => &[
            "Ljava/util/AbstractMap;",
            "Ljava/util/Map;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/Arrays$ArrayList;" => &[
            "Ljava/util/AbstractList;",
            "Ljava/util/AbstractCollection;",
            "Ljava/util/List;",
            "Ljava/util/RandomAccess;",
            "Ljava/io/Serializable;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/Collections$UnmodifiableCollection;" => &[
            OBJ,
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            "Ljava/io/Serializable;",
        ],
        "Ljava/util/Collections$UnmodifiableList;" => &[
            "Ljava/util/Collections$UnmodifiableCollection;",
            "Ljava/util/List;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/Collections$UnmodifiableSet;" => &[
            "Ljava/util/Collections$UnmodifiableCollection;",
            "Ljava/util/Set;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/Collections$UnmodifiableMap;" => {
            &[OBJ, "Ljava/util/Map;", "Ljava/io/Serializable;"]
        }
        "Ljava/util/Collections$SynchronizedCollection;" => &[
            OBJ,
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            "Ljava/io/Serializable;",
        ],
        "Ljava/util/Collections$SynchronizedList;" => &[
            "Ljava/util/Collections$SynchronizedCollection;",
            "Ljava/util/List;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/Collections$SynchronizedSet;" => &[
            "Ljava/util/Collections$SynchronizedCollection;",
            "Ljava/util/Set;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/Collections$SynchronizedMap;" => {
            &[OBJ, "Ljava/util/Map;", "Ljava/io/Serializable;"]
        }
        "Ljava/util/Collections$CheckedCollection;" => &[
            OBJ,
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            "Ljava/io/Serializable;",
        ],
        "Ljava/util/Collections$CheckedList;" => &[
            "Ljava/util/Collections$CheckedCollection;",
            "Ljava/util/List;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/Collections$CheckedSet;" => &[
            "Ljava/util/Collections$CheckedCollection;",
            "Ljava/util/Set;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/Collections$CheckedMap;" => &[OBJ, "Ljava/util/Map;"],
        "Ljava/util/AbstractSequentialList;" => &[
            "Ljava/util/AbstractList;",
            "Ljava/util/AbstractCollection;",
            "Ljava/util/List;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/ArrayList;" => &[
            "Ljava/util/AbstractList;",
            "Ljava/util/List;",
            "Ljava/util/RandomAccess;",
            "Ljava/util/AbstractCollection;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            "Ljava/lang/Cloneable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/LinkedList;" => &[
            "Ljava/util/AbstractSequentialList;",
            "Ljava/util/AbstractList;",
            "Ljava/util/List;",
            "Ljava/util/Deque;",
            "Ljava/util/Queue;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            "Ljava/lang/Cloneable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/Vector;" => &[
            "Ljava/util/AbstractList;",
            "Ljava/util/List;",
            "Ljava/util/RandomAccess;",
            "Ljava/lang/Cloneable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/Stack;" => &[
            "Ljava/util/Vector;",
            "Ljava/util/List;",
            "Ljava/lang/Cloneable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/AbstractSet;" => &[
            "Ljava/util/AbstractCollection;",
            "Ljava/util/Set;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/HashSet;" => &[
            "Ljava/util/AbstractSet;",
            "Ljava/util/Set;",
            "Ljava/util/AbstractCollection;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            "Ljava/lang/Cloneable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/LinkedHashSet;" => &[
            "Ljava/util/HashSet;",
            "Ljava/util/Set;",
            "Ljava/lang/Cloneable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/TreeSet;" => &[
            "Ljava/util/AbstractSet;",
            "Ljava/util/NavigableSet;",
            "Ljava/util/SortedSet;",
            "Ljava/util/Set;",
            "Ljava/lang/Cloneable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/ArrayDeque;" => &[
            "Ljava/util/AbstractCollection;",
            "Ljava/util/Deque;",
            "Ljava/util/Queue;",
            "Ljava/lang/Cloneable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/AbstractQueue;" => &[
            "Ljava/util/AbstractCollection;",
            "Ljava/util/Queue;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/PriorityQueue;" => &[
            "Ljava/util/AbstractQueue;",
            "Ljava/util/Queue;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/Map;" => &[OBJ],
        "Ljava/util/SortedMap;" => &["Ljava/util/Map;", OBJ],
        "Ljava/util/NavigableMap;" => &["Ljava/util/SortedMap;", "Ljava/util/Map;", OBJ],
        "Ljava/util/concurrent/ConcurrentMap;" => &["Ljava/util/Map;", OBJ],
        "Ljava/util/AbstractMap;" => &["Ljava/util/Map;", OBJ],
        "Ljava/util/HashMap;" => &[
            "Ljava/util/AbstractMap;",
            "Ljava/util/Map;",
            "Ljava/lang/Cloneable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/LinkedHashMap;" => &["Ljava/util/HashMap;", "Ljava/util/Map;", OBJ],
        "Ljava/util/TreeMap;" => &[
            "Ljava/util/AbstractMap;",
            "Ljava/util/NavigableMap;",
            "Ljava/util/SortedMap;",
            "Ljava/util/Map;",
            "Ljava/lang/Cloneable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/Hashtable;" => &[
            "Ljava/util/Dictionary;",
            "Ljava/util/Map;",
            "Ljava/lang/Cloneable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/Properties;" => &["Ljava/util/Hashtable;", "Ljava/util/Map;", OBJ],
        "Ljava/util/Dictionary;" => &[OBJ],
        "Ljava/util/WeakHashMap;" => &["Ljava/util/AbstractMap;", "Ljava/util/Map;", OBJ],
        "Ljava/util/EnumMap;" => &[
            "Ljava/util/AbstractMap;",
            "Ljava/util/Map;",
            "Ljava/lang/Cloneable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/EnumSet;"
        | "Ljava/util/RegularEnumSet;"
        | "Ljava/util/JumboEnumSet;" => &[
            "Ljava/util/AbstractSet;",
            "Ljava/util/Set;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            "Ljava/lang/Cloneable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/IdentityHashMap;" => &["Ljava/util/AbstractMap;", "Ljava/util/Map;", OBJ],
        "Ljava/util/concurrent/ConcurrentHashMap;" => &[
            "Ljava/util/AbstractMap;",
            "Ljava/util/concurrent/ConcurrentMap;",
            "Ljava/util/Map;",
            OBJ,
        ],
        "Ljava/util/concurrent/ConcurrentLinkedQueue;" => {
            &["Ljava/util/AbstractQueue;", "Ljava/util/Queue;", OBJ]
        }
        "Ljava/util/concurrent/ConcurrentLinkedDeque;" => {
            &["Ljava/util/AbstractCollection;", "Ljava/util/Deque;", OBJ]
        }
        // JDK: implements List, RandomAccess, Cloneable, Serializable
        // (direct Object subclass — no AbstractList in the chain). The
        // RandomAccess membership is load-bearing: kotlin's
        // MutableList.removeAll(predicate)/filterInPlace picks the indexed
        // removal path for RandomAccess lists, and only falls back to
        // Iterator.remove — which a COW snapshot iterator must reject —
        // for sequential ones. Missing the marker threw a spurious UOE in
        // anki's lifecycle-teardown listener sweep.
        "Ljava/util/concurrent/CopyOnWriteArrayList;" => &[
            "Ljava/util/List;",
            "Ljava/util/RandomAccess;",
            "Ljava/lang/Cloneable;",
            "Ljava/io/Serializable;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/concurrent/CopyOnWriteArraySet;" => {
            &["Ljava/util/AbstractSet;", "Ljava/util/Set;", OBJ]
        }
        "Ljava/util/concurrent/atomic/AtomicReference;" => &[OBJ],
        "Ljava/util/concurrent/atomic/AtomicInteger;" => &["Ljava/lang/Number;", OBJ],
        "Ljava/util/concurrent/atomic/AtomicLong;" => &["Ljava/lang/Number;", OBJ],
        "Ljava/util/concurrent/atomic/AtomicBoolean;" => &[OBJ],
        "Ljava/util/concurrent/atomic/AtomicReferenceArray;" => &[OBJ],
        "Ljava/util/concurrent/atomic/AtomicIntegerArray;" => &[OBJ],
        "Ljava/util/concurrent/atomic/AtomicLongArray;" => &[OBJ],
        "Ljava/util/concurrent/atomic/AtomicReferenceFieldUpdater;" => &[OBJ],
        "Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;" => &[OBJ],
        "Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;" => &[OBJ],
        "Ljava/util/concurrent/atomic/AtomicMarkableReference;" => &[OBJ],
        "Ljava/util/concurrent/atomic/AtomicStampedReference;" => &[OBJ],
        // Executor implementation chain — kotlin coroutines and most
        // concurrent app code cast through these types.
        "Ljava/util/concurrent/AbstractExecutorService;" => {
            &["Ljava/util/concurrent/ExecutorService;", "Ljava/util/concurrent/Executor;", OBJ]
        }
        "Ljava/util/concurrent/ThreadPoolExecutor;" => &[
            "Ljava/util/concurrent/AbstractExecutorService;",
            "Ljava/util/concurrent/ExecutorService;",
            "Ljava/util/concurrent/Executor;",
            OBJ,
        ],
        "Ljava/util/concurrent/ScheduledThreadPoolExecutor;" => &[
            "Ljava/util/concurrent/ThreadPoolExecutor;",
            "Ljava/util/concurrent/ScheduledExecutorService;",
            "Ljava/util/concurrent/AbstractExecutorService;",
            "Ljava/util/concurrent/ExecutorService;",
            OBJ,
        ],
        "Ljava/util/concurrent/ForkJoinPool;" => &[
            "Ljava/util/concurrent/AbstractExecutorService;",
            "Ljava/util/concurrent/ExecutorService;",
            OBJ,
        ],
        "Ljava/net/NetworkInterface;" => &[OBJ],
        "Ljava/util/concurrent/Executors;" => &[OBJ],
        "Ljava/util/concurrent/CompletionStage;" => &[OBJ],
        "Ljava/util/concurrent/CompletableFuture;" => &[
            "Ljava/util/concurrent/Future;",
            "Ljava/util/concurrent/CompletionStage;",
            OBJ,
        ],
        "Ljava/util/concurrent/ConcurrentNavigableMap;" => {
            &["Ljava/util/concurrent/ConcurrentMap;", "Ljava/util/NavigableMap;", "Ljava/util/SortedMap;", "Ljava/util/Map;", OBJ]
        }
        "Ljava/util/concurrent/ConcurrentSkipListMap;" => &[
            "Ljava/util/AbstractMap;",
            "Ljava/util/concurrent/ConcurrentNavigableMap;",
            "Ljava/util/concurrent/ConcurrentMap;",
            "Ljava/util/NavigableMap;",
            "Ljava/util/Map;",
            OBJ,
        ],
        "Ljava/util/concurrent/ConcurrentSkipListSet;" => &[
            "Ljava/util/AbstractSet;",
            "Ljava/util/NavigableSet;",
            "Ljava/util/SortedSet;",
            "Ljava/util/Set;",
            OBJ,
        ],
        "Ljava/util/ResourceBundle;" => &[OBJ],
        "Ljava/util/ListResourceBundle;" => &["Ljava/util/ResourceBundle;", OBJ],
        "Ljava/util/PropertyResourceBundle;" => &["Ljava/util/ResourceBundle;", OBJ],
        "Ljava/io/FileReader;" => &[
            "Ljava/io/InputStreamReader;",
            "Ljava/io/Reader;",
            "Ljava/lang/Readable;",
            "Ljava/io/Closeable;",
            OBJ,
        ],
        "Ljava/io/FileWriter;" => &[
            "Ljava/io/OutputStreamWriter;",
            "Ljava/io/Writer;",
            "Ljava/lang/Appendable;",
            "Ljava/io/Closeable;",
            OBJ,
        ],
        "Ljava/io/ObjectInputStream;" => &[
            "Ljava/io/InputStream;",
            "Ljava/io/ObjectInput;",
            "Ljava/io/DataInput;",
            "Ljava/io/Closeable;",
            OBJ,
        ],
        "Ljava/io/ObjectOutputStream;" => &[
            "Ljava/io/OutputStream;",
            "Ljava/io/ObjectOutput;",
            "Ljava/io/DataOutput;",
            "Ljava/io/Closeable;",
            OBJ,
        ],
        "Ljava/io/ObjectInput;" => &["Ljava/io/DataInput;", "Ljava/io/Closeable;", OBJ],
        "Ljava/io/ObjectOutput;" => &["Ljava/io/DataOutput;", "Ljava/io/Closeable;", OBJ],
        "Ljava/io/DataInput;" => &[OBJ],
        "Ljava/io/DataOutput;" => &[OBJ],
        "Ljava/net/DatagramSocket;" => &["Ljava/io/Closeable;", OBJ],
        // NIO channel hierarchy — real chain is Channel →
        // InterruptibleChannel → AbstractInterruptibleChannel →
        // SelectableChannel → AbstractSelectableChannel → the concrete
        // channel; flattened to the interfaces that matter for routing.
        "Ljava/nio/channels/Channel;" | "Ljava/nio/channels/InterruptibleChannel;" => &[OBJ],
        // channel exception hierarchy — ClosedChannelException is an
        // IOException subclass (apps catch it in their IO handler), the
        // state exceptions are IllegalStateException family.
        "Ljava/nio/channels/NonWritableChannelException;" => &["Ljava/lang/IllegalStateException;", "Ljava/lang/RuntimeException;", OBJ],
        "Ljava/nio/channels/NonReadableChannelException;" => &["Ljava/lang/IllegalStateException;", "Ljava/lang/RuntimeException;", OBJ],
        "Ljava/nio/channels/ClosedChannelException;" => &["Ljava/io/IOException;", "Ljava/lang/Exception;", OBJ],
        // charset coder exceptions — strict decode error handling catches
        // these through CharacterCodingException / IOException.
        "Ljava/nio/charset/CharacterCodingException;" => &["Ljava/io/IOException;", "Ljava/lang/Exception;", THROWABLE, "Ljava/io/Serializable;", OBJ],
        "Ljava/nio/charset/MalformedInputException;" | "Ljava/nio/charset/UnmappableCharacterException;" => &["Ljava/nio/charset/CharacterCodingException;", "Ljava/io/IOException;", "Ljava/lang/Exception;", THROWABLE, OBJ],
        "Ljava/nio/channels/NotYetBoundException;" | "Ljava/nio/channels/NotYetConnectedException;" | "Ljava/nio/channels/AlreadyConnectedException;" | "Ljava/nio/channels/ConnectionPendingException;" => &["Ljava/lang/IllegalStateException;", "Ljava/lang/RuntimeException;", "Ljava/lang/Exception;", OBJ],
        "Ljava/nio/channels/NetworkChannel;" => &["Ljava/nio/channels/Channel;", OBJ],
        // byte-channel interface family (corpus gap: okio/ktor cast
        // channels through these — instanceof must answer).
        "Ljava/nio/channels/ReadableByteChannel;" => &["Ljava/nio/channels/Channel;", OBJ],
        "Ljava/nio/channels/WritableByteChannel;" => &["Ljava/nio/channels/Channel;", OBJ],
        "Ljava/nio/channels/ByteChannel;" => &[
            "Ljava/nio/channels/ReadableByteChannel;",
            "Ljava/nio/channels/WritableByteChannel;",
            "Ljava/nio/channels/Channel;",
            OBJ,
        ],
        "Ljava/nio/channels/ScatteringByteChannel;" => &["Ljava/nio/channels/ReadableByteChannel;", "Ljava/nio/channels/Channel;", OBJ],
        "Ljava/nio/channels/GatheringByteChannel;" => &["Ljava/nio/channels/WritableByteChannel;", "Ljava/nio/channels/Channel;", OBJ],
        // java: FileChannel implements ByteChannel, GatheringByteChannel,
        // ScatteringByteChannel, InterruptibleChannel.
        "Ljava/nio/channels/FileChannel;" => &[
            "Ljava/nio/channels/ByteChannel;",
            "Ljava/nio/channels/ReadableByteChannel;",
            "Ljava/nio/channels/WritableByteChannel;",
            "Ljava/nio/channels/ScatteringByteChannel;",
            "Ljava/nio/channels/GatheringByteChannel;",
            "Ljava/nio/channels/InterruptibleChannel;",
            "Ljava/nio/channels/Channel;",
            OBJ,
        ],
        "Ljava/nio/channels/DatagramChannel;" => &[
            "Ljava/nio/channels/ByteChannel;",
            "Ljava/nio/channels/ReadableByteChannel;",
            "Ljava/nio/channels/WritableByteChannel;",
            "Ljava/nio/channels/ScatteringByteChannel;",
            "Ljava/nio/channels/GatheringByteChannel;",
            "Ljava/nio/channels/spi/AbstractSelectableChannel;",
            "Ljava/nio/channels/SelectableChannel;",
            "Ljava/nio/channels/NetworkChannel;",
            "Ljava/nio/channels/Channel;",
            OBJ,
        ],
        // value objects referenced corpus-wide.
        "Ljava/util/zip/ZipEntry;" => &["Ljava/lang/Cloneable;", OBJ],
        "Ljava/util/zip/JarEntry;" => &["Ljava/util/zip/ZipEntry;", "Ljava/lang/Cloneable;", OBJ],
        "Ljava/nio/channels/FileLock;" => &["Ljava/lang/AutoCloseable;", OBJ],
        "Ljava/lang/ref/ReferenceQueue;" => &[OBJ],
        "Ljava/nio/channels/spi/AbstractInterruptibleChannel;" => &["Ljava/nio/channels/Channel;", "Ljava/nio/channels/InterruptibleChannel;", OBJ],
        // java: Selector extends AbstractSelector implements Closeable;
        // flat transitive closure per desc_is_a semantics.
        "Ljava/nio/channels/Selector;" => &["Ljava/io/Closeable;", OBJ],
        "Ljava/nio/channels/spi/AbstractSelector;" => &["Ljava/nio/channels/Selector;", "Ljava/io/Closeable;", OBJ],
        "Ljava/nio/channels/SelectableChannel;" => &["Ljava/nio/channels/spi/AbstractInterruptibleChannel;", "Ljava/nio/channels/Channel;", OBJ],
        "Ljava/nio/channels/spi/AbstractSelectableChannel;" => &["Ljava/nio/channels/SelectableChannel;", "Ljava/nio/channels/spi/AbstractInterruptibleChannel;", "Ljava/nio/channels/Channel;", OBJ],
        "Ljava/nio/channels/ServerSocketChannel;" => &["Ljava/nio/channels/spi/AbstractSelectableChannel;", "Ljava/nio/channels/SelectableChannel;", "Ljava/nio/channels/NetworkChannel;", "Ljava/nio/channels/Channel;", OBJ],
        "Ljava/nio/channels/SocketChannel;" => &["Ljava/nio/channels/spi/AbstractSelectableChannel;", "Ljava/nio/channels/SelectableChannel;", "Ljava/nio/channels/NetworkChannel;", "Ljava/nio/channels/ByteChannel;", "Ljava/nio/channels/ReadableByteChannel;", "Ljava/nio/channels/WritableByteChannel;", "Ljava/nio/channels/ScatteringByteChannel;", "Ljava/nio/channels/GatheringByteChannel;", "Ljava/nio/channels/Channel;", OBJ],
        "Ljava/net/MulticastSocket;" => &["Ljava/net/DatagramSocket;", "Ljava/io/Closeable;", OBJ],
        "Ljavax/net/ssl/SSLSocket;" => &["Ljava/net/Socket;", "Ljava/io/Closeable;", OBJ],
        "Ljavax/net/ssl/SSLServerSocket;" => &["Ljava/net/ServerSocket;", "Ljava/io/Closeable;", OBJ],
        "Ljavax/net/ssl/TrustManager;" | "Ljavax/net/ssl/KeyManager;" => &[OBJ],
        "Ljavax/net/ssl/X509TrustManager;" => &["Ljavax/net/ssl/TrustManager;", OBJ],
        "Ljavax/net/ssl/X509ExtendedTrustManager;" => &["Ljavax/net/ssl/X509TrustManager;", "Ljavax/net/ssl/TrustManager;", OBJ],
        "Ljavax/net/ssl/X509KeyManager;" => &["Ljavax/net/ssl/KeyManager;", OBJ],
        "Ljavax/net/ssl/HostnameVerifier;" | "Ljavax/net/ssl/SSLSession;" | "Ljavax/net/ssl/SSLSessionContext;" => &[OBJ],
        "Ljavax/net/ssl/HttpsURLConnection;" => &["Ljava/net/HttpURLConnection;", "Ljava/net/URLConnection;", OBJ],
        "Ljava/text/ChoiceFormat;" => &["Ljava/text/NumberFormat;", "Ljava/text/Format;", OBJ],
        "Ljava/text/DateFormatSymbols;" => &["Ljava/lang/Cloneable;", "Ljava/io/Serializable;", OBJ],
        "Ljava/text/DecimalFormatSymbols;" => &["Ljava/lang/Cloneable;", "Ljava/io/Serializable;", OBJ],
        "Ljava/util/concurrent/CountDownLatch;" => &[OBJ],
        // j.u.c locks — AQS is the state-machine base every synchronizer
        // (and dex subclasses like HSQLDB's CountUpDownLatch$Sync) sits on.
        "Ljava/util/concurrent/locks/AbstractQueuedSynchronizer;" => &[
            "Ljava/util/concurrent/locks/AbstractOwnableSynchronizer;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/concurrent/locks/AbstractOwnableSynchronizer;" => {
            &["Ljava/io/Serializable;", OBJ]
        }
        "Ljava/util/concurrent/locks/AbstractQueuedLongSynchronizer;" => {
            &["Ljava/util/concurrent/locks/AbstractOwnableSynchronizer;", "Ljava/io/Serializable;", OBJ]
        }
        "Ljava/util/concurrent/locks/Lock;" | "Ljava/util/concurrent/locks/Condition;"
        | "Ljava/util/concurrent/locks/ReadWriteLock;" => &[OBJ],
        "Ljava/util/concurrent/locks/ReentrantLock;" => {
            &["Ljava/util/concurrent/locks/Lock;", "Ljava/io/Serializable;", OBJ]
        }
        "Ljava/util/concurrent/locks/ReentrantReadWriteLock;" => {
            &["Ljava/util/concurrent/locks/ReadWriteLock;", "Ljava/io/Serializable;", OBJ]
        }
        "Ljava/util/concurrent/Semaphore;" => &["Ljava/io/Serializable;", OBJ],
        "Ljava/util/concurrent/TimeUnit;" => &["Ljava/lang/Enum;", OBJ],
        "Ljava/text/Bidi;" => &[OBJ],
        "Ljava/security/spec/PSSParameterSpec;" => &["Ljava/security/spec/AlgorithmParameterSpec;", OBJ],
        "Ljava/security/spec/MGF1ParameterSpec;" => &["Ljava/security/spec/AlgorithmParameterSpec;", OBJ],
        "Ljava/security/spec/AlgorithmParameterSpec;" => &[OBJ],
        "Ljava/security/AlgorithmParameters;" => &[OBJ],
        "Ljava/security/BasicPermission;" => &[OBJ],
        "Ljava/security/Permission;" => &[OBJ],
        "Ljava/security/cert/CollectionCertStoreParameters;" => &[OBJ],
        "Ljava/security/cert/TrustAnchor;" => &[OBJ],
        "Ljavax/crypto/spec/DHParameterSpec;" => &["Ljava/security/spec/AlgorithmParameterSpec;", OBJ],
        "Ljava/nio/file/SimpleFileVisitor;" => &["Ljava/nio/file/FileVisitor;", OBJ],
        "Ljava/nio/file/FileVisitor;" => &[OBJ],
        "Ljava/nio/file/attribute/UserPrincipal;" => &[OBJ],
        "Ljava/nio/file/FileVisitResult;" => &["Ljava/lang/Enum;", OBJ],
        "Ljavax/crypto/spec/OAEPParameterSpec;" => &["Ljava/security/spec/AlgorithmParameterSpec;", OBJ],
        "Ljava/security/spec/DSAParameterSpec;" => &["Ljava/security/spec/AlgorithmParameterSpec;", "Ljava/security/interfaces/DSAParams;", OBJ],
        "Ljava/security/interfaces/DSAParams;" => &[OBJ],
        "Ljava/security/spec/ECParameterSpec;" => &["Ljava/security/spec/AlgorithmParameterSpec;", OBJ],
        "Ljava/security/spec/ECGenParameterSpec;" => &["Ljava/security/spec/AlgorithmParameterSpec;", OBJ],
        "Ljava/security/spec/ECPublicKeySpec;" => &["Ljava/security/spec/KeySpec;", OBJ],
        "Ljava/security/spec/ECPrivateKeySpec;" => &["Ljava/security/spec/KeySpec;", OBJ],
        "Ljava/security/spec/KeySpec;" => &[OBJ],
        "Ljava/security/spec/ECPoint;" => &[OBJ],
        "Ljava/util/concurrent/ThreadPoolExecutor$AbortPolicy;" => &[OBJ],
        "Ljava/util/logging/ErrorManager;" => &[OBJ],
        "Ljava/time/temporal/TemporalQuery;" => &[OBJ],
        "Ljava/security/spec/ECFieldFp;" => &[OBJ],
        "Ljava/security/spec/RSAKeyGenParameterSpec;" => &[OBJ],
        "Ljava/security/spec/DSAPublicKeySpec;" => &[OBJ],
        "Ljava/security/spec/DSAPrivateKeySpec;" => &[OBJ],
        "Ljavax/crypto/spec/DHPublicKeySpec;" => &[OBJ],
        "Ljavax/crypto/spec/DHPrivateKeySpec;" => &[OBJ],
        "Ljavax/crypto/spec/DESKeySpec;" => &[OBJ],
        "Ljavax/crypto/spec/RC2ParameterSpec;" => &[OBJ],
        "Ljavax/crypto/spec/RC5ParameterSpec;" => &[OBJ],
        "Ljavax/crypto/spec/PSource$PSpecified;" => &[OBJ],
        "Ljava/security/spec/EllipticCurve;" => &[OBJ],
        "Ljava/util/Locale$Category;" => &["Ljava/lang/Enum;", OBJ],
        "Ljava/lang/Thread$State;" => &["Ljava/lang/Enum;", OBJ],
        "Ljava/lang/annotation/RetentionPolicy;" => &["Ljava/lang/Enum;", OBJ],
        "Ljava/lang/annotation/ElementType;" => &["Ljava/lang/Enum;", OBJ],
        "Ljava/nio/charset/CodingErrorAction;" => &["Ljava/lang/Enum;", OBJ],
        "Ljava/text/Normalizer$Form;" => &["Ljava/lang/Enum;", OBJ],
        "Ljava/nio/channels/FileChannel$MapMode;" => &["Ljava/lang/Enum;", OBJ],
        // nio.file option enums — every Files.* call carries these as
        // varargs; guests compare them by reference and instanceof.
        "Ljava/nio/file/StandardOpenOption;" => &["Ljava/nio/file/OpenOption;", "Ljava/lang/Enum;", OBJ],
        "Ljava/nio/file/LinkOption;" => &["Ljava/nio/file/OpenOption;", "Ljava/nio/file/CopyOption;", "Ljava/lang/Enum;", OBJ],
        "Ljava/nio/file/StandardCopyOption;" => &["Ljava/nio/file/CopyOption;", "Ljava/lang/Enum;", OBJ],
        "Ljava/nio/file/OpenOption;" | "Ljava/nio/file/CopyOption;" => &[OBJ],
        // cont.7439 hierarchy completions — the materialized-host-class
        // audit pin found these gaps: intermediate instanceof/casts
        // (SecretKey, Runnable-adjacent types, stream Closeable) failed
        // for host objects even though java guarantees them.
        "Ljava/lang/invoke/MethodHandle;" | "Ljava/net/InterfaceAddress;" | "Ljava/nio/charset/CoderResult;"
        | "Ljava/util/prefs/Preferences;" | "Ljavax/net/ssl/SSLParameters;" | "Ljavax/net/ssl/KeyManagerFactory;"
        | "Ljavax/net/ssl/TrustManagerFactory;" => &[OBJ],
        "Ljava/net/CookieStore;" | "Ljava/time/temporal/TemporalAdjuster;" | "Lorg/apache/http/StatusLine;"
        | "Lorg/xml/sax/XMLReader;" | "Ljava/net/HttpCookie;" | "Ljava/lang/Runtime$Version;" => &[OBJ],
        "Ljava/nio/file/DirectoryStream;" => &[
            "Ljava/io/Closeable;",
            "Ljava/lang/AutoCloseable;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/nio/file/Path;" => &[
            "Ljava/lang/Comparable;",
            "Ljava/lang/Iterable;",
            "Ljava/nio/file/Watchable;",
            OBJ,
        ],
        "Ljava/nio/file/attribute/FileTime;" => &["Ljava/lang/Comparable;", "Ljava/io/Serializable;", OBJ],
        "Ljava/text/BreakIterator;" | "Ljava/util/jar/Manifest;" => &["Ljava/lang/Cloneable;", OBJ],
        "Ljava/util/jar/Attributes;" => &["Ljava/util/Map;", "Ljava/lang/Cloneable;", OBJ],
        "Ljava/util/jar/Attributes$Name;" => &[OBJ],
        "Ljava/time/temporal/ChronoUnit;" => &["Ljava/time/temporal/TemporalUnit;", "Ljava/lang/Enum;", OBJ],
        "Ljava/util/stream/Stream;" | "Ljava/util/stream/IntStream;" => &[
            "Ljava/util/stream/BaseStream;",
            "Ljava/lang/AutoCloseable;",
            OBJ,
        ],
        "Ljavax/crypto/SecretKeySpec;" => &[
            "Ljavax/crypto/SecretKey;",
            "Ljava/security/Key;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/util/concurrent/Executor;"
        | "Ljava/util/concurrent/ExecutorService;"
        | "Ljava/util/concurrent/ScheduledExecutorService;"
        | "Ljava/util/concurrent/Callable;"
        | "Ljava/util/concurrent/Future;" => &[OBJ],
        // Real JDK chain: BlockingQueue extends Queue — the concrete
        // implementations below must satisfy check-cast against both the
        // interface and the java.util collection hierarchy.
        "Ljava/util/concurrent/BlockingQueue;" => {
            &["Ljava/util/Queue;", "Ljava/util/Collection;", "Ljava/lang/Iterable;", OBJ]
        }
        "Ljava/util/concurrent/TransferQueue;" => {
            &["Ljava/util/concurrent/BlockingQueue;", "Ljava/util/Queue;", OBJ]
        }
        "Ljava/util/concurrent/BlockingDeque;" => {
            &["Ljava/util/concurrent/BlockingQueue;", "Ljava/util/Deque;", "Ljava/util/Queue;", OBJ]
        }
        "Ljava/util/concurrent/ArrayBlockingQueue;"
        | "Ljava/util/concurrent/LinkedBlockingQueue;"
        | "Ljava/util/concurrent/PriorityBlockingQueue;"
        | "Ljava/util/concurrent/SynchronousQueue;"
        | "Ljava/util/concurrent/DelayQueue;" => &[
            "Ljava/util/AbstractQueue;",
            "Ljava/util/concurrent/BlockingQueue;",
            "Ljava/util/Queue;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Ljava/util/concurrent/LinkedTransferQueue;" => &[
            "Ljava/util/AbstractQueue;",
            "Ljava/util/concurrent/TransferQueue;",
            "Ljava/util/concurrent/BlockingQueue;",
            "Ljava/util/Queue;",
            OBJ,
        ],
        "Ljava/util/concurrent/LinkedBlockingDeque;" => &[
            "Ljava/util/AbstractCollection;",
            "Ljava/util/concurrent/BlockingDeque;",
            "Ljava/util/concurrent/BlockingQueue;",
            "Ljava/util/Deque;",
            "Ljava/util/Queue;",
            OBJ,
        ],
        "Ljava/util/concurrent/FutureTask;" => &[
            "Ljava/util/concurrent/RunnableFuture;",
            "Ljava/util/concurrent/Future;",
            "Ljava/lang/Runnable;",
            OBJ,
        ],
        "Ljava/util/concurrent/RunnableFuture;" => {
            &["Ljava/util/concurrent/Future;", "Ljava/lang/Runnable;", OBJ]
        }
        "Ljava/util/concurrent/Delayed;" => &["Ljava/lang/Comparable;", OBJ],
        "Ljava/util/concurrent/ScheduledFuture;" => {
            &["Ljava/util/concurrent/Delayed;", "Ljava/util/concurrent/Future;", "Ljava/lang/Comparable;", OBJ]
        }
        "Ljava/util/concurrent/RunnableScheduledFuture;" => &[
            "Ljava/util/concurrent/RunnableFuture;",
            "Ljava/util/concurrent/ScheduledFuture;",
            "Ljava/util/concurrent/Delayed;",
            "Ljava/util/concurrent/Future;",
            "Ljava/lang/Runnable;",
            "Ljava/lang/Comparable;",
            OBJ,
        ],
        "Ljava/util/Iterator;"
        | "Ljava/util/Enumeration;"
        | "Ljava/util/Comparator;"
        | "Ljava/util/Spliterator;"
        | "Ljava/util/Observer;"
        | "Ljava/util/EventListener;"
        | "Ljava/util/RandomAccess;"
        | "Ljava/lang/Cloneable;" => &[OBJ],
        "Ljava/util/ListIterator;" => &["Ljava/util/Iterator;", OBJ],
        "Ljava/util/PrimitiveIterator;" => &["Ljava/util/Iterator;", OBJ],
        "Ljava/util/PrimitiveIterator$OfInt;"
        | "Ljava/util/PrimitiveIterator$OfLong;"
        | "Ljava/util/PrimitiveIterator$OfDouble;" => &[
            "Ljava/util/PrimitiveIterator;",
            "Ljava/util/Iterator;",
            OBJ,
        ],
        "Ljava/util/Spliterator$OfPrimitive;" => &["Ljava/util/Spliterator;", OBJ],
        "Ljava/util/Spliterator$OfInt;"
        | "Ljava/util/Spliterator$OfLong;"
        | "Ljava/util/Spliterator$OfDouble;" => &[
            "Ljava/util/Spliterator$OfPrimitive;",
            "Ljava/util/Spliterator;",
            OBJ,
        ],
        "Ljava/util/Map$Entry;" => &[OBJ],
        "Ljava/util/AbstractMap$SimpleEntry;" => {
            &["Ljava/util/Map$Entry;", "Ljava/io/Serializable;", OBJ]
        }
        "Ljava/util/AbstractMap$SimpleImmutableEntry;" => {
            &["Ljava/util/Map$Entry;", "Ljava/io/Serializable;", OBJ]
        }
        "Ljava/util/Optional;"
        | "Ljava/util/OptionalInt;"
        | "Ljava/util/OptionalLong;"
        | "Ljava/util/OptionalDouble;" => &[OBJ],
        "Ljava/util/Objects;"
        | "Ljava/util/Arrays;"
        | "Ljava/util/Collections;"
        | "Ljava/util/Scanner;" => &[OBJ],
        "Ljava/util/StringTokenizer;" => &["Ljava/util/Enumeration;", OBJ],
        "Ljava/util/Random;" => &["Ljava/io/Serializable;", OBJ],
        "Ljava/security/SecureRandom;" => &["Ljava/util/Random;", OBJ],
        "Ljava/util/UUID;" => &["Ljava/io/Serializable;", "Ljava/lang/Comparable;", OBJ],
        "Ljava/util/Locale;" => &["Ljava/lang/Cloneable;", "Ljava/io/Serializable;", OBJ],
        "Ljava/util/BitSet;" => &["Ljava/lang/Cloneable;", "Ljava/io/Serializable;", OBJ],
        "Ljava/util/Base64;" | "Ljava/util/Base64$Encoder;" | "Ljava/util/Base64$Decoder;" => {
            &[OBJ]
        }
        "Ljava/util/HexFormat;" => &[OBJ],
        "Ljava/util/StringJoiner;" => &[OBJ],
        "Ljava/util/Currency;" => &["Ljava/io/Serializable;", OBJ],
        "Ljava/util/EventObject;" => &["Ljava/io/Serializable;", OBJ],
        "Ljava/util/Observable;" => &[OBJ],
        "Ljava/util/Timer;" | "Ljava/util/TimerTask;" => &[OBJ],
        "Ljava/util/Formatter;" => &[
            "Ljava/io/Closeable;",
            "Ljava/io/Flushable;",
            "Ljava/lang/Appendable;",
            OBJ,
        ],
        "Ljava/util/function/Supplier;"
        | "Ljava/util/function/Function;"
        | "Ljava/util/function/BiFunction;"
        | "Ljava/util/function/Consumer;"
        | "Ljava/util/function/IntConsumer;"
        | "Ljava/util/function/LongConsumer;"
        | "Ljava/util/function/DoubleConsumer;"
        | "Ljava/util/function/BiConsumer;"
        | "Ljava/util/function/Predicate;"
        | "Ljava/util/function/BiPredicate;"
        | "Ljava/util/function/UnaryOperator;"
        | "Ljava/util/function/BinaryOperator;"
        | "Ljava/util/function/IntFunction;"
        | "Ljava/util/function/LongFunction;"
        | "Ljava/util/function/DoubleFunction;"
        | "Ljava/util/function/IntPredicate;"
        | "Ljava/util/function/LongPredicate;"
        | "Ljava/util/function/DoublePredicate;"
        | "Ljava/util/function/IntUnaryOperator;"
        | "Ljava/util/function/LongUnaryOperator;"
        | "Ljava/util/function/DoubleUnaryOperator;"
        | "Ljava/util/function/ToIntFunction;"
        | "Ljava/util/function/ToLongFunction;"
        | "Ljava/util/function/ToDoubleFunction;"
        | "Ljava/util/function/IntToLongFunction;"
        | "Ljava/util/function/IntToDoubleFunction;"
        | "Ljava/util/function/LongToIntFunction;"
        | "Ljava/util/function/LongToDoubleFunction;"
        | "Ljava/util/function/DoubleToIntFunction;"
        | "Ljava/util/function/DoubleToLongFunction;"
        | "Ljava/util/function/ObjIntConsumer;"
        | "Ljava/util/function/ObjLongConsumer;"
        | "Ljava/util/function/ObjDoubleConsumer;"
        | "Ljava/util/function/BooleanSupplier;"
        | "Ljava/util/function/IntSupplier;"
        | "Ljava/util/function/LongSupplier;"
        | "Ljava/util/function/DoubleSupplier;" => &[OBJ],
        "Ljava/util/stream/Stream$Builder;" => &["Ljava/util/function/Consumer;", OBJ],
        "Ljava/util/stream/IntStream$Builder;" => &["Ljava/util/function/IntConsumer;", OBJ],
        "Ljava/util/stream/LongStream$Builder;" => &["Ljava/util/function/LongConsumer;", OBJ],
        "Ljava/util/stream/DoubleStream$Builder;" => &["Ljava/util/function/DoubleConsumer;", OBJ],
        // ----- java.util.date/calendar
        "Ljava/util/Date;" => &[
            "Ljava/io/Serializable;",
            "Ljava/lang/Cloneable;",
            "Ljava/lang/Comparable;",
            OBJ,
        ],
        "Ljava/sql/Date;" | "Ljava/sql/Time;" | "Ljava/sql/Timestamp;" => {
            &["Ljava/util/Date;", OBJ]
        }
        // ----- java.sql interfaces (JDBC) — pure-java embedded drivers
        // (HSQLDB et al) implement these in dex; the hierarchy entries
        // make check-cast/instanceof against them well-formed.
        "Ljava/sql/Driver;" | "Ljava/sql/Connection;" | "Ljava/sql/Statement;"
        | "Ljava/sql/PreparedStatement;" | "Ljava/sql/ResultSet;" | "Ljava/sql/DriverManager;"
        | "Ljava/sql/ResultSetMetaData;" | "Ljava/sql/DatabaseMetaData;" | "Ljava/sql/CallableStatement;"
        | "Ljava/sql/Savepoint;" | "Ljava/sql/Wrapper;" => &[OBJ],
        "Ljava/util/Calendar;" => &[
            "Ljava/io/Serializable;",
            "Ljava/lang/Cloneable;",
            "Ljava/lang/Comparable;",
            OBJ,
        ],
        "Ljava/util/GregorianCalendar;" => &["Ljava/util/Calendar;", OBJ],
        "Ljava/util/TimeZone;" => &["Ljava/io/Serializable;", "Ljava/lang/Cloneable;", OBJ],
        "Ljava/util/SimpleTimeZone;" => &["Ljava/util/TimeZone;", OBJ],
        // ----- java.time
        "Ljava/time/Clock;" => &[OBJ],
        "Ljava/time/Instant;" => &["Ljava/lang/Comparable;", "Ljava/io/Serializable;", OBJ],
        "Ljava/time/chrono/ChronoZonedDateTime;" => &[OBJ],
        "Ljava/time/chrono/ChronoLocalDate;" => &[OBJ],
        "Ljava/time/LocalDate;"
        | "Ljava/time/LocalTime;"
        | "Ljava/time/LocalDateTime;"
        | "Ljava/time/OffsetDateTime;"
        | "Ljava/time/OffsetTime;"
        | "Ljava/time/Duration;"
        | "Ljava/time/Period;"
        | "Ljava/time/Year;"
        | "Ljava/time/YearMonth;"
        | "Ljava/time/MonthDay;"
        | "Ljava/time/ZoneId;"
        | "Ljava/time/ZoneOffset;"
        | "Ljava/time/zone/ZoneRules;"
        | "Ljava/time/format/DateTimeFormatter;" => &[OBJ],
        "Ljava/net/Proxy$Type;" => &[
            "Ljava/lang/Enum;",
            "Ljava/lang/Comparable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/time/ZonedDateTime;" => &[
            "Ljava/time/chrono/ChronoZonedDateTime;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/time/DayOfWeek;" | "Ljava/time/Month;" => &[
            "Ljava/lang/Enum;",
            "Ljava/lang/Comparable;",
            "Ljava/io/Serializable;",
            OBJ,
        ],
        // ----- regex
        "Ljava/util/regex/Pattern;" => &["Ljava/io/Serializable;", OBJ],
        "Ljava/util/regex/Matcher;" => &["Ljava/util/regex/MatchResult;", OBJ],
        "Ljava/util/regex/MatchResult;" => &[OBJ],
        // ----- java.text
        "Ljava/text/Format;" => &["Ljava/io/Serializable;", "Ljava/lang/Cloneable;", OBJ],
        "Ljava/text/DateFormat;" => &["Ljava/text/Format;", OBJ],
        "Ljava/text/SimpleDateFormat;" => &["Ljava/text/DateFormat;", "Ljava/text/Format;", OBJ],
        "Ljava/text/NumberFormat;" => &["Ljava/text/Format;", OBJ],
        "Ljava/text/DecimalFormat;" => &["Ljava/text/NumberFormat;", "Ljava/text/Format;", OBJ],
        "Ljava/text/MessageFormat;" => &["Ljava/text/Format;", OBJ],
        "Ljava/text/Collator;" => &["Ljava/util/Comparator;", "Ljava/lang/Cloneable;", OBJ],
        "Ljava/text/ParsePosition;" | "Ljava/text/FieldPosition;" => &[OBJ],
        // ----- java.io tree
        "Ljava/io/Closeable;" => &["Ljava/lang/AutoCloseable;", OBJ],
        "Ljava/lang/AutoCloseable;" => &[OBJ],
        "Ljava/io/Flushable;" | "Ljava/io/Readable;" => &[OBJ],
        "Ljava/io/InputStream;" => &["Ljava/io/Closeable;", OBJ],
        "Ljava/io/OutputStream;" => &["Ljava/io/Closeable;", "Ljava/io/Flushable;", OBJ],
        "Ljava/io/PipedInputStream;" => &["Ljava/io/InputStream;", "Ljava/io/Closeable;", OBJ],
        "Ljava/io/PipedOutputStream;" => &[
            "Ljava/io/OutputStream;",
            "Ljava/io/Closeable;",
            "Ljava/io/Flushable;",
            OBJ,
        ],
        "Ljava/io/PipedReader;" => &[
            "Ljava/io/Reader;",
            "Ljava/lang/Readable;",
            "Ljava/io/Closeable;",
            OBJ,
        ],
        "Ljava/io/PipedWriter;" => &[
            "Ljava/io/Writer;",
            "Ljava/lang/Appendable;",
            "Ljava/io/Closeable;",
            "Ljava/io/Flushable;",
            OBJ,
        ],
        // java exact: implements DataOutput, DataInput, Closeable.
        "Ljava/io/RandomAccessFile;" => &[
            "Ljava/io/DataOutput;",
            "Ljava/io/DataInput;",
            "Ljava/io/Closeable;",
            OBJ,
        ],
        "Ljava/io/FilterInputStream;" => &["Ljava/io/InputStream;", OBJ],
        "Ljava/util/zip/InflaterInputStream;" => {
            &["Ljava/io/FilterInputStream;", "Ljava/io/InputStream;", OBJ]
        }
        "Ljava/util/zip/ZipInputStream;" => &[
            "Ljava/util/zip/InflaterInputStream;",
            "Ljava/io/FilterInputStream;",
            "Ljava/io/InputStream;",
            OBJ,
        ],
        "Ljava/util/zip/GZIPInputStream;" => &[
            "Ljava/util/zip/InflaterInputStream;",
            "Ljava/io/FilterInputStream;",
            "Ljava/io/InputStream;",
            OBJ,
        ],
        "Ljava/io/FilterOutputStream;" => &["Ljava/io/OutputStream;", OBJ],
        "Ljava/util/zip/DeflaterOutputStream;" => {
            &["Ljava/io/FilterOutputStream;", "Ljava/io/OutputStream;", OBJ]
        }
        "Ljava/util/zip/GZIPOutputStream;" => &[
            "Ljava/util/zip/DeflaterOutputStream;",
            "Ljava/io/FilterOutputStream;",
            "Ljava/io/OutputStream;",
            OBJ,
        ],
        "Ljava/security/DigestOutputStream;" => {
            &["Ljava/io/FilterOutputStream;", "Ljava/io/OutputStream;", OBJ]
        }
        "Ljava/security/DigestInputStream;" => {
            &["Ljava/io/FilterInputStream;", "Ljava/io/InputStream;", OBJ]
        }
        "Ljavax/crypto/CipherOutputStream;" => &["Ljava/io/FilterOutputStream;", "Ljava/io/OutputStream;", OBJ],
        "Ljavax/crypto/CipherInputStream;" => &["Ljava/io/FilterInputStream;", "Ljava/io/InputStream;", OBJ],
        "Ljava/io/BufferedInputStream;" => {
            &["Ljava/io/FilterInputStream;", "Ljava/io/InputStream;", OBJ]
        }
        "Ljava/io/BufferedOutputStream;" => &[
            "Ljava/io/FilterOutputStream;",
            "Ljava/io/OutputStream;",
            OBJ,
        ],
        "Ljava/io/DataInputStream;" => &[
            "Ljava/io/FilterInputStream;",
            "Ljava/io/DataInput;",
            "Ljava/io/InputStream;",
            OBJ,
        ],
        "Ljava/io/DataOutputStream;" => &[
            "Ljava/io/FilterOutputStream;",
            "Ljava/io/DataOutput;",
            "Ljava/io/OutputStream;",
            OBJ,
        ],
        "Ljava/io/ByteArrayInputStream;" => &["Ljava/io/InputStream;", OBJ],
        "Ljava/io/ByteArrayOutputStream;" => &["Ljava/io/OutputStream;", OBJ],
        "Ljava/io/FileInputStream;" | "Ljava/io/FileDescriptor;" => &["Ljava/io/InputStream;", OBJ],
        "Ljava/io/FileOutputStream;" => &["Ljava/io/OutputStream;", OBJ],
        // java.net socket streams — Android libcore chains them through
        // the File streams; okhttp check-casts the getOutputStream()
        // result to OutputStream and the missing chain killed every
        // upgraded TLS request (cointrend, cont.5472).
        "Ljava/io/SocketInputStream;" => &["Ljava/io/FileInputStream;", "Ljava/io/InputStream;", OBJ],
        // android.icu interop — apps cast android.icu timezones to
        // java.util.TimeZone when mixing icu4j and java.util.Calendar.
        "Landroid/icu/util/TimeZone;" => &["Ljava/util/TimeZone;", OBJ],
        "Ljava/io/SocketOutputStream;" => &["Ljava/io/FileOutputStream;", "Ljava/io/OutputStream;", OBJ],
        "Ljava/io/Reader;" => &["Ljava/lang/Readable;", "Ljava/io/Closeable;", OBJ],
        "Ljava/io/Writer;" => &[
            "Ljava/lang/Appendable;",
            "Ljava/io/Closeable;",
            "Ljava/io/Flushable;",
            OBJ,
        ],
        "Ljava/io/BufferedReader;" => &["Ljava/io/Reader;", OBJ],
        "Ljava/io/BufferedWriter;" => &["Ljava/io/Writer;", OBJ],
        "Ljava/io/InputStreamReader;" => &["Ljava/io/Reader;", OBJ],
        "Ljava/io/OutputStreamWriter;" => &["Ljava/io/Writer;", OBJ],
        "Ljava/io/StringReader;" => &["Ljava/io/Reader;", OBJ],
        "Ljava/io/StringWriter;" => &["Ljava/io/Writer;", OBJ],
        "Ljava/io/StreamTokenizer;" => &[OBJ],
        "Ljava/io/CharArrayReader;" => &["Ljava/io/Reader;", OBJ],
        "Ljava/io/CharArrayWriter;" => &["Ljava/io/Writer;", OBJ],
        "Ljava/io/PrintWriter;" => &["Ljava/io/Writer;", OBJ],
        "Ljava/io/PrintStream;" => &[
            "Ljava/io/FilterOutputStream;",
            "Ljava/io/OutputStream;",
            "Ljava/lang/Appendable;",
            "Ljava/io/Closeable;",
            OBJ,
        ],
        "Ljava/io/FilterReader;" | "Ljava/io/PushbackReader;" => &["Ljava/io/Reader;", OBJ],
        "Ljava/io/PushbackInputStream;" => {
            &["Ljava/io/FilterInputStream;", "Ljava/io/InputStream;", OBJ]
        }
        "Ljava/io/File;" => &["Ljava/io/Serializable;", "Ljava/lang/Comparable;", OBJ],
        "Ljava/io/FileFilter;" | "Ljava/io/FilenameFilter;" => &[OBJ],
        // ----- java.net / nio
        "Ljava/net/URL;" | "Ljava/net/URI;" => &["Ljava/io/Serializable;", OBJ],
        "Ljava/net/URLConnection;" => &[OBJ],
        "Ljava/net/HttpURLConnection;" => &["Ljava/net/URLConnection;", OBJ],
        "Ljava/net/URLEncoder;" | "Ljava/net/URLDecoder;" => &[OBJ],
        "Ljava/net/InetAddress;"
        | "Ljava/net/ServerSocket;"
        | "Ljava/net/SocketAddress;"
        | "Ljava/net/Proxy;" => &[OBJ],
        // minidns's InetAddressUtil.ipv4From/ipv6From instanceof-check
        // the getByName result against the versioned subclasses — a
        // base-typed object fails the check and minidns's DnsClient
        // clinit drops every fallback DNS server, so the MX lookup in
        // K-9 autodiscovery cascades into a structured-concurrency
        // cancellation of all autoconfig fetchers (cont.897).
        "Ljava/net/Inet4Address;" | "Ljava/net/Inet6Address;" => {
            &["Ljava/net/InetAddress;", OBJ]
        }
        "Ljava/net/Socket;" => &["Ljava/io/Closeable;", OBJ],
        "Ljavax/net/SocketFactory;" => &[OBJ],
        "Ljavax/net/ssl/SSLSocketFactory;" => &["Ljavax/net/SocketFactory;", OBJ],
        "Ljava/net/InetSocketAddress;" => &["Ljava/net/SocketAddress;", OBJ],
        "Ljava/nio/Buffer;" => &[OBJ],
        "Ljava/nio/ByteBuffer;" => &["Ljava/nio/Buffer;", "Ljava/lang/Comparable;", OBJ],
        "Ljava/nio/MappedByteBuffer;" => &[
            "Ljava/nio/ByteBuffer;",
            "Ljava/nio/Buffer;",
            "Ljava/lang/Comparable;",
            OBJ,
        ],
        "Ljava/nio/CharBuffer;" => &[
            "Ljava/nio/Buffer;",
            "Ljava/lang/CharSequence;",
            "Ljava/lang/Appendable;",
            "Ljava/lang/Readable;",
            OBJ,
        ],
        "Ljava/nio/charset/Charset;" => &["Ljava/lang/Comparable;", OBJ],
        "Lorg/w3c/dom/Node;" | "Lorg/w3c/dom/NodeList;" => &[OBJ],
        "Lorg/w3c/dom/Document;" | "Lorg/w3c/dom/Element;" => &["Lorg/w3c/dom/Node;", OBJ],
        "Lorg/w3c/dom/Text;" => &["Lorg/w3c/dom/CharacterData;", "Lorg/w3c/dom/Node;", OBJ],
        "Lorg/w3c/dom/CharacterData;" => &["Lorg/w3c/dom/Node;", OBJ],
        "Ljava/nio/charset/StandardCharsets;"
        | "Ljava/nio/charset/CharsetEncoder;"
        | "Ljava/nio/charset/CharsetDecoder;"
        | "Ljava/nio/ByteOrder;" => &[OBJ],
        // ----- throwable tree
        "Ljava/lang/Exception;" => &[THROWABLE, "Ljava/io/Serializable;", OBJ],
        "Landroid/graphics/ImageDecoder$DecodeException;" => &[
            "Ljava/io/IOException;",
            "Ljava/lang/Exception;",
            THROWABLE,
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/lang/RuntimeException;" => &[
            "Ljava/lang/Exception;",
            THROWABLE,
            "Ljava/io/Serializable;",
            OBJ,
        ],
        "Ljava/lang/Error;" => &[THROWABLE, "Ljava/io/Serializable;", OBJ],
        // ----- android runtime throws
        "Landroid/util/AndroidRuntimeException;" => &[
            "Ljava/lang/RuntimeException;",
            "Ljava/lang/Exception;",
            THROWABLE,
            OBJ,
        ],
        "Landroid/content/ActivityNotFoundException;" => &[
            "Landroid/util/AndroidRuntimeException;",
            "Ljava/lang/RuntimeException;",
            "Ljava/lang/Exception;",
            THROWABLE,
            OBJ,
        ],
        // ----- android.os
        "Landroid/os/BaseBundle;" => &[OBJ],
        "Landroid/os/Bundle;" => &[
            "Landroid/os/BaseBundle;",
            "Landroid/os/Parcelable;",
            "Ljava/lang/Cloneable;",
            OBJ,
        ],
        "Landroid/os/PersistableBundle;" => {
            &["Landroid/os/BaseBundle;", "Landroid/os/Parcelable;", OBJ]
        }
        "Landroid/os/Parcelable;" | "Landroid/os/Parcel;" | "Landroid/os/IBinder;" => &[OBJ],
        // Nested parcelable creator interfaces: ClassLoaderCreator
        // extends Creator — compose/runtime snapshot states and custom
        // view saved-state hierarchies check-cast dex CREATOR
        // implementations to Creator through this chain.
        "Landroid/os/Parcelable$ClassLoaderCreator;" => {
            &["Landroid/os/Parcelable$Creator;", OBJ]
        }
        "Landroid/os/Parcelable$Creator;" => &[OBJ],
        "Landroid/os/Binder;" => &["Landroid/os/IBinder;", OBJ],
        "Landroid/os/Looper;"
        | "Landroid/os/Handler;"
        | "Landroid/os/Message;"
        | "Landroid/os/Messenger;"
        | "Landroid/os/MessageQueue;"
        | "Landroid/os/AsyncTask;"
        | "Landroid/os/Trace;"
        | "Landroid/os/SystemClock;"
        | "Landroid/os/Process;"
        | "Landroid/os/Build;"
        | "Landroid/os/Build$VERSION;"
        | "Landroid/os/Build$VERSION_CODES;"
        | "Landroid/os/PowerManager;"
        | "Landroid/os/Vibrator;"
        | "Landroid/os/VibrationEffect;"
        | "Landroid/os/ResultReceiver;"
        | "Landroid/os/StrictMode;"
        | "Landroid/os/DeadObjectException;"
        | "Landroid/os/Environment;"
        | "Landroid/os/Debug;"
        | "Landroid/os/BatteryManager;"
        | "Landroid/os/CancellationSignal;"
        | "Landroid/os/UserHandle;"
        | "Landroid/os/UserManager;"
        | "Landroid/os/PatternMatcher;"
        | "Landroid/os/StatFs;" => &[OBJ],
        "Landroid/os/HandlerThread;" => &["Ljava/lang/Thread;", OBJ],
        // ----- android.content tree
        "Landroid/content/Context;" => &[OBJ],
        "Landroid/content/ContextWrapper;" => &["Landroid/content/Context;", OBJ],
        "Landroid/view/ContextThemeWrapper;" => &[
            "Landroid/content/ContextWrapper;",
            "Landroid/content/Context;",
            OBJ,
        ],
        // Gesture-listener family — dex gesture handlers almost always
        // extend the framework SimpleOnGestureListener convenience class;
        // without these edges every check-cast to OnGestureListener fails
        // (just24hoursplus, feedwatcher, and the whole gesture-using
        // catalog family).
        "Landroid/view/GestureDetector$SimpleOnGestureListener;" => &[
            "Landroid/view/GestureDetector$OnGestureListener;",
            "Landroid/view/GestureDetector$OnDoubleTapListener;",
            "Landroid/view/GestureDetector$OnContextClickListener;",
            OBJ,
        ],
        "Landroid/view/GestureDetector$OnGestureListener;" => &[OBJ],
        "Landroid/view/GestureDetector$OnDoubleTapListener;" => &[OBJ],
        "Landroid/view/GestureDetector$OnContextClickListener;" => &[OBJ],
        "Landroid/view/ScaleGestureDetector$SimpleOnScaleGestureListener;" => &[
            "Landroid/view/ScaleGestureDetector$OnScaleGestureListener;",
            OBJ,
        ],
        "Landroid/view/ScaleGestureDetector$OnScaleGestureListener;" => &[OBJ],
        // ComponentCallbacks2 extends ComponentCallbacks (interface
        // inheritance) — dex classes implementing the v2 interface must
        // satisfy casts to the base interface (coil SystemCallbacks et al).
        "Landroid/content/ComponentCallbacks2;" => &[
            "Landroid/content/ComponentCallbacks;",
            OBJ,
        ],
        "Landroid/content/ComponentCallbacks;" => &[OBJ],
        "Landroid/app/Activity;" => &[
            "Landroid/view/ContextThemeWrapper;",
            "Landroid/content/ContextWrapper;",
            "Landroid/content/Context;",
            "Landroid/content/ComponentCallbacks2;",
            "Landroid/content/ComponentCallbacks;",
            OBJ,
        ],
        // AOSP: TabActivity extends Activity (deprecated since API 13 but
        // still the base of legacy tab apps) — without the edge, virtual
        // resolution of inherited framework methods (setContentView,
        // getIntent) through a dex subclass dies unresolved
        // (automation2 onCreate chain, cont.1381).
        "Landroid/app/TabActivity;" => &[
            "Landroid/app/Activity;",
            "Landroid/view/ContextThemeWrapper;",
            "Landroid/content/ContextWrapper;",
            "Landroid/content/Context;",
            OBJ,
        ],
        // AOSP: ListActivity extends Activity; PreferenceActivity extends
        // ListActivity. Both are legacy-but-shipping framework classes —
        // without the edges every inherited framework method invoked
        // through a dex subclass receiver dies unresolved, including the
        // super.onCreate chain itself (simpledecredwidget, cont.1406).
        "Landroid/app/ListActivity;" => &[
            "Landroid/app/Activity;",
            "Landroid/view/ContextThemeWrapper;",
            "Landroid/content/ContextWrapper;",
            "Landroid/content/Context;",
            "Landroid/content/ComponentCallbacks2;",
            "Landroid/content/ComponentCallbacks;",
            OBJ,
        ],
        "Landroid/preference/PreferenceActivity;" => &[
            "Landroid/app/ListActivity;",
            "Landroid/app/Activity;",
            "Landroid/view/ContextThemeWrapper;",
            "Landroid/content/ContextWrapper;",
            "Landroid/content/Context;",
            "Landroid/content/ComponentCallbacks2;",
            "Landroid/content/ComponentCallbacks;",
            OBJ,
        ],
        "Landroid/app/NativeActivity;" => &[
            "Landroid/app/Activity;",
            "Landroid/view/ContextThemeWrapper;",
            "Landroid/content/ContextWrapper;",
            "Landroid/content/Context;",
            "Landroid/content/ComponentCallbacks2;",
            "Landroid/content/ComponentCallbacks;",
            OBJ,
        ],
        // ContextImpl extends Context DIRECTLY — never ContextWrapper.
        // This is what terminates the getBaseContext unwrap loop
        // (etb.filemanager ContextUtils.getContextImpl spun forever).
        "Landroid/app/ContextImpl;" => &["Landroid/content/Context;", OBJ],
        "Landroid/app/Application;" => &[
            "Landroid/content/ContextWrapper;",
            "Landroid/content/Context;",
            "Landroid/content/ComponentCallbacks2;",
            "Landroid/content/ComponentCallbacks;",
            OBJ,
        ],
        "Landroid/app/Service;" => &[
            "Landroid/content/ContextWrapper;",
            "Landroid/content/Context;",
            "Landroid/content/ComponentCallbacks2;",
            "Landroid/content/ComponentCallbacks;",
            OBJ,
        ],
        "Landroid/app/IntentService;" => &[
            "Landroid/app/Service;",
            "Landroid/content/ContextWrapper;",
            "Landroid/content/Context;",
            "Landroid/content/ComponentCallbacks2;",
            "Landroid/content/ComponentCallbacks;",
            OBJ,
        ],
        "Landroid/app/job/JobService;" => &[
            "Landroid/app/Service;",
            "Landroid/content/ContextWrapper;",
            "Landroid/content/Context;",
            OBJ,
        ],
        "Landroid/content/Intent;" => &["Landroid/os/Parcelable;", "Ljava/lang/Cloneable;", OBJ],
        "Landroid/content/IntentFilter;" => &["Landroid/os/Parcelable;", OBJ],
        "Landroid/content/ComponentName;" => &[
            "Landroid/os/Parcelable;",
            "Ljava/lang/Cloneable;",
            "Ljava/lang/Comparable;",
            OBJ,
        ],
        "Landroid/content/BroadcastReceiver;" => &[OBJ],
        "Landroid/content/ContentResolver;"
        | "Landroid/content/ContentProvider;"
        | "Landroid/content/ClipboardManager;"
        | "Landroid/content/ClipData;"
        | "Landroid/content/DialogInterface;"
        | "Landroid/content/SharedPreferences;"
        | "Landroid/content/SharedPreferences$Editor;" => &[OBJ],
        "Landroid/content/ContentValues;" => &["Landroid/os/Parcelable;", OBJ],
        "Landroid/content/pm/PackageManager;"
        | "Landroid/content/pm/PackageInfo;"
        | "Landroid/content/pm/ApplicationInfo;"
        | "Landroid/content/pm/ActivityInfo;"
        | "Landroid/content/pm/ResolveInfo;"
        | "Landroid/content/pm/ServiceInfo;"
        | "Landroid/content/pm/ProviderInfo;"
        | "Landroid/content/pm/PermissionInfo;"
        | "Landroid/content/pm/ConfigurationInfo;"
        | "Landroid/content/pm/Signature;" => &[OBJ],
        // ----- android.app
        "Landroid/content/Loader;" => &[OBJ],
        "Landroid/content/AsyncTaskLoader;" => &["Landroid/content/Loader;", OBJ],
        "Landroid/app/ListFragment;" => &["Landroid/app/Fragment;", OBJ],
        // Legacy preference hierarchy — dex fragments extending
        // android.preference.PreferenceFragment must resolve up to
        // android.app.Fragment or every check-cast in fragment-manager
        // transactions throws (blitzmail onCreate died on exactly this).
        "Landroid/preference/PreferenceFragment;" => &["Landroid/app/Fragment;", OBJ],
        "Landroid/preference/DialogPreference;" => {
            &["Landroid/preference/Preference;", OBJ]
        }
        "Landroid/preference/Preference;" => &[OBJ],
        // Exact AOSP chain: EditText/List/MultiSelectList extend
        // DialogPreference; CheckBox/Switch extend TwoStatePreference;
        // RingtonePreference extends Preference directly.
        "Landroid/preference/TwoStatePreference;" => {
            &["Landroid/preference/Preference;", OBJ]
        }
        "Landroid/preference/CheckBoxPreference;"
        | "Landroid/preference/SwitchPreference;" => {
            &[
                "Landroid/preference/TwoStatePreference;",
                "Landroid/preference/Preference;",
                OBJ,
            ]
        }
        "Landroid/preference/EditTextPreference;"
        | "Landroid/preference/ListPreference;"
        | "Landroid/preference/MultiSelectListPreference;" => {
            &[
                "Landroid/preference/DialogPreference;",
                "Landroid/preference/Preference;",
                OBJ,
            ]
        }
        "Landroid/preference/RingtonePreference;" => {
            &["Landroid/preference/Preference;", OBJ]
        }
        "Landroid/preference/PreferenceGroup;" => {
            &["Landroid/preference/Preference;", OBJ]
        }
        "Landroid/preference/PreferenceCategory;"
        | "Landroid/preference/PreferenceScreen;" => {
            &[
                "Landroid/preference/PreferenceGroup;",
                "Landroid/preference/Preference;",
                OBJ,
            ]
        }
        "Landroid/app/Dialog;" => &[OBJ],
        "Landroid/app/AlertDialog;" => &["Landroid/app/Dialog;", OBJ],
        "Landroid/app/ProgressDialog;" => {
            &["Landroid/app/AlertDialog;", "Landroid/app/Dialog;", OBJ]
        }
        "Landroid/app/DatePickerDialog;" | "Landroid/app/TimePickerDialog;" => {
            &["Landroid/app/AlertDialog;", "Landroid/app/Dialog;", OBJ]
        }
        "Landroid/app/AlertDialog$Builder;" => &[OBJ],
        "Landroid/app/Fragment;"
        | "Landroid/app/FragmentManager;"
        | "Landroid/app/LoaderManager;"
        | "Landroid/app/PendingIntent;"
        | "Landroid/app/ActivityManager;"
        | "Landroid/app/NotificationManager;"
        | "Landroid/app/Notification;"
        | "Landroid/app/Notification$Builder;"
        | "Landroid/app/NotificationChannel;"
        | "Landroid/app/NotificationChannelGroup;"
        | "Landroid/app/AlarmManager;"
        | "Landroid/app/backup/BackupManager;"
        | "Landroid/app/KeyguardManager;"
        | "Landroid/app/LocaleManager;"
        | "Landroid/icu/util/ULocale;"
        | "Landroid/app/SearchManager;"
        | "Landroid/app/DownloadManager;"
        | "Landroid/app/UiModeManager;"
        | "Landroid/app/WallpaperManager;"
        | "Landroid/app/TaskStackBuilder;"
        | "Landroid/app/Instrumentation;"
        | "Landroid/app/ActivityOptions;"
        | "Landroid/app/PictureInPictureParams;"
        | "Landroid/app/ActivityManager$RunningAppProcessInfo;"
        | "Landroid/app/ActivityManager$MemoryInfo;"
        | "Landroid/app/role/RoleManager;" => &[OBJ],
        // ----- android.view tree
        // Real android.view.View implements Drawable.Callback (drawables
        // install views as their invalidation callback) and
        // KeyEvent.Callback. Missing these severed lawful check-casts.
        "Landroid/view/View;" => &[
            "Landroid/graphics/drawable/Drawable$Callback;",
            "Landroid/view/KeyEvent$Callback;",
            OBJ,
        ],
        "Landroid/view/ViewGroup;" => &[
            "Landroid/view/View;",
            "Landroid/view/ViewParent;",
            "Landroid/view/ViewManager;",
            OBJ,
        ],
        "Landroid/view/ViewParent;" | "Landroid/view/ViewManager;" => &[OBJ],
        // LayoutParams hierarchy — dex-side layout-param classes
        // (CoordinatorLayout$LayoutParams, LinearLayout$LayoutParams in
        // androidx/appcompat) extend MarginLayoutParams across the
        // dex/host boundary; without the host edges every widening
        // check-cast to ViewGroup$LayoutParams dies.
        "Landroid/view/ViewGroup$LayoutParams;" => &[OBJ],
        "Landroid/view/ViewGroup$MarginLayoutParams;" => &[
            "Landroid/view/ViewGroup$LayoutParams;",
            OBJ,
        ],
        "Landroid/widget/LinearLayout;" => {
            &["Landroid/view/ViewGroup;", "Landroid/view/View;", OBJ]
        }
        "Landroid/widget/FrameLayout;"
        | "Landroid/widget/RelativeLayout;"
        | "Landroid/widget/AbsoluteLayout;"
        | "Landroid/widget/GridLayout;" => {
            &["Landroid/view/ViewGroup;", "Landroid/view/View;", OBJ]
        }
        // AOSP: ViewFlipper/ViewSwitcher extend ViewAnimator, which
        // extends FrameLayout — without the chain, declared-type
        // invocations (ViewAnimator.getCurrentView) missed every
        // fan-in gate and stubbed (wave231 fitnotifications).
        "Landroid/widget/ViewAnimator;" => &[
            "Landroid/widget/FrameLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/ViewSwitcher;" | "Landroid/widget/ViewFlipper;" => &[
            "Landroid/widget/ViewAnimator;",
            "Landroid/widget/FrameLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        // AOSP: TextSwitcher/ImageSwitcher extend ViewSwitcher
        // (fitnotifications' receiver — the chain must reach ViewAnimator
        // for inherited-method resolution and gate checks).
        "Landroid/widget/TextSwitcher;" | "Landroid/widget/ImageSwitcher;" => &[
            "Landroid/widget/ViewSwitcher;",
            "Landroid/widget/ViewAnimator;",
            "Landroid/widget/FrameLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        // Edge audit batch 2 (cont.1389): ViewStub is layout-frequency
        // (lazy-inflation placeholder), the adapter interfaces/wrappers
        // matter for check-cast.
        "Landroid/widget/ViewStub;" => &["Landroid/view/View;", OBJ],
        "Landroid/widget/TwoLineListItem;" => &[
            "Landroid/widget/RelativeLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/ZoomButton;" => &[
            "Landroid/widget/ImageButton;",
            "Landroid/widget/ImageView;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/ExpandableListAdapter;" => &[OBJ],
        "Landroid/widget/WrapperListAdapter;" => &["Landroid/widget/ListAdapter;", OBJ],
        "Landroid/widget/HeaderViewListAdapter;" => &[
            "Landroid/widget/WrapperListAdapter;",
            "Landroid/widget/ListAdapter;",
            "Landroid/widget/Filterable;",
            OBJ,
        ],
        "Landroid/widget/BaseExpandableListAdapter;" => &[
            "Landroid/widget/ExpandableListAdapter;",
            "Landroid/widget/HeterogeneousExpandableList;",
            OBJ,
        ],
        "Landroid/widget/SimpleExpandableListAdapter;" => &[
            "Landroid/widget/BaseExpandableListAdapter;",
            "Landroid/widget/ExpandableListAdapter;",
            OBJ,
        ],
        // AOSP: TableLayout extends LinearLayout (always vertical),
        // TableRow extends LinearLayout (always horizontal).
        "Landroid/widget/TableLayout;" | "Landroid/widget/TableRow;" => &[
            "Landroid/widget/LinearLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/ScrollView;" | "Landroid/widget/HorizontalScrollView;" => &[
            "Landroid/widget/FrameLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/TextView;" => &["Landroid/view/View;", OBJ],
        "Landroid/widget/Button;" | "Landroid/widget/EditText;" => {
            &["Landroid/widget/TextView;", "Landroid/view/View;", OBJ]
        }
        "Landroid/widget/ImageView;" => &["Landroid/view/View;", OBJ],
        "Landroid/widget/ImageButton;" => {
            &["Landroid/widget/ImageView;", "Landroid/view/View;", OBJ]
        }
        "Landroid/widget/Checkable;" => &[OBJ],
        "Landroid/widget/CheckBox;" | "Landroid/widget/RadioButton;" => &[
            "Landroid/widget/CompoundButton;",
            "Landroid/widget/Checkable;",
            "Landroid/widget/Button;",
            "Landroid/widget/TextView;",
            "Landroid/view/View;",
            OBJ,
        ],
        // CompoundButton implements Checkable in AOSP — the cast surface
        // every appcompat checkbox/radio relies on (hauk crashed on
        // check-cast AppCompatCheckBox -> Checkable without this edge).
        "Landroid/widget/CompoundButton;" => &[
            "Landroid/widget/Checkable;",
            "Landroid/widget/Button;",
            "Landroid/widget/TextView;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/Switch;" => &[
            "Landroid/widget/CompoundButton;",
            "Landroid/widget/Checkable;",
            "Landroid/widget/Button;",
            "Landroid/widget/TextView;",
            "Landroid/view/View;",
            OBJ,
        ],
        // AOSP: ToggleButton extends CompoundButton; StackView extends
        // AdapterViewAnimator; androidx NestedScrollView extends
        // FrameLayout — systematic edge audit after the ViewAnimator
        // family whack-a-mole (cont.1389).
        "Landroid/widget/ToggleButton;" => &[
            "Landroid/widget/CompoundButton;",
            "Landroid/widget/Checkable;",
            "Landroid/widget/Button;",
            "Landroid/widget/TextView;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/StackView;" => &[
            "Landroid/widget/AdapterViewAnimator;",
            "Landroid/widget/AdapterView;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroidx/core/widget/NestedScrollView;" => &[
            "Landroid/widget/FrameLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/ProgressBar;" => &["Landroid/view/View;", OBJ],
        "Landroid/widget/RadioGroup;" => &[
            "Landroid/widget/LinearLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/SeekBar;" | "Landroid/widget/RatingBar;" => {
            &["Landroid/widget/ProgressBar;", "Landroid/view/View;", OBJ]
        }
        "Landroid/widget/AbsListView;" => &[
            "Landroid/widget/AdapterView;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/ListView;" | "Landroid/widget/GridView;" => &[
            "Landroid/widget/AbsListView;",
            "Landroid/widget/AdapterView;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/AdapterView;" => &["Landroid/view/ViewGroup;", "Landroid/view/View;", OBJ],
        "Landroid/widget/Spinner;" | "Landroid/widget/AbsSpinner;" => &[
            "Landroid/widget/AdapterView;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/Gallery;" => &[
            "Landroid/widget/AbsSpinner;",
            "Landroid/widget/AdapterView;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        // Interface inheritance: ListAdapter/SpinnerAdapter extend Adapter —
        // the transitive host walk consults these entries when a dex class
        // reaches the interface through BaseAdapter, so omitting the parent
        // interface makes a lawful `check-cast .. -> Adapter` fail (daap).
        "Landroid/widget/Adapter;" => &[OBJ],
        "Landroid/widget/ListAdapter;" => &["Landroid/widget/Adapter;", OBJ],
        "Landroid/widget/SpinnerAdapter;" => &["Landroid/widget/Adapter;", OBJ],
        "Landroid/widget/BaseAdapter;" => &[
            "Landroid/widget/ListAdapter;",
            "Landroid/widget/SpinnerAdapter;",
            "Landroid/widget/Adapter;",
            OBJ,
        ],
        "Landroid/widget/ArrayAdapter;" => &["Landroid/widget/BaseAdapter;", OBJ],
        "Landroid/widget/CursorAdapter;" => &["Landroid/widget/BaseAdapter;", OBJ],
        "Landroid/widget/ResourceCursorAdapter;" => &["Landroid/widget/CursorAdapter;", OBJ],
        "Landroid/widget/SimpleCursorAdapter;" => &["Landroid/widget/ResourceCursorAdapter;", OBJ],
        // TextClock/Chronometer/DigitalClock are TextViews — guest
        // widgets (MyTextClock) extend them and must check-cast to View.
        "Landroid/widget/TextClock;"
        | "Landroid/widget/Chronometer;"
        | "Landroid/widget/DigitalClock;" => {
            &["Landroid/widget/TextView;", "Landroid/view/View;", OBJ]
        }
        "Landroid/widget/Space;" => &["Landroid/view/View;", OBJ],
        "Landroid/widget/VideoView;" => &["Landroid/view/SurfaceView;", "Landroid/view/View;", OBJ],
        "Landroid/widget/Toast;" => &[OBJ],
        "Landroid/view/ViewStub;" | "Landroid/view/SurfaceView;" | "Landroid/view/TextureView;" => {
            &["Landroid/view/View;", OBJ]
        }
        "Landroid/webkit/WebView;" => &[
            "Landroid/widget/AbsoluteLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/view/Window;"
        | "Landroid/view/WindowManager;"
        | "Landroid/view/WindowManager$LayoutParams;"
        | "Landroid/view/Display;"
        | "Landroid/view/Gravity;"
        | "Landroid/view/Menu;"
        | "Landroid/view/MenuItem;"
        | "Landroid/view/SubMenu;"
        | "Landroid/view/ContextMenu;"
        | "Landroid/view/MenuInflater;"
        | "Landroid/view/LayoutInflater;"
        | "Landroid/view/ViewTreeObserver;"
        | "Landroid/view/GestureDetector;"
        | "Landroid/view/ScaleGestureDetector;"
        | "Landroid/view/ViewConfiguration;"
        | "Landroid/view/VelocityTracker;"
        | "Landroid/view/InflateException;"
        | "Landroid/view/Surface;"
        | "Landroid/view/SurfaceHolder;"
        | "Landroid/view/Choreographer;"
        | "Landroid/view/View$OnClickListener;"
        | "Landroid/view/View$OnTouchListener;"
        | "Landroid/view/View$OnLongClickListener;"
        | "Landroid/view/animation/Animation;"
        | "Landroid/view/animation/AnimationUtils;"
        | "Landroid/view/animation/Interpolator;"
        | "Landroid/view/animation/BaseInterpolator;"
        | "Landroid/view/animation/LinearInterpolator;"
        | "Landroid/view/animation/AccelerateInterpolator;"
        | "Landroid/view/animation/DecelerateInterpolator;"
        | "Landroid/view/animation/OvershootInterpolator;"
        | "Landroid/view/animation/PathInterpolator;"
        | "Landroid/view/ViewPropertyAnimator;" => &[OBJ],
        // Real animation hierarchy — arrays are covariant in Java, so
        // check-cast ObjectAnimator[] -> Animator[] is legal and support
        // FAB elevation changes rely on it; lumping these into OBJ made
        // every FloatingActionButton throw ClassCastException on init.
        "Landroid/animation/ObjectAnimator;" => {
            &["Landroid/animation/ValueAnimator;", "Landroid/animation/Animator;", OBJ]
        }
        "Landroid/animation/ValueAnimator;" => &["Landroid/animation/Animator;", OBJ],
        "Landroid/animation/AnimatorSet;" => &["Landroid/animation/Animator;", OBJ],
        "Landroid/animation/Animator;" => &["Ljava/lang/Cloneable;", OBJ],
        // Animator listener interfaces — anonymous dex implementors
        // (speedometer/gauge libraries are the canonical case) check-cast
        // to these; the edges must exist or every cast fails.
        "Landroid/animation/Animator$AnimatorListener;" => &[OBJ],
        "Landroid/animation/Animator$AnimatorPauseListener;" => &[OBJ],
        "Landroid/animation/ValueAnimator$AnimatorUpdateListener;" => &[OBJ],
        "Landroid/animation/TimeAnimator$TimeListener;" => &[OBJ],
        "Landroid/animation/TypeEvaluator;" => &[OBJ],
        "Landroid/animation/Animator$AnimatorCaller;" => &[OBJ],
        "Landroid/animation/ArgbEvaluator;"
        | "Landroid/animation/TimeInterpolator;" => &[OBJ],
        // The adapter implements both listener interfaces — anonymous dex
        // subclasses (speedviewlib's gauge listener is canonical) must
        // check-cast to either through the host walk.
        "Landroid/animation/AnimatorListenerAdapter;" => &[
            "Landroid/animation/Animator$AnimatorListener;",
            "Landroid/animation/Animator$AnimatorPauseListener;",
            OBJ,
        ],
        "Landroid/view/MotionEvent;" | "Landroid/view/KeyEvent;" => {
            &["Landroid/view/InputEvent;", OBJ]
        }
        "Landroid/view/InputEvent;" => &[OBJ],
        // ----- android.widget remaining
        "Landroid/widget/AutoCompleteTextView;" => &[
            "Landroid/widget/EditText;",
            "Landroid/widget/TextView;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/MultiAutoCompleteTextView;" => &[
            "Landroid/widget/AutoCompleteTextView;",
            "Landroid/widget/EditText;",
            "Landroid/widget/TextView;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/NumberPicker;" => &[
            "Landroid/widget/LinearLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/DatePicker;" | "Landroid/widget/TimePicker;" => &[
            "Landroid/widget/LinearLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        // AOSP: TabHost extends FrameLayout, TabWidget extends LinearLayout
        // (horizontal). Typing them as bare Object descendants collapsed
        // every tab child onto the same position — the host materializer
        // uses the ancestry chain to pick stacking vs. overlay layout.
        "Landroid/widget/TabHost;" => &[
            "Landroid/widget/FrameLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/TabWidget;" => &[
            "Landroid/widget/LinearLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/ExpandableListView;" => &[
            "Landroid/widget/ListView;",
            "Landroid/widget/AbsListView;",
            "Landroid/widget/AdapterView;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/SearchView;" => &[
            "Landroid/widget/LinearLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/PopupWindow;"
        | "Landroid/widget/PopupMenu;"
        | "Landroid/widget/Scroller;"
        | "Landroid/widget/OverScroller;"
        | "Landroid/widget/EdgeEffect;"
        | "Landroid/widget/Filter;"
        | "Landroid/widget/Filterable;" => &[OBJ],
        // Real widget/adapter hierarchies — lumping these into the OBJ
        // catch-all severs lawful check-casts (daap's ServerAdapter extends
        // SimpleAdapter and must reach android.widget.Adapter through
        // BaseAdapter; the view widgets must reach View).
        "Landroid/widget/SimpleAdapter;" => &["Landroid/widget/BaseAdapter;", OBJ],
        "Landroid/widget/CheckedTextView;" => {
            &["Landroid/widget/TextView;", "Landroid/view/View;", OBJ]
        }
        "Landroid/widget/CalendarView;" => &[
            "Landroid/widget/FrameLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/AnalogClock;" => &["Landroid/view/View;", OBJ],
        "Landroid/widget/QuickContactBadge;" => {
            &["Landroid/widget/ImageView;", "Landroid/view/View;", OBJ]
        }
        "Landroid/widget/ZoomControls;" => &[
            "Landroid/widget/LinearLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroid/widget/AdapterViewFlipper;" => &[
            "Landroid/widget/AdapterViewAnimator;",
            "Landroid/widget/AdapterView;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        // ----- android.util
        "Landroid/util/Log;"
        | "Landroid/util/Pair;"
        | "Landroid/util/AttributeSet;"
        | "Landroid/util/Xml;"
        | "Landroid/util/Base64;"
        | "Landroid/util/TypedValue;"
        | "Landroid/util/LruCache;"
        | "Landroid/util/Patterns;"
        | "Landroid/util/JsonToken;"
        | "Landroid/util/JsonReader;"
        | "Landroid/util/JsonWriter;"
        | "Landroid/util/MalformedJsonException;"
        | "Landroid/util/Size;"
        | "Landroid/util/SizeF;"
        | "Landroid/util/Rational;"
        | "Landroid/util/Range;"
        | "Landroid/util/LogPrinter;" => &[OBJ],
        "Landroid/util/ArraySet;" => &[
            "Ljava/util/Set;",
            "Ljava/util/Collection;",
            "Ljava/lang/Iterable;",
            OBJ,
        ],
        "Landroid/util/ArrayMap;" => &["Ljava/util/Map;", OBJ],
        "Landroid/util/DisplayMetrics;" => &["Landroid/os/Parcelable;", OBJ],
        // ----- android.text
        "Landroid/text/TextUtils;"
        | "Landroid/text/SpannableStringInternal;"
        | "Landroid/text/TextWatcher;"
        | "Landroid/text/InputFilter;"
        | "Landroid/text/Html;"
        | "Landroid/text/Selection;"
        | "Landroid/text/method/TransformationMethod;"
        | "Landroid/text/GetChars;"
        | "Landroid/text/NoCopySpan;" => &[OBJ],
        // StaticLayout extends Layout — text-measurement code casts
        // between them constantly (getLayout() returns Layout typed
        // references to StaticLayout instances).
        // InputFilter implementations — array covariance casts like
        // LengthFilter[] -> InputFilter[] (cliphistory onCreate death)
        // resolve through this chain.
        "Landroid/text/InputFilter$LengthFilter;" => &["Landroid/text/InputFilter;", OBJ],
        "Landroid/text/InputFilter$AllCaps;" => &["Landroid/text/InputFilter;", OBJ],
        "Landroid/text/StaticLayout;" => &["Landroid/text/Layout;", OBJ],
        "Landroid/text/Layout;" => &[OBJ],
        "Landroid/text/Spanned;" => &["Ljava/lang/CharSequence;", OBJ],
        "Landroid/text/Spannable;" => &["Landroid/text/Spanned;", "Ljava/lang/CharSequence;", OBJ],
        "Landroid/text/Editable;" => &[
            "Landroid/text/Spannable;",
            "Landroid/text/Spanned;",
            "Ljava/lang/CharSequence;",
            "Ljava/lang/Appendable;",
            OBJ,
        ],
        "Landroid/text/SpannableString;" => &[
            "Landroid/text/SpannableStringInternal;",
            "Landroid/text/Spannable;",
            "Landroid/text/Spanned;",
            "Ljava/lang/CharSequence;",
            OBJ,
        ],
        "Landroid/text/SpannedString;" => {
            &["Landroid/text/Spanned;", "Ljava/lang/CharSequence;", OBJ]
        }
        "Landroid/text/SpannableStringBuilder;" => &[
            "Landroid/text/SpannableStringInternal;",
            "Landroid/text/Editable;",
            "Landroid/text/Spannable;",
            "Ljava/lang/CharSequence;",
            "Ljava/lang/Appendable;",
            OBJ,
        ],
        // ----- android.graphics
        // TextPaint is the framework class compose text layout extends
        // (obfuscated dex subclasses check-cast to Paint) — without the
        // link every compose text measure dies ClassCastException.
        "Landroid/text/TextPaint;" => &["Landroid/graphics/Paint;", OBJ],
        // Real-Android chains for framework classes dex code commonly
        // subclasses and then casts to a framework grandparent — same
        // family as the TextPaint break (cont.10543l): without these the
        // host-side chain walk dead-ends at the first framework boundary.
        "Landroid/text/style/CharacterStyle;" => &[OBJ],
        "Landroid/text/style/ClickableSpan;" => &["Landroid/text/style/CharacterStyle;", OBJ],
        "Landroid/text/style/ReplacementSpan;" => &["Landroid/text/style/CharacterStyle;", OBJ],
        "Landroid/text/style/MetricAffectingSpan;" => &["Landroid/text/style/CharacterStyle;", OBJ],
        "Landroid/util/Property;" => &[OBJ],
        "Landroid/view/ViewOutlineProvider;" => &[OBJ],
        "Landroid/view/View$BaseSavedState;" => &["Landroid/view/AbsSavedState;", "Landroid/os/Parcelable;", OBJ],
        "Landroid/view/AbsSavedState;" => &["Landroid/os/Parcelable;", OBJ],
        "Landroid/view/inputmethod/InputConnectionWrapper;" => &["Landroid/view/inputmethod/InputConnection;", OBJ],
        "Landroid/view/inputmethod/InputConnection;" => &[OBJ],
        "Landroid/view/View$AccessibilityDelegate;" => &[OBJ],
        "Landroid/view/accessibility/AccessibilityNodeProvider;" => &[OBJ],
        "Landroid/app/AppComponentFactory;" => &[OBJ],
        "Landroid/graphics/drawable/Drawable$ConstantState;" => &[OBJ],
        "Landroid/widget/LinearLayout$LayoutParams;" => &["Landroid/view/ViewGroup$MarginLayoutParams;", "Landroid/view/ViewGroup$LayoutParams;", OBJ],
        "Landroid/transition/Transition$EpicenterCallback;" => &[OBJ],
        "Landroid/view/ActionMode;" => &[OBJ],
        "Landroid/view/animation/AnimationSet;" => &["Landroid/view/animation/Animation;", OBJ],
        "Landroid/graphics/RenderNode;" => &[OBJ],
        "Landroid/graphics/RecordingCanvas;" => &["Landroid/graphics/Canvas;", OBJ],
        "Landroid/graphics/Paint;"
        | "Landroid/graphics/Canvas;"
        | "Landroid/graphics/Bitmap;"
        | "Landroid/graphics/BitmapFactory;"
        | "Landroid/graphics/Bitmap$Config;"
        | "Landroid/graphics/Color;"
        | "Landroid/graphics/ColorFilter;"
        | "Landroid/graphics/PorterDuff;"
        | "Landroid/graphics/PorterDuff$Mode;"
        | "Landroid/graphics/Xfermode;"
        | "Landroid/graphics/PorterDuffXfermode;"
        | "Landroid/graphics/Matrix;"
        | "Landroid/graphics/Path;"
        | "Landroid/graphics/Region;"
        | "Landroid/graphics/Shader;"
        | "Landroid/graphics/LinearGradient;"
        | "Landroid/graphics/RadialGradient;"
        | "Landroid/graphics/SweepGradient;"
        | "Landroid/graphics/BitmapShader;"
        | "Landroid/graphics/Typeface;"
        | "Landroid/graphics/Point;"
        | "Landroid/graphics/PointF;"
        | "Landroid/graphics/Rect;"
        | "Landroid/graphics/RectF;"
        | "Landroid/graphics/Camera;"
        | "Landroid/graphics/NinePatch;"
        | "Landroid/graphics/Picture;"
        | "Landroid/graphics/ImageDecoder;"
        | "Landroid/graphics/ImageDecoder$Source;"
        | "Landroid/graphics/Movie;"
        | "Landroid/graphics/PathMeasure;"
        | "Landroid/graphics/BlurMaskFilter;"
        | "Landroid/graphics/Paint$Style;"
        | "Landroid/graphics/Paint$Align;"
        | "Landroid/graphics/Paint$Cap;"
        | "Landroid/graphics/Paint$Join;"
        | "Landroid/graphics/Paint$FontMetrics;"
        | "Landroid/graphics/drawable/Drawable;"
        | "Landroid/graphics/drawable/Drawable$Callback;"
        | "Landroid/graphics/drawable/PaintDrawable;" => &[OBJ],
        "Landroid/graphics/drawable/shapes/OvalShape;" => {
            &["Landroid/graphics/drawable/shapes/RectShape;", "Landroid/graphics/drawable/shapes/Shape;", OBJ]
        }
        "Landroid/graphics/drawable/shapes/RoundRectShape;" => {
            &["Landroid/graphics/drawable/shapes/RectShape;", "Landroid/graphics/drawable/shapes/Shape;", OBJ]
        }
        "Landroid/graphics/drawable/shapes/RectShape;" => {
            &["Landroid/graphics/drawable/shapes/Shape;", OBJ]
        }
        "Landroid/graphics/drawable/shapes/Shape;" => &[OBJ],
        "Landroid/graphics/drawable/VectorDrawable;"
        | "Landroid/graphics/drawable/AnimatedVectorDrawable;"
        | "Landroid/graphics/drawable/ColorDrawable;" => {
            &["Landroid/graphics/drawable/Drawable;", OBJ]
        }
        "Landroid/graphics/drawable/BitmapDrawable;" => {
            &["Landroid/graphics/drawable/Drawable;", OBJ]
        }
        "Landroid/graphics/drawable/GradientDrawable;" => {
            &["Landroid/graphics/drawable/Drawable;", OBJ]
        }
        "Landroid/graphics/drawable/ShapeDrawable;" => {
            &["Landroid/graphics/drawable/Drawable;", OBJ]
        }
        "Landroid/graphics/drawable/DrawableContainer;" => {
            &["Landroid/graphics/drawable/Drawable;", OBJ]
        }
        "Landroid/graphics/drawable/StateListDrawable;"
        | "Landroid/graphics/drawable/LevelListDrawable;"
        | "Landroid/graphics/drawable/LayerDrawable;"
        | "Landroid/graphics/drawable/AnimationDrawable;" => &[
            "Landroid/graphics/drawable/DrawableContainer;",
            "Landroid/graphics/drawable/Drawable;",
            OBJ,
        ],
        "Landroid/graphics/drawable/ClipDrawable;"
        | "Landroid/graphics/drawable/DrawableWrapper;"
        | "Landroid/graphics/drawable/InsetDrawable;"
        | "Landroid/graphics/drawable/RotateDrawable;"
        | "Landroid/graphics/drawable/ScaleDrawable;"
        | "Landroid/graphics/drawable/NinePatchDrawable;" => {
            &["Landroid/graphics/drawable/Drawable;", OBJ]
        }
        // Really `LayerDrawable` — ripple content layers are addressed
        // with `findDrawableByLayerId`, a LayerDrawable method.
        "Landroid/graphics/drawable/RippleDrawable;" => &[
            "Landroid/graphics/drawable/LayerDrawable;",
            "Landroid/graphics/drawable/DrawableContainer;",
            "Landroid/graphics/drawable/Drawable;",
            OBJ,
        ],
        // ----- android.content.res
        "Landroid/content/res/Resources;"
        | "Landroid/content/res/AssetManager;"
        | "Landroid/content/res/Configuration;"
        | "Landroid/content/res/TypedArray;"
        | "Landroid/content/res/Resources$Theme;"
        | "Landroid/content/res/ColorStateList;"
        | "Landroid/content/res/AssetFileDescriptor;" => &[OBJ],
        "Landroid/content/res/XmlResourceParser;" => &[
            "Lorg/xmlpull/v1/XmlPullParser;",
            "Landroid/util/AttributeSet;",
            "Ljava/lang/AutoCloseable;",
            "Ljava/io/Closeable;",
            OBJ,
        ],
        // AOSP: NotFoundException extends RuntimeException.
        "Landroid/content/res/Resources$NotFoundException;" => &[
            "Ljava/lang/RuntimeException;",
            "Ljava/lang/Exception;",
            THROWABLE,
            OBJ,
        ],
        // ----- android.net
        "Landroid/net/Uri;" => &["Landroid/os/Parcelable;", "Ljava/lang/Comparable;", OBJ],
        "Landroid/net/Uri$Builder;" => &[OBJ],
        "Landroid/net/LinkProperties;" | "Landroid/net/LinkAddress;" | "Landroid/net/RouteInfo;" => {
            &["Landroid/os/Parcelable;", OBJ]
        }
        "Landroid/net/ConnectivityManager;"
        | "Landroid/net/NetworkInfo;"
        | "Landroid/net/Network;"
        | "Landroid/net/NetworkCapabilities;"
        | "Landroid/net/NetworkRequest;"
        | "Landroid/net/Proxy;"
        | "Landroid/net/wifi/WifiManager;"
        | "Landroid/net/wifi/WifiInfo;"
        | "Landroid/net/LocalSocket;" => &[OBJ],
        // ----- android.media / hardware
        "Landroid/media/MediaPlayer;"
        | "Landroid/media/MediaRecorder;"
        | "Landroid/media/MediaCodec;"
        | "Landroid/media/MediaCodec$BufferInfo;"
        | "Landroid/media/MediaCodec$Callback;"
        | "Landroid/media/MediaCodec$CryptoInfo;"
        | "Landroid/media/MediaCodecList;"
        | "Landroid/media/MediaCodecInfo;"
        | "Landroid/media/MediaCodecInfo$CodecCapabilities;"
        | "Landroid/media/MediaCodecInfo$AudioCapabilities;"
        | "Landroid/media/MediaCodecInfo$VideoCapabilities;"
        | "Landroid/media/MediaCodecInfo$CodecProfileLevel;"
        | "Landroid/media/MediaFormat;"
        | "Landroid/media/AudioManager;"
        | "Landroid/media/SoundPool;"
        | "Landroid/media/ToneGenerator;"
        | "Landroid/media/MediaMetadataRetriever;"
        | "Landroid/media/AudioTrack;"
        | "Landroid/media/AudioTrack$Builder;"
        | "Landroid/media/AudioFormat;"
        | "Landroid/media/AudioFormat$Builder;"
        | "Landroid/media/AudioAttributes;"
        | "Landroid/media/AudioAttributes$Builder;"
        | "Landroid/media/AudioFocusRequest;"
        | "Landroid/media/AudioFocusRequest$Builder;"
        | "Landroid/media/session/PlaybackState;"
        | "Landroid/media/session/PlaybackState$Builder;"
        | "Landroid/media/session/PlaybackState$CustomAction;"
        | "Landroid/media/session/PlaybackState$CustomAction$Builder;"
        | "Landroid/media/AudioRecord;"
        | "Landroid/media/AudioRecord$Builder;"
        | "Landroid/media/Image;"
        | "Landroid/hardware/Camera;"
        | "Landroid/hardware/camera2/CameraManager;"
        | "Landroid/hardware/Sensor;"
        | "Landroid/hardware/SensorManager;"
        | "Landroid/hardware/SensorEvent;"
        | "Landroid/hardware/display/DisplayManager;"
        | "Landroid/bluetooth/BluetoothAdapter;"
        | "Landroid/bluetooth/BluetoothDevice;"
        | "Landroid/bluetooth/BluetoothSocket;"
        | "Landroid/location/Location;"
        | "Landroid/location/Address;"
        | "Landroid/location/LocationManager;"
        | "Landroid/location/LocationListener;"
        | "Landroid/telephony/TelephonyManager;"
        | "Landroid/nfc/NfcAdapter;" => &[OBJ],
        // ----- android.database / provider
        // Cursor is a Closeable interface; CursorWrapper/AbstractCursor
        // implement it and MatrixCursor extends AbstractCursor. These
        // edges matter to dex subclasses (FoxyDroid's ObservableCursor):
        // Loader results are check-cast back to the Cursor interface
        // before RecyclerView binding can consume them.
        "Landroid/database/Cursor;" => {
            &["Ljava/io/Closeable;", "Ljava/lang/AutoCloseable;", OBJ]
        }
        "Landroid/database/CursorWrapper;" | "Landroid/database/AbstractCursor;" => &[
            OBJ,
            "Landroid/database/Cursor;",
            "Ljava/io/Closeable;",
            "Ljava/lang/AutoCloseable;",
        ],
        "Landroid/database/MatrixCursor;" => &[
            "Landroid/database/AbstractCursor;",
            OBJ,
            "Landroid/database/Cursor;",
            "Ljava/io/Closeable;",
            "Ljava/lang/AutoCloseable;",
        ],
        // SQLiteClosable implements Closeable; SQLiteDatabase extends it,
        // while SQLiteOpenHelper itself is merely Closeable.
        "Landroid/database/sqlite/SQLiteDatabase;" => &[
            "Landroid/database/sqlite/SQLiteClosable;",
            "Ljava/io/Closeable;",
            "Ljava/lang/AutoCloseable;",
            OBJ,
        ],
        "Landroid/database/sqlite/SQLiteOpenHelper;" => {
            &["Ljava/io/Closeable;", "Ljava/lang/AutoCloseable;", OBJ]
        }
        // Real hierarchy: SQLiteQuery/SQLiteStatement extend SQLiteProgram
        // extends SQLiteClosable — Room's cursor factory check-casts the
        // query it receives to SQLiteProgram, which a flat hierarchy
        // rejects.
        "Landroid/database/sqlite/SQLiteQuery;"
        | "Landroid/database/sqlite/SQLiteStatement;" => &[
            "Landroid/database/sqlite/SQLiteProgram;",
            "Landroid/database/sqlite/SQLiteClosable;",
            "Ljava/io/Closeable;",
            "Ljava/lang/AutoCloseable;",
            OBJ,
        ],
        "Landroid/database/sqlite/SQLiteProgram;" => &[
            "Landroid/database/sqlite/SQLiteClosable;",
            "Ljava/io/Closeable;",
            "Ljava/lang/AutoCloseable;",
            OBJ,
        ],
        "Landroid/database/sqlite/SQLiteClosable;" => {
            &["Ljava/io/Closeable;", "Ljava/lang/AutoCloseable;", OBJ]
        }
        "Landroid/database/DatabaseUtils;"
        | "Landroid/database/ContentObserver;"
        | "Landroid/database/DataSetObserver;"
        | "Landroid/database/sqlite/SQLiteQueryBuilder;"
        | "Landroid/database/CursorIndexOutOfBoundsException;" => &[OBJ],
        // android.database exceptions — SQLite*Exception extends
        // SQLException extends RuntimeException (AOSP).
        "Landroid/database/SQLException;" => &[
            "Ljava/lang/RuntimeException;",
            "Ljava/lang/Exception;",
            THROWABLE,
            OBJ,
        ],
        "Landroid/database/sqlite/SQLiteException;"
        | "Landroid/database/StaleDataException;"
        | "Landroid/database/CursorWindowAllocationException;" => &[
            "Landroid/database/SQLException;",
            "Ljava/lang/RuntimeException;",
            "Ljava/lang/Exception;",
            THROWABLE,
            OBJ,
        ],
        // Every SQLite*Exception subclass extends SQLiteException in
        // AOSP — flattening the whole family onto SQLException skipped
        // the intermediate type, so `catch (SQLiteException)` never
        // matched a CantOpen/Constraint/… throw even though the direct
        // SQLException catch did (droidshows' first-boot database probe
        // chain escaped exactly this way).
        "Landroid/database/sqlite/SQLiteDatabaseCorruptException;"
        | "Landroid/database/sqlite/SQLiteConstraintException;"
        | "Landroid/database/sqlite/SQLiteDiskIOException;"
        | "Landroid/database/sqlite/SQLiteFullException;"
        | "Landroid/database/sqlite/SQLiteReadOnlyDatabaseException;"
        | "Landroid/database/sqlite/SQLiteTableLockedException;"
        | "Landroid/database/sqlite/SQLiteDatabaseLockedException;"
        | "Landroid/database/sqlite/SQLiteAbortException;"
        | "Landroid/database/sqlite/SQLiteAccessPermException;"
        | "Landroid/database/sqlite/SQLiteBindOrColumnIndexOutOfRangeException;"
        | "Landroid/database/sqlite/SQLiteBlobTooBigException;"
        | "Landroid/database/sqlite/SQLiteCantOpenDatabaseException;"
        | "Landroid/database/sqlite/SQLiteDoneException;"
        | "Landroid/database/sqlite/SQLiteMisuseException;"
        | "Landroid/database/sqlite/SQLiteOutOfMemoryException;" => &[
            "Landroid/database/sqlite/SQLiteException;",
            "Landroid/database/SQLException;",
            "Ljava/lang/RuntimeException;",
            "Ljava/lang/Exception;",
            THROWABLE,
            OBJ,
        ],
        "Landroid/provider/Settings;"
        | "Landroid/provider/Settings$System;"
        | "Landroid/provider/Settings$Secure;"
        | "Landroid/provider/Settings$Global;"
        | "Landroid/provider/MediaStore;"
        | "Landroid/provider/ContactsContract;"
        | "Landroid/provider/CalendarContract;"
        | "Landroid/provider/DocumentsContract;"
        | "Landroid/provider/OpenableColumns;"
        | "Landroid/provider/Browser;" => &[OBJ],
        // ----- android.webkit / opengl / renderscript
        "Landroid/webkit/WebSettings;"
        | "Landroid/webkit/WebViewClient;"
        | "Landroid/webkit/WebChromeClient;"
        | "Landroid/webkit/CookieManager;"
        | "Landroid/webkit/JavascriptInterface;"
        | "Landroid/webkit/WebResourceRequest;"
        | "Landroid/webkit/WebResourceError;"
        | "Landroid/webkit/WebResourceResponse;"
        | "Landroid/webkit/MimeTypeMap;"
        | "Landroid/webkit/URLUtil;"
        | "Landroid/webkit/ValueCallback;"
        | "Landroid/opengl/Matrix;"
        | "Landroid/opengl/GLUtils;"
        | "Landroid/opengl/EGL14;"
        | "Landroid/opengl/GLES20;"
        | "Landroid/opengl/GLES30;" => &[OBJ],
        "Landroid/opengl/GLSurfaceView;" => {
            &["Landroid/view/SurfaceView;", "Landroid/view/View;", OBJ]
        }
        // ----- androidx (treated as host-model classes too)
        "Landroidx/appcompat/app/AppCompatActivity;" => &[
            "Landroidx/fragment/app/FragmentActivity;",
            "Landroidx/activity/ComponentActivity;",
            "Landroid/app/Activity;",
            "Landroid/view/ContextThemeWrapper;",
            "Landroid/content/ContextWrapper;",
            "Landroid/content/Context;",
            OBJ,
        ],
        "Landroidx/fragment/app/FragmentActivity;" => &[
            "Landroidx/activity/ComponentActivity;",
            "Landroid/app/Activity;",
            OBJ,
        ],
        "Landroidx/activity/ComponentActivity;" => &["Landroid/app/Activity;", OBJ],
        "Landroidx/recyclerview/widget/RecyclerView;" => {
            &["Landroid/view/ViewGroup;", "Landroid/view/View;", OBJ]
        }
        // AOSP androidx: FragmentContainerView extends FrameLayout. The
        // chain matters beyond dex resolution: default-LP generation and
        // measure-spec decisions key on FrameLayout inheritance, and the
        // dex superclass walk is unavailable for host-only constructions.
        "Landroidx/fragment/app/FragmentContainerView;" => &[
            "Landroid/widget/FrameLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroidx/appcompat/widget/ButtonBarLayout;" => &[
            "Landroid/widget/LinearLayout;",
            "Landroid/view/ViewGroup;",
            "Landroid/view/View;",
            OBJ,
        ],
        "Landroidx/viewpager/widget/ViewPager;" => {
            &["Landroid/view/ViewGroup;", "Landroid/view/View;", OBJ]
        }
        "Landroidx/fragment/app/Fragment;"
        | "Landroidx/fragment/app/FragmentManager;"
        | "Landroidx/appcompat/app/AlertDialog$Builder;"
        | "Landroidx/appcompat/widget/Toolbar;"
        | "Landroidx/core/app/NotificationCompat;"
        | "Landroidx/core/content/ContextCompat;"
        | "Landroidx/core/app/ActivityCompat;"
        | "Landroidx/lifecycle/ViewModel;"
        | "Landroidx/lifecycle/LiveData;"
        | "Landroidx/lifecycle/MutableLiveData;"
        | "Landroidx/lifecycle/ViewModelProvider;"
        | "Landroidx/preference/PreferenceManager;"
        | "Landroidx/work/WorkManager;"
        | "Landroidx/core/util/Pair;"
        | "Landroidx/collection/ArrayMap;"
        | "Landroidx/collection/ArraySet;"
        | "Landroidx/collection/SparseArrayCompat;"
        | "Landroidx/core/app/NotificationManagerCompat;"
        | "Landroidx/localbroadcastmanager/content/LocalBroadcastManager;" => &[OBJ],
        // ----- kotlin stdlib (host-modeled)
        "Lkotlin/Unit;"
        | "Lkotlin/Pair;"
        | "Lkotlin/Triple;"
        | "Lkotlin/KotlinNullPointerException;"
        | "Lkotlin/jvm/internal/Intrinsics;"
        | "Lkotlin/jvm/internal/DefaultConstructorMarker;"
        | "Lkotlin/jvm/internal/Ref$ObjectRef;"
        | "Lkotlin/jvm/internal/Ref$IntRef;"
        | "Lkotlin/jvm/internal/Ref$LongRef;"
        | "Lkotlin/jvm/internal/Ref$BooleanRef;"
        | "Lkotlin/jvm/internal/Ref$ByteRef;"
        | "Lkotlin/jvm/internal/Ref$ShortRef;"
        | "Lkotlin/jvm/internal/Ref$FloatRef;"
        | "Lkotlin/jvm/internal/Ref$DoubleRef;"
        | "Lkotlin/jvm/internal/Ref$CharRef;"
        | "Lkotlin/text/StringsKt;"
        | "Lkotlin/collections/CollectionsKt;"
        | "Lkotlin/collections/ArraysKt;"
        | "Lkotlin/ExceptionsKt;" => &[OBJ],
        "Lkotlin/jvm/internal/Lambda;" => &["Ljava/lang/Object;"],
        // ----- org.json
        "Lorg/json/JSONObject;"
        | "Lorg/json/JSONArray;"
        | "Lorg/json/JSONTokener;"
        | "Lorg/json/JSONStringer;"
        | "Lorg/json/JSONObject$Null;" => &[OBJ],
        // ----- android.window
        "Landroid/window/OnBackAnimationCallback;" => &["Landroid/window/OnBackInvokedCallback;"],
        "Landroid/window/OnBackInvokedCallback;" => &[OBJ],
        // ----- misc
        "Ldalvik/system/DexClassLoader;"
        | "Ldalvik/system/PathClassLoader;"
        | "Ldalvik/system/BaseDexClassLoader;" => &["Ljava/lang/ClassLoader;", OBJ],
        "Ljava/lang/ref/Reference;" => &[OBJ],
        "Ljava/lang/ref/WeakReference;"
        | "Ljava/lang/ref/SoftReference;"
        | "Ljava/lang/ref/PhantomReference;" => &["Ljava/lang/ref/Reference;", OBJ],
        "Ljava/security/cert/X509Certificate;" => &["Ljava/security/cert/Certificate;", OBJ],
        "Ljava/security/Principal;" => &[OBJ],
        "Ljavax/security/auth/x500/X500Principal;" => &["Ljava/security/Principal;", "Ljava/io/Serializable;", OBJ],
        "Ljavax/xml/namespace/QName;" => &["Ljava/io/Serializable;", OBJ],
        "Ljava/security/cert/Certificate;" | "Ljava/security/cert/CertPath;" => &[OBJ],
        "Ljava/security/CodeSigner;" => &["Ljava/io/Serializable;", OBJ],
        "Ljava/security/DigestException;"
        | "Ljava/security/NoSuchAlgorithmException;"
        | "Ljava/security/InvalidAlgorithmParameterException;"
        | "Ljava/security/KeyException;" => {
            &["Ljava/security/GeneralSecurityException;", OBJ]
        }
        "Ljava/security/InvalidKeyException;" => &["Ljava/security/KeyException;", "Ljava/security/GeneralSecurityException;", OBJ],
        // JCA: AEADBadTagException extends BadPaddingException extends
        // GeneralSecurityException — Tink catches the crypto failure at
        // either level, so the chain must be visible to catch matching.
        "Ljavax/crypto/AEADBadTagException;" => &["Ljavax/crypto/BadPaddingException;", "Ljava/security/GeneralSecurityException;", "Ljava/lang/Exception;", OBJ],
        "Ljavax/crypto/BadPaddingException;" | "Ljavax/crypto/IllegalBlockSizeException;" | "Ljavax/crypto/NoSuchPaddingException;" => {
            &["Ljava/security/GeneralSecurityException;", OBJ]
        }
        "Ljava/security/GeneralSecurityException;" => &["Ljava/lang/Exception;", OBJ],
        "Ljava/security/Key;" => &["Ljava/io/Serializable;", OBJ],
        // JCA: Provider extends Properties — dex provider subclasses
        // (BouncyCastleProvider) inherit Hashtable/Map operations through
        // this chain, and the dex-aware family walk needs the link.
        "Ljava/security/Provider;" => &["Ljava/util/Properties;", "Ljava/util/Hashtable;", OBJ],
        // JLS: SecretKey extends Key; SecretKeySpec implements Key, SecretKey.
        // Modeled as bare Object children, the KDBX writer's check-cast of a
        // SecretKeySpec to java.security.Key failed and killed
        // vault database serialization (keepassdx creation end-to-end).
        "Ljavax/crypto/SecretKey;" => &["Ljava/security/Key;", "Ljava/io/Serializable;", OBJ],
        "Ljavax/crypto/spec/SecretKeySpec;" => {
            &["Ljavax/crypto/SecretKey;", "Ljava/security/Key;", "Ljava/io/Serializable;", OBJ]
        }

        "Ljava/security/MessageDigest;"
        | "Ljava/security/KeyStore;"
        | "Ljava/security/Signature;"
        | "Ljava/security/KeyFactory;"
        | "Ljava/security/KeyPair;"
        | "Ljava/security/KeyPairGenerator;"
        | "Ljava/security/spec/X509EncodedKeySpec;"
        | "Ljava/security/spec/PKCS8EncodedKeySpec;"
        | "Ljavax/crypto/Cipher;"
        | "Ljavax/crypto/Mac;"
        | "Ljavax/crypto/KeyAgreement;"
        | "Landroid/security/keystore/KeyGenParameterSpec;"
        | "Landroid/security/keystore/KeyGenParameterSpec$Builder;"
        | "Ljavax/crypto/KeyGenerator;"
        | "Ljavax/crypto/SecretKeyFactory;"
        | "Ljavax/crypto/spec/IvParameterSpec;"
        | "Ljavax/crypto/spec/PBEKeySpec;"
        | "Ljavax/crypto/spec/PBEParameterSpec;"
        | "Ljavax/crypto/spec/GCMParameterSpec;" => &[OBJ],
        // JCA: PrivateKey extends Key — apps branching on key type
        // (cipher init validation, keychain inspection) need the link.
        "Ljava/security/PrivateKey;" | "Ljava/security/PublicKey;" => {
            &["Ljava/security/Key;", "Ljava/io/Serializable;", OBJ]
        }
        // javax.xml xpath surface — interfaces chain to Object.
        "Ljavax/xml/xpath/XPath;" => &[OBJ],
        "Ljavax/xml/xpath/XPathExpression;" => &[OBJ],
        "Ljavax/xml/xpath/XPathFactory;" => &[OBJ],
        _ => &[],
    }
}

/// java.util.logging surface: loggers are identity-stable per name,
/// all sinks are silent no-ops, levels carry their int values.
/// JDBC `java.sql` host surface. The embedded pure-java drivers apps
/// ship (HSQLDB in qz, SQLite-jdbc elsewhere) implement Connection/
/// Statement/ResultSet entirely in dex — the ONLY link the framework
/// must provide is `DriverManager`'s driver registry: drivers register
/// themselves from their `<clinit>`, and `getConnection` delegates to
/// each registered driver in order until one accepts the URL. Once a
/// real dex Connection object comes back, every later call dispatches
/// into dex naturally. Stubbing this surface (the previous behavior)
/// made every query return a shell object with no data — qz's TMC
/// location database silently answered null for every lookup.
fn sql_call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    if class != "Ljava/sql/DriverManager;" {
        return Ok(None);
    }
    fn registry(vm: &mut Vm) -> u32 {
        if let Some(&h) = vm.fw_singletons.get("Ljava/sql/DriverManager;#drivers") {
            return h;
        }
        let v = host(vm, "Ljava/sql/DriverManager;", HostState::List(vec![]));
        if let V::Ref(h) = v {
            vm.fw_singletons
                .insert("Ljava/sql/DriverManager;#drivers".to_string(), h);
            h
        } else {
            0
        }
    }
    Ok(Some(match name {
        "registerDriver" => {
            let reg = registry(vm);
            if let Some(V::Ref(d)) = args.first().copied() {
                if d != 0 {
                    if let Some(Obj::Host {
                        state: HostState::List(l),
                        ..
                    }) = vm.heap.get_mut(reg)
                    {
                        if !l.iter().any(|v| matches!(v, V::Ref(x) if *x == d)) {
                            l.push(V::Ref(d));
                        }
                    }
                }
            }
            None
        }
        "deregisterDriver" => {
            let reg = registry(vm);
            if let Some(V::Ref(d)) = args.first().copied() {
                if let Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) = vm.heap.get_mut(reg)
                {
                    l.retain(|v| !matches!(v, V::Ref(x) if *x == d));
                }
            }
            None
        }
        "getConnection" => {
            // JDBC4 auto-loading: real DriverManager scans
            // META-INF/services/java.sql.Driver through ServiceLoader and
            // instantiates each listed class once, whose <clinit> then
            // self-registers. Embedded drivers (HSQLDB ships exactly this
            // file) otherwise never enter the registry.
            if !vm.fw_singletons.contains_key("Ljava/sql/DriverManager;#scan") {
                vm.fw_singletons
                    .insert("Ljava/sql/DriverManager;#scan".to_string(), 0);
                if let Some(bytes) = vm
                    .apk_res
                    .as_ref()
                    .and_then(|r| r.read("META-INF/services/java.sql.Driver"))
                {
                    let text = String::from_utf8_lossy(&bytes);
                    for line in text.lines() {
                        let cn = line.split('#').next().unwrap_or("").trim();
                        if cn.is_empty() {
                            continue;
                        }
                        let desc = format!("L{};", cn.replace('.', "/"));
                        if vm.type_index_of(&desc).is_some() {
                            if crate::dbg_flag("OVELO_SQLDBG") {
                                eprintln!("[sqldbg] service-loading driver {desc}");
                            }
                            let _ = vm.instantiate(&desc);
                        }
                    }
                }
            }
            let url = args.first().copied().unwrap_or(V::Ref(0));
            // Properties argument: explicit for the (url, info) overload;
            // for (url, user, password) build a Hashtable-backed Properties
            // carrying the two keys, matching java.sql semantics.
            let info = if sig == "(Ljava/lang/String;Ljava/util/Properties;)Ljava/sql/Connection;" {
                args.get(1).copied().unwrap_or(V::Ref(0))
            } else if sig == "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/sql/Connection;" {
                let props = host(vm, "Ljava/util/Properties;", HostState::Map(vec![]));
                if let (V::Ref(ph), Some(user), Some(pass)) =
                    (props, args.get(1).copied(), args.get(2).copied())
                {
                    if ph != 0 {
                        let ku = jstr(vm, "user");
                        let kp = jstr(vm, "password");
                        if let Some(Obj::Host {
                            state: HostState::Map(m),
                            ..
                        }) = vm.heap.get_mut(ph)
                        {
                            m.push((ku, user));
                            m.push((kp, pass));
                        }
                    }
                }
                props
            } else {
                V::Ref(0)
            };
            let reg = registry(vm);
            let drivers: Vec<u32> = match vm.heap.get(reg) {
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
            if crate::dbg_flag("OVELO_SQLDBG") {
                eprintln!("[sqldbg] getConnection drivers={} sig={sig}", drivers.len());
            }
            let mut found = V::Ref(0);
            for d in drivers {
                if crate::dbg_flag("OVELO_SQLDBG") {
                    eprintln!("[sqldbg] trying driver {d} url={}", sv(vm, url).unwrap_or_default());
                }
                match vm.call_virtual_rt(d, "connect", &[url, info]) {
                    Ok(Some(conn)) if !is_null(conn) => {
                        if crate::dbg_flag("OVELO_SQLDBG") {
                            eprintln!("[sqldbg] driver {d} accepted url");
                        }
                        found = conn;
                        break;
                    }
                    Ok(_) => {
                        if crate::dbg_flag("OVELO_SQLDBG") {
                            eprintln!("[sqldbg] driver {d} returned null (rejected url)");
                        }
                    }
                    Err(e) => {
                        if crate::dbg_flag("OVELO_SQLDBG") {
                            match e {
                        crate::E::Throw(th) => {
                            let desc = class_of(vm, V::Ref(th));
                            let msg = shallow_s(vm, V::Ref(th));
                            eprintln!("[sqldbg] driver {d} connect threw {desc}: {msg}");
                        }
                        crate::E::Vm(oe) => {
                            eprintln!("[sqldbg] driver {d} connect vm error: {oe:?}");
                        }                    }
                        }
                    }
                }
            }
            Some(found)
        }
        "getDrivers" => {
            let reg = registry(vm);
            // Real JDBC returns an Enumeration; few apps consume it —
            // answer a null ref rather than a poisoned shell.
            let _ = reg;
            Some(V::Ref(0))
        }
        "println" | "setLogWriter" | "getLogWriter" | "setLoginTimeout" | "getLoginTimeout"
        | "setLogStream" | "getLogStream" => {
            if sig.starts_with("()") {
                Some(stub_ret(vm, sig))
            } else {
                None
            }
        }
        _ => return Ok(None),
    }))
}

fn jul_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<Option<V>> {
    if class.ends_with("logging/Handler;")
        || class.ends_with("logging/FileHandler;")
        || class.ends_with("logging/ConsoleHandler;")
        || class.ends_with("logging/StreamHandler;")
        || class.ends_with("logging/SimpleFormatter;")
        || class.ends_with("logging/Formatter;")
        || class.ends_with("logging/ErrorManager;")
    {
        // Handler/Formatter bean surface: formatter, level and filter are
        // plain per-handler state in JUL. File logging is diagnostic
        // write-only output for these apps, so publish routing through
        // the formatter is the whole behavioral contract that matters.
        let h = match args.first() {
            Some(V::Ref(h)) => *h,
            _ => 0,
        };
        match name {
            "getHead" | "getTail" => {
                // java Formatter: header/footer wrappers around a batch
                // of records — the base implementations answer empty;
                // guest formatters override virtually.
                return Some(Some(jstr(vm, "")));
            }
            "formatMessage" => {
                // java Formatter helper: java.text.MessageFormat-style
                // {0} substitution plus localization — the no-args case
                // (the dominant shape) is the raw message.
                let raw = args.get(1).and_then(|v| crate::jdk::sv(vm, *v)).unwrap_or_default();
                return Some(Some(jstr(vm, &raw)));
            }
            "error" => {
                // ErrorManager.error — the logging subsystem's internal
                // error sink; the host runtime has no stderr contract to
                // honor, so accept-and-drop (java's own default behavior
                // prints once to System.err, which ovelo's logging
                // surface has no equivalent of).
                return Some(None);
            }
            "setFormatter" => {
                if let Some(v) = args.get(1).copied() {
                    pseudo_set(vm, h, u32::MAX - 5261, v);
                }
                return Some(None);
            }
            "getFormatter" => {
                return Some(Some(pseudo_get(vm, h, u32::MAX - 5261).unwrap_or(V::Ref(0))));
            }
            "setLevel" => {
                if let Some(v) = args.get(1).copied() {
                    pseudo_set(vm, h, u32::MAX - 5262, v);
                }
                return Some(None);
            }
            "getLevel" => {
                return Some(Some(pseudo_get(vm, h, u32::MAX - 5262).unwrap_or(V::Ref(0))));
            }
            "setFilter" => {
                if let Some(v) = args.get(1).copied() {
                    pseudo_set(vm, h, u32::MAX - 5263, v);
                }
                return Some(None);
            }
            "getFilter" => {
                return Some(Some(pseudo_get(vm, h, u32::MAX - 5263).unwrap_or(V::Ref(0))));
            }
            "<init>" | "close" | "flush" | "setEncoding" | "publish" | "isLoggable" => {
                if name == "isLoggable" {
                    return Some(Some(V::I32(1)));
                }
                return Some(None);
            }
            _ => {}
        }
    }
    if class == "Ljava/util/logging/LogManager;" {
        return Some(match name {
            "getLogManager" | "getLoggingMXBean" => {
                Some(fw_singleton(vm, "Ljava/util/logging/LogManager;#singleton"))
            }
            // LogManager.getLogger routes into the same cache as
            // Logger.getLogger — JUL treats both as the one registry, and
            // library setup code (kermit, okhttp) chains
            // getLogManager().getLogger(...) expecting a live object.
            "getLogger" => {
                let key = args
                    .first()
                    .and_then(|v| sv(vm, *v))
                    .unwrap_or_else(|| "anonymous".to_string());
                let cache_key = format!("Ljava/util/logging/Logger;#{key}");
                Some(fw_singleton(vm, &cache_key))
            }
            "addLogger" | "removeLogger" | "reset" | "readConfiguration" | "<init>" => None,
            _ => return None,
        });
    }
    if class == "Ljava/util/logging/LogRecord;" {
        // java.util.logging.LogRecord — plain data holder. java-ported
        // libraries build records then read them back through the
        // formatter path; the stub surface lost every field (x34 each in
        // wave153). Pseudo-keyed beans with AOSP defaults.
        let h = match args.first() {
            Some(V::Ref(h)) => *h,
            _ => 0,
        };
        match name {
            "<init>" => {
                if let Some(v) = args.get(1).copied() {
                    pseudo_set(vm, h, u32::MAX - 5101, v);
                }
                if let Some(v) = args.get(2).copied() {
                    pseudo_set(vm, h, u32::MAX - 5102, v);
                }
                return Some(None);
            }
            "setThrown" => {
                if let Some(v) = args.get(1).copied() {
                    pseudo_set(vm, h, u32::MAX - 5103, v);
                }
                return Some(None);
            }
            "getThrown" => {
                return Some(Some(pseudo_get(vm, h, u32::MAX - 5103).unwrap_or(V::Ref(0))));
            }
            "setSourceMethodName" | "setSourceClassName" | "setLoggerName" => {
                let key = match name {
                    "setSourceMethodName" => u32::MAX - 5104,
                    "setSourceClassName" => u32::MAX - 5105,
                    _ => u32::MAX - 5106,
                };
                if let Some(v) = args.get(1).copied() {
                    pseudo_set(vm, h, key, v);
                }
                return Some(None);
            }
            "getSourceMethodName" | "getSourceClassName" | "getLoggerName" => {
                let key = match name {
                    "getSourceMethodName" => u32::MAX - 5104,
                    "getSourceClassName" => u32::MAX - 5105,
                    _ => u32::MAX - 5106,
                };
                return Some(Some(pseudo_get(vm, h, key).unwrap_or(V::Ref(0))));
            }
            "getLevel" => {
                return Some(Some(pseudo_get(vm, h, u32::MAX - 5101).unwrap_or(V::Ref(0))));
            }
            "getMessage" => {
                return Some(Some(pseudo_get(vm, h, u32::MAX - 5102).unwrap_or(V::Ref(0))));
            }
            "setLevel" => {
                if let Some(v) = args.get(1).copied() {
                    pseudo_set(vm, h, u32::MAX - 5101, v);
                }
                return Some(None);
            }
            "setMessage" => {
                if let Some(v) = args.get(1).copied() {
                    pseudo_set(vm, h, u32::MAX - 5102, v);
                }
                return Some(None);
            }
            "getMillis" => return Some(Some(V::I64(0))),
            "getSequenceNumber" => return Some(Some(V::I64(0))),
            "getThreadID" => return Some(Some(V::I32(0))),
            "setMillis" | "setSequenceNumber" | "setParameters"
            | "setResourceBundle" | "setResourceBundleName" | "setThreadID" => {
                return Some(None)
            }
            "getParameters" | "getResourceBundle" | "getResourceBundleName" => {
                return Some(Some(V::Ref(0)))
            }
            _ => return None,
        }
    }
    if class == "Ljava/util/logging/Logger;" {
        return Some(match name {
            "getLogger" | "getAnonymousLogger" => {
                let key = args
                    .first()
                    .and_then(|v| sv(vm, *v))
                    .unwrap_or_else(|| "anonymous".to_string());
                let cache_key = format!("Ljava/util/logging/Logger;#{key}");
                let r = fw_singleton(vm, &cache_key);
                // carry the registry name on the object itself — getName
                // reads it back (idempotent on the singleton).
                if let V::Ref(h) = r {
                    let nj = jstr(vm, &key);
                    pseudo_set(vm, h, u32::MAX - 7033, nj);
                    if pseudo_get(vm, h, u32::MAX - 7034).is_none() {
                        // java default level: INFO (800)
                        pseudo_set(vm, h, u32::MAX - 7034, V::I32(800));
                    }
                }
                if crate::dbg_flag("OVELO_JULDBG") {
                    eprintln!("[juldbg] getLogger({key:?}) -> {r:?}");
                }
                Some(r)
            }
            "getName" => {
                // the registry name carried on the object — the constant
                // "ovelo" stub broke every name-keyed logging config
                // lookup (cont.8236).
                let n = match args.first().copied() {
                    Some(V::Ref(h)) if h != 0 => pseudo_get(vm, h, u32::MAX - 7033)
                        .unwrap_or_else(|| jstr(vm, "ovelo")),
                    _ => jstr(vm, "ovelo"),
                };
                Some(n)
            }
            "isLoggable" => {
                // honor setLevel — a constant-true answer makes libraries
                // pay for trace-level formatting they configured off.
                let cur = match args.first().copied() {
                    Some(V::Ref(h)) => pseudo_get(vm, h, u32::MAX - 7034).map(i32v).unwrap_or(800),
                    _ => 800,
                };
                let want = match args.get(1).copied() {
                    Some(V::Ref(lh)) if lh != 0 => match vm.heap.get(lh) {
                        Some(Obj::Host { state: HostState::Slot(v), .. }) => i32v(*v),
                        Some(Obj::Host { state: HostState::Millis(ms), .. }) => *ms as i32,
                        _ => 800,
                    },
                    Some(V::I32(x)) => x,
                    _ => 800,
                };
                Some(V::I32((want >= cur) as i32))
            }
            "getUseParentHandlers" => Some(V::I32(1)),
            "getLevel" => {
                // defect #166: was a constant INFO object — setLevel
                // never round-tripped. Return the exact level object
                // last set (java object identity), else the default INFO.
                let lv = match args.first().copied() {
                    Some(V::Ref(h)) if h != 0 => pseudo_get(vm, h, u32::MAX - 7037),
                    _ => None,
                };
                match lv {
                    Some(V::Ref(r)) if r != 0 => Some(V::Ref(r)),
                    _ => Some(host(
                        vm,
                        "Ljava/util/logging/Level;",
                        HostState::Slot(V::I32(800)),
                    )),
                }
            }
            "getHandlers" => Some(arr(vm, "Ljava/util/logging/Handler;", vec![])),
            "getParent" => Some(V::Ref(0)),
            "getFilter" => Some(V::Ref(0)),
            "setLevel" => {
                if let (Some(V::Ref(h)), Some(lv)) = (args.first().copied(), args.get(1).copied()) {
                    let v = match lv {
                        V::Ref(lh) if lh != 0 => match vm.heap.get(lh) {
                            Some(Obj::Host { state: HostState::Slot(x), .. }) => i32v(*x),
                            Some(Obj::Host { state: HostState::Millis(ms), .. }) => *ms as i32,
                            _ => 800,
                        },
                        V::I32(x) => x,
                        _ => 800,
                    };
                    pseudo_set(vm, h, u32::MAX - 7034, V::I32(v));
                    if matches!(lv, V::Ref(r) if r != 0) {
                        pseudo_set(vm, h, u32::MAX - 7037, lv);
                    }
                }
                None
            }
            "log"
            | "logp"
            | "logrb"
            | "setUseParentHandlers"
            | "addHandler"
            | "removeHandler"
            | "setFilter"
            | "setParent"
            | "entering"
            | "exiting"
            | "throwing"
            | "fine"
            | "finer"
            | "finest"
            | "info"
            | "warning"
            | "severe"
            | "config"
            | "<init>" => None,
            _ => return None,
        });
    }
    if class == "Ljava/util/logging/Level;" {
        return Some(match name {
            "intValue" => {
                let v = match args.first().copied().unwrap_or(V::Ref(0)) {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Slot(v),
                            ..
                        }) => *v,
                        _ => V::I32(800),
                    },
                    _ => V::I32(800),
                };
                Some(v)
            }
            "getLocalizedName" => {
                // java: localized level name — identical to getName for
                // the standard levels in the default locale bundle.
                let v = match args.first().copied().unwrap_or(V::Ref(0)) {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Slot(v),
                            ..
                        }) => i32v(*v),
                        _ => 800,
                    },
                    _ => 800,
                };
                let n = match v {
                    1000 => "SEVERE",
                    900 => "WARNING",
                    700 => "CONFIG",
                    500 => "FINE",
                    400 => "FINER",
                    300 => "FINEST",
                    i32::MAX => "OFF",
                    _ => "INFO",
                };
                Some(jstr(vm, n))
            }
            "getName" => {
                let v = match args.first().copied().unwrap_or(V::Ref(0)) {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Slot(v),
                            ..
                        }) => i32v(*v),
                        _ => 800,
                    },
                    _ => 800,
                };
                let n = match v {
                    1000 => "SEVERE",
                    900 => "WARNING",
                    700 => "CONFIG",
                    500 => "FINE",
                    400 => "FINER",
                    300 => "FINEST",
                    i32::MAX => "OFF",
                    0 => "FINEST",
                    _ => "INFO",
                };
                Some(jstr(vm, if v == i32::MIN { "ALL" } else { n }))
            }
            "parse" => {
                // Name or integer parse — the documented contract answers
                // the standard level objects for their names and accepts
                // numeric strings directly.
                // static method — real invoke-static passes the string at
                // args[0] with no receiver placeholder (cont.7411 audit)
                let t = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let v = match t.as_str() {
                    "SEVERE" => 1000,
                    "WARNING" => 900,
                    "INFO" => 800,
                    "CONFIG" => 700,
                    "FINE" => 500,
                    "FINER" => 400,
                    "FINEST" => 300,
                    "OFF" => i32::MAX,
                    "ALL" => i32::MIN,
                    other => other.trim().parse::<i32>().unwrap_or(800),
                };
                Some(host(
                    vm,
                    "Ljava/util/logging/Level;",
                    HostState::Slot(V::I32(v)),
                ))
            }
            "toString" => {
                let v = match args.first().copied().unwrap_or(V::Ref(0)) {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Slot(v),
                            ..
                        }) => i32v(*v),
                        _ => 800,
                    },
                    _ => 800,
                };
                let n = match v {
                    1000 => "SEVERE",
                    900 => "WARNING",
                    700 => "CONFIG",
                    500 => "FINE",
                    400 => "FINER",
                    300 => "FINEST",
                    i32::MAX => "OFF",
                    i32::MIN => "ALL",
                    _ => "INFO",
                };
                Some(jstr(vm, n))
            }
            _ => return None,
        });
    }
    if class == "Ljava/util/logging/Handler;" || class == "Ljava/util/logging/ConsoleHandler;" {
        return Some(match name {
            "<init>" | "publish" | "flush" | "close" | "setLevel" | "setFormatter"
            | "setFilter" | "setEncoding" => None,
            "isLoggable" => Some(V::I32(1)),
            _ => return None,
        });
    }
    if class == "Ljava/util/logging/LogManager;" {
        return Some(match name {
            "getLogManager" => Some(fw_singleton(vm, "Ljava/util/logging/LogManager;")),
            "getLogger" => Some(V::Ref(0)),
            "addLogger" | "removeLogger" | "reset" | "readConfiguration" => None,
            _ => return None,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn context_impl_is_not_a_context_wrapper() {
        // The getBaseContext unwrap loop `while (c instanceof
        // ContextWrapper)` terminates only because ContextImpl extends
        // Context directly (etb.filemanager spin, cont.5477).
        let supers = host_supers("Landroid/app/ContextImpl;");
        assert!(supers.contains(&"Landroid/content/Context;"));
        assert!(!supers.contains(&"Landroid/content/ContextWrapper;"));
        let app = host_supers("Landroid/app/Application;");
        assert!(app.contains(&"Landroid/content/ContextWrapper;"));
    }

    #[test]
    fn copy_on_write_list_marks_random_access() {
        // JDK: CopyOnWriteArrayList implements List, RandomAccess,
        // Cloneable, Serializable. The RandomAccess marker selects the
        // indexed removal path in kotlin's MutableList.removeAll — without
        // it the iterator fallback hits the COW snapshot iterator's
        // mandated UOE (anki teardown listener sweep crash).
        let supers = host_supers("Ljava/util/concurrent/CopyOnWriteArrayList;");
        assert!(supers.contains(&"Ljava/util/RandomAccess;"));
        assert!(supers.contains(&"Ljava/util/List;"));
        assert!(supers.contains(&"Ljava/lang/Cloneable;"));
        assert!(supers.contains(&"Ljava/io/Serializable;"));
        // ArrayList/Vector keep theirs — the marker family must not
        // regress asymmetrically.
        assert!(host_supers("Ljava/util/ArrayList;").contains(&"Ljava/util/RandomAccess;"));
        assert!(host_supers("Ljava/util/Vector;").contains(&"Ljava/util/RandomAccess;"));
        // And the sequential-access negative control: LinkedList is
        // deliberately NOT RandomAccess in the JDK.
        assert!(!host_supers("Ljava/util/LinkedList;").contains(&"Ljava/util/RandomAccess;"));
    }

    #[test]
    fn locale_static_constants_match_java_tags() {
        // Language-only constants carry no country; country constants do.
        assert_eq!(super::static_locale_tag("ENGLISH"), Some("en"));
        assert_eq!(super::static_locale_tag("FRENCH"), Some("fr"));
        assert_eq!(super::static_locale_tag("FRANCE"), Some("fr-FR"));
        assert_eq!(super::static_locale_tag("GERMAN"), Some("de"));
        assert_eq!(super::static_locale_tag("GERMANY"), Some("de-DE"));
        assert_eq!(super::static_locale_tag("ITALIAN"), Some("it"));
        assert_eq!(super::static_locale_tag("ITALY"), Some("it-IT"));
        assert_eq!(super::static_locale_tag("JAPANESE"), Some("ja"));
        assert_eq!(super::static_locale_tag("JAPAN"), Some("ja-JP"));
        assert_eq!(super::static_locale_tag("KOREAN"), Some("ko"));
        assert_eq!(super::static_locale_tag("KOREA"), Some("ko-KR"));
        assert_eq!(super::static_locale_tag("CHINESE"), Some("zh"));
        assert_eq!(super::static_locale_tag("CHINA"), Some("zh-CN"));
        assert_eq!(super::static_locale_tag("SIMPLIFIED_CHINESE"), Some("zh-CN"));
        assert_eq!(super::static_locale_tag("TRADITIONAL_CHINESE"), Some("zh-TW"));
        assert_eq!(super::static_locale_tag("TAIWAN"), Some("zh-TW"));
        assert_eq!(super::static_locale_tag("CANADA"), Some("en-CA"));
        assert_eq!(super::static_locale_tag("CANADA_FRENCH"), Some("fr-CA"));
        assert_eq!(super::static_locale_tag("US"), Some("en-US"));
        assert_eq!(super::static_locale_tag("UK"), Some("en-GB"));
        assert_eq!(super::static_locale_tag("ROOT"), Some(""));
        assert_eq!(super::static_locale_tag("NOT_A_LOCALE"), None);
    }

    use super::*;
    use ovelo_dex::testdex::*;

    // cont.6174: a nested activation of a runnable whose first activation
    // is still mid-execution must defer, never dispatch — double-creating
    // corrupts the coroutine registry (two live coroutines share one
    // handle; the zombie execution wild-jumps, cont.6132 family).
    #[test]
    fn reentrant_activation_defers_instead_of_dispatching() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/lang/Object;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.worker_active.insert(42);
        let out = super::run_on_worker(&mut vm, 42);
        assert!(
            matches!(out, Ok(None)),
            "reentrant worker activation must defer, got {out:?}"
        );
        assert!(
            vm.delayed_runnables
                .iter()
                .any(|(h, main, _)| *h == 42 && !main),
            "the deferred repost must queue for a later pass"
        );
        let out = super::run_on_main(&mut vm, 42);
        assert!(matches!(out, Ok(None)));
        assert!(
            vm.delayed_runnables
                .iter()
                .any(|(h, main, _)| *h == 42 && *main),
            "the main-lane repost must keep its lane flag"
        );
    }

    // cont.6132: a quantum suspension requested while execution is NOT
    // inside the coroutine being parked (cur_runnable diverged from the
    // executing coroutine — the sp lives on the main native stack) must
    // be refused. Suspending through the yielder in that state switches
    // context against foreign memory and the next resume jumps wild
    // through data — the wikipedia SIGBUS lane.
    #[test]
    fn suspend_refused_outside_coroutine_stack() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/lang/Object;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.cur_runnable = 42;
        // The yielder slot must dereference cleanly (the guard runs after
        // the yielder lookup) — a real aligned usize stands in.
        let fake_yielder: usize = 0;
        vm.worker_yielders
            .insert(42, &fake_yielder as *const usize as usize);
        // A recorded coroutine stack range nowhere near any real native
        // stack: the test's own sp can never fall inside it, reproducing
        // the diverged-context condition exactly.
        vm.worker_stack_ranges.insert(42, (0x1000, 0x2000));
        assert!(
            !super::suspend_worker_until(&mut vm, 0),
            "suspend from a foreign stack context must be refused"
        );
    }

    // AOT_VM is per-thread while a compiled frame is per-coroutine. The
    // suspension return path must republish it even when the host thread
    // ran other work (or the coroutine resumed elsewhere) while parked.
    #[test]
    #[allow(unsafe_code)]
    fn suspend_resume_republishes_aot_vm() {
        static OBSERVED: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/lang/Object;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let r = 424242;
        vm.cur_runnable = r;
        let stack = crate::GcScanStack::new(1024 * 1024);
        vm.worker_stack_ranges.insert(r, stack.range());
        let ptr = &mut vm as *mut Vm as usize;
        let mut co = crate::WorkerCoroutine::with_stack(stack, |yielder, (ptr, r)| {
            let vm = unsafe { &mut *ptr };
            vm.worker_yielders
                .insert(r, yielder as *const crate::WorkerYielder as usize);
            assert!(super::suspend_worker_until(vm, 0));
            OBSERVED.store(
                crate::AOT_VM.with(|c| c.get()),
                std::sync::atomic::Ordering::Relaxed,
            );
            vm.worker_yielders.remove(&r);
            Ok(None)
        });
        crate::AOT_VM.with(|c| c.set(ptr));
        let first = co.resume((ptr as *mut Vm, r));
        assert!(matches!(first, corosensei::CoroutineResult::Yield(())));
        // Simulate the coroutine-local activation resuming after foreign
        // native work or on another dispatcher thread: without the suspend
        // hook's republish, JIT services would see this empty TLS slot.
        crate::AOT_VM.with(|c| c.set(0));
        let second = co.resume((ptr as *mut Vm, r));
        assert!(matches!(second, corosensei::CoroutineResult::Return(_)));
        assert_eq!(
            OBSERVED.load(std::sync::atomic::Ordering::Relaxed),
            ptr,
            "suspension resume must restore the compiled frame's VM context"
        );
        crate::AOT_VM.with(|c| c.set(0));
    }

    // Boxed-integer interning: the JVM-mandated cache range is
    // -128..=127, the array fast path extends to 1024, and out-of-range
    // values intern through the HashMap — identity must be consistent
    // for every repeated boxing while distinct values stay distinct.
    #[test]
    fn boxed_integer_interning_identity() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/lang/Integer;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        for value in [0, 5, 127, 1024, 5000, -200, i32::MAX, i32::MIN + 1] {
            let a = boxed_integer(&mut vm, value);
            let b = boxed_integer(&mut vm, value);
            assert_eq!(a, b, "value {value} must box to one identity");
        }
        let x = boxed_integer(&mut vm, 5000);
        let y = boxed_integer(&mut vm, 5001);
        assert_ne!(x, y, "distinct values never share identity");
    }

    // The counter "timestamp" leaf: a dex-created string key held in a
    // non-canonical representation (host StrBuf or dex Instance) has no
    // dex hashCode override the host can resolve, and fell back to an
    // identity hash — the map pre-filter then skipped equal keys and
    // every lookup missed. Keyed hashes must be content-based for every
    // string representation.
    #[test]
    fn map_string_keys_hash_by_content_across_representations() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/lang/String;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let canonical = crate::jdk::jstr(&mut vm, "timestamp");
        let host_key = host(
            &mut vm,
            "Ljava/lang/String;",
            HostState::StrBuf("timestamp".into()),
        );
        let kh_a = key_hash(&mut vm, canonical, false);
        let kh_b = key_hash(&mut vm, host_key, false);
        assert_eq!(kh_a, kh_b, "equal strings hash equal in any representation");

        // End-to-end: a map seeded with a canonical string key must
        // answer a lookup keyed by the host representation.
        let m = host(&mut vm, "Ljava/util/HashMap;", HostState::Map(vec![]));
        let mh = match m {
            V::Ref(h) => h,
            _ => panic!("map ref"),
        };
        map_put(&mut vm, mh, canonical, V::I32(7));
        assert_eq!(
            map_get(&mut vm, mh, host_key),
            Some(V::I32(7)),
            "host-representation key finds canonical-key entry"
        );
    }

    #[test]
    fn configuration_screen_fields_track_window_size() {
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
        let configuration = host(
            &mut vm,
            "Landroid/content/res/Configuration;",
            HostState::Empty,
        );
        let h = match configuration {
            V::Ref(h) => h,
            _ => panic!("configuration ref"),
        };
        vm.set_window_size(411, 891);
        for (name, value) in [
            ("screenWidthDp", 411),
            ("screenHeightDp", 891),
            ("smallestScreenWidthDp", 411),
            ("densityDpi", 160),
            ("orientation", 1),
        ] {
            assert_eq!(
                ifield(&vm, h, "Landroid/content/res/Configuration;", name),
                Some(V::I32(value)),
                "portrait {name}"
            );
        }
        vm.set_window_size(891, 411);
        for (name, value) in [
            ("screenWidthDp", 891),
            ("screenHeightDp", 411),
            ("smallestScreenWidthDp", 411),
            ("densityDpi", 160),
            ("orientation", 2),
        ] {
            assert_eq!(
                ifield(&vm, h, "Landroid/content/res/Configuration;", name),
                Some(V::I32(value)),
                "landscape {name}"
            );
        }
    }

    #[test]
    fn annotation_type_returns_the_annotation_interface_class() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Anno;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let ann = host(&mut vm, "Ltest/Anno;", HostState::Map(vec![]));
        let got = match call(
            &mut vm,
            "Ljava/lang/annotation/Annotation;",
            "annotationType",
            "()Ljava/lang/Class;",
            &[ann],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("annotationType was not handled"),
        };
        assert_eq!(got, class_obj(&mut vm, "Ltest/Anno;".into()));
    }

    #[test]
    fn annotation_type_resolves_through_annotation_interface_owner() {
        // cont.1733 regression: dex invoke-interface sites name the
        // concrete annotation interface as owner — ACRA crashed with
        // invoke.unresolved on ReportsCrashes;.annotationType() because
        // the universal arm only fired for the base-interface owner.
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Anno2;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let ann = host(&mut vm, "Ltest/Anno2;", HostState::Map(vec![]));
        let got = match call(
            &mut vm,
            "Ltest/Anno2;",
            "annotationType",
            "()Ljava/lang/Class;",
            &[ann],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("annotationType through interface owner was not handled"),
        };
        assert_eq!(got, class_obj(&mut vm, "Ltest/Anno2;".into()));
    }

    #[test]
    fn flt_bits_reinterprets_int_bits_as_float() {
        // 1.0f raw bits arrive as V::I32 through const/high16 + aput
        // (dalvik registers are untyped) — must read as 1.0, not 1e9.
        assert_eq!(flt_bits(V::I32(1065353216)), 1.0f32);
        assert_eq!(flt_bits(V::I32(0x3F000000)), 0.5f32);
        // genuinely float-typed values pass through unchanged
        assert_eq!(flt_bits(V::F32(2.5)), 2.5f32);
        // hue 360.0f bits — the HSVToColor regression witness
        assert_eq!(flt_bits(V::I32(0x43B40000)), 360.0f32);
    }

    #[test]
    fn equals_on_dex_instances_without_an_override_is_identity_not_error() {
        // Regression for the lifecycle observer kill chain: java.lang.Enum
        // declares `final equals` and dex enums never carry it, so deferring
        // every dex instance's equals to dex dispatch sent resolution into
        // host-only territory where it ERRORS instead of answering identity
        // — androidx observers comparing Lifecycle.Event crashed, breaking
        // repeatOnLifecycle catch-up app-wide. With no dex override the
        // universal fallback must answer identity, never error.
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/E;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let a = vm.alloc_instance_raw("Ltest/E;").unwrap();
        let b = vm.alloc_instance_raw("Ltest/E;").unwrap();
        let distinct = call(
            &mut vm,
            "Ljava/lang/Object;",
            "equals",
            "(Ljava/lang/Object;)Z",
            &[V::Ref(a), V::Ref(b)],
        );
        assert!(
            matches!(distinct, Ok(Some(Some(V::I32(0))))),
            "distinct handles without an override answer identity false"
        );
        let same = call(
            &mut vm,
            "Ljava/lang/Object;",
            "equals",
            "(Ljava/lang/Object;)Z",
            &[V::Ref(a), V::Ref(a)],
        );
        assert!(
            matches!(same, Ok(Some(Some(V::I32(1))))),
            "same handle answers identity true"
        );
    }
    // Regression for the compose-coroutine white-screen fix: kotlinx-
    // coroutines-android ships HandlerContext with either a 2-arg
    // (Handler, boolean) or 3-arg (Handler, String, boolean) constructor
    // depending on version. main_dispatcher picks the arity from
    // ctor_list because instantiate_with silently skips construction on
    // an arity mismatch — this test pins the detection input.
    #[test]
    fn ctor_list_reports_overload_param_counts() {
        let ctor2 = M {
            name: "<init>", ret: "V",
            params: &["Landroid/os/Handler;", "Z"],
            is_virtual: false, regs: 3, ins: 3, outs: 0,
            insns: vec![0x000e], tries: vec![], lits: &[],
        };
        let ctor3 = M {
            name: "<init>", ret: "V",
            params: &["Landroid/os/Handler;", "Ljava/lang/String;", "Z"],
            is_virtual: false, regs: 4, ins: 4, outs: 0,
            insns: vec![0x000e], tries: vec![], lits: &[],
        };
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Lkotlinx/coroutines/android/HandlerContext;",
            sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![ctor3],
        }]);
        let vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let arities: Vec<usize> = vm
            .ctor_list("Lkotlinx/coroutines/android/HandlerContext;")
            .iter()
            .map(|(_, p)| p.len())
            .collect();
        assert_eq!(arities, vec![3], "3-arg-only dex reports arity 3");

        let (bytes2, _ix2) = build(&[C {
            ext: false,
            class: "Lkotlinx/coroutines/android/HandlerContext;",
            sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![ctor2],
        }]);
        let vm2 = Vm::new(ovelo_dex::DexFile::open(bytes2).unwrap()).unwrap();
        let max_arity = vm2
            .ctor_list("Lkotlinx/coroutines/android/HandlerContext;")
            .iter()
            .map(|(_, p)| p.len())
            .max()
            .unwrap_or(0);
        assert_eq!(max_arity, 2, "2-arg-only dex reports max arity 2");
    }

    // Artifact-version assertions (cont.804): pin the exact Build surface
    // the runtime claims — apps gate features on SDK_INT and parse
    // RELEASE, so silent drift here corrupts behavior across every app.
    #[test]
    fn build_version_surface_matches_the_claimed_artifact() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Lx/V;",
            sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let sdk = sfield(&mut vm, "Landroid/os/Build$VERSION;", "SDK_INT", "I");
        assert_eq!(sdk, Some(V::I32(35)), "SDK_INT must be 35 (Vanilla Ice Cream)");

        let release = sfield(&mut vm, "Landroid/os/Build$VERSION;", "RELEASE", "Ljava/lang/String;");
        match release {
            Some(V::Ref(r)) => {
                assert_eq!(vm.heap.str_val(r), Some("15"), "Build.VERSION.RELEASE must read '15'");
            }
            _other => panic!("RELEASE must be a string ref"),
        }

        for (name, want) in [
            ("VANILLA_ICE_CREAM", 35),
            ("UPSIDE_DOWN_CAKE", 34),
            ("TIRAMISU", 33),
            ("S", 31),
            ("R", 30),
            ("Q", 29),
            ("KITKAT", 19),
            ("BASE", 1),
        ] {
            let got = sfield(&mut vm, "Landroid/os/Build$VERSION_CODES;", name, "I");
            assert_eq!(got, Some(V::I32(want)), "VERSION_CODES.{name}");
        }

        let abis = sfield(&mut vm, "Landroid/os/Build;", "SUPPORTED_ABIS", "[Ljava/lang/String;");
        assert!(matches!(abis, Some(V::Ref(_))), "SUPPORTED_ABIS must be an array ref");

        let mfr = sfield(&mut vm, "Landroid/os/Build;", "MANUFACTURER", "Ljava/lang/String;");
        assert!(matches!(mfr, Some(V::Ref(_))), "MANUFACTURER must be a string ref");
    }
}

#[cfg(test)]
mod wait_contract_tests {
    use super::*;

    /// negative Object.wait(timeout) is IllegalArgumentException —
    /// clamping converted arithmetic bugs into wait-forever hangs.
    #[test]
    fn wait_negative_timeout_throws() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let obj = host(&mut vm, "Ljava/lang/Object;", HostState::Empty);
        // cur_thread must be non-zero for the wait machinery.
        let t = host(&mut vm, "Ljava/lang/Thread;", HostState::Empty);
        if let V::Ref(th) = t {
            vm.cur_thread = th;
        }
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/lang/Object;",
            "wait",
            "(J)V",
            &[obj, V::I64(-3)],
        );
        assert!(r.is_err(), "negative wait timeout must throw IAE");
    }
}

#[cfg(test)]
mod fmt_float_tests {
    /// Oracle-verified java Double.toString/Float.toString vectors
    /// (cont.7362): the scientific/decimal threshold at 10^-3/10^7,
    /// shortest-round-trip digits, signed zero, subnormals — this
    /// formatting feeds every number-to-string conversion in every app.
    #[test]
    fn fmt_f64_java_tostring_vectors() {
        use crate::jdk::fmt_f64;
        let cases: &[(f64, &str)] = &[
            (1.0, "1.0"),
            (0.1, "0.1"),
            (100.0, "100.0"),
            (0.001, "0.001"),
            (9999999.0, "9999999.0"),
            (1e7, "1.0E7"),
            (12345678.0, "1.2345678E7"),
            (1e-4, "1.0E-4"),
            (1.5e300, "1.5E300"),
            (1.7976931348623157e308, "1.7976931348623157E308"),
            (-0.0, "-0.0"),
            (0.0, "0.0"),
            (f64::NAN, "NaN"),
            (f64::INFINITY, "Infinity"),
            (f64::NEG_INFINITY, "-Infinity"),
            (-42.5, "-42.5"),
            (0.5, "0.5"),
            (2.0e-3, "0.002"),
        ];
        for (v, want) in cases {
            assert_eq!(&fmt_f64(*v), want, "fmt_f64({v})");
        }
    }

    #[test]
    fn fmt_f32_java_tostring_vectors() {
        use crate::jdk::fmt_f32;
        let cases: &[(f32, &str)] = &[
            (1.07f32, "1.07"),
            (1.0f32, "1.0"),
            (0.1f32, "0.1"),
            (3.4028235e38f32, "3.4028235E38"),
            (1e7f32, "1.0E7"),
            (0.001f32, "0.001"),
        ];
        for (v, want) in cases {
            assert_eq!(&fmt_f32(*v), want, "fmt_f32({v})");
        }
    }
}

#[cfg(test)]
mod jul_level_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #166 — Logger.getLevel answered a constant INFO object;
    /// setLevel never round-tripped. java: getLevel returns the level
    /// object last set (or null when unset on a non-root logger — the
    /// effective level then inherits, but the accessor is exact).
    #[test]
    fn probe_logger_level_roundtrip() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const LG: &str = "Ljava/util/logging/Logger;";
        let name = jstr(&mut vm, "probe.jul");
        let logger = match crate::jdk::call(&mut vm, LG, "getLogger", "(Ljava/lang/String;)Ljava/util/logging/Logger;", &[name]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("getLogger unresolved"),
        };
        // default level is INFO (800) when never set explicitly
        let l0 = match crate::jdk::call(&mut vm, LG, "getLevel", "()Ljava/util/logging/Level;", &[logger]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("getLevel unresolved"),
        };
        if let V::Ref(lh) = l0 {
            match vm.heap.get(lh) {
                Some(Obj::Host { state: HostState::Slot(v), .. }) => {
                    assert_eq!(i32v(*v), 800, "default INFO 800")
                }
                _ => panic!("level not a slot"),
            }
        }
        // setLevel(FINE=500) round-trips the exact object
        let fine = host(&mut vm, "Ljava/util/logging/Level;", HostState::Slot(V::I32(500)));
        let _ = crate::jdk::call(&mut vm, LG, "setLevel", "(Ljava/util/logging/Level;)V", &[logger, fine]);
        let l1 = match crate::jdk::call(&mut vm, LG, "getLevel", "()Ljava/util/logging/Level;", &[logger]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("getLevel after set unresolved"),
        };
        assert!(matches!((l1, fine), (V::Ref(a), V::Ref(b)) if a == b), "exact level object round-trips");
        // and isLoggable honors the lowered level: FINE(500) now loggable
        let r = crate::jdk::call(&mut vm, LG, "isLoggable", "(Ljava/util/logging/Level;)Z", &[logger, fine]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "FINE loggable after setLevel(FINE)"),
            _ => panic!("isLoggable unresolved"),
        }
    }
}


#[cfg(test)]
mod source_hygiene_tests {
    /// Meta-guard: conflict markers must never persist in the jdk sources
    /// (the merge automation resolves them, and a slip once broke main —
    /// cont.8075). Scan the actual source files at test time.
    #[test]
    fn no_conflict_markers_in_jdk_sources() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/jdk");
        for entry in std::fs::read_dir(dir).expect("jdk source dir") {
            let entry = entry.expect("entry");
            let path = entry.path();
            if path.extension().and_then(|x| x.to_str()) != Some("rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("readable");
            for (n, line) in text.lines().enumerate() {
                assert!(
                    !line.starts_with("<<<<<<<")
                        && !line.starts_with("|||||||")
                        && !line.starts_with(">>>>>>>"),
                    "{}:{}: conflict marker persisted",
                    path.display(),
                    n + 1
                );
                // bare ======= lines are valid rust nowhere but appear in
                // conflicts — however `====` also appears in doc banners,
                // so only flag the exact 7-char form at column 0.
                assert!(
                    line != "=======",
                    "{}:{}: conflict separator persisted",
                    path.display(),
                    n + 1
                );
            }
        }
    }
}

#[cfg(test)]
mod probe_cfg_discipline_tests {
    /// Meta-guard: every `mod *_probe_tests` / `*_fuzz_tests` in the jdk
    /// sources must sit behind #[cfg(test)] — otherwise probe helpers
    /// compile into production and fail strict clippy (hard-won rule in
    /// AGENTS.md). Scan source text: the mod declaration line must be
    /// immediately preceded (ignoring blank lines) by #[cfg(test)].
    #[test]
    fn probe_modules_are_cfg_test() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/jdk");
        for entry in std::fs::read_dir(dir).expect("jdk source dir") {
            let entry = entry.expect("entry");
            let path = entry.path();
            if path.extension().and_then(|x| x.to_str()) != Some("rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("readable");
            let lines: Vec<&str> = text.lines().collect();
            for (n, line) in lines.iter().enumerate() {
                let t = line.trim();
                let is_probe_mod = t.starts_with("mod ")
                    && (t.contains("_probe_tests") || t.contains("_fuzz_tests"))
                    && !t.starts_with("mod tests");
                if !is_probe_mod {
                    continue;
                }
                // walk backwards past blank lines
                let mut k = n;
                let mut guarded = false;
                while k > 0 {
                    k -= 1;
                    let prev = lines[k].trim();
                    if prev.is_empty() {
                        continue;
                    }
                    guarded = prev == "#[cfg(test)]";
                    break;
                }
                assert!(
                    guarded,
                    "{}:{}: probe module `{t}` not behind #[cfg(test)]",
                    path.display(),
                    n + 1
                );
            }
        }
    }
}

#[cfg(test)]
mod pseudo_key_uniqueness_tests {
    /// Meta-guard: the pseudo-key space is unified — two different names
    /// must never share an offset (state collision) and one name must
    /// never carry two different offsets (the io.rs P_DATA2 split, found
    /// and unified in cont.8442). Scans pseudo-key constant declarations
    /// declarations across jdk sources. Documented shared-key exceptions
    /// are intentional cross-module aliases.
    #[test]
    fn pseudo_keys_are_unique() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/jdk");
        let mut by_offset: std::collections::HashMap<u32, std::collections::BTreeSet<String>> =
            std::collections::HashMap::new();
        let mut by_name: std::collections::HashMap<String, std::collections::BTreeSet<u32>> =
            std::collections::HashMap::new();
        let re = regex_lite_capture();
        for entry in std::fs::read_dir(dir).expect("jdk source dir") {
            let entry = entry.expect("entry");
            let path = entry.path();
            if path.extension().and_then(|x| x.to_str()) != Some("rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("readable");
            for line in text.lines() {
                if let Some((name, off)) = re(line) {
                    by_offset.entry(off).or_default().insert(name.clone());
                    by_name.entry(name).or_default().insert(off);
                }
            }
        }
        // intentional aliases: names designed to share one key
        let allowed_sharing: &[&[&str]] = &[&["P_TREE_COMPARATOR"]];
        let _ = allowed_sharing;
        for (off, names) in &by_offset {
            assert!(
                names.len() <= 1,
                "pseudo-key offset u32::MAX-{off} shared by unrelated names: {names:?}"
            );
        }
        for (name, offs) in &by_name {
            assert!(
                offs.len() <= 1,
                "pseudo-key {name} declared with inconsistent offsets: {offs:?}"
            );
        }
    }

    /// Inline-literal audit: pseudo keys written as raw `u32::MAX - N`
    /// literals (outside const declarations) must not collide with a
    /// const-declared key of a DIFFERENT purpose — the collision is
    /// invisible to the declaration scan. Documented intentional
    /// cross-site uses (same key, same purpose, read or written through
    /// the literal before/without importing the const) are allowlisted
    /// per offset; NEW overlaps fail the audit.
    #[test]
    fn inline_pseudo_key_literals_do_not_collide() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/jdk");
        let mut const_offs: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
        let mut inline: std::collections::HashMap<u32, Vec<(String, usize)>> =
            std::collections::HashMap::new();
        for entry in std::fs::read_dir(dir).expect("jdk source dir") {
            let entry = entry.expect("entry");
            let path = entry.path();
            if path.extension().and_then(|x| x.to_str()) != Some("rs") {
                continue;
            }
            let fname = path.file_name().unwrap().to_string_lossy().to_string();
            let text = std::fs::read_to_string(&path).expect("readable");
            for (ln, line) in text.lines().enumerate() {
                let is_const = line.contains("const ");
                let mut rest = line;
                while let Some(pos) = rest.find("u32::MAX -") {
                    let after = &rest[pos + "u32::MAX -".len()..];
                    let digits: String = after
                        .trim_start()
                        .chars()
                        .take_while(|c| c.is_ascii_digit())
                        .collect();
                    if let Ok(off) = digits.parse::<u32>() {
                        if is_const {
                            if let Some((name, _)) = parse_const_decl(line) {
                                const_offs.entry(off).or_insert(name);
                            }
                        } else {
                            inline.entry(off).or_default().push((fname.clone(), ln + 1));
                        }
                    }
                    rest = &after[digits.len()..];
                }
            }
        }
        // Same-purpose cross-site uses, verified when the audit was
        // introduced (cont.8453): monitor generation (lang.rs mirrors the
        // monitor lane), timer cancellation probed in tests, tree
        // comparator read in the dispatch layer, zip/deflate level keys
        // shared inside io lanes, unmodifiable backing read at dispatch,
        // proxy type, action/method carriers in android lanes.
        let allowed: &[u32] = &[1, 44, 401, 829, 917, 983, 1507, 1530, 1540, 1541, 1543, 5333];
        let mut violations: Vec<String> = Vec::new();
        for (off, sites) in &inline {
            if const_offs.contains_key(off) && !allowed.contains(off) {
                violations.push(format!(
                    "offset {off} (const {}) also used inline at {:?}",
                    const_offs[off],
                    &sites[..sites.len().min(2)]
                ));
            }
        }
        assert!(
            violations.is_empty(),
            "inline pseudo-key literals colliding with const keys: {violations:?}"
        );
    }

    fn parse_const_decl(line: &str) -> Option<(String, u32)> {
        let after = line.split("const ").nth(1)?;
        let name: String = after
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if !name.starts_with("P_") {
            return None;
        }
        let num = line.split("u32::MAX -").nth(1)?;
        let digits: String = num.chars().take_while(|c| c.is_ascii_digit()).collect();
        let off: u32 = digits.parse().ok()?;
        Some((name, off))
    }

    fn regex_lite_capture() -> impl Fn(&str) -> Option<(String, u32)> {
        |line: &str| {
            let line = line.trim();
            if !line.contains("const P_") || !line.contains("u32::MAX -") {
                return None;
            }
            let after = line.split("const ").nth(1)?;
            let name: String = after
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !name.starts_with("P_") {
                return None;
            }
            let num = line.split("u32::MAX -").nth(1)?;
            let digits: String = num.chars().take_while(|c| c.is_ascii_digit()).collect();
            let off: u32 = digits.parse().ok()?;
            Some((name, off))
        }
    }
}


#[cfg(test)]
mod host_supers_chain_integrity_tests {
    use super::host_supers_table;

    /// Every host-implemented framework class must chain to Object
    /// through the table alone — the invariant whose violation killed
    /// compose text measurement in 22+ apps (dex subclasses check-cast
    /// to framework grandparents; cont.10543l). Walk each probed class
    /// and require the walk to terminate at java/lang/Object without
    /// dead-ending on a class the table does not know.
    fn chain_reaches_object(leaf: &str) -> bool {
        let mut cur = leaf;
        for _ in 0..64 {
            if cur == "Ljava/lang/Object;" {
                return true;
            }
            let supers = host_supers_table(cur);
            if supers.is_empty() {
                return cur == "Ljava/lang/Object;";
            }
            // The last entry is the superclass chain link in the
            // table's convention (interfaces precede the class link).
            cur = supers[supers.len() - 1];
        }
        false
    }

    #[test]
    fn critical_framework_chains_reach_object() {
        for leaf in [
            "Landroid/text/TextPaint;",
            "Landroid/graphics/Paint;",
            "Landroid/text/style/CharacterStyle;",
            "Landroid/text/style/ClickableSpan;",
            "Landroid/text/style/ReplacementSpan;",
            "Landroid/text/style/MetricAffectingSpan;",
            "Landroid/view/ViewOutlineProvider;",
            "Landroid/view/View$BaseSavedState;",
            "Landroid/view/View$AccessibilityDelegate;",
            "Landroid/view/accessibility/AccessibilityNodeProvider;",
            "Landroid/app/AppComponentFactory;",
            "Landroid/graphics/drawable/Drawable$ConstantState;",
            "Landroid/widget/LinearLayout$LayoutParams;",
            "Landroid/view/ActionMode;",
            "Landroid/view/animation/AnimationSet;",
        ] {
            assert!(
                chain_reaches_object(leaf),
                "chain from {leaf} dead-ends before Object"
            );
        }
    }

    #[test]
    fn table_has_no_self_loops() {
        for leaf in [
            "Landroid/text/TextPaint;",
            "Landroid/view/View$BaseSavedState;",
            "Landroid/widget/LinearLayout$LayoutParams;",
        ] {
            let supers = host_supers_table(leaf);
            assert!(
                !supers.contains(&leaf),
                "{leaf} lists itself as a super — infinite chain walk"
            );
        }
    }
}
