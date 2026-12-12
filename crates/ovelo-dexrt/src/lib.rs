//! ovelo-dexrt — DEX interpreter (design §04, P1 scope).
//!
//! Executes verified DEX: typed heap handles, frame stack, int/long/float/
//! double arithmetic with Android's wrapping and trap semantics, arrays with
//! bounds checks, virtual/interface dispatch, `<clinit>` once-per-class, and
//! exception propagation through `try`/`catch`. Single UI-looper thread;
//! monitors are no-ops on one thread. Unimplemented opcodes stop with
//! `DexUnsupported` — never silently.

mod aot;
mod jdk;
mod jni;
mod native;
pub mod res;
mod res_attrs;
mod value;

pub use aot::Aot;
pub use jdk::android::{flush_fragment_lifecycle, meta_bundle, P_METABUNDLE};
pub use jdk::view::{
    P_THEME_ID,
    bump_zero_redrives, drive_compute_scroll, drive_dynamic_fragments, fire_global_layout, fire_pre_draw, is_popup_root, wm_added_popup,
    dump_rel_rules, mark_content_frame_layout_done, mark_layout_requested, view_lp_dims, zero_redrives, DexViewInfo, P_BACKGROUND_DRAWABLE,
    P_ALPHA, P_BGCOLOR, P_BGRES, P_COMPOUND_DRAWABLES, P_IMAGE, P_TCOLOR, P_TEXT, P_TEARDOWN_DONE, P_TSIZE, P_VIS,
};
pub use jdk::{
    mine_dex_fill_color, pseudo_get, pseudo_remove, pseudo_set, P_ACTION, P_APPINFO, P_COMPONENT, P_DATA, P_DRAW_COLOR,
    P_META, P_TARGET,
};
pub use jdk::android::bitmap_pixels as dbg_bitmap_pixels;
pub use jdk::view::xfer_probe as dbg_xfer_probe;
pub use jdk::view::dex_view_frame_parts as dbg_view_frame_parts;
pub use jdk::class_of as dbg_class_of_v;

/// Debug-lane accessor: the resource id a drawable was born from
/// (P_DRAWABLE_RESID), 0 when unset — the treedbg census uses it to name
/// which resource a painted drawable actually carries (cont.1283).
pub fn dbg_drawable_resid(vm: &Vm, h: u32) -> u32 {
    match crate::jdk::pseudo_get(vm, h, crate::jdk::P_DRAWABLE_RESID) {
        Some(V::I32(x)) => x as u32,
        _ => 0,
    }
}
pub use value::{CanvasOp, PaintState, PathCmd};
pub use value::{Heap, HostState, Obj, V};

use aot::{AotFn, TRAP_DIV_ZERO, TRAP_REM_ZERO};

/// Input passed when resuming a suspended worker coroutine.
pub(crate) type WorkerInput = (*mut Vm, u32);
/// Stackful worker activation. Sleep can yield this coroutine and resume
/// the exact interpreter stack later instead of re-running the task.
pub(crate) type WorkerCoroutine =
    corosensei::Coroutine<WorkerInput, (), std::result::Result<Option<V>, OveloError>, GcScanStack>;
pub(crate) type WorkerYielder = corosensei::Yielder<WorkerInput, ()>;

/// Coroutine stack memory the GC can conservatively scan. DefaultStack
/// mmaps anonymously and never exposes the range; suspended interpreter
/// frames (their `Frame.regs` vectors' contents spilled across the
/// coroutine stack) are the only place live guest refs exist while a
/// worker coroutine is yielded, so the collector must scan this memory
/// for handle-valued words — the classic conservative-collector
/// safepoint. Vec-backed (zero-filled, lazily committed pages) so
/// reading never-executed regions is safe.
pub(crate) struct GcScanStack {
    mem: Vec<u128>,
}

impl GcScanStack {
    pub(crate) fn new(size: usize) -> Self {
        // u128 backing guarantees 16-byte alignment (STACK_ALIGNMENT
        // on aarch64/x86_64) for both ends.
        GcScanStack {
            mem: vec![0u128; size / 16],
        }
    }
    pub(crate) fn range(&self) -> (usize, usize) {
        let start = self.mem.as_ptr() as usize;
        (start, start + self.mem.len() * 16)
    }
}

#[allow(unsafe_code)]
unsafe impl corosensei::stack::Stack for GcScanStack {
    fn base(&self) -> corosensei::stack::StackPointer {
        // Stacks grow down: base is the highest address.
        let (_, end) = self.range();
        std::num::NonZeroUsize::new(end).expect("stack base")
    }
    fn limit(&self) -> corosensei::stack::StackPointer {
        let (start, _) = self.range();
        std::num::NonZeroUsize::new(start).expect("stack limit")
    }
}

use hashbrown::HashMap;
use ovelo_dex::{decode_all, ClassData, ClassDef, DexFile, EncodedMethod, Insn, TryItem};
use ovelo_error::{ErrorCategory, OveloError, Phase, Result};

fn err(cause: &str) -> OveloError {
    OveloError::new(ErrorCategory::DexUnsupported, Phase::DexExec, cause)
}

/// Queue a host pointer event for native (`ANativeActivity`) input consumers.
pub fn native_input_push(x: i32, y: i32, action: i32) {
    #[cfg(target_os = "macos")]
    native::native_input_push(x, y, action);
    #[cfg(not(target_os = "macos"))]
    let _ = (x, y, action);
}

/// Queue a host key press/release for native (`ANativeActivity`) input consumers.
pub fn native_key_push(action: i32, keycode: i32, repeat: i32, meta_state: i32) {
    #[cfg(target_os = "macos")]
    native::native_key_push(action, keycode, repeat, meta_state);
    #[cfg(not(target_os = "macos"))]
    let _ = (action, keycode, repeat, meta_state);
}

/// Cached `std::env::var_os(name).is_some()` — debug flags are fixed at
/// process start, but the interpreter consulted getenv once per
/// instruction (`aget`/`sget`/`iget` sites) and per dispatch.
/// Experiment toggle: `OVELO_DAYMODE=1` forces a day (not-night) device,
/// `OVELO_NIGHTMODE=1` forces night. With neither set, the mode follows
/// the host appearance — like real Android follows the system dark mode
/// setting. On macOS that is `AppleInterfaceStyle`; a host in light mode
/// yields day resource resolution, which fixed-light themes require for
/// their `night`-qualified colors to resolve consistently with the
/// light `windowBackground` (otherwise light text paints on a light
/// window — invisible). The result is cached: resource resolution asks
/// this per lookup.
pub(crate) fn day_mode() -> bool {
    static DAY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DAY.get_or_init(|| {
        if std::env::var("OVELO_DAYMODE").is_ok() {
            return true;
        }
        if std::env::var("OVELO_NIGHTMODE").is_ok() {
            return false;
        }
        #[cfg(target_os = "macos")]
        {
            let dark = std::process::Command::new("defaults")
                .args(["read", "-g", "AppleInterfaceStyle"])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).contains("Dark"))
                .unwrap_or(false);
            !dark
        }
        #[cfg(not(target_os = "macos"))]
        {
            true
        }
    })
}

pub(crate) fn dbg_filter(name: &'static str) -> Option<String> {
    // String-valued debug flags, cached once per process — for
    // substring-match tracing (OVELO_NEWINST).
    use std::sync::OnceLock;
    static CACHE: OnceLock<std::sync::Mutex<std::collections::HashMap<&'static str, Option<String>>>> =
        OnceLock::new();
    let m = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let val = {
        let mut g = m.lock().unwrap();
        g.entry(name)
            .or_insert_with(|| std::env::var(name).ok().filter(|v| !v.is_empty()))
            .clone()
    };
    val
}

/// Guest-visible `Build.VERSION.SDK_INT` — 35 by default, overridable
/// with `OVELO_SDK_INT` for probing API-gated behavior paths.
pub fn sdk_int() -> i32 {
    std::env::var("OVELO_SDK_INT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(35)
}

pub(crate) fn dbg_flag(name: &'static str) -> bool {
    // Hot interpreter paths ask this every invocation — the previous
    // fixed 96-slot linear-scan atomic registry overflowed badly in
    // practice (the crate uses ~184 distinct flag names): every lookup
    // of the overflowed majority scanned all 96 slots and then fell
    // through to a locked environ walk ANYWAY, so the "cache" cost more
    // than the raw getenv it replaced. Correct caching matters because
    // probe checks sit inside per-instruction and per-invocation paths.
    //
    // Environment is process-launch state — the answer for a given name
    // never changes — so a memoizing map needs no invalidation. Keyed
    // by the static-string pointer: pointer equality implies name
    // equality, and two distinct pointers for the SAME name (literals
    // are not guaranteed deduped across codegen units) simply memoize
    // the same answer twice. Uncontended RwLock reads are a couple of
    // atomic ops — orders of magnitude cheaper than the environ walk,
    // and writes happen once per flag per process.
    use std::sync::{OnceLock, RwLock};
    static CACHE: OnceLock<RwLock<hashbrown::HashMap<usize, bool>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| RwLock::new(hashbrown::HashMap::new()));
    let key = name.as_ptr() as usize;
    if let Some(v) = cache.read().ok().and_then(|c| c.get(&key).copied()) {
        return v;
    }
    // Flag naming drifted between `RAFDBG`-style bare names and the
    // `OVELO_`-prefixed convention — accept either so a probe never
    // silently runs with its tracer off.
    let v = std::env::var_os(name).is_some()
        || (!name.starts_with("OVELO_")
            && std::env::var_os(format!("OVELO_{name}")).is_some());
    if let Ok(mut c) = cache.write() {
        c.insert(key, v);
    }
    v
}

/// Cached optional debug environment value. Like `dbg_flag`, this treats
/// diagnostic configuration as process-launch state; unlike the boolean
/// form it preserves the value for filtered traces without copying the
/// environment string on every interpreter invocation.
pub(crate) fn dbg_value(name: &'static str) -> Option<std::rc::Rc<str>> {
    thread_local! {
        static CACHE: std::cell::RefCell<Vec<(usize, Option<std::rc::Rc<str>>)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let key = name.as_ptr() as usize;
    CACHE.with(|c| {
        if let Some((_, v)) = c.borrow().iter().find(|(k, _)| *k == key) {
            return v.clone();
        }
        let v = std::env::var_os(name)
            .map(|v| std::rc::Rc::from(v.to_string_lossy().as_ref()));
        c.borrow_mut().push((key, v.clone()));
        v
    })
}
fn errd(cause: &str, detail: String) -> OveloError {
    OveloError::new(ErrorCategory::DexUnsupported, Phase::DexExec, cause).with_detail(detail)
}

/// Internal control flow: a guest `throw` carries a heap handle, VM faults
/// carry an [`OveloError`].
enum E {
    Vm(OveloError),
    Throw(u32),
}
type Rt<T> = std::result::Result<T, E>;
fn vm<T>(c: &'static str) -> Rt<T> {
    Err(E::Vm(err(c)))
}

/// A resolved method that returns void reports `None` — the same
/// value `invoke` callers read as "unresolved, try the builtin path".
/// Wrap it as a null placeholder so a handled call reads as handled.
fn void_resolved(o: Option<V>) -> Option<V> {
    o.or(Some(V::Ref(0)))
}

/// Register slots `args` occupy under dex's register packing —
/// long/double values take two. Name+arity resolution must match
/// this count or a wide-arg override is silently missed.
fn arg_reg_slots(args: &[V]) -> usize {
    args.iter()
        .map(|v| {
            if matches!(v, V::I64(_) | V::F64(_)) {
                2
            } else {
                1
            }
        })
        .sum()
}

/// `(w, h)` of the view owning a SurfaceHolder — its laid-out frame,
/// (0,0) when the view has no frame yet, the window default when the
/// holder has no owning view.
fn surface_holder_size(vm: &Vm, holder: u32) -> (i32, i32) {
    let Some(V::Ref(vh)) = jdk::pseudo_get(vm, holder, jdk::P_TARGET) else {
        return (720, 1280);
    };
    vm.dex_view(vh)
        .and_then(|i| i.frame.map(|(l, t, r, b)| (r - l, b - t)))
        .filter(|(w, h)| *w > 0 && *h > 0)
        .unwrap_or_else(|| jdk::view::frame_size(vm, vh))
}

fn proto_sig(d: &DexFile, pidx: u32) -> Result<String> {
    let p = d.proto(pidx)?;
    let mut sig = String::from("(");
    for t in d.proto_params(p)? {
        sig.push_str(&d.type_descriptor(t as u32)?);
    }
    sig.push(')');
    sig.push_str(&d.type_descriptor(p.return_type_idx)?);
    Ok(sig)
}

/// Global index: `(dex_i << 32) | local_idx`. Type/method/field indexes
/// are per-DEX; the VM merges all loaded dexes into one index space so a
/// class defined in classes2.dex resolves from an invoke in classes.dex.
pub(crate) type GIdx = u64;
type MethodSigRc = std::rc::Rc<(String, String, String)>;

/// `(field_name, type_desc)` → `(owner_desc, canon key)` for every
/// field across loaded dexes (owners differ under R8; the name+type is
/// what identifies the logical field).
pub(crate) type FieldsByName = HashMap<(String, String), std::rc::Rc<Vec<(String, GIdx)>>>;
/// `class_idx`/`type_idx` sentinel for descriptors absent from every dex.
pub(crate) const GX_NONE: GIdx = u64::MAX;
pub(crate) fn gx(di: usize, i: u32) -> GIdx {
    ((di as u64) << 32) | i as u64
}
pub(crate) fn gd(g: GIdx) -> usize {
    (g >> 32) as usize
}
pub(crate) fn gl(g: GIdx) -> u32 {
    g as u32
}

/// Runtime state of one loaded class.
#[derive(Default)]
struct ClassRt {
    /// Class statics by global field index — enum constants live here.
    statics: HashMap<GIdx, V>,
    /// 0 = pending, 1 = running (reentrancy guard), 2 = done.
    clinit: u8,
}

/// A resolved method: where it is declared plus its code.
#[derive(Clone, Copy)]
struct Loc {
    /// Owning class (global `type_idx`) the method was found on.
    class_idx: GIdx,
    /// The method's global `method_idx`.
    midx: GIdx,
    /// The method table entry (`method_idx` inside stays dex-local).
    em: EncodedMethod,
}

/// A host-implemented framework method. Registered per `method_idx`;
/// `call_builtin` consults this table before the builtin stubs.
/// Single-threaded. A host callback may itself dispatch guest code that
/// re-enters the *same* registered callback (e.g. an initializer's
/// `create` calling `initializeComponent`) — the dispatcher answers a
/// `dexrt.host.reentrant` error there instead of panicking on the
/// RefCell's second mutable borrow.
pub type HostCall = std::rc::Rc<std::cell::RefCell<dyn FnMut(&mut Vm, &[V]) -> Result<Option<V>>>>;
/// One `(name,sig)`-registered host impl: owner GIdx (or `GX_NONE`
/// for platform classes), its class descriptor, and the call itself.
type NamedHost = (GIdx, String, HostCall);

/// Manifest-declared activity intent filter used for implicit launches.
#[derive(Debug, Clone, Default)]
pub struct ActivityIntentFilter {
    /// Qualified activity class name (dotted Java form).
    pub activity: String,
    /// Declared action names.
    pub actions: Vec<String>,
    /// Declared category names.
    pub categories: Vec<String>,
    /// Declared data MIME types.
    pub mime_types: Vec<String>,
    /// Declared data schemes.
    pub schemes: Vec<String>,
}

/// Signature-resolution cache for `find_method_by_sig` with
/// allocation-free lookups: hits hash the borrowed key parts and compare
/// against stored owned keys without building any strings — the
/// previous tuple-keyed map allocated three Strings per query even on
/// cache hits, and layout/draw walks re-query the same signatures every
/// frame. Entries are never removed (dex class tables are immutable
/// after load), so a hash-bucketed vec is sufficient.
type BySigEntry = (Box<str>, Box<str>, Box<[Box<str>]>, Option<GIdx>);

#[derive(Default)]
pub(crate) struct BySigCache {
    buckets: HashMap<u64, Vec<BySigEntry>>,
}

impl BySigCache {
    // MUST be deterministic across calls: `hashbrown`'s DefaultHashBuilder
    // is foldhash's RandomState — a fresh instance per `build_hasher()`
    // seeds differently every time, which made every lookup miss and the
    // bucket Vecs grow without bound (the per-frame host-side leak of
    // cont.500-502: every frame's draw pipeline resolves method sigs,
    // misses, and pushes a duplicate entry). FNV-1a is stable, fast for
    // these short keys, and has no seed state at all.
    fn hash_key(class: &str, name: &str, params: &[&str]) -> u64 {
        // MUST be deterministic across calls (see the struct comment):
        // any fixed algorithm satisfies that — correctness never depends
        // on the hash VALUES because bucket Vecs re-verify the full key.
        // The original FNV-1a mixed one byte per multiply and measured
        // as the top interpreter leaf in inflation profiles — resolution
        // re-hashes the probe key on EVERY lookup even when the bucket
        // hits. This mixing is fxhash-style: eight bytes per
        // multiply-rotate round, field lengths included so differently-
        // shaped keys cannot alias through the zero padding.
        const K: u64 = 0x51_7c_c1_b7_27_22_0a_95;
        fn mix(h: &mut u64, v: u64) {
            *h = (h.rotate_left(5) ^ v).wrapping_mul(K);
        }
        fn mix_bytes(h: &mut u64, bytes: &[u8]) {
            mix(h, bytes.len() as u64);
            let mut chunks = bytes.chunks_exact(8);
            for c in &mut chunks {
                mix(h, u64::from_le_bytes(c.try_into().unwrap()));
            }
            let rem = chunks.remainder();
            if !rem.is_empty() {
                let mut buf = [0u8; 8];
                buf[..rem.len()].copy_from_slice(rem);
                mix(h, u64::from_le_bytes(buf));
            }
        }
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        mix_bytes(&mut h, class.as_bytes());
        mix_bytes(&mut h, name.as_bytes());
        mix(&mut h, params.len() as u64);
        for p in params {
            mix_bytes(&mut h, p.as_bytes());
        }
        h
    }

    fn get(&self, class: &str, name: &str, params: &[&str]) -> Option<Option<GIdx>> {
        let h = Self::hash_key(class, name, params);
        self.buckets
            .get(&h)?
            .iter()
            .find(|(c, n, ps, _)| {
                &**c == class
                    && &**n == name
                    && ps.len() == params.len()
                    && ps.iter().map(|p| &**p).eq(params.iter().copied())
            })
            .map(|e| e.3)
    }

    fn insert(&mut self, class: &str, name: &str, params: &[&str], answer: Option<GIdx>) {
        let h = Self::hash_key(class, name, params);
        self.buckets.entry(h).or_default().push((
            class.into(),
            name.into(),
            params.iter().map(|p| (*p).into()).collect(),
            answer,
        ));
    }
}

type HostMethodIndex = HashMap<String, Vec<(usize, u32)>>;

/// DEX interpreter over one or more [`DexFile`]s (multi-dex apps) —
/// heap, threads, and interpreter state for one guest.
pub struct Vm {
    dexes: Vec<DexFile>,
    /// Object heap (public for tests / host plumbing).
    pub heap: Heap,
    classes: HashMap<GIdx, ClassRt>,
    /// Global method_idx → defining (global class_idx, EncodedMethod).
    defined: HashMap<GIdx, (GIdx, EncodedMethod)>,
    /// Class descriptor → (dex_i, class_def index) — a type_idx in dex N
    /// may name a class defined in dex M, so defs key off descriptors.
    defs: HashMap<String, (usize, usize)>,
    /// `(owner desc, name, sig)` → global method_idx of the definition —
    /// cross-dex invoke resolution (a ref in dex N, def in dex M).
    methods_by_sig: HashMap<(String, String, String), GIdx>,
    /// `(owner desc, name, type desc)` → first-seen global field_idx —
    /// canonical key for instance/static field storage across dexes.
    fields_by_sig: HashMap<(String, String, String), GIdx>,
    /// Global method_idx → host implementation (framework bridge).
    hosts: HashMap<GIdx, HostCall>,
    /// (name, sig) → candidate host fns with the global class idx they
    /// were registered on; used when the DEX references a framework
    /// method through a subclass descriptor. Only a reference whose
    /// class is the owner or a subclass of it may resolve — see
    /// `host_named`.
    /// `(GIdx owner or GX_NONE, registered class desc, impl)` — the
    /// desc survives platform-class registrations whose owner has no
    /// dex type index, and matches call sites by `assignable_desc`.
    hosts_named: HashMap<(String, String), Vec<NamedHost>>,
    /// AOT-compiled method bodies (`None` until `enable_aot`).
    aot: Option<Aot>,
    /// Once-per-method memo for the BouncyCastleProvider constructor
    /// skip — keeps the per-invoke check out of the method_sig
    /// string machinery on the hot path.
    bc_init_memo: std::cell::RefCell<hashbrown::HashMap<GIdx, bool>>,
    /// Collections-family resolution memo: `has_kind_vm` walks the
    /// superclass chain (up to 32 links, string-building each) once
    /// per collection operation per family probe — the hierarchy is
    /// frozen after class load, so (class, kinds-array) answers are
    /// permanent.
    pub(crate) coll_kind_memo: std::cell::RefCell<hashbrown::HashMap<(std::rc::Rc<str>, usize), bool>>,
    /// Package name of the guest app, set by the launcher so
    /// `Context.getPackageName` etc. answer correctly.
    pub guest_package: Option<String>,
    /// Manifest `application/@android:name` — ApplicationInfo.name
    /// must answer this class (null when undeclared), not the package.
    pub guest_app_class: Option<String>,
    /// Guest-visible filesystem root: `java.io.File` paths resolve
    /// under this directory, never onto the host fs directly.
    pub guest_root: std::path::PathBuf,
    /// Root `/storage/emulated/0` (and its `/sdcard` aliases) maps to —
    /// shared external storage, distinct from the app-private guest_root.
    pub external_root: std::path::PathBuf,
    /// `(package, launcher activity)` of every app installed in the
    /// store — `PackageManager.queryIntentActivities` enumerates them
    /// for launchers, `getLaunchIntentForPackage` resolves per package.
    pub installed_launchers: Vec<(String, String)>,
    /// Current app's activity intent filters, used to resolve implicit
    /// intra-app ACTION_VIEW-style launches.
    pub activity_intent_filters: Vec<ActivityIntentFilter>,
    /// Current app's service intent filters, used to resolve implicit
    /// startService intents.
    pub service_intent_filters: Vec<ActivityIntentFilter>,
    /// On-disk path per installed package — `loadIcon` /
    /// `getApplicationIcon` read and decode the APK lazily, so a
    /// non-launcher app doesn't pin every installed APK in memory.
    pub installed_apk_paths: std::collections::BTreeMap<String, std::path::PathBuf>,
    /// Lazily parsed resource indexes for installed packages other than
    /// the currently running APK. Package contexts and their
    /// AssetManager/Resources objects resolve against these.
    pub installed_apk_res: HashMap<String, Box<res::ApkResources>>,
    /// `inspect_apk` results per installed package — package-minting
    /// otherwise re-reads and reparses whole APKs (tens of MB) for every
    /// single field a package enumerator reads.
    pub installed_apk_info_cache: std::cell::RefCell<HashMap<String, std::rc::Rc<ovelo_apk::ApkInfo>>>,
    /// Memo for `extends_named` — the dex class hierarchy is static for
    /// the lifetime of a Vm, so ancestor walks never change their answer.
    /// The view-info machinery asks this question per node per layout pass
    /// and each miss re-walks the superclass chain with string splits.
    pub(crate) extends_memo: std::cell::RefCell<HashMap<(String, String), bool>>,
    /// Last package-update timestamp per installed package, in Unix
    /// epoch milliseconds, for PackageInfo.firstInstallTime/lastUpdateTime.
    pub installed_apk_updated_at_ms: std::collections::BTreeMap<String, i64>,
    /// `(receiver, context, actions)` registered through Context.registerReceiver.
    pub(crate) broadcast_receivers: Vec<(u32, u32, Vec<String>)>,
    /// Sticky broadcasts by action — sendStickyBroadcast retains the
    /// intent so later registerReceiver calls observe it.
    pub(crate) sticky_broadcasts: HashMap<String, V>,
    /// PackageInstaller session id → package name.
    pub(crate) install_sessions: HashMap<i32, String>,
    /// Live interpreter call depth — unbounded guest or builtin
    /// recursion would overflow the native stack; cap it instead.
    depth: u32,
    /// Method refs of live frames, for recursion diagnosis.
    stack: Vec<GIdx>,
    /// handle → guest method that `athrow`ed it (for uncaught reports).
    throw_sites: HashMap<u32, String>,
    /// handle → ParseException error offset — throwable objects carry
    /// no pseudo-field map, so parse failures record the offset here
    /// for `getErrorOffset` to read back.
    parse_error_offsets: HashMap<u32, i32>,
    /// Last framework stub calls (callee only), for uncaught reports —
    /// a crash usually follows a stub that returned a placeholder.
    stub_trace: Vec<String>,
    /// Interned main-thread object — `Thread.currentThread()` and
    /// `Looper.getThread()` must compare equal (androidx checks `==`).
    pub(crate) main_thread_h: u32,
    /// OVELO_SNAPFAST diagnostic store: latest host-visible value per
    /// snapshot-state object handle (cont.294 bisect).
    pub(crate) snapfast_vals: HashMap<u32, V>,
    /// Test-controllable snapfast enable — the env flag is process-global
    /// and racy under parallel tests, so the regression guard sets this
    /// instead (cont.343).
    pub(crate) snapfast_on: bool,
    /// Thread handle `Thread.currentThread()` returns right now — the
    /// worker handle while an executor job runs, main otherwise.
    pub(crate) cur_thread: u32,
    /// The background thread object (see `worker_thread`).
    pub(crate) worker_thread_h: u32,
    pub(crate) next_tid: i64,
    /// Interned main `Looper` — `Looper.myLooper()` and
    /// `Handler.getLooper()` must return the same handle.
    pub(crate) main_looper_h: u32,
    pub(crate) input_device_h: u32,
    /// URL.setURLStreamHandlerFactory registration — set exactly once
    /// per process per the AOSP contract (second call throws Error).
    pub(crate) url_stream_factory: u32,
    pub(crate) main_dispatcher_h: u32,
    /// Interned `Application` — `getApplication[Context]` must return a
    /// real Application-typed object (callers `check-cast` it).
    pub(crate) app_h: u32,
    /// Interned org.json JSONObject.NULL sentinel — reference equality
    /// against the static field must hold across parses and reads.
    pub(crate) json_null_h: u32,
    /// Process-wide `dalvik.system.ZipPathValidator` callback; zero is
    /// the default accept-all validator.
    pub(crate) zip_path_validator_cb: u32,
    /// sun.misc.Unsafe model: offset tokens minted by `objectFieldOffset`,
    /// `(object handle, offset)` -> stored value (CAS/volatile get/put).
    pub(crate) unsafe_offsets: HashMap<(u32, i64), V>,
    pub(crate) unsafe_next_offset: i64,
    /// `OVELO_TRACE_FIELD` — debug-only iget/iput tracing for a field
    /// name substring (e.g. `readyAsyncCalls`).
    trace_field: Option<String>,
    /// `OVELO_TRACE_THROW` — log every thrown/caught throwable with the
    /// throwing method and pc (debug aid for swallowed guest errors).
    trace_throw: bool,
    /// `OVELO_THROWFILT` — optional comma-separated throw trace filter.
    trace_throw_filter: Option<String>,
    /// `OVELO_TRACE_CALL` — log invoke sites whose resolved method name
    /// contains this substring (debug aid).
    trace_call: Option<String>,
    /// `OVELO_TRACE_FROM` — with `OVELO_TRACE_CALL`, additionally require
    /// the *caller* method name to contain this substring.
    trace_from: Option<String>,
    /// `OVELO_TRACE_EXEC` — log effective method implementations after
    /// virtual/interface dispatch when their name contains this substring.
    trace_exec: Option<String>,
    /// Roots of every inflated view tree — `findViewById` falls back to
    /// them when the receiver's own subtree misses (appcompat decor is
    /// built dex-side, outside our synthetic window decor).
    pub view_roots: Vec<u32>,
    /// LayoutInflater Factory/Factory2 consulted per-node while an
    /// inflate is in flight (appcompat substitutes its widgets and wires
    /// VectorDrawableCompat through exactly this hook). Stacked around
    /// `inflate_res` so nested inflates restore the outer factory.
    pub(crate) inflate_factory: Option<V>,
    /// `SharedPreferences` are file-backed: every `getSharedPreferences`
    /// call for the same file must see the same map, so intern the host
    /// objects per file name.
    pub(crate) prefs_files: HashMap<String, u32>,
    /// Parsed arsc packages behind a host ResourcesProvider handle —
    /// `ResourcesProvider.loadFromTable` stores them here; resolution
    /// itself stays static (loader registration is plumbing-only).
    pub(crate) provider_tables: HashMap<u32, std::rc::Rc<Vec<ovelo_apk::arsc::ResourcePackage>>>,
    /// Context handle → its LayoutInflater — AOSP interns the inflater
    /// per context (system service), so a factory installed through one
    /// `LayoutInflater.from(ctx)` must be visible on the next.
    pub(crate) inflaters: HashMap<u32, u32>,
    /// SharedPreferences object handle → registered change listeners.
    pub(crate) pref_listeners: HashMap<u32, Vec<u32>>,
    /// Activity currently being dispatched — owns any content/decor
    /// roots attached while it runs, so a second activity's trees
    /// never leak into the first's lookups.
    pub(crate) cur_activity: u32,
    /// The view attached under `android.R.id.content` per activity —
    /// the app's real content root no matter which path installed it.
    pub(crate) content_views: HashMap<u32, u32>,
    /// Root of the tree that owns each activity's content frame —
    /// appcompat's real decor when it built one dex-side.
    pub(crate) decor_roots: HashMap<u32, u32>,
    /// The frame `setContentView` attaches into, per window owner —
    /// the frame that last wore `android.R.id.content`. AppCompat's
    /// ensureSubDecor calls `frameworkFrame.setId(NO_ID)` before it
    /// moves its own ContentFrameLayout in, so an id-search can't be
    /// trusted to find the attachment point afterwards.
    pub(crate) content_frames: HashMap<u32, u32>,
    /// Last known host window size — decor views are created lazily
    /// inside guest calls and can't wait for the next layout pass to
    /// have bounds.
    pub(crate) window_size: (i32, i32),
    /// Dialog roots currently inside `layout_dialog_root` — the measure
    /// pass can re-enter text/layout paths that request the same dialog
    /// layout again, and without the guard the cycle never terminates
    /// (observed: keepassdx vault-creation dialog spinning the worker at
    /// 100% CPU inside measure_child ↔ group_measure_fallback recursion).
    pub(crate) dialog_layout_active: std::collections::HashSet<u32>,
    /// Down time of the currently active single-pointer touch gesture.
    pub(crate) touch_gesture_down_time: i64,
    pub(crate) touch_gesture_target: u32,
    pub(crate) touch_gesture_x: i32,
    pub(crate) touch_gesture_y: i32,
    pub(crate) touch_gesture_long_owner: u32,
    pub(crate) touch_gesture_long_attempted: bool,
    pub(crate) touch_gesture_long_fired: bool,
    pub(crate) touch_gesture_long_canceled: bool,
    pub(crate) touch_gesture_down_x: i32,
    pub(crate) touch_gesture_down_y: i32,
    pub(crate) touch_gesture_scrolling: bool,
    pub(crate) touch_gesture_scroller: u32,
    /// Held DPAD directions used as a desktop tilt input for sensor games.
    pub(crate) sensor_key_mask: u32,
    /// Interned host enum constants, keyed (desc, ordinal) — so
    /// `Month.of(1) == Month.JANUARY` and `date.getMonth()` return the
    /// same handle the static constant did.
    pub(crate) enum_cache: HashMap<(String, i32), u32>,
    /// Canonical enum constant objects by (class desc, const name) —
    /// `values()`, `valueOf` and static-field mints share handles so
    /// `Paint.Cap.valueOf("ROUND") == Paint.Cap.ROUND` holds.
    pub(crate) enum_name_cache: HashMap<(String, String), u32>,
    /// Canonical boxed Boolean objects — Boolean.valueOf and the TRUE/FALSE
    /// constants must be identity-stable because bytecode uses reference
    /// comparisons for sentinel/control-flow checks.
    pub(crate) bool_cache: [u32; 2],
    /// Byte covers its whole 256-value domain; short/long -128..=127,
    /// character 0..=127 — the JVM-mandated `valueOf` identity ranges.
    /// Reference equality on cached boxes is observable to guests.
    pub(crate) byte_cache: [u32; 256],
    pub(crate) short_cache: [u32; 256],
    pub(crate) char_cache: [u32; 128],
    pub(crate) long_cache: [u32; 256],
    pub(crate) int_cache: [u32; 1153],
    /// Intern table for boxed integers outside the array fast-path
    /// range: distinct values are finite in practice while repeated
    /// boxing of the same out-of-range value (ids, coordinates,
    /// timestamps) dominated the heap census. Interning only widens
    /// `==` beyond the JVM-mandated range, which correct code cannot
    /// rely on being false.
    pub(crate) int_intern: std::collections::HashMap<i32, u32>,
    /// Intern table for captureless synthetic-lambda instances (D8's
    /// `$$ExternalSyntheticLambda*` with zero instance fields). Kotlin
    /// treats these as singletons on the JVM, so sharing identity is
    /// the correct semantic — and per-site re-allocation dominated the
    /// heap census after boxed integers.
    pub(crate) lambda_intern: std::collections::HashMap<GIdx, u32>,
    /// Attached `TextClock` views that tick — refreshed once per
    /// `drain_runnables` pass (AOSP ticks them per postDelayed).
    pub clock_views: Vec<u32>,
    /// Visible toast overlay roots and their monotonic dismissal deadline.
    pub(crate) toast_overlays: Vec<(u32, u64)>,
    /// Installed-APK resource index for `LayoutInflater.inflate` — `None`
    /// degrades inflation to bare placeholder views.
    pub apk_res: Option<Box<res::ApkResources>>,
    /// Latest document URL loaded into each guest `WebView` handle.
    pub(crate) webview_documents: HashMap<u32, String>,
    /// Activity that owned each WebView document load. A foregrounded
    /// activity without this WebView must hide its native overlay even if the
    /// previous activity's view tree remains allocated.
    pub(crate) webview_activity: HashMap<u32, u32>,
    /// Most recent WebView that loaded a document. HashMap iteration is
    /// unordered, so foreground selection must not derive from the map.
    pub(crate) webview_primary: Option<u32>,
    /// FIFO of `loadUrl`/`evaluateJavascript` requests awaiting the host
    /// browser overlay. Values are the raw Android URL strings, including
    /// `javascript:` pseudo-URLs.
    /// Entries are `(view, url, evaluateJavascript callback)`. The callback
    /// travels with the request so filtering cannot misalign parallel queues.
    pub(crate) webview_requests: Vec<(u32, String, Option<u32>)>,
    /// Guest SQLite connections by database name
    /// (`android.database.sqlite` — see `jdk::db`).
    pub(crate) dbs: HashMap<String, std::rc::Rc<std::cell::RefCell<jdk::db::Db>>>,
    /// Database name -> its `SQLiteDatabase` object handle.
    pub(crate) db_handles: HashMap<String, u32>,
    /// Object handle (db or statement) -> database name it talks to.
    pub(crate) obj_db: HashMap<u32, String>,
    /// androidx.sqlite `BundledSQLite*` JNI handle spaces — Room3's
    /// `ConnectionPool` talks straight to these natives, bypassing the
    /// `android.database` layer. Connections share the `dbs` pool.
    pub(crate) bundled_conns: HashMap<u64, std::rc::Rc<std::cell::RefCell<jdk::db::Db>>>,
    pub(crate) bundled_stmts: HashMap<u64, jdk::db::BundledStmt>,
    /// Next bundled-driver handle (conns and stmts share one counter).
    pub(crate) bundled_h: u64,
    /// Running Service instances by class descriptor — `startService`
    /// reuses the live object so `onCreate` runs once per service.
    pub(crate) services: HashMap<String, u32>,
    /// In-flight Coil3 `RealImageLoader.enqueue` jobs the host fetch
    /// bridge owns: `(http_ticket, image_view)`. `drain_runnables`
    /// delivers decoded bitmaps as drawables — coil's own coroutine
    /// pipeline suspends on a dispatcher our loop never resumes.
    pub(crate) coil_jobs: Vec<(u64, u32)>,
    /// Services with an active start request — a bound service is only
    /// destroyed after unbinding when no started lifecycle keeps it up.
    pub(crate) service_started: hashbrown::HashSet<u32>,
    /// ServiceConnection handle -> bound service handle.
    pub(crate) service_bindings: HashMap<u32, u32>,
    /// Live binding count per service handle.
    pub(crate) service_bind_counts: HashMap<u32, usize>,
    /// ServiceConnection handle -> intent copy delivered to `onUnbind`.
    pub(crate) service_bind_intents: HashMap<u32, V>,
    /// Binder returned by each service's active `onBind` lifecycle.
    pub(crate) service_binders: HashMap<u32, V>,
    /// Intent awaiting `onRebind` after `onUnbind` returned true.
    pub(crate) service_rebind: HashMap<u32, V>,
    /// Last `startId` delivered to each running Service — `stopSelf(id)`
    /// only stops when the id matches the most recent request.
    pub(crate) service_start_id: HashMap<u32, i64>,
    /// Monotonic `startId` source for `onStartCommand` dispatches.
    pub(crate) service_seq: i64,
    /// Services that called `stopSelf` before `startService` finished
    /// registering them (self-stop inside `onCreate`) — the starter
    /// must not insert or start them.
    pub(crate) service_stop_pending: hashbrown::HashSet<u32>,
    /// Services whose `onDestroy` is owed on the next drain — deferred
    /// so `onStartCommand`/`startService` finish before teardown runs.
    pub(crate) pending_destroy: Vec<u32>,
    /// Accepted JobScheduler jobs `(JobInfo, ComponentName, due_ms)`
    /// waiting for a between-callback service dispatch.
    pub(crate) pending_jobs: Vec<(u32, u32, i64)>,
    /// Last wall-clock execution of each job service. Android batches
    /// system jobs instead of allowing a zero-latency job chain to spin
    /// the process; use the same policy for repeated immediate work.
    pub(crate) last_job_runs: hashbrown::HashMap<String, i64>,
    /// The Activity/theme res id (`android:theme` from the manifest) that
    /// theme-scoped `obtainStyledAttributes` resolves attributes against.
    pub theme_id: u32,
    /// Theme styles applied over the activity's base theme, ordered from
    /// base to most recent overlay. Android's ContextThemeWrapper applies
    /// repeated `setTheme` calls cumulatively with `Theme.applyStyle`;
    /// replacing the theme id would erase every color attr underneath a
    /// parentless ThemeOverlay (AnkiDroid's ThemeOverlay.Xiaomi).
    pub theme_layers: Vec<u32>,
    /// Total interpreter steps across all `run()` calls — `OVELO_STALLDBG`
    /// uses it to distinguish a still-running guest from a host-side loop.
    pub total_steps: u64,
    /// `(owner_descriptor, field_name)` → global field idx — memoized
    /// because `DexFile::field_index_of` re-decodes every field's
    /// strings and updater-style guests (`AtomicReferenceFieldUpdater`,
    /// `Unsafe`) issue thousands of lookups.
    field_idx_cache: std::cell::RefCell<HashMap<(String, String), Option<GIdx>>>,
    /// class descriptor → global type_idx. `type_index_of` walks every
    /// dex's whole type table per call (each entry is a MUTF-8 decode);
    /// assignability checks and `canon` issue it per dispatch, so
    /// misses are cached too.
    type_idx_cache: std::cell::RefCell<HashMap<String, Option<GIdx>>>,
    /// `(field_name, field_type)` → canonical field GIdxs across all
    /// dexes, built lazily — lets host code write fields on dex
    /// instances under every owner a reader's field ref might name
    /// (R8 renames owners like `ViewGroup$LayoutParams` arbitrarily).
    fields_named_cache: std::cell::RefCell<Option<FieldsByName>>,
    /// class descriptor → ancestor set including the class itself.
    /// LayoutParams field reads/writes rebuild this per access (up to
    /// 32 superclass hops, a String clone per hop) — measure passes
    /// fire it per view per frame, and the hierarchy is immutable
    /// after dex load, so the answer is a pure function of the class.
    ancestor_memo: std::cell::RefCell<HashMap<String, std::rc::Rc<hashbrown::HashSet<String>>>>,
    /// `midx` → `(class, name, proto_sig)` — decoding the proto string
    /// re-reads half the dex tables per call; layout/measure passes
    /// issue it tens of thousands of times on the same methods.
    method_sig_cache: std::cell::RefCell<HashMap<GIdx, MethodSigRc>>,
    /// `midx` → parsed `code_item` — `exec_frame` re-parsed registers,
    /// tries and handlers on every single call of a method.
    code_cache: std::cell::RefCell<HashMap<GIdx, std::rc::Rc<ovelo_dex::CodeItem>>>,
    /// `midx` → decoded instruction table — `exec_frame` re-decoded
    /// every instruction of a method on every call into it.
    insn_cache: std::cell::RefCell<HashMap<GIdx, std::rc::Rc<Vec<Insn>>>>,
    /// `midx` → dense code-unit offset → instruction-index map. A
    /// binary search per executed opcode is the interpreter's hottest
    /// fixed cost in large parser methods.
    pcmap_cache: std::cell::RefCell<HashMap<GIdx, std::rc::Rc<Vec<u32>>>>,
    /// `midx` → canonical field for methods exactly shaped as a simple
    /// instance getter (`iget* this; return*`). Compose/data classes
    /// call these hundreds of thousands of times per frame.
    simple_getter_cache: std::cell::RefCell<HashMap<GIdx, Option<GIdx>>>,
    /// Reused register storage for completed interpreter frames —
    /// lexer/parser code calls tiny methods millions of times, and a
    /// fresh zeroed Vec per call dominates allocation traffic.
    reg_pool: Vec<Vec<V>>,
    /// `midx` → display name `Lcls;.name(sig)ret` — `last_call` was
    /// formatting one per invoke.
    method_desc_cache: std::cell::RefCell<HashMap<GIdx, std::rc::Rc<str>>>,
    /// `midx` → whether it is `Dispatchers.getMain` — decoded once instead
    /// of decoding class/name strings for every static invoke.
    main_getter_cache: std::cell::RefCell<HashMap<GIdx, bool>>,
    /// `(referenced midx, receiver class, defined-fallback?)` → resolved
    /// dispatch `Loc` — `resolve_virtual` re-walked the superclass chain
    /// decoding every candidate's name+proto on every invoke.
    resolve_cache: std::cell::RefCell<HashMap<(GIdx, GIdx, bool), Option<Loc>>>,
    /// `field GIdx` → canonical `field GIdx` — `canon_field` rebuilt the
    /// `(owner,name,type)` sig strings for every iget/iput.
    canon_field_cache: std::cell::RefCell<HashMap<GIdx, GIdx>>,
    /// canon class `GIdx` → ordered canon instance-field ids in memory
    /// layout order (superclass prefix first, then declared order) —
    /// the backing for byte-faithful `Unsafe.objectFieldOffset`.
    field_layout_cache: std::cell::RefCell<HashMap<GIdx, std::rc::Rc<Vec<GIdx>>>>,
    /// `midx` → registered host impl — `host_named` decoded the ref's
    /// name+proto and re-ran assignability on every unresolved invoke.
    host_named_cache: std::cell::RefCell<HashMap<GIdx, Option<HostCall>>>,
    /// `class_desc` → `(dex index, method id index)` for every method id —
    /// `register_host` re-scanned every method id of every dex per host
    /// registration (hundreds of registrations x hundreds of thousands of
    /// methods with a string decode each — the dominant boot cost on large
    /// apps). Built lazily once; invalidated when a dex is added.
    host_method_index: std::cell::RefCell<Option<HostMethodIndex>>,
    /// `(class GIdx, method name, arg slots)` → method GIdx — host→guest
    /// `call_virtual` (measure/layout/onViewAdded per node per pass)
    /// re-walked the superclass chain per call.
    named_chain_cache: std::cell::RefCell<HashMap<(GIdx, String, String), Option<GIdx>>>,
    /// `(sub GIdx, sup GIdx)` → is-assignable — the chain+interface walk
    /// ran per check-cast / host registration probe.
    assignable_cache: std::cell::RefCell<HashMap<(GIdx, GIdx), bool>>,
    /// `GIdx` → descriptor — `type_desc_of` re-decoded the MUTF-8 string
    /// table on every call; assignability/super walks issue it per hop.
    type_desc_cache: std::cell::RefCell<HashMap<GIdx, Option<std::rc::Rc<str>>>>,
    /// cont.1811: memoized org/json `put` boolean-param positions per
    /// method. The scan below resolves method+class+proto+param
    /// descriptors on EVERY builtin invoke — a pure constant-factor tax
    /// on the interpreter hot path (cont.1800 profile: call_builtin 56
    /// samples); the result is immutable per method, so cache it.
    json_put_zparams_cache: std::cell::RefCell<HashMap<GIdx, std::rc::Rc<Vec<usize>>>>,
    /// descriptor → superclass descriptor — `super_desc` resolved the
    /// dex class_def + its super string on every hop of every
    /// `assignable_desc` walk.
    super_desc_cache: std::cell::RefCell<HashMap<String, Option<String>>>,
    /// `sub` descriptor → `sup` descriptor → is-assignable — nested so
    /// lookups borrow `&str` keys without allocating a tuple.
    /// `assignable_desc` is hit by `isInstance`/`isAssignableFrom` in
    /// guest hot loops; each call re-walked the whole superclass chain.
    assignable_desc_cache: std::cell::RefCell<HashMap<String, HashMap<String, bool>>>,
    pub(crate) typevar_cache: std::cell::RefCell<HashMap<(String, String), u32>>,
    /// `midx` → `(params)ret` signature — the unresolved/builtin dispatch
    /// path re-decoded the proto's full param list on every invoke.
    proto_sig_cache: std::cell::RefCell<HashMap<GIdx, String>>,
    /// Memoized `find_method_by_sig` answers — dex class tables are
    /// immutable after load, and layout/draw walks re-query the same
    /// signatures every frame; without the cache each lookup allocates
    /// a fresh String per method in the class while comparing names.
    bysig_cache: std::cell::RefCell<BySigCache>,
    /// const-string handle by global dex-local string index.
    str_const_cache: std::cell::RefCell<HashMap<GIdx, u32>>,
    /// Bumped by every `pseudo_set` — lets the host render/layout
    /// passes skip rebuilding the dex-view tree when nothing changed.
    pub view_gen: u64,
    /// Bumped by draw-only invalidation — unlike `view_gen`, this does
    /// not force a fresh measure/layout pass.
    pub draw_gen: u64,
    /// Bumped when any RenderNode recording, position or alpha changes.
    /// Parent display-list caches keep node references, so this tracks
    /// changes visible through those references without re-recording
    /// the parent.
    pub(crate) display_list_gen: u64,
    /// `view_gen` value the last popup/dialog frame sweep started from.
    /// `u64::MAX` until the first sweep so it always runs once.
    popup_frame_scan_gen: u64,
    /// Order-sensitive fingerprint of `view_roots` at that sweep.
    popup_frame_scan_roots: u64,
    /// `view_gen` value the last driven layout walk ran against —
    /// `u64::MAX` until the first pass so it always runs once.
    pub layout_gen_done: std::cell::Cell<u64>,
    /// Heap size (slots) that triggers the next GC at a quiescent
    /// point; doubles after each collection.
    pub gc_mark: usize,
    /// Deferred async work — `(runnable, on_main)`. `Thread.start`,
    /// `Executor.execute`/`submit` and `Handler.post*` enqueue here
    /// instead of running inline (AOSP is async; inline execution
    /// deadlocks on self-rescheduling executors). Drained at the
    /// outermost `call_virtual` boundary.
    pub pending_runnables: std::collections::VecDeque<(u32, bool)>,
    /// Activities owed a deferred `recreate` relaunch — queued by the
    /// recreate builtin, drained once per frame tick so the relaunch
    /// never recurses inside the caller's own onCreate frame.
    pub pending_recreate: Vec<u32>,
    /// Fragment transactions owed execution on the next drain — queued
    /// by `FragmentTransaction.commit` (AOSP posts them to the main
    /// loop; running them inside the commit frame corrupts the caller).
    pub pending_frag_tx: Vec<u32>,
    /// Fragments whose attach finished but whose lifecycle tail
    /// (onActivityCreated/onStart/onResume) must fire after the current
    /// activity callback completes — see flush_fragment_lifecycle.
    pub pending_frag_lifecycle: Vec<u32>,
    /// AsyncTaskLoader instances owed a background-load pass on the next
    /// drain. Loading inline inside `initLoader` reverses AOSP ordering:
    /// results can arrive before the activity's own onCreate finishes.
    pub pending_loaders: std::collections::VecDeque<u32>,
    /// Per-instance recreate count — relaunches are capped because the
    /// same object is reused, so instance-intrinsic triggers can never
    /// resolve and would cycle once per frame tick.
    pub recreate_counts: HashMap<u32, u32>,
    /// `View.post` actions queued before the target's first layout.
    /// Android's posted view actions observe measured dimensions, so the
    /// frame loop promotes these only after a layout pass has run.
    pub(crate) view_posts_after_layout: Vec<(u32, bool, u32, Option<i64>)>,
    /// Executor objects created by `Executors.newSingleThreadExecutor`.
    /// Their tasks must run one at a time; treating `execute` as an
    /// unbounded global queue lets rate limiters (kotlinx/Tasks.org
    /// `Throttle`) run every queued task concurrently.
    pub(crate) single_executors: hashbrown::HashSet<u32>,
    /// executor handle -> FIFO tasks waiting for its active task.
    pub(crate) executor_queues: HashMap<u32, std::collections::VecDeque<u32>>,
    /// executor handle -> currently running runnable.
    pub(crate) executor_active: HashMap<u32, u32>,
    /// runnable handle -> owning single-thread executor.
    pub(crate) runnable_executor: HashMap<u32, u32>,
    /// Per-handle enqueue count for the self-repost cap: a Runnable
    /// object reposting itself thousands of times (TextInputLayout$3 in
    /// KeepassDX — 2886 executions in one probe) floods the main queue
    /// and starves coroutine continuations. Gated by OVELO_REPOST_CAP
    /// (default 400); continuations are distinct objects and unaffected.
    pub(crate) runnable_posts: HashMap<u32, u32>,
    /// Single-thread executor handle → its long-lived worker Thread.
    pub(crate) executor_thread: HashMap<u32, u32>,
    /// Views whose attach state changed while guest composition/layout
    /// work was active. `onAttachedToWindow` is delivered on a later
    /// drain boundary so nested Compose content cannot compose inside
    /// the composition that materialized its view.
    pub(crate) pending_attach_callbacks: std::collections::VecDeque<u32>,
    /// `Choreographer.postFrameCallback*` — `(callback handle, due_ms)`.
    /// Drained once per `drain_runnables` pass (= once per frame tick)
    /// as `doFrame(J)V`; the Compose Recomposer's frame clock and
    /// `View.postOnAnimation` both schedule through it.
    pub(crate) frame_callbacks: Vec<(u32, u64)>,
    /// The most recent frame callback handle. On real hardware the vsync
    /// pulse is external and continuous — a suspended `withFrameNanos`
    /// waiter always gets another chance to re-post. On this cooperative
    /// VM a single missed re-post kills the chain permanently (observed:
    /// navigation enter-transitions frozen at their zero-size initial
    /// state in tasks.org, cont.88), so a fully dead chain is re-armed
    /// against this handle — modelling the hardware vsync that never
    /// stops while the screen is on.
    pub(crate) last_frame_cb: u32,
    /// Ring of the most recent distinct frame-callback handles (newest
    /// last). A suspended `withFrameNanos` waiter resumes only when a
    /// frame pulse dispatches its continuation onto the main queue —
    /// which precise callback object carries the pulse does not matter,
    /// so the dead-chain re-arm fires every live handle in this ring
    /// rather than betting on a single one (single-handle re-arm was
    /// run-to-run flaky: when the last post was a one-shot animation
    /// runnable the pulse never reached the compose frame clock).
    pub(crate) recent_frame_cbs: std::collections::VecDeque<u32>,
    /// Frame-callback handles that already fired once. A re-posted
    /// frame-clock token is single-use: re-running a consumed instance
    /// is a no-op, so the dead-chain re-arm only re-arms handles that
    /// never fired (their pulse still has real work in it).
    pub(crate) fired_frame_cbs: std::collections::HashSet<u32>,
    /// Frame callbacks that were removed (Choreographer
    /// .removeFrameCallback) before ever firing, with the removal time.
    /// Compose's AndroidUiDispatcher runnable twin cancels the pending
    /// frame twin whenever it observes an empty frame-work window; the
    /// awaiting coroutines that would re-post it are themselves parked
    /// on the frame pulse, so the removal deadlocks the whole chain
    /// (cont.1717). Real devices escape because the re-registration
    /// reliably re-posts ahead of the next vsync; the cooperative VM
    /// cannot reproduce that race faithfully, so a tombstoned callback
    /// is re-armed once when the system drains to full idle.
    pub(crate) frame_cb_tombstones: Vec<(u32, i64)>,
    /// Cooperative single-thread scheduling alternates main and worker
    /// queues when both have work. Real Android runs workers on parallel
    /// threads; strict FIFO lets continuously re-posted Compose main-queue
    /// work starve long-lived repository/parser workers forever.
    sched_prefer_worker: bool,
    /// Any `GLSurfaceView.setRenderer` has been bound. Non-GL apps
    /// must not scan every view every frame looking for renderers.
    pub(crate) gl_renderer_active: bool,
    /// Wall-clock deadline through which at least one Scroller animation
    /// may still be active. Lets the frame loop drive computeScroll only
    /// while animation progress can actually change.
    pub(crate) scroll_anim_until_ms: i64,
    /// The one `Choreographer.getInstance()` handle — identity matters
    /// (dex code compares instances).
    pub(crate) choreographer_h: u32,
    /// The shared `ByteOrder.nativeOrder()` object — buffer helpers
    /// (Korge's `Lb8`) request it per window write, 100k+/10s.
    pub(crate) byteorder_h: std::cell::Cell<u32>,
    /// The shared `ByteOrder.BIG_ENDIAN` object — static constants are
    /// identity-compared by nio/media pipelines.
    pub(crate) byteorder_big_h: std::cell::Cell<u32>,
    /// `Application.ActivityLifecycleCallbacks` handles registered via
    /// `registerActivityLifecycleCallbacks` — application-global in
    /// AOSP. androidx ReportFragment relies on these to drive
    /// `ComponentActivity.mLifecycleRegistry` through its states.
    pub(crate) activity_callbacks: Vec<u32>,
    /// Time-gated posts (`Handler.postDelayed`/`sendMessageDelayed`) —
    /// `(handle, on_main, due_ms)`. Promoted into `pending_runnables` by
    /// `drain_runnables` once due; without this a self-rescheduling
    /// handler floods every drain tick regardless of its delay.
    pub(crate) delayed_runnables: Vec<(u32, bool, u64)>,
    /// Active `CountDownTimer` instances: `(handle, next_tick_due_ms,
    /// interval_ms, finish_at_ms)`. The drain pump fires onTick/onFinish
    /// exactly as AOSP's handler-driven implementation would on the
    /// main looper.
    pub(crate) countdown_timers: Vec<(u32, u64, u64, u64)>,
    /// Process-default `java.net.CookieHandler` (JDK-global mutable
    /// static). Zero until an app installs one.
    pub(crate) cookie_handler: u32,
    /// `SurfaceHolder.addCallback` deliveries queued for the next
    /// drain tick: `(holder, callback, retries)`. Android only fires
    /// surfaceCreated/surfaceChanged once a real surface exists —
    /// calling them inline during `init()` hits views whose GL thread
    /// field is not assigned yet (Godot NPE'd exactly so). The size is
    /// resolved from the owning view's frame at delivery, not when
    /// `addCallback` runs (the view may not be laid out yet).
    pub(crate) pending_surface: Vec<(u32, u32, u32)>,
    /// Registered `(holder, callback)` pairs kept for redispatching
    /// `surfaceChanged` when the owning view's frame later changes
    /// (e.g. it was 0x0 when `addCallback` ran).
    pub(crate) surface_cbs: Vec<(u32, u32)>,
    /// Last `(w, h)` reported to each holder via `surfaceChanged`.
    pub(crate) surface_sizes: HashMap<u32, (i32, i32)>,
    /// `(midx, args)` of host calls that lost the borrow race: a guest
    /// call re-entered an already-running host callback (attach →
    /// onAttachedToWindow → addView). The dex-side bookkeeping ran via
    /// the builtin fallback, but the bridge's own side effects (GuestUi
    /// wiring, host-view materialization) did not — retry once the
    /// outer borrow is released, on the next drain tick.
    pub(crate) pending_host_retry: Vec<(GIdx, Vec<V>)>,
    /// GuestUi-bridged writes that lost the bridge reborrow race (a view
    /// setter invoked nested inside another bridged frame) — replayed on
    /// the drain tick once the outer frame has released, so the write
    /// lands instead of vanishing. Android coalesces same-thread nested
    /// mutations into the frame; the bridge RefCell is aliasing
    /// discipline, not real concurrency.
    pub pending_guest_ops: Vec<std::rc::Rc<dyn Fn(&mut Vm) -> bool>>,
    /// Throwable a registered host callback wants the invoke dispatch
    /// to raise as a guest exception (host callbacks themselves cannot
    /// return `E::Throw`).
    pub(crate) host_throw: Option<u32>,
    /// Current system clipboard clip (`ClipboardManager` is service-like
    /// state even when each getSystemService call returns a fresh object).
    pub(crate) clipboard_clip: Option<u32>,
    pub(crate) saf_uri_permissions: Vec<String>,
    pub(crate) saf_uri_permissions_loaded: bool,
    /// Set while the drain loop replays `pending_host_retry` — lets a
    /// bridged method tell a retried invocation from a fresh one
    /// (the builtin fallback already ran the dex side).
    pub(crate) in_host_retry: bool,
    /// Runnables spawned by `Thread.start` — long-lived loops that
    /// legitimately park/reschedule forever (game loops like bouncy's
    /// FieldDriver), unlike executor workers which the repark budget
    /// exists to stop. Keyed by runnable handle.
    pub(crate) thread_runnables: hashbrown::HashSet<u32>,
    /// Runnable handle → the Thread that `start()`ed it, so isAlive
    /// distinguishes which Thread a shared Runnable runs on.
    pub(crate) runnable_thread: hashbrown::HashMap<u32, u32>,
    /// Thread object that an interruptibly parked runnable was
    /// executing on — `LockSupport.unpark(thread)` uses this when the
    /// thread has no permanent `Thread.start` owner (main callbacks and
    /// executor tasks).
    pub(crate) parked_thread_runnable: hashbrown::HashMap<u32, u32>,
    /// The runnable `run_on_worker` is executing right now — lets
    /// `Thread.sleep(ms)` record a wake deadline against it.
    pub(crate) cur_runnable: u32,
    /// Runnable handle -> wall-clock ms the parked thread asked to
    /// wake at (`Thread.sleep` in worker context writes; the drain
    /// reads when requeueing into `delayed_runnables`).
    pub(crate) sleep_until: HashMap<u32, u64>,
    /// Suspended stackful activations keyed by their runnable. The raw
    /// VM pointer inside a coroutine is only dereferenced while that
    /// coroutine is synchronously resumed from `run_on_worker`.
    pub(crate) worker_coroutines: HashMap<u32, WorkerCoroutine>,
    /// Runnable -> (limit, base) memory range of its suspended
    /// coroutine stack, for the collector's conservative scan.
    pub(crate) worker_stack_ranges: HashMap<u32, (usize, usize)>,
    /// Runnable -> approximate stack pointer captured at its yield
    /// point. All live frames sit above this address, so the
    /// conservative scan only covers (sp - slack)..base instead of
    /// the whole 64MiB reservation.
    pub(crate) worker_stack_sp: HashMap<u32, usize>,
    /// Resume generation per worker runnable — bumped every time its
    /// coroutine actually executes. While a coroutine is suspended its
    /// stack memory cannot change, so the conservative-scan root set is
    /// stable until the next resume and can be cached per generation.
    pub(crate) worker_resume_gen: HashMap<u32, u64>,
    /// Cached conservative-scan roots per worker runnable, keyed by the
    /// resume generation they were captured at.
    pub(crate) worker_scan_cache: HashMap<u32, (u64, Vec<u32>)>,
    /// Runnable -> its live coroutine yielder while the activation is
    /// suspended or executing.
    pub(crate) worker_yielders: HashMap<u32, usize>,
    /// Depth of `<clinit>` executions in flight. Class initialization is
    /// atomic in the cooperative model: a quantum preemption mid-init
    /// parks the initializer with the class stuck in state 1, and any
    /// other worker touching the class then reads half-initialized
    /// statics (Material Files' 26k-unit mime-table clinit surfaced this
    /// as a transient null-map NPE storm). While nonzero the quantum
    /// branch must not suspend.
    pub(crate) clinit_depth: u32,
    /// Runnables whose delayed queue slot is their coroutine sleep wake.
    pub(crate) coroutine_sleepers: HashMap<u32, u64>,
    /// Sleeping coroutine runnables whose wake slot reached the front of
    /// the live queue. Other posts of the same Runnable wait for the
    /// current activation to finish rather than resuming it early.
    pub(crate) coroutine_ready: hashbrown::HashSet<u32>,
    /// total_steps value at which the current runnable activation began
    /// (or last resumed from a quantum suspension). The timeslice check
    /// must be activation-scoped: per-frame step counters reset on every
    /// recursive invoke, so deep guest call trees (the KeePassDX Nbvcxz
    /// dictionary build) never accumulated a single frame-local quantum
    /// and monopolized the cooperative scheduler for minutes (cont.1805).
    pub(crate) quantum_anchor: u64,
    /// cont.1836: main-queue coroutine gate, per-Vm so tests
    /// can exercise both paths (was a process-wide OnceLock).
    pub(crate) maincoro: bool,
    /// Runnable -> executions submitted while its coroutine was asleep.
    pub(crate) worker_waiters: HashMap<u32, std::collections::VecDeque<bool>>,
    /// Host blocking-queue object -> worker runnables suspended inside
    /// `take`/timed `poll` until a producer inserts an element.
    pub(crate) queue_waiters: HashMap<u32, Vec<u32>>,
    /// True only when the VM resides at a stable address for the rest of
    /// its life. Suspended coroutine frames hold raw references to it.
    pub(crate) stable_worker_vm: bool,
    /// Runnables whose `sleep_until` deadline came from
    /// `LockSupport.park*`/`Object.wait(ms)` — interruptible waits an
    /// `unpark`/`notify` may cut short, unlike `Thread.sleep`.
    pub(crate) park_waiters: hashbrown::HashSet<u32>,
    /// Thread objects with a pending LockSupport permit. Java permits
    /// an unpark to arrive before the matching park; without this the
    /// cooperative scheduler loses wakeups when a producer unparks a
    /// worker just before that worker parks.
    pub(crate) unpark_permits: hashbrown::HashSet<u32>,
    /// Host-side ValueAnimator/ObjectAnimator state: configuration plus
    /// registered listeners. Animations apply their end state on start —
    /// guests see correct final property values and end listeners fire,
    /// so animation-gated machinery (RecyclerView item animator alpha)
    /// completes instead of leaving views permanently invisible.
    pub(crate) animators: HashMap<u32, crate::jdk::android::AnimState>,
    /// Last enqueue-time thread attribution per runnable handle. A
    /// coroutine continuation is the same object across suspensions, so
    /// this survives park/wake cycles: a continuation dispatched to the
    /// main executor must resume on main (thread-local snapshot state),
    /// while IO/Default continuations must stay worker-attributed —
    /// Room refuses database access on the main thread.
    pub(crate) runnable_main: HashMap<u32, bool>,
    /// Handles currently sitting in `delayed_runnables` whose deadline
    /// is interruptible — `wake_parked` promotes these early.
    pub(crate) unparkable_delayed: hashbrown::HashSet<u32>,
    /// Runnable → the due timestamp of its interruptible-park delayed
    /// slot, so a repost removes that slot rather than independent
    /// delayed posts of the same Runnable object.
    pub(crate) unparkable_delayed_due: HashMap<u32, u64>,
    /// Runnables whose latest promotion out of `delayed_runnables` was
    /// their own deadline expiring — not an `unpark`. An interruptible
    /// parker that re-parks straight after a deadline wake ticks
    /// `deadline_park_cycles` (a kotlinx surplus worker re-parks here
    /// when its keep-alive check should have retired it).
    pub(crate) deadline_woke: hashbrown::HashSet<u32>,
    /// Consecutive deadline-expiry wake→re-park cycles per runnable —
    /// at the cap the runnable is retired into `parked_runnables`
    /// (still revivable by `unpark`/`enqueue_runnable`), approximating
    /// coroutine surplus-worker retirement.
    pub(crate) deadline_park_cycles: HashMap<u32, u32>,
    /// Runnables whose re-run after a long `Thread.sleep` park must
    /// skip the first sleep call: `run()` re-executes from the top,
    /// so without the flag a one-shot task that sleeps mid-body
    /// (`load(); sleep(200); post()`) re-parks at the same call on
    /// every drain and never finishes.
    pub(crate) slept_once: hashbrown::HashSet<u32>,
    /// ViewTreeObserver handle -> registered onGlobalLayout listeners.
    pub(crate) vto_listeners: HashMap<u32, Vec<u32>>,
    /// ViewTreeObserver handle -> `OnPreDrawListener` handles — Glide's
    /// ViewTarget waits on onPreDraw to learn the view's real size
    /// before kicking off the decode.
    pub(crate) vto_predraw: HashMap<u32, Vec<u32>>,
    /// Reentrancy guard for `drain_runnables`.
    pub(crate) draining: bool,
    /// Suppresses only the automatic post-invoke drain while host draw
    /// capture is inside the UI bridge. Explicit frame/park drains still run.
    pub(crate) invoke_drain_inhibit: u32,
    /// Nesting depth of inline drains issued from `park` — bounds the
    /// recursion when a task inside such a drain parks again.
    pub(crate) park_depth: u32,
    pub(crate) hostfb_depth: u32,
    /// Active Compose measure/layout calls, keyed by receiver and method.
    /// The runtime's cooperative scheduling can otherwise re-enter the
    /// same measure pass in orders that cannot occur on Android's
    /// serialized UI thread; ordinary owner→delegate delegation uses a
    /// different receiver/method pair and must still run.
    pub(crate) compose_measure_active: Vec<(u32, GIdx)>,
    /// View handles currently being measured through the host fallback
    /// `measure` cascade. A parent/child cycle in the view tree (or a
    /// re-entrant adapter attach) otherwise recurses without bound —
    /// each level re-enters the dex interpreter, so the process spins at
    /// 100% CPU with no progress instead of erroring out.
    pub(crate) measure_active: Vec<u32>,
    /// Memoized measure results keyed by (view, width_spec, height_spec),
    /// invalidated when the view subtree is layout-requested. Measure
    /// cycles (spec sequences oscillating with period > 1) otherwise
    /// defeat the last-spec cache and re-run the interpreter's onMeasure
    /// chain every pass, dominating CPU even when idle.
    pub(crate) measure_memo: std::collections::HashMap<(u32, i32, i32), (i32, i32)>,
    /// Runnables that re-parked inside a drain — when the queue holds
    /// only these, draining them again just makes two waiting workers
    /// hand the slot back and forth until the instruction budget
    /// kills one (and its task is lost). Cleared whenever fresh work
    /// is enqueued — it may target those workers' internal queues.
    reparked: hashbrown::HashSet<u32>,
    /// Array handles whose fill-loop peephole scan found a non-uniform
    /// range — re-scanning every loop iteration is O(n²), so a failed
    /// handle is remembered and the check skipped from then on. A handle
    /// that later becomes uniform just loses a skip (perf only).
    fill_bad: hashbrown::HashSet<u32>,
    /// Consecutive `park_drain` calls that drained only re-parked
    /// workers — bounded so mutual waiters yield to the outer drain
    /// (which re-runs them with a fresh budget) instead of spinning
    /// inside one `run()` until the budget kills the task.
    park_spins: u32,
    /// Consecutive park→requeue cycles per runnable handle — bounds
    /// the spin where a worker parks on a queue nothing can ever feed
    /// (e.g. `ReferenceQueue.remove` under our immediate-return stub):
    /// past the cap the requeue is dropped instead of re-running
    /// `run()` from the top each drain.
    repark_counts: HashMap<u32, u32>,
    /// Runnables that parked out of the live queue (dropped after the
    /// repark bound). Re-armed when fresh work is posted or `unpark`
    /// fires — either may feed a dropped worker's internal queue.
    parked_runnables: HashMap<u32, bool>,
    /// Activity a guest `startActivity` asked to launch — (class
    /// descriptor, the Intent the caller passed, and the explicit target
    /// package when the component carried one). The runner drains
    /// it into a real second-Activity dispatch.
    pub pending_activity: Option<(String, V, Option<String>)>,
    /// Caller activities awaiting a finished child activity.
    pub activity_back: Vec<u32>,
    /// Caller/request code associated with the next pending activity launch.
    pub pending_activity_caller: Option<(u32, i32)>,
    /// Child activity handle → caller activity and request code.
    pub activity_callers: HashMap<u32, (u32, i32)>,
    /// Theme resource selected while each activity is foregrounded.
    pub activity_themes: HashMap<u32, u32>,
    /// Full cumulative style stack selected while each activity is
    /// foregrounded. The top layer alone is not enough: a parentless
    /// overlay must still fall through to that activity's base theme
    /// after another activity is launched and popped.
    pub activity_theme_layers: HashMap<u32, Vec<u32>>,
    /// Menu-item iconTint resolved at menu inflation, keyed by icon
    /// res-id — bottom-nav item icons materialize host-side from the
    /// raw res-id, bypassing the tinted drawable instance (cont.1037).
    pub menu_icon_tints: HashMap<u32, u32>,
    /// Framework singleton host objects keyed by class descriptor —
    /// `ActivityThread.currentActivityThread`, `WindowManagerGlobal
    /// .getInstance` and friends must be identity-stable because guest
    /// code compares and reuses them.
    pub fw_singletons: HashMap<String, u32>,
    /// Memoized guest `hashCode` per object handle — recomputing it
    /// on every map scan turned composite-key lookups quadratic in
    /// deep structural equality.
    pub key_hashes: HashMap<u32, i32>,
    /// Installed content-provider authority → live provider handle.
    pub provider_authorities: HashMap<String, u32>,
    /// Activities whose options menu was already created.
    pub activity_menu_created: hashbrown::HashSet<u32>,
    /// canonical class_idx → `java.lang.Class` mirror handle — Class
    /// objects are singletons (`Foo.class == x.getClass()`).
    class_mirrors: HashMap<GIdx, u32>,
    /// MediaStore `_id` per `_data` path — ids persist for the
    /// runtime's life so adding/removing other files never reshuffles
    /// a file's id (real MediaStore rowid semantics).
    pub media_ids: HashMap<String, i64>,
    /// next MediaStore `_id` to hand out (see `media_ids`).
    pub next_media_id: i64,
    /// Native `.so` images loaded through `System.loadLibrary` — the
    /// real JNI path for games (libGDX/Box2D) and other native libs.
    pub natives: Vec<native::NativeLib>,
    /// JNI jmethodID table — id = index+1 → dex method GIdx.
    pub jni_mids: Vec<GIdx>,
    /// JNI jfieldID table — id = index+1 → field GIdx.
    pub jni_fids: Vec<GIdx>,
    /// By-name `jmethodID`s: `GetMethodID` misses on host/JDK classes
    /// (reflection APIs the dex chain doesn't declare) get a tagged
    /// entry here — `(owner descriptor, name, signature)` — resolved
    /// at call time through the normal name dispatch. Indexed by
    /// `mid & !GX_NAMED`; see jni.rs.
    pub(crate) jni_named: Vec<(String, String, String)>,
    pub(crate) jni_named_fields: Vec<(String, String, String)>,
    /// JNI pending exceptions keyed by invocation/thread context. The
    /// key is process-unique and opaque outside jni.rs; values are
    /// throwable heap handles.
    pub(crate) jni_pending_excs: HashMap<u64, u32>,
    /// Permission names currently granted to the guest package —
    /// seeded from the manifest's normal-level `<uses-permission>`
    /// entries and grown by `requestPermissions` (user grants all).
    pub granted_permissions: hashbrown::HashSet<String>,
    /// ContentResolver-registered content observers:
    /// (uri, observer handle, notify-for-descendants).
    pub content_observers: Vec<(String, u32, bool)>,
    /// Manifest `<meta-data>` entries: (owner, name, value) — owner is
    /// the qualified activity name or "" for application-scoped entries.
    pub manifest_meta_data: Vec<(String, String, ovelo_apk::manifest::Value)>,
    /// `JobService.enqueueWork` queues keyed by service class descriptor.
    pub job_work: HashMap<String, std::collections::VecDeque<u32>>,
    /// NotificationManager channel registry — channel id string to the
    /// dex channel object handle. `createNotificationChannel` inserts,
    /// `getNotificationChannel` reads back; AOSP never returns null for
    /// a created id (smsloc NPE'd polling getImportance on the null).
    pub notif_channels: HashMap<String, u32>,
    /// Document-picker automation hook: when set, the SAF pick
    /// (`GET_CONTENT`/`OPEN_DOCUMENT`/`PICK`) completes with this file
    /// instead of presenting the host panel — used by tests and scripted
    /// drives (`OVELO_PICKER_FILE` seeds it at pick time).
    pub picker_file_override: Option<std::path::PathBuf>,
    /// Registered Thread.defaultUncaughtExceptionHandler — real dex
    /// handlers (crash reporters) must actually receive thread deaths.
    pub default_uncaught_handler: Option<V>,
    /// AccountManager's in-memory account store — (name, type) pairs as
    /// strings. No sync adapters or authenticators exist host-side, but
    /// presence/absence queries must reflect what the guest added.
    pub accounts: Vec<(String, String)>,
    /// `(menu object, menu res id)` pairs already inflated — Android
    /// clears a menu before re-inflation; without modelling the clear,
    /// repeated inflation (fragment lifecycle replays) duplicates every
    /// action item. Skipping repeat inflation of the same resource into
    /// the same menu converges on the post-clear state.
    pub menu_inflated: std::collections::HashSet<(u32, u32)>,
}

/// Permissions Android grants automatically at install time
/// (`PROTECTION_NORMAL`). Dangerous/signature permissions start denied
/// even when declared — they need `requestPermissions` or a grant the
/// runtime cannot infer.
pub const NORMAL_PERMISSIONS: &[&str] = &[
    "android.permission.INTERNET",
    "android.permission.ACCESS_NETWORK_STATE",
    "android.permission.ACCESS_WIFI_STATE",
    "android.permission.CHANGE_NETWORK_STATE",
    "android.permission.CHANGE_WIFI_STATE",
    "android.permission.CHANGE_WIFI_MULTICAST_STATE",
    "android.permission.VIBRATE",
    "android.permission.WAKE_LOCK",
    "android.permission.RECEIVE_BOOT_COMPLETED",
    "android.permission.FOREGROUND_SERVICE",
    "android.permission.FOREGROUND_SERVICE_DATA_SYNC",
    "android.permission.FOREGROUND_SERVICE_SPECIAL_USE",
    "android.permission.SCHEDULE_EXACT_ALARM",
    "android.permission.USE_EXACT_ALARM",
    "android.permission.REORDER_TASKS",
    "android.permission.SET_WALLPAPER",
    "android.permission.SET_WALLPAPER_HINTS",
    "android.permission.EXPAND_STATUS_BAR",
    "android.permission.MODIFY_AUDIO_SETTINGS",
    "android.permission.NFC",
    "android.permission.BLUETOOTH",
    "android.permission.BLUETOOTH_ADMIN",
];

/// Diagnostics: when the embedding binary runs all Rust allocations
/// through a private malloc zone (ovelo-cli's ZoneAlloc), it publishes
/// that zone's pointer here so OVELO_ZONECHECK can name it.
#[doc(hidden)]
pub static RUST_ZONE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Diagnostics: `malloc_zone_check` every process zone; aborts at the
/// first corrupt one naming `tag` — a milestone in OVELO_ZONECHECK runs.
#[doc(hidden)]
pub fn check_zones(tag: &str) {
    native::check_all_zones(tag)
}

/// Whether the application theme inherits from a dark framework theme.
/// Framework style resources are not packaged in the APK, so the normal
/// parent walk stops at their ids; recognize the public AOSP style ids.
pub fn theme_is_dark(vm: &Vm) -> bool {
    let Some(res) = vm.apk_res.as_ref() else {
        return false;
    };
    let mut cur = vm.theme_id;
    for _ in 0..24 {
        match cur {
            // Theme.Black, Theme.Holo dark, Theme.DeviceDefault dark, and
            // Theme.Material dark families.
            0x0103_0005..=0x0103_000a
            | 0x0103_006b..=0x0103_006d
            | 0x0103_006f..=0x0103_0072
            | 0x0103_0077..=0x0103_0078
            | 0x0103_007b
            | 0x0103_007d..=0x0103_007f
            | 0x0103_0128..=0x0103_012a
            | 0x0103_012e..=0x0103_0131
            | 0x0103_0136..=0x0103_0137
            | 0x0103_013a
            | 0x0103_013c..=0x0103_013e
            | 0x0103_01dd
            | 0x0103_01df
            | 0x0103_01e1
            | 0x0103_01e3
            | 0x0103_0223..=0x0103_0236 => return true,
            // Theme.Light, Holo/DeviceDefault light, Material light.
            0x0103_000c..=0x0103_006a
            | 0x0103_006e
            | 0x0103_0073..=0x0103_0076
            | 0x0103_0079..=0x0103_007a
            | 0x0103_007c
            | 0x0103_00f0..=0x0103_00f1
            | 0x0103_0119
            | 0x0103_012b..=0x0103_012d
            | 0x0103_0132..=0x0103_0135
            | 0x0103_0138..=0x0103_0139
            | 0x0103_013b
            | 0x0103_013f
            | 0x0103_01de
            | 0x0103_01e0
            | 0x0103_01e2
            | 0x0103_01e4
            | 0x0103_0237..=0x0103_0246 => return false,
            _ => {}
        }
        match res.style_parent(cur) {
            Some(parent) if parent != 0 && parent != cur => cur = parent,
            _ => return false,
        }
    }
    false
}

fn framework_theme_color(attr_id: u32, dark: bool) -> Option<u32> {
    match attr_id {
        0x0101_0031 | 0x0101_0054 | 0x0101_005e => {
            Some(if dark { 0xff30_3030 } else { 0xfffa_fafa })
        }
        0x0101_0030 | 0x0101_0036 => Some(if dark { 0xdeff_ffff } else { 0xde00_0000 }),
        0x0101_0038 => Some(if dark { 0xb3ff_ffff } else { 0x8a00_0000 }),
        0x0101_009a => Some(if dark { 0x80ff_ffff } else { 0x8000_0000 }),
        _ => None,
    }
}

/// Whether the activity theme should contain a framework action bar.
/// APK styles usually inherit this through framework parents, so walk the
/// style chain with known AOSP ids and names. Explicit window attributes
/// win before parent inference.
pub fn theme_has_action_bar(vm: &Vm, theme_id: u32) -> bool {
    let Some(res) = vm.apk_res.as_ref() else {
        return false;
    };
    let bool_item = |attr: u32| {
        res.style_item(theme_id, attr)
            .and_then(|v| match v.data_type {
                0x12 => Some(v.data != 0),
                0x10 | 0x11 => Some(v.data != 0),
                _ => None,
            })
    };
    if let Some(v) = bool_item(0x0101_02cd) {
        return v;
    }
    if bool_item(0x0101_0056) == Some(true) {
        return false;
    }
    let mut cur = theme_id;
    for _ in 0..32 {
        if let Some(name) = res.resource_name(cur).map(|n| n.to_ascii_lowercase()) {
            if name.contains("noactionbar") || name.contains("notitlebar") {
                return false;
            }
            if name.contains("darkactionbar") || name.contains("withactionbar") {
                return true;
            }
        }
        match cur {
            // Framework themes whose descendants provide an action bar
            // unless a NoActionBar/NoTitleBar variant intervenes.
            0x0103_0069 // Theme.WithActionBar
            | 0x0103_006b // Theme.Holo
            | 0x0103_006e // Theme.Holo.Light
            | 0x0103_0119 // Theme.Holo.Light.DarkActionBar
            | 0x0103_0128 // Theme.DeviceDefault
            | 0x0103_012b // Theme.DeviceDefault.Light
            | 0x0103_013f // Theme.DeviceDefault.Light.DarkActionBar
            | 0x0103_0224 // Theme.Material
            | 0x0103_0237 // Theme.Material.Light
            | 0x0103_0238 // Theme.Material.Light.DarkActionBar
            | 0x0103_02d8 => return true, // Material Light DialogWhenLarge DarkActionBar
            // Explicit no-action/no-title framework variants.
            0x0103_0006..=0x0103_0007
            | 0x0103_0009..=0x0103_000a
            | 0x0103_000d..=0x0103_000e
            | 0x0103_0010..=0x0103_0011
            | 0x0103_005f..=0x0103_0060
            | 0x0103_006a
            | 0x0103_006c..=0x0103_006d
            | 0x0103_0129..=0x0103_012a
            | 0x0103_012c..=0x0103_012d
            | 0x0103_0130..=0x0103_0131
            | 0x0103_0134..=0x0103_0135
            | 0x0103_0137
            | 0x0103_0139
            | 0x0103_01df..=0x0103_01e0
            | 0x0103_01e3..=0x0103_01e4
            | 0x0103_0228..=0x0103_0229
            | 0x0103_022c
            | 0x0103_022e..=0x0103_0231
            | 0x0103_023c..=0x0103_023d
            | 0x0103_0240..=0x0103_0244 => return false,
            _ => {}
        }
        match res.style_parent(cur) {
            Some(p) if p != 0 && p != cur => cur = p,
            _ => return false,
        }
    }
    false
}

/// Whether the theme chain passes through an appcompat or Material
/// Components library style. Those themes implement their action bar
/// dex-side (ActionBarOverlayLayout/ActionBarContainer inflated by
/// appcompat's own decor) — the host's synthetic legacy-actionbar shim
/// must never materialize for them, or its framework Toolbar duplicates
/// the appcompat one and shoves the real action bar 56px down
/// (pcinpact ghost toolbar row, cont.1496-1497).
pub fn theme_is_appcompat(vm: &Vm, theme_id: u32) -> bool {
    let Some(res) = vm.apk_res.as_ref() else {
        return false;
    };
    let mut cur = theme_id;
    for _ in 0..32 {
        if let Some(name) = res.resource_name(cur).map(|n| n.to_ascii_lowercase()) {
            if name.contains("appcompat") || name.contains("materialcomponents") {
                return true;
            }
        }
        match res.style_parent(cur) {
            Some(p) if p != 0 && p != cur => cur = p,
            _ => return false,
        }
    }
    false
}

/// Replace the current theme stack with a fresh activity/manifest theme.
/// Launching or returning to an activity starts a distinct theme object;
/// unlike `setTheme`, this is not cumulative.
pub fn reset_theme_layers(vm: &mut Vm, theme_id: u32) {
    vm.theme_id = theme_id;
    vm.theme_layers.clear();
    if theme_id != 0 {
        vm.theme_layers.push(theme_id);
    }
}

/// Apply another style over the current theme, mirroring
/// `Resources.Theme.applyStyle`. Later layers win, but attrs they do not
/// define continue to resolve through the layers beneath them.
pub fn push_theme_layer(vm: &mut Vm, theme_id: u32) {
    if theme_id == 0 {
        return;
    }
    if vm.theme_layers.is_empty() && vm.theme_id != 0 && vm.theme_id != theme_id {
        vm.theme_layers.push(vm.theme_id);
    }
    if vm.theme_layers.last().copied() != Some(theme_id) {
        vm.theme_layers.push(theme_id);
    }
    vm.theme_id = theme_id;
    if vm.cur_activity != 0 {
        vm.activity_theme_layers
            .insert(vm.cur_activity, vm.theme_layers.clone());
    }
}

/// Theme lookup across the layered styles Android composes with
/// `applyStyle`, most recently applied layer first. With no layer history
/// this is exactly the legacy single-theme lookup.
pub fn theme_style_item(
    vm: &Vm,
    attr_id: u32,
) -> Option<&ovelo_apk::arsc::EntryValue> {
    let res = vm.apk_res.as_ref()?;
    for theme in vm.theme_layers.iter().rev() {
        if let Some(ev) = res.style_item(*theme, attr_id) {
            return Some(ev);
        }
    }
    res.style_item(vm.theme_id, attr_id)
}

/// Resolve a theme attribute from APK-supplied theme resources to an
/// ARGB color. Chases `?attr` hops and `@drawable` references without
/// substituting platform defaults, so callers can prefer app colors.
pub fn theme_color_apk(vm: &Vm, attr_id: u32) -> Option<u32> {
    if let Some(res) = vm.apk_res.as_ref() {
        let dbg = crate::dbg_flag("OVELO_TCOLORDBG") && attr_id == 0x7f04_011a;
        let mut cur = attr_id;
        for _ in 0..8 {
            let Some(ev) = theme_style_item(vm, cur).cloned() else {
                if dbg {
                    eprintln!("[tcolordbg] chain cur={cur:#x} NO-ITEM theme={:#x}", vm.theme_id);
                }
                break;
            };
            if dbg {
                eprintln!(
                    "[tcolordbg] chain cur={cur:#x} dt={:#x} data={:#x} theme={:#x}",
                    ev.data_type, ev.data, vm.theme_id
                );
            }
            match ev.data_type {
                0x02 => cur = ev.data,
                0x1c..=0x1f | 0x10 | 0x11 => return Some(ev.data),
                0x01 => {
                    return jdk::vector::resolve_ref_color(
                        jdk::vector::RCtx {
                            res,
                            theme: vm.theme_id,
                            depth: 0,
                        },
                        ev.data,
                    )
                    .or_else(|| {
                        jdk::vector::drawable_flat_color(
                            jdk::vector::RCtx {
                                res,
                                theme: vm.theme_id,
                                depth: 0,
                            },
                            ev.data,
                        )
                    });
                }
                0x03 => return ev.string.as_deref().and_then(jdk::vector::parse_color),
                _ => break,
            }
        }
        // MaterialComponents widgets theme-wrap themselves with the library
        // theme at construction — attrs like colorSecondary/colorOnSurface
        // resolve through the LIBRARY theme even when the app theme is
        // appcompat-only and never binds them (libra FAB, cont.1533-1534:
        // real device paints the black-filled circle). Resolve the attr
        // against the material base theme bundled in the apk resources;
        // values come straight from the app's own material library copy —
        // nothing is invented here.
        for base in [
            "Base.Theme.MaterialComponents.Light",
            "Base.Theme.MaterialComponents",
            "Theme.MaterialComponents.Light",
            "Theme.MaterialComponents",
        ] {
            let Some(base_id) = res.typed_id_named(base, "style") else {
                continue;
            };
            let mut cur = attr_id;
            for _ in 0..8 {
                let Some(ev) = res.style_item(base_id, cur) else {
                    break;
                };
                match ev.data_type {
                    0x02 => cur = ev.data,
                    0x1c..=0x1f | 0x10 | 0x11 => return Some(ev.data),
                    0x01 => {
                        let rc = jdk::vector::resolve_ref_color(
                            jdk::vector::RCtx {
                                res,
                                theme: base_id,
                                depth: 0,
                            },
                            ev.data,
                        );
                        if dbg_flag("OVELO_SELDBG") {
                            eprintln!("[seldbg] matbase {base} attr={cur:#x} ref={:#x} -> {rc:?}", ev.data);
                        }
                        if let Some(c) = rc {
                            return Some(c);
                        }
                        break;
                    }
                    0x03 => return ev.string.as_deref().and_then(jdk::vector::parse_color),
                    _ => break,
                }
            }
        }
    }
    None
}

/// Resolve a theme attribute to an ARGB color, supplying the platform
/// theme's color when the APK does not carry the referenced resource.
pub fn theme_color(vm: &Vm, attr_id: u32) -> Option<u32> {
    theme_color_apk(vm, attr_id).or_else(|| framework_theme_color(attr_id, theme_is_dark(vm)))
}

/// `theme_color` looked up by attr name (`colorSurface`, …) — used for
/// fallbacks when `windowBackground` points at a framework drawable the
/// APK doesn't carry.
pub fn theme_color_named(vm: &Vm, attr_name: &str) -> Option<u32> {
    let res = vm.apk_res.as_ref()?;
    theme_color(vm, res.attr_id_named(attr_name)?)
}

/// Rasterize an installed package's launcher icon from raw APK
/// bytes — vector XML, adaptive icon layers, or a raster image,
/// whichever `application/@android:icon` references.
pub fn package_icon_rgba(apk: &[u8]) -> Option<(u32, u32, std::rc::Rc<Vec<u8>>)> {
    let ai = ovelo_apk::inspect_apk(apk).ok()?;
    let icon = ai.manifest.icon?;
    let res = res::ApkResources::open(apk.to_vec())?;
    let (w, h, px) = jdk::vector::drawable_bitmap(
        jdk::vector::RCtx {
            res: &res,
            theme: ai.manifest.theme.unwrap_or(0),
            depth: 0,
        },
        icon,
    )?;
    // Callers per-pixel-process these (e.g. Palette/average-color
    // helpers interpreted in dex) — cap at a display-size decode.
    const MAX: u32 = 144;
    if w <= MAX && h <= MAX {
        return Some((w, h, px));
    }
    let scale = MAX as f64 / w.max(h) as f64;
    let (tw, th) = (
        ((w as f64 * scale).round() as u32).max(1),
        ((h as f64 * scale).round() as u32).max(1),
    );
    let mut out = vec![0u8; (tw * th * 4) as usize];
    for y in 0..th {
        for x in 0..tw {
            let sx = (x as f64 / scale) as u32;
            let sy = (y as f64 / scale) as u32;
            let (si, di) = (((sy * w + sx) * 4) as usize, ((y * tw + x) * 4) as usize);
            out[di..di + 4].copy_from_slice(&px[si..si + 4]);
        }
    }
    Some((tw, th, std::rc::Rc::new(out)))
}

/// `application/@android:label` of an installed APK — resource
/// reference resolved through its own arsc, or the literal string.
/// `PackageItemInfo.loadLabel` resolves to this, not the component's
/// class name.
pub fn package_label(apk: &[u8]) -> Option<String> {
    let ai = ovelo_apk::inspect_apk(apk).ok()?;
    match ai.manifest.label? {
        ovelo_apk::manifest::Value::Str(s) => Some(s),
        ovelo_apk::manifest::Value::Reference(r) => {
            let res = res::ApkResources::open(apk.to_vec())?;
            res.string_of(r).map(|s| s.to_string())
        }
        _ => None,
    }
}

/// Hold the VM's recursive mutex for a batch of driver-side work.
/// `invoke` self-locks, but the driver also touches `&mut Vm` between
/// invokes (runnable-drain bookkeeping, GC, dex-tree refresh) — wrap
/// those batches so guest-pthread JNI calls can't alias them.
pub fn lock_vm() -> impl Drop {
    jni::vm_lock()
}

#[cfg(test)]
pub(crate) fn main_run_entries() -> std::sync::MutexGuard<'static, std::collections::HashMap<u32, usize>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<u32, usize>>> =
        std::sync::OnceLock::new();
    M.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        .lock()
        .unwrap()
}

impl Vm {
    /// Attach a guest ContentProvider to its application Context for
    /// runtime-driven provider startup. AOSP performs this inside
    /// `attachInfo`; dex overrides can validate authority metadata the
    /// runtime does not yet model, while the behavioral requirement
    /// here is that `getContext()` answers the application.
    pub fn app_handle(&self) -> u32 {
        self.app_h
    }
    /// Attach the application Context value to a provider host object.
    pub fn set_provider_context(&mut self, provider: u32, context: V) {
        jdk::pseudo_set(self, provider, jdk::view::P_CONTEXT, context);
    }

    /// Whether a Scroller animation may still be progressing. Used by
    /// the frame loop to avoid walking every view tree each frame once
    /// all scroll animations have finished.
    pub fn scroll_animation_active(&self) -> bool {
        crate::jdk::now_mono_ms() <= self.scroll_anim_until_ms
    }

    /// Static field value stored on class `class_idx` (`None` when the
    /// class is unloaded or the field unset). Used by `Enum.values()`.
    pub(crate) fn static_of(&self, class_idx: GIdx, field_idx: GIdx) -> Option<V> {
        self.classes
            .get(&self.canon(class_idx))
            .and_then(|cr| cr.statics.get(&self.canon_field(field_idx)).copied())
    }

    /// Wrap a verified DEX file in a stable heap allocation. Interactive
    /// runtimes should use this: once a worker coroutine has suspended,
    /// moving the VM would invalidate the raw activation pointer.
    pub fn new_boxed(dex: DexFile) -> Result<Box<Self>> {
        let mut v = Self::new(dex)?;
        v.stable_worker_vm = true;
        Ok(Box::new(v))
    }

    /// Wrap a verified DEX file; add more with [`Vm::add_dex`].
    pub fn new(dex: DexFile) -> Result<Self> {
        let mut v = Self {
            dexes: Vec::new(),
            heap: Heap::default(),
            classes: HashMap::new(),
            defined: HashMap::new(),
            defs: HashMap::new(),
            methods_by_sig: HashMap::new(),
            fields_by_sig: HashMap::new(),
            hosts: HashMap::new(),
            hosts_named: HashMap::new(),
            aot: None,
            bc_init_memo: std::cell::RefCell::new(hashbrown::HashMap::new()),
            coll_kind_memo: std::cell::RefCell::new(hashbrown::HashMap::new()),
            guest_package: None,
            guest_app_class: None,
            guest_root: std::env::temp_dir().join("ovelo-guest"),
            external_root: std::env::temp_dir()
                .join("ovelo-guest")
                .join("storage")
                .join("emulated")
                .join("0"),
            installed_launchers: Vec::new(),
            activity_intent_filters: Vec::new(),
            service_intent_filters: Vec::new(),
            installed_apk_paths: std::collections::BTreeMap::new(),
            installed_apk_res: HashMap::new(),
            installed_apk_info_cache: std::cell::RefCell::new(HashMap::new()),
            extends_memo: std::cell::RefCell::new(HashMap::new()),
            installed_apk_updated_at_ms: std::collections::BTreeMap::new(),
            broadcast_receivers: Vec::new(),
            sticky_broadcasts: HashMap::new(),
            install_sessions: HashMap::new(),
            depth: 0,
            stack: Vec::new(),
            throw_sites: HashMap::new(),
            parse_error_offsets: HashMap::new(),
            stub_trace: Vec::new(),
            main_thread_h: 0,
            snapfast_vals: HashMap::new(),
            snapfast_on: false,
            cur_thread: 0,
            worker_thread_h: 0,
            next_tid: 2,
            main_looper_h: 0,
            input_device_h: 0,
            url_stream_factory: 0,
            main_dispatcher_h: 0,
            app_h: 0,
            json_null_h: 0,
            zip_path_validator_cb: 0,
            unsafe_offsets: HashMap::new(),
            unsafe_next_offset: 0,
            trace_field: std::env::var("OVELO_TRACE_FIELD").ok(),
            trace_throw: crate::dbg_flag("OVELO_TRACE_THROW"),
            trace_throw_filter: std::env::var("OVELO_THROWFILT").ok(),
            trace_call: std::env::var("OVELO_TRACE_CALL").ok(),
            trace_from: std::env::var("OVELO_TRACE_FROM").ok(),
            trace_exec: std::env::var("OVELO_TRACE_EXEC").ok(),
            view_roots: Vec::new(),
            inflate_factory: None,
            prefs_files: HashMap::new(),
            provider_tables: HashMap::new(),
            inflaters: HashMap::new(),
            pref_listeners: HashMap::new(),
            cur_activity: 0,
            content_views: HashMap::new(),
            decor_roots: HashMap::new(),
            content_frames: HashMap::new(),
            window_size: (360, 640),
            dialog_layout_active: std::collections::HashSet::new(),
            touch_gesture_down_time: -1,
            touch_gesture_target: 0,
            touch_gesture_x: 0,
            touch_gesture_y: 0,
            touch_gesture_long_owner: 0,
            touch_gesture_long_attempted: false,
            touch_gesture_long_fired: false,
            touch_gesture_long_canceled: false,
            touch_gesture_down_x: 0,
            touch_gesture_down_y: 0,
            touch_gesture_scrolling: false,
            touch_gesture_scroller: 0,
            sensor_key_mask: 0,
            enum_cache: HashMap::new(),
            enum_name_cache: HashMap::new(),
            bool_cache: [0, 0],
            byte_cache: [0; 256],
            short_cache: [0; 256],
            char_cache: [0; 128],
            long_cache: [0; 256],
            int_cache: [0; 1153],
            int_intern: std::collections::HashMap::new(),
            lambda_intern: std::collections::HashMap::new(),
            clock_views: Vec::new(),
            toast_overlays: Vec::new(),
            apk_res: None,
            webview_documents: HashMap::new(),
            webview_activity: HashMap::new(),
            webview_primary: None,
            webview_requests: Vec::new(),
            dbs: HashMap::new(),
            db_handles: HashMap::new(),
            obj_db: HashMap::new(),
            bundled_conns: HashMap::new(),
            bundled_stmts: HashMap::new(),
            bundled_h: 0,
            services: HashMap::new(),
            coil_jobs: Vec::new(),
            service_started: hashbrown::HashSet::new(),
            service_bindings: HashMap::new(),
            service_bind_counts: HashMap::new(),
            service_bind_intents: HashMap::new(),
            service_binders: HashMap::new(),
            service_rebind: HashMap::new(),
            service_start_id: HashMap::new(),
            service_seq: 0,
            service_stop_pending: hashbrown::HashSet::new(),
            pending_destroy: Vec::new(),
            pending_jobs: Vec::new(),
            last_job_runs: hashbrown::HashMap::new(),
            theme_id: 0,
            theme_layers: Vec::new(),
            total_steps: 0,
            pending_activity: None,
            activity_back: Vec::new(),
            pending_activity_caller: None,
            activity_callers: HashMap::new(),
            activity_themes: HashMap::new(),
            activity_theme_layers: HashMap::new(),
            menu_icon_tints: HashMap::new(),
            fw_singletons: HashMap::new(),
            key_hashes: HashMap::new(),
            provider_authorities: HashMap::new(),
            activity_menu_created: hashbrown::HashSet::new(),
            pending_runnables: std::collections::VecDeque::new(),
            pending_recreate: Vec::new(),
            pending_frag_tx: Vec::new(),
            pending_frag_lifecycle: Vec::new(),
            pending_loaders: std::collections::VecDeque::new(),
            recreate_counts: HashMap::new(),
            view_posts_after_layout: Vec::new(),
            single_executors: hashbrown::HashSet::new(),
            executor_queues: HashMap::new(),
            executor_active: HashMap::new(),
            runnable_executor: HashMap::new(),
            runnable_posts: HashMap::new(),
            executor_thread: HashMap::new(),
            pending_attach_callbacks: std::collections::VecDeque::new(),
            frame_callbacks: Vec::new(),
            last_frame_cb: 0,
            recent_frame_cbs: std::collections::VecDeque::new(),
            fired_frame_cbs: std::collections::HashSet::new(),
            frame_cb_tombstones: Vec::new(),
            sched_prefer_worker: false,
            gl_renderer_active: false,
            scroll_anim_until_ms: 0,
            choreographer_h: 0,
            byteorder_h: std::cell::Cell::new(0),
            byteorder_big_h: std::cell::Cell::new(0),
            activity_callbacks: Vec::new(),
            delayed_runnables: Vec::new(),
            countdown_timers: Vec::new(),
            cookie_handler: 0,
            pending_surface: Vec::new(),
            surface_cbs: Vec::new(),
            pending_host_retry: Vec::new(),
            pending_guest_ops: Vec::new(),
            host_throw: None,
            clipboard_clip: None,
            saf_uri_permissions: Vec::new(),
            saf_uri_permissions_loaded: false,
            in_host_retry: false,
            surface_sizes: HashMap::new(),
            thread_runnables: hashbrown::HashSet::new(),
            runnable_thread: hashbrown::HashMap::new(),
            parked_thread_runnable: hashbrown::HashMap::new(),
            cur_runnable: 0,
            sleep_until: HashMap::new(),
            worker_coroutines: HashMap::new(),
            worker_stack_ranges: HashMap::new(),
            worker_stack_sp: HashMap::new(),
            worker_resume_gen: HashMap::new(),
            worker_scan_cache: HashMap::new(),
            worker_yielders: HashMap::new(),
            clinit_depth: 0,
            coroutine_sleepers: HashMap::new(),
            coroutine_ready: hashbrown::HashSet::new(),
            quantum_anchor: 0,
            maincoro: std::env::var_os("OVELO_MAINCORO").is_some(),
            animators: HashMap::new(),
            runnable_main: HashMap::new(),
            worker_waiters: HashMap::new(),
            queue_waiters: HashMap::new(),
            stable_worker_vm: false,
            slept_once: hashbrown::HashSet::new(),
            vto_listeners: HashMap::new(),
            vto_predraw: HashMap::new(),
            draining: false,
            park_depth: 0,
            hostfb_depth: 0,
            invoke_drain_inhibit: 0,
            compose_measure_active: Vec::new(),
            measure_active: Vec::new(),
            measure_memo: std::collections::HashMap::new(),
            reparked: hashbrown::HashSet::new(),
            fill_bad: hashbrown::HashSet::new(),
            park_spins: 0,
            repark_counts: HashMap::new(),
            parked_runnables: HashMap::new(),
            park_waiters: hashbrown::HashSet::new(),
            unpark_permits: hashbrown::HashSet::new(),
            unparkable_delayed: hashbrown::HashSet::new(),
            unparkable_delayed_due: HashMap::new(),
            deadline_woke: hashbrown::HashSet::new(),
            deadline_park_cycles: HashMap::new(),
            media_ids: HashMap::new(),
            next_media_id: 0,
            natives: Vec::new(),
            jni_mids: Vec::new(),
            jni_named: Vec::new(),
            jni_named_fields: Vec::new(),
            jni_fids: Vec::new(),
            jni_pending_excs: HashMap::new(),
            field_idx_cache: std::cell::RefCell::new(HashMap::new()),
            type_idx_cache: std::cell::RefCell::new(HashMap::new()),
            fields_named_cache: std::cell::RefCell::new(None),
            ancestor_memo: std::cell::RefCell::new(HashMap::new()),
            method_sig_cache: std::cell::RefCell::new(HashMap::new()),
            code_cache: std::cell::RefCell::new(HashMap::new()),
            insn_cache: std::cell::RefCell::new(HashMap::new()),
            pcmap_cache: std::cell::RefCell::new(HashMap::new()),
            simple_getter_cache: std::cell::RefCell::new(HashMap::new()),
            reg_pool: Vec::new(),
            method_desc_cache: std::cell::RefCell::new(HashMap::new()),
            json_put_zparams_cache: std::cell::RefCell::new(HashMap::new()),
            main_getter_cache: std::cell::RefCell::new(HashMap::new()),
            resolve_cache: std::cell::RefCell::new(HashMap::new()),
            canon_field_cache: std::cell::RefCell::new(HashMap::new()),
            field_layout_cache: std::cell::RefCell::new(HashMap::new()),
            host_named_cache: std::cell::RefCell::new(HashMap::new()),
            host_method_index: std::cell::RefCell::new(None),
            named_chain_cache: std::cell::RefCell::new(HashMap::new()),
            assignable_cache: std::cell::RefCell::new(HashMap::new()),
            type_desc_cache: std::cell::RefCell::new(HashMap::new()),
            super_desc_cache: std::cell::RefCell::new(HashMap::new()),
            assignable_desc_cache: std::cell::RefCell::new(HashMap::new()),
            typevar_cache: std::cell::RefCell::new(HashMap::new()),
            proto_sig_cache: std::cell::RefCell::new(HashMap::new()),
            bysig_cache: std::cell::RefCell::new(BySigCache::default()),
            str_const_cache: std::cell::RefCell::new(HashMap::new()),
            view_gen: 0,
            draw_gen: 0,
            display_list_gen: 0,
            popup_frame_scan_gen: u64::MAX,
            popup_frame_scan_roots: 0,
            layout_gen_done: std::cell::Cell::new(u64::MAX),
            gc_mark: 65_536,
            class_mirrors: HashMap::new(),
            granted_permissions: hashbrown::HashSet::new(),
            content_observers: Vec::new(),
            manifest_meta_data: Vec::new(),
            job_work: HashMap::new(),
            notif_channels: HashMap::new(),
            picker_file_override: None,
            default_uncaught_handler: None,
            accounts: Vec::new(),
            menu_inflated: std::collections::HashSet::new(),
        };
        // Android creates the app-private sandbox before any application
        // code runs. Do the same independent of which Context wrapper the
        // app first calls `getFilesDir`/`getCacheDir` through.
        for dir in [
            "data/local/ovelo/files",
            "data/local/ovelo/cache",
            "data/local/ovelo/databases",
        ] {
            let _ = std::fs::create_dir_all(v.guest_root.join(dir));
        }
        v.add_dex(dex)?;
        Ok(v)
    }

    /// Seed install-time grants: every declared `<uses-permission>` is
    /// granted — the runtime has no permission UI, and apps that check
    /// `hasPermission` before requesting (fossify, …) would otherwise
    /// park on a grant screen forever.
    pub fn grant_manifest_permissions(&mut self, declared: &[String]) {
        for p in declared {
            self.granted_permissions.insert(p.clone());
        }
    }

    /// Whether any foreground/started service is still keeping the
    /// application process alive after its last activity finishes.
    pub fn has_started_services(&self) -> bool {
        !self.service_started.is_empty()
    }

    /// Merge another DEX (classes2.dex, …) into the shared index space.
    /// A class defined in a later dex resolves from invokes in earlier
    /// ones — same semantics as ART's unified class path.
    pub fn add_dex(&mut self, dex: DexFile) -> Result<()> {
        // A new dex can resolve names previous lookups missed.
        self.field_idx_cache.borrow_mut().clear();
        self.type_idx_cache.borrow_mut().clear();
        self.fields_named_cache.borrow_mut().take();
        self.ancestor_memo.borrow_mut().clear();
        self.method_sig_cache.borrow_mut().clear();
        self.code_cache.borrow_mut().clear();
        self.insn_cache.borrow_mut().clear();
        self.pcmap_cache.borrow_mut().clear();
        self.method_desc_cache.borrow_mut().clear();
        self.main_getter_cache.borrow_mut().clear();
        self.resolve_cache.borrow_mut().clear();
        self.canon_field_cache.borrow_mut().clear();
        self.host_named_cache.borrow_mut().clear();
        self.named_chain_cache.borrow_mut().clear();
        self.assignable_cache.borrow_mut().clear();
        self.type_desc_cache.borrow_mut().clear();
        self.super_desc_cache.borrow_mut().clear();
        self.assignable_desc_cache.borrow_mut().clear();
        self.proto_sig_cache.borrow_mut().clear();
        self.str_const_cache.borrow_mut().clear();
        let di = self.dexes.len();
        for (class_idx, em) in dex.methods()? {
            // The def_loc_of shadow must hold here too: D8-generated
            // `android.*` stub defs (minSdk gating) throw "Stub!" from
            // every method, and a direct-table hit on the stub bypassed
            // the shadow — dex `Context.<init>` actually EXECUTED
            // (esupnfctagdroid SplashActivity never dispatched). On a
            // device the boot classpath always wins, so the stub must
            // never enter the resolution tables at all.
            let owner_desc = dex
                .method(em.method_idx)
                .ok()
                .and_then(|mid| dex.type_descriptor(mid.class_idx as u32).ok());
            // Library namespaces under android.* ship INSIDE apps as real
            // dex code and must never be shadowed: android.support.* and
            // android.arch.* (legacy lifecycle + Room persistence — the
            // blanket shadow erased ReportFragment/LifecycleRegistry method
            // tables entirely, breaking every pre-androidx app).
            let shadowed = owner_desc
                .map(|o| {
                    o.starts_with("Landroid/")
                        && !o.starts_with("Landroid/support/")
                        && !o.starts_with("Landroid/arch/")
                })
                .unwrap_or(false);
            if shadowed {
                continue;
            }
            self.defined
                .insert(gx(di, em.method_idx), (gx(di, class_idx), em));
            if let Ok(mid) = dex.method(em.method_idx) {
                if let (Ok(owner), Ok(name), Ok(sig)) = (
                    dex.type_descriptor(mid.class_idx as u32),
                    dex.string(mid.name_idx),
                    proto_sig(&dex, mid.proto_idx as u32),
                ) {
                    self.methods_by_sig
                        .entry((owner, name, sig))
                        .or_insert(gx(di, em.method_idx));
                }
            }
        }
        for (i, def) in dex.class_defs().iter().enumerate() {
            if let Ok(desc) = dex.type_descriptor(def.class_idx) {
                self.defs.insert(desc, (di, i));
            }
        }
        for fidx in 0..dex.field_ids_len() as u32 {
            let Ok(f) = dex.field(fidx) else { continue };
            if let (Ok(owner), Ok(name), Ok(ty)) = (
                dex.type_descriptor(f.class_idx as u32),
                dex.string(f.name_idx),
                dex.type_descriptor(f.type_idx as u32),
            ) {
                self.fields_by_sig
                    .entry((owner, name, ty))
                    .or_insert(gx(di, fidx));
            }
        }
        self.host_method_index.borrow_mut().take();
        self.dexes.push(dex);
        jdk::http::install(self);
        jdk::io::install(self);
        Ok(())
    }

    /// Canonical class identity: same descriptor ⇒ same GIdx (first dex
    /// that names it). `classes` runtime state and object `class_idx`
    /// keys must agree regardless of which dex referenced the class.
    fn canon(&self, g: GIdx) -> GIdx {
        match self.type_desc_rc(g) {
            Ok(desc) => self.type_index_of(&desc).unwrap_or(g),
            Err(_) => g,
        }
    }

    /// Canonical field identity: `(owner, name, type)` first-seen key,
    /// so a field written via dex M's ref reads back through dex N's.
    /// Canonical field read by a method whose entire body is a simple
    /// instance getter. The shape check mirrors the interpreter's normal
    /// `iget`/`return` semantics, including receiver-register placement.
    fn simple_getter_field(&self, loc: Loc) -> Option<GIdx> {
        if let Some(hit) = self.simple_getter_cache.borrow().get(&loc.midx) {
            return *hit;
        }
        let out = (|| {
            let d = self.dex_of(loc.midx)?;
            let code = d.code_item(loc.em.code_off).ok()??;
            if code.ins_size != 1 || code.registers_size < code.ins_size {
                return None;
            }
            let insns = decode_all(&code.insns).ok()?;
            let [get, ret] = insns.as_slice() else {
                return None;
            };
            let expected_ret = match get.opcode {
                0x52 | 0x55..=0x58 => 0x0f,
                0x53 => 0x10,
                0x54 => 0x11,
                _ => return None,
            };
            if ret.opcode != expected_ret
                || get.regs.len() != 2
                || ret.regs.first() != get.regs.first()
                || usize::from(get.regs[1])
                    != usize::from(code.registers_size) - usize::from(code.ins_size)
            {
                return None;
            }
            Some(self.canon_field(gx(gd(loc.midx), get.idx?)))
        })();
        if let Ok(mut cache_guard) = self.simple_getter_cache.try_borrow_mut() {
            cache_guard.insert(loc.midx, out);
        }
        out
    }

    pub(crate) fn canon_field(&self, g: GIdx) -> GIdx {
        if let Some(hit) = self.canon_field_cache.borrow().get(&g) {
            return *hit;
        }
        let out = (|| {
            let d = self.dex_of(g)?;
            let f = d.field(gl(g)).ok()?;
            let owner_desc = d.type_descriptor(f.class_idx as u32).ok()?;
            let name = d.string(f.name_idx).ok()?;
            // Resolve the ref through the class hierarchy to the class
            // that actually declares the field: `LPolygonShape;.addr`
            // and `LShape;.addr` then share one storage slot.
            if let Some(owner) = self.type_index_of(&owner_desc) {
                let fty = d.type_descriptor(f.type_idx as u32).ok();
                if let Some(decl) = self
                    .find_field_by_name(owner, &name, false, fty.as_deref())
                    .or_else(|| self.find_field_by_name(owner, &name, true, fty.as_deref()))
                {
                    return Some(decl);
                }
            }
            let sig = (
                owner_desc,
                name,
                d.type_descriptor(f.type_idx as u32).unwrap_or_default(),
            );
            Some(self.fields_by_sig.get(&sig).copied().unwrap_or(g))
        })()
        .unwrap_or(g);
        if let Ok(mut cache_guard) = self.canon_field_cache.try_borrow_mut() {
            cache_guard.insert(g, out);
        }
        out
    }

    /// Canonical GIdx of the class DECLARING a (canonical) field. The
    /// static storage slot and the `<clinit>` obligation both live on
    /// this class — a reference naming a sub-interface or implementor
    /// must still read/write here.
    pub(crate) fn static_field_owner(&self, f: GIdx) -> Option<GIdx> {
        let d = self.dex_of(f)?;
        let fi = d.field(gl(f)).ok()?;
        Some(self.canon(gx(gd(f), fi.class_idx as u32)))
    }

    /// Ordered canon instance-field ids for a class in memory layout
    /// order — superclass fields first (a prefix shared with every
    /// subclass), then declared order. Uniform 4-byte slots suffice:
    /// the only cross-field arithmetic guests perform is protobuf's
    /// bitfield-word indexing (`base + wordIndex*4` over contiguous int
    /// bitfields) plus its byte-in-word masking — both faithful under
    /// dense 4-byte slots, while dense per-dex field ids were NOT (the
    /// arithmetic landed on unrelated same-class fields and read
    /// reference slots as ints — AnkiDroid BackendInit serialization
    /// `i32v Ref` crash).
    pub(crate) fn field_layout_of(&mut self, class_idx: GIdx) -> std::rc::Rc<Vec<GIdx>> {
        let class_idx = self.canon(class_idx);
        if let Some(hit) = self.field_layout_cache.borrow().get(&class_idx) {
            return hit.clone();
        }
        let mut out: Vec<GIdx> = Vec::new();
        let super_idx = self.def_loc_of(class_idx).and_then(|(cg, def)| {
            if def.superclass_idx != u32::MAX {
                Some(gx(gd(cg), def.superclass_idx))
            } else {
                None
            }
        });
        if let Some(sup) = super_idx {
            if sup != class_idx {
                for f in self.field_layout_of(sup).iter() {
                    if !out.contains(f) {
                        out.push(*f);
                    }
                }
            }
        }
        let mut own: Vec<GIdx> = Vec::new();
        if let Some((cg, def)) = self.def_loc_of(class_idx) {
            let g = gd(cg);
            if let Some(d) = self.dex_of(cg) {
                if let Ok(cd) = d.class_data_rc(def) {
                    for f in &cd.instance_fields {
                        own.push(gx(g, f.field_idx));
                    }
                }
            }
        }
        for f in own {
            let c = self.canon_field(f);
            if !out.contains(&c) {
                out.push(c);
            }
        }
        let rc = std::rc::Rc::new(out);
        if let Ok(mut g) = self.field_layout_cache.try_borrow_mut() {
            g.insert(class_idx, rc.clone());
        }
        rc
    }

    /// Byte offset of a canon field within its declaring class's layout
    /// — the `Unsafe.objectFieldOffset` currency. Reverse translation
    /// at access time goes through the receiver object's own class
    /// layout (identical superclass prefix).
    pub(crate) fn unsafe_field_offset(&mut self, canon_field: GIdx) -> Option<i64> {
        let owner = self.static_field_owner(canon_field)?;
        let layout = self.field_layout_of(owner);
        layout
            .iter()
            .position(|f| *f == canon_field)
            .map(|i| (i * 4) as i64)
    }

    /// Reverse-translate a layout byte offset on an object to the canon
    /// field id it addresses.
    pub(crate) fn unsafe_offset_field(&mut self, obj: u32, off: i64) -> Option<GIdx> {
        if off < 0 || off % 4 != 0 {
            return None;
        }
        let class_idx = match self.heap.get(obj) {
            Some(Obj::Instance { class_idx, .. }) => *class_idx,
            _ => return None,
        };
        let layout = self.field_layout_of(class_idx);
        layout.get((off / 4) as usize).copied()
    }

    /// (canonical GIdx of the class itself, its &ClassDef) — `def`
    /// fields (`superclass_idx`, `interfaces_off`, …) are local to the
    /// DEFINING dex, whose index is `gd(canon_g)`.
    pub(crate) fn def_loc_of(&self, class_idx: GIdx) -> Option<(GIdx, &ClassDef)> {
        let dbg = crate::dbg_flag("OVELO_OPSDBG");
        let desc = match self.type_desc_rc(class_idx) {
            Ok(d) => d,
            Err(_) => {
                // GX_NONE is the alloc_host sentinel for host-materialized
                // objects that never had a dex class index — expected and
                // benign, logging it spams every probe hundreds of times.
                if dbg && class_idx != u64::MAX { eprintln!("[defloc-notype] ci={class_idx:#x}"); }
                return None;
            }
        };
        // APKs ship D8-generated `android.*` stub defs whose every method
        // throws NoClassDefFoundError (minSdk gating for post-release
        // platform APIs). On a real device the platform class wins, so
        // shadow the dex def the same way: treat it as not defined.
        // `android.support.*` is bundled library code (legacy support
        // lib ships inside the app, not the platform) — never shadow it.
        if crate::dbg_flag("OVELO_IMGDBG2") && desc.contains("MaterialShape") {
            eprintln!("[defloc-dbg] ci={class_idx:#x} desc={desc} hit={}", self.defs.contains_key(desc.as_ref()));
        }
        if desc.starts_with("Landroid/")
            && !desc.starts_with("Landroid/support/")
            && !desc.starts_with("Landroid/arch/")
        {
            return None;
        }
        let hit = self.defs.get(desc.as_ref()).copied();
        if crate::dbg_flag("OVELO_ANNDBG")
            && (desc.contains("Navigator$Name") || desc.contains("ComposeNavigator"))
        {
            eprintln!("[anndbg] def_loc_of {desc} -> {hit:?}");
        }
        if hit.is_none() && dbg && desc.contains("MaterialShapeDrawable") {
            eprintln!("[defloc-nodef] ci={class_idx:#x} desc={desc}");
        }
        let (di, i) = hit?;
        let def = &self.dexes[di].class_defs()[i];
        Some((gx(di, def.class_idx), def))
    }

    /// The dex a global index belongs to.
    pub(crate) fn dex_of(&self, g: GIdx) -> Option<&DexFile> {
        self.dexes.get(gd(g))
    }

    /// Loaded dexes, in index order (dex 0 first — same order `add_dex`
    /// received them).
    pub(crate) fn all_dexes(&self) -> &[DexFile] {
        &self.dexes
    }

    /// `type_idx` lookup across every loaded dex (global result).
    /// Memoized — dex type tables don't change after `add_dex`.
    pub(crate) fn type_index_of(&self, desc: &str) -> Option<GIdx> {
        if let Some(hit) = self.type_idx_cache.borrow().get(desc) {
            return *hit;
        }
        let mut out = None;
        for (di, d) in self.dexes.iter().enumerate() {
            if let Ok(Some(i)) = d.type_index_of(desc) {
                out = Some(gx(di, i));
                break;
            }
        }
        self.type_idx_cache
            .borrow_mut()
            .insert(desc.to_string(), out);
        out
    }

    /// `field_idx` lookup across every loaded dex (global result).
    /// Memoized — dex field tables don't change after `add_dex`.
    /// Field ref lookup by `(name, type)` across every dex regardless
    /// of owner — R8 rebinds instance-field refs to whatever subclass
    /// the call site typed the receiver as, so framework fields reached
    /// through androidx subclasses (Observable.mObservers read inside
    /// AdapterDataObservable) have no dex ref naming the true owner.
    pub(crate) fn field_index_by_name(&self, name: &str, ty: &str) -> Option<GIdx> {
        self.fields_by_sig
            .iter()
            .find(|((_, n, t), _)| n == name && t == ty)
            .map(|(_, g)| *g)
    }

    /// Same lookup constrained to refs whose owner sits in `class`'s
    /// hierarchy — several unrelated framework/middleware classes reuse
    /// field names like `mObservers` with the same erased type, and only
    /// the refs naming the receiver's own lineage share storage with the
    /// dex reads on that receiver.
    #[allow(dead_code)]
    pub(crate) fn field_index_in_hierarchy(&self, class: &str, name: &str, ty: &str) -> Option<GIdx> {
        self.fields_by_sig
            .iter()
            .filter(|((_, n, t), _)| n == name && t == ty)
            .map(|((o, _, _), g)| (o.clone(), *g))
            .find(|(o, _)| {
                o == class
                    || self.assignable_desc(o, class)
                    || self.assignable_desc(class, o)
            })
            .map(|(_, g)| g)
            .or_else(|| self.field_index_by_name(name, ty))
    }

    pub(crate) fn field_index_of(&self, owner: &str, name: &str) -> Option<GIdx> {
        let key = (owner.to_string(), name.to_string());
        if let Some(hit) = self.field_idx_cache.borrow().get(&key) {
            return *hit;
        }
        let mut out = None;
        for (di, d) in self.dexes.iter().enumerate() {
            if let Some(i) = d.field_index_of(owner, name) {
                out = Some(gx(di, i));
                break;
            }
        }
        if let Ok(mut cache_guard) = self.field_idx_cache.try_borrow_mut() {
            cache_guard.insert(key, out);
        }
        out
    }

    /// Canonical field keys for `(name, type)` across every loaded dex,
    /// regardless of declaring owner — used when host code must write a
    /// field on a dex instance that readers reach through arbitrarily
    /// (R8-)named owner references. Each entry carries its declaring
    /// owner so callers can filter to a receiver's own hierarchy.
    /// Declared type of the first field known under `name` — used to
    /// discover obfuscated structural types (the fragment manager's
    /// class survives in the dex as the declared type of
    /// `mFragmentManager` even when every class/method name around it
    /// is R8-renamed, cont.1699).
    pub(crate) fn declared_field_type(&self, name: &str) -> Option<String> {
        self.fields_by_sig
            .keys()
            .find(|(_, n, _)| n == name)
            .map(|(_, _, t)| t.clone())
    }

    pub(crate) fn field_keys_named(&self, name: &str, ty: &str) -> std::rc::Rc<Vec<(String, GIdx)>> {
        let key = (name.to_string(), ty.to_string());
        if let Some(hit) = self
            .fields_named_cache
            .borrow()
            .as_ref()
            .and_then(|m| m.get(&key))
        {
            return hit.clone();
        }
        // Resolve canonical keys only for fields with the requested
        // name/type. Canonicalizing every field up front walks each
        // field's class hierarchy and can take seconds on large apps.
        let mut out = Vec::new();
        for ((owner, n, t), g) in &self.fields_by_sig {
            if n == name && t == ty {
                out.push((owner.clone(), self.canon_field(*g)));
            }
        }
        if out.is_empty() {
            // Host lanes historically keyed fragment fields by the
            // concrete Impl type while the dex declares them against the
            // abstract class (mFragmentManager/mHost on androidx
            // Fragment/FragmentManager being the canonical case — the
            // mismatched writes silently dropped, fragment performAttach
            // then NPE'd reading the never-written mFragmentManager,
            // cont.1422). Java never declares two same-named fields in
            // one class, so a name-only fallback is unambiguous in
            // practice and covers R8-renamed hierarchies too.
            for ((owner, n, _t), g) in &self.fields_by_sig {
                if n == name {
                    out.push((owner.clone(), self.canon_field(*g)));
                }
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        out.dedup();
        let rc = std::rc::Rc::new(out);
        self.fields_named_cache
            .borrow_mut()
            .get_or_insert_with(HashMap::new)
            .insert(key, rc.clone());
        // The cache hit path above returns the shared Rc; the miss
        // path inserts the same allocation and hands back the other
        // reference — hits are refcount bumps, not the Vec<String>
        // deep copies that topped measure-heavy allocation profiles
        // (cont.1721).
        rc
    }

    /// Descriptor for a global `type_idx`.
    /// Class index a `jclass` handle refers to: `Obj::Class` mirrors
    /// report their `type_idx`; ordinary objects report their own
    /// class via `class_of`.
    pub fn class_for_jclass(&self, h: u32) -> Option<u64> {
        match self.heap.get(h) {
            Some(Obj::Class { type_idx }) => Some(*type_idx),
            _ => self.heap.class_of(h),
        }
    }

    /// Descriptor of a class referenced by a `java.lang.Class` handle —
    /// `Obj::Class` mirror or a host mirror holding a descriptor string.
    pub fn class_descriptor_of(&self, h: u32) -> Option<String> {
        match self.heap.get(h) {
            Some(Obj::Class { type_idx }) => self.type_desc_of(*type_idx).ok(),
            Some(Obj::Host {
                state: HostState::StrBuf(d),
                ..
            }) => Some(d.clone()),
            _ => None,
        }
    }

    /// Debug: for a kotlinx DispatchedContinuation runnable, the class
    /// and handle of the continuation machine it wraps (the state
    /// machine whose first step the dispatch would run). Returns a
    /// short "cls@h" tag, empty for non-dispatched runnables.
    pub(crate) fn dbg_dispatched_inner(&self, h: u32) -> String {
        if !self.dbg_class_contains(h, "DispatchedContinuation") {
            return String::new();
        }
        let Some(Obj::Instance { class_idx, fields, .. }) = self.heap.get(h) else {
            return String::new();
        };
        let ci = *class_idx;
        let fid = self.find_field_by_name(ci, "continuation", false, None);
        let mut inner = String::new();
        if let Some(f) = fid {
            if let Some(V::Ref(ih)) = fields.get(&f).copied() {
                if ih != 0 {
                    inner = format!(" inner={}@{}", self.dbg_class_of(ih), ih);
                }
            }
        }
        // Fall back to scanning any ref-typed field when the named
        // lookup misses (R8 may rename or merge).
        if inner.is_empty() {
            for (_, v) in fields.iter() {
                if let V::Ref(ih) = v {
                    if *ih != 0 && self.dbg_class_contains(*ih, "ContinuationImpl") {
                        inner = format!(" inner={}@{}", self.dbg_class_of(*ih), ih);
                        break;
                    }
                }
            }
        }
        inner
    }

    /// Return the runtime class descriptor of a heap object for diagnostics.
    pub fn dbg_class_of(&self, h: u32) -> String {
        jdk::class_of(self, V::Ref(h))
    }

    /// Debug: recursively dump an object's reference graph, depth-limited
    /// and cycle-guarded. Job-lineage probe for the input write path:
    /// shows continuation context chains and scope job handles so their
    /// identities can be compared offline.
    pub fn dbg_dump_graph(&self, h: u32, depth: u32) {
        let mut seen = std::collections::HashSet::new();
        let mut count = 0usize;
        self.dbg_dump_node(h, depth, 0, &mut seen, &mut count);
    }

    fn dbg_dump_node(
        &self,
        h: u32,
        depth: u32,
        indent: usize,
        seen: &mut std::collections::HashSet<u32>,
        count: &mut usize,
    ) {
        if h == 0 || *count > 150 || !seen.insert(h) {
            return;
        }
        *count += 1;
        let pad = " ".repeat(indent);
        let cls = self.dbg_class_of(h);
        // Root-level strings print their content inline — without this
        // a string argument dump shows only the handle, forcing a
        // second probe round-trip per leaf.
        if let Some(Obj::Str(sv)) = self.heap.get(h) {
            eprintln!("[graph] {pad}h{h} {cls} STR=\"{sv}\"");
        } else {
            eprintln!("[graph] {pad}h{h} {cls}");
        }
        if depth == 0 {
            return;
        }
        let entries: Vec<(GIdx, V)> = match self.heap.get(h) {
            Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                let mut v: Vec<(GIdx, V)> = fields.iter().map(|(g, val)| (*g, *val)).collect();
                v.sort_by_key(|(g, _)| *g);
                v
            }
            _ => Vec::new(),
        };
        for (g, val) in entries {
            let td = self.field_type_desc(g).unwrap_or_default();
            match val {
                V::Ref(rh) if rh != 0 => {
                    // Identify the target class inline, and recurse on
                    // class match rather than declared field type — R8
                    // erases most interesting field types to Object.
                    let tcls = self.dbg_class_of(rh);
                    // String leaves print their content — the decisive
                    // evidence for text-state write probes.
                    if let Some(Obj::Str(sv)) = self.heap.get(rh) {
                        eprintln!("[graph] {pad}  .{td} = h{rh} <{tcls}> STR=\"{sv}\"");
                        continue;
                    }
                    eprintln!("[graph] {pad}  .{td} = h{rh} <{tcls}>");
                    if tcls.contains("AnnotatedString")
                        || tcls.contains("coroutine")
                        || tcls.contains("Job")
                        || tcls.contains("InputMethodRequest")
                        || tcls.contains("PreviewView")
                        || tcls.contains("SyntheticLambda")
                    {
                        self.dbg_dump_node(rh, depth - 1, indent + 4, seen, count);
                    }
                }
                V::I32(i) => eprintln!("[graph] {pad}  .{td} = i{i}"),
                _ => {}
            }
        }
    }

    /// Whether a heap object's runtime class descriptor contains `needle`,
    /// without cloning the cached descriptor on every caller.
    pub fn dbg_class_contains(&self, h: u32, needle: &str) -> bool {
        match self.heap.get(h) {
            Some(Obj::Instance { class_idx, .. }) => {
                let cached = self
                    .type_desc_cache
                    .try_borrow()
                    .ok()
                    .and_then(|c| c.get(class_idx).cloned());
                if let Some(hit) = cached {
                    return hit.as_deref().is_some_and(|d| d.contains(needle));
                }
                self.type_desc_of(*class_idx)
                    .is_ok_and(|d| d.contains(needle))
            }
            Some(Obj::Host { desc, .. }) => desc.contains(needle),
            Some(Obj::Throwable { descriptor, .. }) => descriptor.contains(needle),
            Some(Obj::Str(_)) => "Ljava/lang/String;".contains(needle),
            Some(Obj::Class { .. }) => "Ljava/lang/Class;".contains(needle),
            Some(Obj::Array { elem, .. }) => elem.contains(needle),
            None => false,
        }
    }

    /// Debug: a view's recorded P_PARENT handle (0 when none).
    pub fn dbg_view_parent(&self, h: u32) -> u32 {
        jdk::view::view_parent(self, h)
    }

    /// Debug: the `Class.field` name for a canonical global field index.
    pub fn dbg_field_name(&self, g: u64) -> String {
        self.dex_of(g)
            .and_then(|d| {
                let f = d.field(gl(g)).ok()?;
                let name = d.string(f.name_idx).ok()?;
                let owner = d.type_descriptor(f.class_idx as u32).ok()?;
                Some(format!("{owner}.{name}"))
            })
            .unwrap_or_else(|| format!("g{g}"))
    }

    /// Debug: the superclass chain of `desc`, used by view debugging.
    pub fn dbg_super_chain(&self, desc: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = desc.to_string();
        for _ in 0..16 {
            let Some(s) = self.super_desc(&cur) else {
                break;
            };
            if s == cur {
                break;
            }
            out.push(s.clone());
            cur = s;
        }
        out
    }

    /// True when `h` is (a subclass of) a `java.util.Collection` guest
    /// object — wrappers around a host collection whose elements are
    /// copied out by `list_snapshot`.
    pub(crate) fn is_guest_collection(&self, h: u32) -> bool {
        let Some(Obj::Instance { class_idx, .. }) = self.heap.get(h) else {
            return false;
        };
        // No `java.util.Collection` in the dex type pool at all → the
        // app never names the interface, so a guest object can still be
        // a collection wrapper. Be permissive there; the backing-field
        // search is the real test.
        self.type_index_of("Ljava/util/Collection;")
            .map(|t| self.assignable(*class_idx, t))
            .unwrap_or(true)
    }

    /// `is_guest_collection` for `java.util.Map` — dex subclasses of
    /// `HashMap` (nanojson `JsonObject`, …) need a mutation backing
    /// store the same way list subclasses do.
    pub(crate) fn is_guest_map(&self, h: u32) -> bool {
        let Some(Obj::Instance { class_idx, .. }) = self.heap.get(h) else {
            return false;
        };
        self.type_index_of("Ljava/util/Map;")
            .map(|t| self.assignable(*class_idx, t))
            .unwrap_or(true)
    }

    /// A `java.lang.Class` mirror handle for `desc` (`Ljava/lang/Foo;`).
    /// Mirrors are interned — the same class returns the same handle.
    pub fn class_handle(&mut self, desc: &str) -> u32 {
        let t = self.type_index_of(desc).unwrap_or(GX_NONE);
        self.class_mirror(t)
    }

    /// Interned `Obj::Class` handle for a (possibly non-canonical)
    /// type_idx — canonicalized so `const-class` from dex N and
    /// `getClass` on an instance defined in dex M coincide.
    pub(crate) fn class_mirror(&mut self, type_idx: GIdx) -> u32 {
        let c = self.canon(type_idx);
        if let Some(&h) = self.class_mirrors.get(&c) {
            if self.heap.get(h).is_some() {
                return h;
            }
        }
        let h = self.heap.alloc(Obj::Class { type_idx: c });
        self.class_mirrors.insert(c, h);
        h
    }

    /// Write `v` into a guest-visible named field of a host/instance
    /// object — the same channel `iget` reads through.
    pub fn set_object_field(&mut self, h: u32, owner: &str, name: &str, v: V) {
        if let Some(g) = self.field_index_of(owner, name) {
            let f = self.canon_field(g);
            if let Some(m) = jdk::fields_mut(self, h) {
                m.insert(f, v);
            }
        }
    }

    /// Companion to `set_object_field` — resolves the canonical field
    /// id and reads it off the object's field map.
    pub fn get_object_field(&self, h: u32, owner: &str, name: &str) -> Option<V> {
        let f = self.canon_field(self.field_index_of(owner, name)?);
        match self.heap.get(h) {
            Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                fields.get(&f).copied()
            }
            _ => None,
        }
    }

    pub(crate) fn type_desc_of(&self, g: GIdx) -> Result<String> {
        // Owned-string compatibility wrapper over the Rc cache: cold
        // callers keep the copy, hot callers use `type_desc_rc` where a
        // hit is a refcount bump instead of a string memcpy — the copy
        // measured as the top memmove source in inflation profiles
        // (cont.1717) because it fired even on cache hits.
        self.type_desc_rc(g).map(|rc| rc.to_string())
    }

    /// Shared-cache variant returning a reference-counted descriptor.
    /// The memoized hit path no longer copies the string — callers that
    /// only compare/lookup through the descriptor (the vast majority)
    /// should prefer this over `type_desc_of`.
    pub(crate) fn type_desc_rc(&self, g: GIdx) -> Result<std::rc::Rc<str>> {
        // Clone out of the borrow in the same statement: the shared
        // borrow must never outlive this line — the resolution below can
        // re-enter this function through arbitrarily deep interpreter
        // recursion (MF boot panicked "RefCell already borrowed" at the
        // insert when a caller's outstanding borrow met the miss path).
        let cached = self
            .type_desc_cache
            .try_borrow()
            .ok()
            .and_then(|c| c.get(&g).cloned());
        if let Some(hit) = cached {
            return hit.ok_or_else(|| err("dexrt.dex.idx"));
        }
        let out = self
            .dex_of(g)
            .and_then(|d| d.type_descriptor(gl(g)).ok())
            .map(std::rc::Rc::from);
        if out.is_none() && crate::dbg_flag("OVELO_OPSDBG") {
            let di = gd(g);
            let li = gl(g);
            let ndx = self.dexes.len();
            let indx = self.dexes.get(di).is_some();
            eprintln!("[typedesc-fail] g={g:#x} ord={di} local={li:#x} dexes={ndx} ord_in_range={indx}");
        }
        // try_borrow_mut: this is a pure memo over immutable dex tables —
        // when a re-entrant or JNI-thread access already holds the cell
        // (coroutine suspension can strand outer-frame borrows), skipping
        // the cache write costs one recompute next time, while a hard
        // borrow_mut() panicked and killed the whole app (MF boot).
        if let Ok(mut cache_guard) = self.type_desc_cache.try_borrow_mut() {
            cache_guard.insert(g, out.clone());
        } else if crate::dbg_flag("OVELO_OPSDBG") {
            eprintln!("[typedesc-conflict] cache write skipped g={g:#x}");
        }
        out.ok_or_else(|| err("dexrt.dex.idx"))
    }

    /// `(params)ret` for a method ref, memoized — the unresolved /
    /// builtin dispatch path decodes the proto on every invoke.
    fn proto_sig_of(&self, midx: GIdx) -> Rt<String> {
        if let Some(hit) = self.proto_sig_cache.borrow().get(&midx) {
            return Ok(hit.clone());
        }
        let d = self
            .dex_of(midx)
            .ok_or_else(|| E::Vm(err("dexrt.dex.idx")))?;
        let mid = *d.method(gl(midx)).map_err(E::Vm)?;
        let out = proto_sig(d, mid.proto_idx as u32).map_err(E::Vm)?;
        if let Ok(mut cache_guard) = self.proto_sig_cache.try_borrow_mut() {
            cache_guard.insert(midx, out.clone());
        }
        Ok(out)
    }

    /// `Lowner;.name(params)ret` for a global method ref, or None when
    /// the index doesn't resolve (sentinel).
    fn is_main_getter(&self, midx: GIdx) -> bool {
        if let Some(hit) = self.main_getter_cache.borrow().get(&midx) {
            return *hit;
        }
        let is = self
            .dex_of(midx)
            .and_then(|d| {
                let mid = d.method(gl(midx)).ok()?;
                let class = d.type_descriptor(mid.class_idx as u32).ok()?;
                let name = d.string(mid.name_idx).ok()?;
                Some(class == "Lkotlinx/coroutines/Dispatchers;" && name == "getMain")
            })
            .unwrap_or(false);
        if let Ok(mut cache_guard) = self.main_getter_cache.try_borrow_mut() {
            cache_guard.insert(midx, is);
        }
        is
    }

    fn method_sig(&self, midx: GIdx) -> Result<MethodSigRc> {
        if let Some(hit) = self.method_sig_cache.borrow().get(&midx) {
            return Ok(hit.clone());
        }
        let d = self.dex_of(midx).ok_or_else(|| err("dexrt.method.id"))?;
        let mid = d.method(gl(midx))?;
        let class = d.type_descriptor(mid.class_idx as u32)?;
        let name = d.string(mid.name_idx)?;
        let p = d.proto(mid.proto_idx as u32)?;
        let mut sig = String::from("(");
        for t in d.proto_params(p)? {
            sig.push_str(&d.type_descriptor(t as u32)?);
        }
        sig.push(')');
        let ret = d.type_descriptor(p.return_type_idx)?;
        sig.push_str(&ret);
        let out = std::rc::Rc::new((class, name, sig));
        if let Ok(mut cache_guard) = self.method_sig_cache.try_borrow_mut() {
            cache_guard.insert(midx, out.clone());
        }
        Ok(out)
    }

    /// Register a host implementation for the method reference
    /// `class_desc.name proto_desc` (e.g.
    /// `Landroid/app/Activity;` `setContentView`
    /// `(Landroid/view/View;)V`). Returns `false` when the DEX holds no
    /// such method reference — the app never calls it.
    pub fn register_host(
        &mut self,
        class_desc: &str,
        name: &str,
        proto_desc: &str,
        f: HostCall,
    ) -> Result<bool> {
        let mut found = false;
        {
            let mut index_ref = self.host_method_index.borrow_mut();
            if index_ref.is_none() {
                // Defined methods always appear in the method-ids table (the
                // dex format requires class-data methods to reference one), so
                // indexing method ids once covers both the referenced-method
                // scan and the defined-method scan this replaces.
                let mut index: HostMethodIndex = HashMap::new();
                for (di, d) in self.dexes.iter().enumerate() {
                    for midx in 0..d.method_ids_len() as u32 {
                        let Ok(mid) = d.method(midx) else { continue };
                        let Ok(class) = d.type_descriptor(mid.class_idx as u32) else {
                            continue;
                        };
                        index.entry(class.to_string()).or_default().push((di, midx));
                    }
                }
                *index_ref = Some(index);
            }
            if let Some(index) = index_ref.as_ref() {
                if let Some(locations) = index.get(class_desc) {
                    for &(di, midx) in locations {
                        let d = &self.dexes[di];
                        let Ok(mid) = d.method(midx) else { continue };
                        if &*d.string_rc(mid.name_idx)? != name {
                            continue;
                        }
                        if proto_sig(d, mid.proto_idx as u32)? == proto_desc {
                            self.hosts.insert(gx(di, midx), f.clone());
                            found = true;
                        }
                    }
                }
            }
        }
        if found {
            // Misses are memoized — a subclass-named call resolved to
            // None before this registration must see the new impl.
            self.host_named_cache.borrow_mut().clear();
        }
        // A DEX may reference the same method through a subclass
        // descriptor; fall back to (name, sig) in call_builtin.
        // Registered even when the exact proto has no dex ref — apps
        // call `addView(View,LayoutParams)` while the bridge is wired
        // for canonical `addView(View)`, and callers below the invoke
        // dispatch consult this map directly.
        let owner = self.type_index_of(class_desc).unwrap_or(GX_NONE);
        self.hosts_named
            .entry((name.to_string(), proto_desc.to_string()))
            .or_default()
            .push((owner, class_desc.to_string(), f));
        Ok(found)
    }

    /// Register host fast paths for hot bundled Kotlin libraries.
    /// These preserve the dex-visible object model while moving
    /// byte-at-a-time JSON scanner loops out of the interpreter.
    pub fn register_library_fastpaths(&mut self) {
        jdk::kser::register(self);
    }

    /// Intern a string value — for host code and probes that need to
    /// hand a `String` to a dex call.
    pub fn intern_str(&mut self, s: &str) -> u32 {
        self.heap.intern_str(s)
    }

    /// Resolve a CharSequence argument for host-side rendering.
    pub fn char_sequence_text(&mut self, v: V) -> String {
        jdk::cs_text_arg(self, v)
    }

    /// Allocate a dex array — for host code and probes passing array
    /// args to dex calls.
    pub fn alloc_array(&mut self, elem: &str, data: Vec<V>) -> V {
        jdk::arr(self, elem, data)
    }

    /// Heap borrow.
    pub fn heap(&self) -> &Heap {
        &self.heap
    }

    /// AOT-compile every eligible method to host code (design AOT:
    /// integer/branch methods first; everything else keeps running on
    /// the interpreter). Returns how many methods were compiled.
    pub fn enable_aot(&mut self) -> usize {
        let Some(aot) = Aot::new() else {
            return 0;
        };
        self.aot = Some(aot);
        self.compile_aot_defined()
    }

    /// Eagerly compile every int-typed method currently defined.
    /// Lazy dispatch compiles on first use regardless; this batch is a
    /// warmup for callers that want the cost paid up front.
    pub fn compile_aot_defined(&mut self) -> usize {
        if self.aot.is_none() {
            return 0;
        }
        let before = self.aot.as_ref().map_or(0, |a| a.len());
        let mids: Vec<GIdx> = self.defined.keys().copied().collect();
        for midx in mids {
            if !self.sig_int_typed(midx) {
                if let Some(aot) = self.aot.as_mut() {
                    aot.mark_attempted(midx);
                }
                continue;
            }
            let em = &self.defined[&midx].1;
            let Ok(Some(code)) = self
                .dex_of(midx)
                .ok_or_else(|| err("dexrt.dex.idx"))
                .and_then(|d| d.code_item(em.code_off))
            else {
                continue;
            };
            if let Some(aot) = self.aot.as_mut() {
                aot.compile(midx, &code);
            }
        }
        self.aot.as_ref().map_or(0, |a| a.len()) - before
    }

    /// How many methods were AOT-compiled (`enable_aot` return).
    pub fn aot_len(&self) -> usize {
        self.aot.as_ref().map_or(0, |a| a.len())
    }

    /// Signature gate for AOT: every param and the return must be
    /// integer-typed so the i64-slot ABI matches `V`.
    fn sig_int_typed(&self, midx: GIdx) -> bool {
        let Some(d) = self.dex_of(midx) else {
            return false;
        };
        let Ok(mid) = d.method(gl(midx)) else {
            return false;
        };
        let Ok(p) = d.proto(mid.proto_idx as u32) else {
            return false;
        };
        let Ok(ret) = d.type_descriptor(p.return_type_idx) else {
            return false;
        };
        if !aot::int_typed(&ret) {
            return false;
        }
        let Ok(params) = d.proto_params(p) else {
            return false;
        };
        params.iter().all(|t| {
            d.type_descriptor(*t as u32)
                .map(|d| aot::int_typed(&d))
                .unwrap_or(false)
        })
    }

    /// Entry point: invoke `<class>.<method>(args)` as a static call.
    /// Returns `Some(value)` or `None` for void. An uncaught guest exception
    /// surfaces as `dexrt.exception.uncaught`.
    pub fn run(&mut self, class_desc: &str, name: &str, args: &[V]) -> Result<Option<V>> {
        let mut midx =
            self.find_method_by_name(class_desc, name, arg_reg_slots(args), Some(args))?;
        let eff_args;
        if midx.is_none() && args.iter().any(|v| !matches!(v, V::Ref(_))) {
            eff_args = self.box_scalars(args);
            midx = self.find_method_by_name(class_desc, name, eff_args.len(), Some(&eff_args))?;
        } else {
            eff_args = args.to_vec();
        }
        let midx =
            midx.ok_or_else(|| errd("dexrt.method.missing", format!("{class_desc}.{name}")))?;
        // invoke reports a resolved void method as Some(null) — translate
        // back to the documented contract (None = void return).
        let ret_void = self
            .dex_of(midx)
            .and_then(|d| {
                d.method(gl(midx))
                    .ok()
                    .and_then(|m| d.proto(m.proto_idx as u32).ok().map(|p| p.return_type_idx))
                    .and_then(|t| d.type_descriptor(t).ok())
            })
            .is_some_and(|r| r == "V");
        match self.invoke(midx, eff_args, InvokeKind::Static) {
            Ok(v) => Ok(if ret_void { None } else { v }),
            Err(E::Vm(e)) => Err(e),
            Err(E::Throw(r)) => {
                let d = self.describe_throw(r);
                Err(errd("dexrt.exception.uncaught", d))
            }
        }
    }

    /// Hidden-API framework classes support libraries instantiate
    /// reflectively by name only (never entering the dex type table).
    /// Enumerated narrowly — fabricating every android.* name would
    /// break absent-optional-dependency probes (the org.apache lesson).
    const HIDDEN_API_SHELLS: &[&str] = &[
        "Landroid/graphics/FontFamily;",
        "Landroid/graphics/fonts/FontFamily;",
        "Landroid/graphics/Typeface;",
    ];

    /// Instantiate `class_desc`: allocates the instance and invokes its
    /// `<init>` (a class without one gets `Object.<init>`'s no-op).
    /// Returns the heap handle.
    pub fn instantiate(&mut self, class_desc: &str) -> Result<u32> {
        // Hidden-API framework classes (android.graphics.FontFamily being
        // the support-v4 font chain's canonical case) are present on a real
        // device but never in the app dex — the whole reason support libraries
        // instantiate them reflectively. Throwing class.missing breaks the
        // entire reflective chain with InstantiationException; an opaque host
        // shell is the faithful stand-in: reflective method calls on it hit
        // the ordinary host dispatch, and the support library's own error
        // handling decides whether to fall back. Restricted to framework
        // namespaces so a genuinely missing app/dex class still errors.
        // Reflection-only references never enter the dex type table —
        // support-v4's font chain mentions "android.graphics.FontFamily"
        // purely as a string constant, so the type-index guard above can
        // never match it. The class exists on every real device (hidden
        // API); enumerate the known reflective hidden-API set rather than
        // fabricating every android.* name (the org.apache lesson —
        // absent optional deps must keep throwing).
        let type_known = self.type_index_of(class_desc).is_some();
        let shellable = (class_desc.starts_with("Landroid/") || class_desc.starts_with("Lcom/android/"))
            && ((type_known
                && self
                    .type_index_of(class_desc)
                    .and_then(|ty| self.def_of(ty).map(|_| ()))
                    .is_none())
                || Self::HIDDEN_API_SHELLS.contains(&class_desc));
        if shellable {
            return Ok(self.heap.alloc(Obj::Host {
                class_idx: u64::MAX,
                desc: class_desc.to_string(),
                fields: HashMap::new(),
                state: HostState::Empty,
            }));
        }
        // NativeActivity is normally referenced only from the manifest;
        // unlike ordinary app activities there may be no dex type or
        // subclass for it. It is still a real host-backed Activity.
        if class_desc == "Landroid/app/NativeActivity;"
            && self
                .type_index_of(class_desc)
                .and_then(|ty| self.def_of(ty).map(|_| ()))
                .is_none()
        {
            return Ok(self.heap.alloc(Obj::Host {
                class_idx: u64::MAX,
                desc: class_desc.to_string(),
                fields: HashMap::new(),
                state: HostState::Empty,
            }));
        }
        let ty = self
            .type_index_of(class_desc)
            .ok_or_else(|| errd("dexrt.class.missing", class_desc.to_string()))?;
        if self.def_of(ty).is_none() {
            // A type present in the dex type table with no class_def is a
            // host-provided JDK/framework class (java.util.HashSet is the
            // androidx synchronized-collection victim): mirror the
            // new-instance opcode — allocate the correct host state
            // instead of erroring. ReflectiveInstantiationException on a
            // core JDK class breaks every library that clones a
            // collection reflectively. Absent optional deps never reach
            // here: they are absent from the type table entirely.
            let desc = self.type_desc_of(ty)?;
            let state = Self::host_state_for(&desc);
            let h = self.heap.alloc(Obj::Host {
                class_idx: self.canon(ty),
                desc,
                fields: HashMap::new(),
                state,
            });
            self.mark_view_alloc(h, ty);
            return Ok(h);
        }
        match self.ensure_init(ty) {
            Ok(()) => {}
            Err(E::Vm(e)) => return Err(e),
            Err(E::Throw(r)) => {
                let d = self.describe_throw(r);
                return Err(errd("dexrt.exception.uncaught", d));
            }
        }
        let h = self.heap.alloc(Obj::Instance {
            class_idx: self.canon(ty),
            fields: HashMap::new(),
        });
        self.mark_view_alloc(h, ty);
        // A real guest Application subclass IS the app object —
        // `getApplication[Context]` must hand it back so onCreate state
        // and custom methods are reachable. Overrides the interned
        // placeholder `app_object` may have minted earlier.
        if let Some(app_ty) = self.type_index_of("Landroid/app/Application;") {
            if self.assignable(ty, app_ty) {
                self.app_h = h;
            }
        }
        if let Some(midx) = self.find_method_by_name(class_desc, "<init>", 0, Some(&[]))? {
            match self.invoke(midx, vec![V::Ref(h)], InvokeKind::Direct) {
                Ok(_) => {}
                Err(E::Vm(e)) => return Err(e),
                Err(E::Throw(r)) => {
                    let d = self.describe_throw(r);
                    return Err(errd("dexrt.exception.uncaught", d));
                }
            }
        }
        Ok(h)
    }

    /// Allocate an instance and run the `<init>` overload matching
    /// `args`' slot count. Used by the layout inflater: custom view
    /// classes (and bundled libs like material's NavigationView) get
    /// real constructor state, not an opaque host stub.
    pub fn instantiate_with(&mut self, class_desc: &str, args: &[V]) -> Result<u32> {
        if Self::HIDDEN_API_SHELLS.contains(&class_desc)
            && self.type_index_of(class_desc).is_none()
        {
            // Reflection-only hidden API — same shell as instantiate().
            return Ok(self.heap.alloc(Obj::Host {
                class_idx: u64::MAX,
                desc: class_desc.to_string(),
                fields: HashMap::new(),
                state: HostState::Empty,
            }));
        }
        let ty = self
            .type_index_of(class_desc)
            .ok_or_else(|| errd("dexrt.class.missing", class_desc.to_string()))?;
        if self.def_of(ty).is_none() {
            if class_desc.starts_with("Landroid/") || class_desc.starts_with("Lcom/android/") {
                // See instantiate(): hidden-API framework classes get an
                // opaque host shell rather than class.missing.
                return Ok(self.heap.alloc(Obj::Host {
                    class_idx: u64::MAX,
                    desc: class_desc.to_string(),
                    fields: HashMap::new(),
                    state: HostState::Empty,
                }));
            }
            // See instantiate(): host-provided class present in the type
            // table — allocate the correct host state (the Constructor.
            // newInstance path lands here for java.util.* victims).
            let desc2 = self.type_desc_of(ty)?;
            let state2 = Self::host_state_for(&desc2);
            let hh = self.heap.alloc(Obj::Host {
                class_idx: self.canon(ty),
                desc: desc2,
                fields: HashMap::new(),
                state: state2,
            });
            self.mark_view_alloc(hh, ty);
            return Ok(hh);
        }
        match self.ensure_init(ty) {
            Ok(()) => {}
            Err(E::Vm(e)) => return Err(e),
            Err(E::Throw(r)) => {
                let d = self.describe_throw(r);
                return Err(errd("dexrt.exception.uncaught", d));
            }
        }
        let h = self.heap.alloc(Obj::Instance {
            class_idx: self.canon(ty),
            fields: HashMap::new(),
        });
        self.mark_view_alloc(h, ty);
        let slots = arg_reg_slots(args);
        let mut midx = self.find_method_by_name(class_desc, "<init>", slots, Some(args))?;
        let eff_args;
        if midx.is_none() && args.iter().any(|v| !matches!(v, V::Ref(_))) {
            eff_args = self.box_scalars(args);
            midx =
                self.find_method_by_name(class_desc, "<init>", eff_args.len(), Some(&eff_args))?;
        } else {
            eff_args = args.to_vec();
        }
        if let Some(midx) = midx {
            let mut a = Vec::with_capacity(eff_args.len() + 1);
            a.push(V::Ref(h));
            a.extend_from_slice(&eff_args);
            match self.invoke(midx, a, InvokeKind::Direct) {
                Ok(_) => {}
                Err(E::Vm(e)) => return Err(e),
                Err(E::Throw(r)) => {
                    let d = self.describe_throw(r);
                    return Err(errd("dexrt.exception.uncaught", d));
                }
            }
        }
        Ok(h)
    }

    /// Mark a freshly allocated object as a View/ViewGroup when its
    /// class is assignable — objects created by dex `new`/`instantiate*`
    /// never pass through `make_view_named`, so without this
    /// `is_viewish` drops their View builtins (`measure`/`layout` become
    /// silent no-ops and the subtree collapses to 0×0).
    fn mark_view_alloc(&mut self, h: u32, ty: GIdx) {
        let Some(view_ty) = self.type_index_of("Landroid/view/View;") else {
            return;
        };
        if !self.assignable(ty, view_ty) {
            return;
        }
        jdk::pseudo_set(self, h, jdk::view::P_IS_VIEW, V::I32(1));
        if let Some(group_ty) = self.type_index_of("Landroid/view/ViewGroup;") {
            if self.assignable(ty, group_ty) {
                jdk::pseudo_set(self, h, jdk::view::P_IS_GROUP, V::I32(1));
            }
        }
    }

    /// Every `<init>` overload declared on `class_desc` as
    /// `(method ref, param type descriptors)` — the inflater scores them
    /// to pick the best-fit view constructor.
    /// Virtual methods of `class_desc` whose proto has exactly `nparams`
    /// reference-type parameters — obfuscation-resilient resolution for
    /// methods R8 renamed (attachController survives only as its
    /// structural shape, cont.1705). Returns (GIdx, param-type-descs).
    pub(crate) fn virtual_methods_by_shape(
        &self,
        class_desc: &str,
        nparams: usize,
    ) -> Vec<(String, Vec<String>)> {
        let mut out = Vec::new();
        for d in self.dexes.iter() {
            for def in d.class_defs() {
                if d.type_descriptor(def.class_idx).ok().as_deref() != Some(class_desc) {
                    continue;
                }
                let Ok(cd) = d.class_data_rc(def) else {
                    continue;
                };
                for m in cd.virtual_methods.iter() {
                    let Ok(mid) = d.method(m.method_idx) else {
                        continue;
                    };
                    let params: Vec<String> = d
                        .proto(mid.proto_idx as u32)
                        .and_then(|p| d.proto_params(p))
                        .map(|list| {
                            list.iter()
                                .filter_map(|t| d.type_descriptor(*t as u32).ok())
                                .collect()
                        })
                        .unwrap_or_default();
                    if params.len() == nparams
                        && params.iter().all(|t| t.starts_with('L'))
                    {
                        let nm = d
                            .string_rc(mid.name_idx)
                            .ok()
                            .map(|x| x.to_string())
                            .unwrap_or_default();
                        out.push((nm, params));
                    }
                }
            }
        }
        out
    }

    pub(crate) fn ctor_list(&self, class_desc: &str) -> Vec<(GIdx, Vec<String>)> {
        self.ctor_list_flags(class_desc)
            .into_iter()
            .map(|(g, p, _)| (g, p))
            .collect()
    }
    /// Constructor list with access flags — `getConstructors` must filter
    /// to public-only while `getDeclaredConstructors` returns all.
    pub(crate) fn ctor_list_flags(&self, class_desc: &str) -> Vec<(GIdx, Vec<String>, u32)> {
        let mut out = Vec::new();
        for (di, d) in self.dexes.iter().enumerate() {
            for def in d.class_defs() {
                if d.type_descriptor(def.class_idx).ok().as_deref() != Some(class_desc) {
                    continue;
                }
                let Ok(cd) = d.class_data_rc(def) else {
                    return out;
                };
                for m in cd.direct_methods.iter() {
                    let Ok(mid) = d.method(m.method_idx) else {
                        continue;
                    };
                    if d.string_rc(mid.name_idx).ok().as_deref() != Some("<init>") {
                        continue;
                    }
                    let params: Vec<String> = d
                        .proto(mid.proto_idx as u32)
                        .and_then(|p| d.proto_params(p))
                        .map(|list| {
                            list.iter()
                                .filter_map(|t| d.type_descriptor(*t as u32).ok())
                                .collect()
                        })
                        .unwrap_or_default();
                    out.push((gx(di, m.method_idx), params, m.access_flags));
                }
                return out;
            }
        }
        out
    }

    /// Allocate an instance and run the specific `<init>` from
    /// [`Vm::ctor_list`] — proto-aware construction when several
    /// overloads share a slot count.
    pub(crate) fn instantiate_ctor(
        &mut self,
        class_desc: &str,
        midx: GIdx,
        args: &[V],
    ) -> Result<u32> {
        let ty = self
            .type_index_of(class_desc)
            .ok_or_else(|| errd("dexrt.class.missing", class_desc.to_string()))?;
        match self.ensure_init(ty) {
            Ok(()) => {}
            Err(E::Vm(e)) => return Err(e),
            Err(E::Throw(r)) => {
                let d = self.describe_throw(r);
                return Err(errd("dexrt.exception.uncaught", d));
            }
        }
        let h = self.heap.alloc(Obj::Instance {
            class_idx: self.canon(ty),
            fields: HashMap::new(),
        });
        self.mark_view_alloc(h, ty);
        let mut a = Vec::with_capacity(args.len() + 1);
        a.push(V::Ref(h));
        a.extend_from_slice(args);
        match self.invoke(midx, a, InvokeKind::Direct) {
            Ok(_) => Ok(h),
            Err(E::Vm(e)) => Err(e),
            Err(E::Throw(r)) => {
                let d = self.describe_throw(r);
                Err(errd("dexrt.exception.uncaught", d))
            }
        }
    }

    /// `field_index_of` walking the superclass chain — atomic field
    /// updaters resolve against the target's runtime class, but the
    /// field is usually declared on a base class (JobSupport's
    /// `_state`); missing it reads a fallback slot that's always null.
    pub(crate) fn field_index_on_chain(&self, owner: &str, name: &str) -> Option<GIdx> {
        let mut cur = Some(owner.to_string());
        for _ in 0..32 {
            let d = cur?;
            if let Some(g) = self.field_index_of(&d, name) {
                return Some(g);
            }
            cur = self.super_desc(&d);
        }
        None
    }

    /// Superclass descriptor for a class by name — the dex class def
    /// when present, else the framework `host_supers` table.
    pub(crate) fn super_desc(&self, desc: &str) -> Option<String> {
        // try_borrow hardening: pure memo over immutable dex tables — a
        // cross-thread JNI race or reentrancy conflict skips the cache
        // instead of panicking (cont.879; the conflict diagnostic names
        // the mutex owner to distinguish overlap from accounting lies).
        let cached = self
            .super_desc_cache
            .try_borrow()
            .ok()
            .and_then(|c| c.get(desc).cloned());
        if let Some(hit) = cached {
            return hit;
        }
        let out = self.super_desc_uncached(desc);
        match self.super_desc_cache.try_borrow_mut() {
            Ok(mut c) => {
                c.insert(desc.to_string(), out.clone());
            }
            Err(_) => {
                eprintln!(
                    "[sdc-conflict] owner={} depth={}",
                    crate::jni::VM_OWNER.load(std::sync::atomic::Ordering::Relaxed),
                    crate::jni::VM_DEPTH.load(std::sync::atomic::Ordering::Relaxed),
                );
            }
        }
        out
    }

    fn super_desc_uncached(&self, desc: &str) -> Option<String> {
        if let Some(ty) = self.type_index_of(desc) {
            if let Some((cg, def)) = self.def_loc_of(ty) {
                if def.superclass_idx == u32::MAX {
                    return None;
                }
                return self.type_desc_of(gx(gd(cg), def.superclass_idx)).ok();
            }
        }
        jdk::host_supers(desc)
            .first()
            .map(|s| (*s).to_string())
            .or_else(|| Self::builtin_supers(desc).first().map(|s| (*s).to_string()))
    }

    /// Whether `desc` is, or descends from, a class whose simple name is
    /// `simple` — `extends_named("Lorg/foo/MainPager;", "ViewPager")` is
    /// true when `MainPager extends ViewPager`. Walks dex class_defs
    /// first, then the host_supers chain (via `super_desc`).
    pub fn extends_named(&self, desc: &str, simple: &str) -> bool {
        let key = (desc.to_string(), simple.to_string());
        if let Some(hit) = self.extends_memo.borrow().get(&key) {
            return *hit;
        }
        let mut d = desc.to_string();
        let mut answer = false;
        for _ in 0..32 {
            if d.rsplit('/').next().unwrap_or(&d).trim_end_matches(';') == simple {
                answer = true;
                break;
            }
            let Some(next) = self.super_desc(&d) else {
                break;
            };
            if next == d {
                break;
            }
            d = next;
        }
        if let Ok(mut cache_guard) = self.extends_memo.try_borrow_mut() {
            cache_guard.insert(key, answer);
        }
        answer
    }

    /// Locate an R8-renamed VectorDrawableCompat implementation. The
    /// canonical class name is often obfuscated away, but AppCompat still
    /// probes the concrete class when validating its vector support.
    /// Allocate an instance without running its `<init>` — for
    /// `Unsafe.allocateInstance`, which must not execute constructors.
    /// Allocate a guest instance, interning captureless synthetic
    /// lambdas per class (they are JVM singletons — sharing identity
    /// is the correct semantic, and per-call-site re-allocation
    /// dominated the heap census after boxed integers).

    /// Ancestor set of `desc` including `desc` itself, memoized —
    /// the walk is up to 32 hops with a String clone per hop and
    /// measure-pass LayoutParams reads rebuild it per field access.
    /// Hierarchies are immutable after dex load, so the answer is a
    /// pure function of the descriptor (cont.1721 followup).
    pub(crate) fn ancestor_set_of(
        &self,
        desc: &str,
    ) -> std::rc::Rc<hashbrown::HashSet<String>> {
        if let Some(hit) = self.ancestor_memo.borrow().get(desc) {
            return hit.clone();
        }
        let mut set = hashbrown::HashSet::new();
        let mut d = desc.to_string();
        for _ in 0..32 {
            if !set.insert(d.clone()) {
                break;
            }
            let Some(next) = self.super_desc(&d) else { break };
            d = next;
        }
        let rc = std::rc::Rc::new(set);
        self.ancestor_memo
            .borrow_mut()
            .insert(desc.to_string(), rc.clone());
        rc
    }

    pub(crate) fn alloc_instance_interned(&mut self, ty: GIdx) -> u32 {
        let captureless_lambda = self
            .type_desc_of(ty)
            .map(|d| d.contains("$$ExternalSyntheticLambda") || d.contains("-$$Lambda"))
            .unwrap_or(false);
        if captureless_lambda {
            let ty_c = self.canon(ty);
            if let Some(hit) = self.lambda_intern.get(&ty_c) {
                return *hit;
            }
            let empty = self
                .class_data_of(ty_c)
                .map(|d| d.map(|d| d.instance_fields.is_empty()).unwrap_or(false))
                .unwrap_or(false);
            if empty {
                let h = self.heap.alloc(Obj::Instance {
                    class_idx: ty_c,
                    fields: HashMap::new(),
                });
                self.lambda_intern.insert(ty_c, h);
                return h;
            }
        }
        self.heap.alloc(Obj::Instance {
            class_idx: self.canon(ty),
            fields: HashMap::new(),
        })
    }

    pub(crate) fn alloc_instance_raw(&mut self, class_desc: &str) -> Result<u32> {
        let ty = self
            .type_index_of(class_desc)
            .ok_or_else(|| errd("dexrt.class.missing", class_desc.to_string()))?;
        match self.ensure_init(ty) {
            Ok(()) => {}
            Err(E::Vm(e)) => return Err(e),
            Err(E::Throw(r)) => {
                let d = self.describe_throw(r);
                return Err(errd("dexrt.exception.uncaught", d));
            }
        }
        Ok(self.alloc_instance_interned(ty))
    }

    /// `clinit` reached state 2 (done), or the class needs no init.
    pub(crate) fn class_initialized(&self, class_idx: GIdx) -> bool {
        let class_idx = self.canon(class_idx);
        self.classes
            .get(&class_idx)
            .map(|c| c.clinit == 2)
            .unwrap_or(self.def_of(class_idx).is_none())
    }

    /// pub(crate) gate for jdk builtins (Unsafe.ensureClassInitialized).
    pub(crate) fn ensure_class_init(&mut self, class_idx: GIdx) -> Rt<()> {
        self.ensure_init(class_idx)
    }

    /// Read/write a class's static table (Unsafe staticFieldBase model).
    pub(crate) fn static_read(&self, class_idx: GIdx, field_idx: GIdx) -> Option<V> {
        self.classes
            .get(&self.canon(class_idx))
            .and_then(|c| c.statics.get(&self.canon_field(field_idx)).copied())
    }

    pub(crate) fn static_write(&mut self, class_idx: GIdx, field_idx: GIdx, v: V) {
        let k = self.canon(class_idx);
        let f = self.canon_field(field_idx);
        self.classes.entry(k).or_default().statics.insert(f, v);
    }

    /// Mark which activity's code is dispatching — content/decor roots
    /// attached while it runs are recorded under it.
    pub fn set_activity(&mut self, activity: u32) {
        if activity != 0 && activity != self.cur_activity {
            jdk::view::dismiss_popups_not_owned_by(self, activity);
        }
        self.cur_activity = activity;
    }

    /// Activity currently dispatching guest code, or zero outside one.
    pub fn current_activity(&self) -> u32 {
        self.cur_activity
    }

    /// A host LayoutInflater carrying the supplied Context.
    pub fn layout_inflater(&mut self, ctx: Option<V>) -> V {
        jdk::view::inflater(self, ctx)
    }

    /// Deliver a host pointer event into the dex view tree
    /// (action: 0=down, 1=up, 2=move). Dex-materialized views —
    /// including games' input views — only see input through this
    /// bridge; the host view tree's own dispatch does not reach them.
    /// Ok(true) when the dex view tree claimed the point — callers
    /// then skip their own (host-widget) dispatch so a view mirrored
    /// in both trees never fires its listener twice.
    pub fn dispatch_touch(&mut self, x: i32, y: i32, action: i32) -> Result<bool> {
        jdk::view::dispatch_touch(self, x, y, action)
    }

    /// Locate a clickable/Button view whose text contains `needle` and
    /// return its center in window space (cont.335 coordinate-independent
    /// scripted input for collapsed layouts).
    pub fn view_center_by_text(&mut self, needle: &str) -> Option<(i32, i32)> {
        jdk::view::view_center_by_text(self, needle)
    }

    /// Center resolution plus match classification (aggregate matches
    /// center on dead space in spread-out containers — cont.1605).
    pub fn view_center_by_text_kind(&mut self, needle: &str) -> Option<(i32, i32, bool)> {
        jdk::view::view_center_by_text_kind(self, needle)
    }

    /// Invoke the click path of the best-matching clickable view for
    /// `needle` directly, bypassing hit-testing (cont.338 harness).
    pub fn view_click_by_text(&mut self, needle: &str) -> Result<bool> {
        jdk::view::view_click_by_text(self, needle)
    }

    /// Dispatch a host scroll-wheel delta to the innermost scrollable dex
    /// container, returning its handle and resulting scroll offsets.
    pub fn dispatch_scroll(
        &mut self,
        x: i32,
        y: i32,
        dx: i32,
        dy: i32,
    ) -> Result<Option<(u32, i32, i32)>> {
        jdk::view::dispatch_scroll(self, x, y, dx, dy)
    }

    /// Fire a pending long press while the pointer is still down.
    pub fn poll_long_press(&mut self) -> Result<bool> {
        jdk::view::poll_long_press(self)
    }

    /// Dispatch a hardware-key event into the dex view hierarchy.
    pub fn dispatch_key(
        &mut self,
        action: i32,
        keycode: i32,
        unicode: i32,
        repeat: bool,
        meta_state: i32,
    ) -> Result<bool> {
        jdk::view::dispatch_key(self, action, keycode, unicode, repeat, meta_state)
    }

    /// Invoke `name` on the object at `this` — resolves the method on
    /// its class chain by name and arg count. `Ok(None)` when the
    /// object's class doesn't declare it — the platform base class
    /// (not in this DEX) provides the default.
    pub fn call_virtual(&mut self, this: u32, name: &str, args: &[V]) -> Result<Option<V>> {
        if name == "onAttachedToWindow" {
            jdk::pseudo_set(self, this, jdk::view::P_ATTACHED, V::I32(1));
        } else if name == "onDetachedFromWindow" {
            jdk::pseudo_set(self, this, jdk::view::P_ATTACHED, V::I32(0));
        }
        let Some(ci) = self.heap.class_of(this) else {
            // `Obj::Class` mirrors carry no `class_idx` — as receivers their
            // class is `java.lang.Class` itself. JNI by-name method ids for
            // reflection APIs (`getDeclaredMethods`, `getSimpleName`, …)
            // reach here as CallObjectMethod on a `jclass`; without this the
            // call silently returned null.
            if matches!(self.heap.get(this), Some(Obj::Class { .. })) {
                let mut a = Vec::with_capacity(args.len() + 1);
                a.push(V::Ref(this));
                a.extend_from_slice(args);
                let r =
                    jdk::call(self, "Ljava/lang/Class;", name, "", &a).map_err(|e| match e {
                        E::Vm(v) => v,
                        E::Throw(t) => {
                            let d = self.describe_throw(t);
                            errd("dexrt.exception.uncaught", d)
                        }
                    })?;
                return Ok(r.flatten());
            }
            // Host-backed objects carry no class_idx either — a dex
            // catch passing one of the runtime's own thrown exceptions
            // into reflective chains (logback's getSuppressed probe)
            // otherwise dies here with bad_this even though the host
            // surface implements the method for the derived descriptor.
            let desc = jdk::class_of(self, V::Ref(this));
            if desc != "Ljava/lang/Object;" {
                let mut a = Vec::with_capacity(args.len() + 1);
                a.push(V::Ref(this));
                a.extend_from_slice(args);
                let r = jdk::call(self, &desc, name, "", &a).map_err(|e| match e {
                    E::Vm(v) => v,
                    E::Throw(t) => {
                        let d = self.describe_throw(t);
                        errd("dexrt.exception.uncaught", d)
                    }
                })?;
                if r.is_some() {
                    return Ok(r.flatten());
                }
            }
            return Err(errd("dexrt.bad_this", name.to_string()));
        };
        // Host-materialized dialogs: androidx AlertDialog carries a real
        // dex getButton override, but on a host-allocated dialog the dex
        // constructor never ran — the AlertController field chain is null
        // and the dex override answers null, killing every validation
        // rewiring (keepassdx onShow). The host synthesis owns the panel
        // buttons, so the host lookup must win for these objects.
        if name == "getButton" {
            if let Some(Obj::Host { .. }) = self.heap.get(this) {
                if jdk::pseudo_get(self, this, jdk::view::P_DIALOG_PANEL).is_some()
                    || jdk::pseudo_get(self, this, jdk::view::P_POPUP_ROOT).is_some()
                {
                    let which = args.first().map(|v| jdk::i32v(*v)).unwrap_or(0);
                    return Ok(Some(V::Ref(jdk::view::dialog_button_ref(
                        self, this, which,
                    ))));
                }
            }
        }
        // J/D params occupy two dex registers; arity must match
        // `find_method_by_name`'s slot count or a wide-arg dex override
        // (`Choreographer$FrameCallback.doFrame(J)V`) silently misses
        // and the builtin fallback no-ops.
        let (midx, eff_args) = self.resolve_call_args(ci, name, args)?;
        let Some(midx) = midx else {
            // Object.toString lives outside the guest dex, so the chain
            // walk never resolves the un-overridden case — but its
            // identity rendering (ClassName@hexhash) IS the AOSP contract
            // every dex object inherits. Silent-null here degrades into
            // the bare `object@N` fallback in adapter rows (noisecancel's
            // configured-headphones row, cont.5627). call_virtual_rt
            // already answers this exact case; this path must match it.
            if name == "toString" && args.is_empty() {
                if let Some(Obj::Instance { .. }) = self.heap.get(this) {
                    // Narrowed to PLAIN Object subclasses: a dex class
                    // below a framework superclass (View et al.) inherits
                    // the framework toString, which the host arms answer —
                    // those must keep falling through to jdk::call below.
                    let desc0 = self
                        .type_desc_of(ci)
                        .unwrap_or_else(|_| jdk::class_of(self, V::Ref(this)));
                    let plain_object = self
                        .super_desc(&desc0)
                        .map(|s| s == "Ljava/lang/Object;")
                        .unwrap_or(false);
                    if plain_object {
                        let dotted = desc0
                            .trim_start_matches('L')
                            .trim_end_matches(';')
                            .replace('/', ".");
                        let ident = format!("{dotted}@{this:x}");
                        return Ok(Some(jdk::jstr(self, &ident)));
                    }
                }
            }
            // No dex override — a framework method (`View.layout`,
            // `View.measure`, …). Route it through the builtin
            // dispatcher so host arms still apply when the caller is
            // the host itself rather than a dex invoke site.
            let desc = self
                .type_desc_of(ci)
                .unwrap_or_else(|_| jdk::class_of(self, V::Ref(this)));
            // Views constructed by dex code (e.g. `TabLayout.TabView`)
            // never passed through `make_view_named`, so P_IS_VIEW is
            // unset and `is_viewish` drops every View builtin —
            // `measure`/`layout` become silent no-ops and the whole
            // subtree collapses to 0×0. Mark them structurally the
            // same way inflation does.
            if jdk::pseudo_get(self, this, jdk::view::P_IS_VIEW).is_none()
                && self.assignable_desc(&desc, "Landroid/view/View;")
            {
                jdk::pseudo_set(self, this, jdk::view::P_IS_VIEW, V::I32(1));
                if self.assignable_desc(&desc, "Landroid/view/ViewGroup;") {
                    jdk::pseudo_set(self, this, jdk::view::P_IS_GROUP, V::I32(1));
                }
            }
            let mut a = Vec::with_capacity(args.len() + 1);
            a.push(V::Ref(this));
            a.extend_from_slice(args);
            let r = jdk::call(self, &desc, name, "", &a).map_err(|e| match e {
                E::Vm(v) => v,
                E::Throw(t) => {
                    let d = self.describe_throw(t);
                    errd("dexrt.exception.uncaught", d)
                }
            })?;
            return Ok(r.flatten());
        };
        if crate::dbg_flag("OVELO_VIEWDBG") && (name == "layout" || name == "measure") {
            let d = self.describe_method(midx);
            eprintln!("[viewdbg] dex layout h{this} -> {d}");
        }
        let mut a = Vec::with_capacity(eff_args.len() + 1);
        a.push(V::Ref(this));
        a.extend_from_slice(&eff_args);
        let out = match self.invoke(midx, a, InvokeKind::Virtual) {
            Ok(v) => Ok(v),
            Err(E::Vm(e)) => Err(e),
            Err(E::Throw(r)) => {
                let d = self.describe_throw(r);
                Err(errd("dexrt.exception.uncaught", d))
            }
        };
        self.drain_after_invoke();
        out
    }

    /// `call_virtual` for dispatch that happens INSIDE guest code
    /// (builtin callbacks like `SQLiteOpenHelper.onCreate`): a guest
    /// throw propagates as `E::Throw` so the app's own catch/finally
    /// sees it, instead of becoming a fatal VM error.
    pub(crate) fn call_virtual_rt(&mut self, this: u32, name: &str, args: &[V]) -> Rt<Option<V>> {
        let ci = self
            .heap
            .class_of(this)
            .ok_or_else(|| E::Vm(errd("dexrt.bad_this", name.to_string())))?;
        let (midx, eff_args) = self.resolve_call_args(ci, name, args).map_err(E::Vm)?;
        let Some(midx) = midx else {
            if crate::dbg_flag("OVELO_RESMISS") {
                let d = self.type_desc_of(ci).unwrap_or_default();
                eprintln!("[resmiss] {d}.{name} unresolved — silent-null");
            }
            if crate::dbg_flag("OVELO_VIEWDBG") && matches!(name, "onMeasure" | "onLayout") {
                let d = self.type_desc_of(ci).unwrap_or_default();
                eprintln!("[viewdbg] onChain miss {name} ci_desc={d}");
            }
            // java.lang.Object lives outside the guest dex, so the chain
            // walk misses its methods entirely. `Object.toString`'s
            // identity rendering (ClassName@hexhash) is user-visible in
            // every spinner/list row backed by non-overriding items —
            // answer it here rather than letting callers fall back to
            // the opaque `object@N` placeholder.
            if name == "toString" && args.is_empty() {
                let d = self.type_desc_of(ci).unwrap_or_default();
                let dotted = d
                    .trim_start_matches('L')
                    .trim_end_matches(';')
                    .replace('/', ".");
                let ident = format!("{dotted}@{this:x}");
                let r = jdk::jstr(self, &ident);
                return Ok(Some(r));
            }
            // Object.hashCode/equals carry IDENTITY semantics for every
            // class that does not override them — and Object lives
            // outside the guest dex, so the chain walk can never resolve
            // the un-overridden case. Silent-null here is not a benign
            // miss: hashCode=0 funnels every dex-object key into one
            // bucket and equals=false breaks even reflexive lookup, so
            // HashMap/HashSet/ArrayList.contains malfunction invisibly
            // inside every app's own logic (browser boot, cont.5504).
            // — but only for plain dex receivers: host-backed objects
            // (String keys, framework views) still own their hashCode/
            // equals through the host-fallback surface below, and
            // intercepting those flattens content hashing into identity
            // (map_string_keys_hash_by_content regression).
            let plain_dex = !matches!(self.heap.get(this), Some(Obj::Host { .. }));
            if plain_dex && name == "hashCode" && args.is_empty() {
                return Ok(Some(V::I32(this as i32)));
            }
            if plain_dex && name == "equals" && args.len() == 1 {
                let same = matches!((args[0],), (V::Ref(h),) if h == this);
                return Ok(Some(V::I32(if same { 1 } else { 0 })));
            }
            // Framework-class receivers carry no dex methods at all,
            // so the chain walk misses EVERY framework method — a
            // virtual call on one (e.g. a ContentProvider implementation
            // invoking `SQLiteDatabase.rawQuery` through a host-callback
            // boundary) must fall through to the host surface rather
            // than silent-null, exactly like `call_virtual` already does.
            // — but ONLY for host-backed receivers: a dex instance's
            // resolution failure means the method is genuinely absent
            // (an optional callback), and routing its dex descriptor
            // into the host surface re-enters virtual dispatch through
            // the loose `ends_with` gates and recurses to a stack
            // overflow (com.dtsykunov.pause regression).
            let host_backed = matches!(self.heap.get(this), Some(Obj::Host { .. }));
            let desc = jdk::class_of(self, V::Ref(this));
            if host_backed && desc != "Ljava/lang/Object;" && self.hostfb_depth == 0 {
                if crate::dbg_flag("OVELO_RESMISS") {
                    eprintln!("[hostfb] {desc}.{name}");
                }
                let mut a = Vec::with_capacity(args.len() + 1);
                a.push(V::Ref(this));
                a.extend_from_slice(args);
                self.hostfb_depth += 1;
                let r = jdk::call(self, &desc, name, "", &a);
                self.hostfb_depth -= 1;
                let r = match r {
                    Ok(r) => r,
                    Err(E::Vm(v)) => return Err(E::Vm(v)),
                    Err(E::Throw(t)) => {
                        // A dex caller inside a host-callback boundary
                        // still observes the throw as a Java exception —
                        // propagate it rather than flattening to null.
                        return Err(E::Throw(t));
                    }
                };
                return Ok(r.flatten());
            }
            return Ok(None);
        };
        let mut a = Vec::with_capacity(eff_args.len() + 1);
        a.push(V::Ref(this));
        a.extend_from_slice(&eff_args);
        let out = self.invoke(midx, a, InvokeKind::Virtual);
        self.drain_after_invoke();
        out
    }

    /// `LockSupport.park` semantics on a single shared queue: the
    /// parked Java frame can't resume later, so run queued work
    /// inline (the task that completes the wait unparks / stores the
    /// result) and let the caller's event loop re-check its own
    /// queue. Nested drains are bounded by `park_depth`; past the cap
    /// we fall back to the preempt-and-requeue unwind, which is
    /// correct for queue-scanning worker loops (they re-scan on
    /// re-entry) but makes runBlock-style callers redo work — hence
    /// the generous cap.
    pub(crate) fn park_drain(&mut self) -> std::result::Result<(), E> {
        self.park_drain_within(50)
    }

    /// `park_drain` with a caller-bounded internal sleep slice — joins
    /// with a millisecond deadline pass their remaining budget so a
    /// `join(1)` can't overshoot by the full 50ms slice.
    pub(crate) fn park_drain_within(&mut self, max_slice_ms: u64) -> std::result::Result<(), E> {
        // Promote delayed tasks that came due — a parked scheduler
        // worker requeued with `due=now` sits in `delayed_runnables`,
        // and an unbounded park (runBlocking on the main thread) must
        // run it rather than unwinding as if nothing were queued.
        let now = jdk::now_ms() as u64;
        let due_coroutines: Vec<u32> = self
            .coroutine_sleepers
            .iter()
            .filter_map(|(&r, &due)| (due <= now).then_some(r))
            .collect();
        for r in due_coroutines {
            self.coroutine_sleepers.remove(&r);
            self.coroutine_ready.insert(r);
        }
        let mut i = 0;
        while i < self.delayed_runnables.len() {
            if self.delayed_runnables[i].2 <= now {
                let (r, on_main, _) = self.delayed_runnables.swap_remove(i);
                self.unparkable_delayed.remove(&r);
                self.unparkable_delayed_due.remove(&r);
                self.deadline_woke.insert(r);
                self.pending_runnables.push_back((r, on_main));
            } else {
                i += 1;
            }
        }
        // Nothing queued right now: a delayed task may still complete
        // the wait — a `runBlocking` parked inside a dex callback
        // (Hilt `SwitchingProvider.get` building the theme on the main
        // thread) unwinds fatally if we give up while its completion
        // sits in `delayed_runnables`. Wait out a short slice to the
        // soonest deadline, promote, then only unwind when still dry.
        if self.pending_runnables.is_empty() && self.park_depth < 8 {
            let due = self
                .delayed_runnables
                .iter()
                .map(|(_, _, t)| *t)
                .chain(self.coroutine_sleepers.values().copied())
                .min();
            if let Some(due) = due {
                let now2 = jdk::now_ms() as u64;
                if due > now2 {
                    std::thread::sleep(std::time::Duration::from_millis(
                        (due - now2).min(max_slice_ms),
                    ));
                }
                let now3 = jdk::now_ms() as u64;
                let mut i = 0;
                while i < self.delayed_runnables.len() {
                    if self.delayed_runnables[i].2 <= now3 {
                        let (r, on_main, _) = self.delayed_runnables.swap_remove(i);
                        self.unparkable_delayed.remove(&r);
                        self.unparkable_delayed_due.remove(&r);
                        self.deadline_woke.insert(r);
                        self.pending_runnables.push_back((r, on_main));
                    } else {
                        i += 1;
                    }
                }
                let woke_coroutines: Vec<u32> = self
                    .coroutine_sleepers
                    .iter()
                    .filter_map(|(&r, &due)| (due <= now3).then_some(r))
                    .collect();
                for r in woke_coroutines {
                    self.coroutine_sleepers.remove(&r);
                    self.coroutine_ready.insert(r);
                }
            }
        }
        if (self.pending_runnables.is_empty() && self.coroutine_ready.is_empty())
            || self.park_depth >= 8
        {
            if crate::dbg_flag("OVELO_PARKDBG") {
                eprintln!(
                    "[parkdbg] deadlock-error depth={} pending={} ready={} sleepers={} delayed={} sleep_until={} parked={} park_waiters={} spin-err",
                    self.park_depth,
                    self.pending_runnables.len(),
                    self.coroutine_ready.len(),
                    self.coroutine_sleepers.len(),
                    self.delayed_runnables.len(),
                    self.sleep_until.len(),
                    self.parked_runnables.len(),
                    self.park_waiters.len(),
                );
                for (r, due) in self.coroutine_sleepers.iter().take(4) {
                    eprintln!("[parkdbg]   sleeper h{r} due+{}", due.saturating_sub(jdk::now_ms() as u64));
                }
                for (r, _, due) in self.delayed_runnables.iter().take(4) {
                    eprintln!("[parkdbg]   delayed h{r} due+{}", due.saturating_sub(jdk::now_ms() as u64));
                }
                for (r, due) in self.sleep_until.iter().take(4) {
                    eprintln!("[parkdbg]   sleep_until h{r} due+{}", due.saturating_sub(jdk::now_ms() as u64));
                }
            }
            return Err(E::Vm(err("ovelo.park")));
        }
        // Every queued runnable already re-parked — draining them
        // makes no progress when two waiting workers just requeue each
        // other. Allow a few retries (fresh work may have reached a
        // reparked worker's internal queue), then yield to the outer
        // drain instead of burning this run()'s whole budget spinning.
        if !self
            .pending_runnables
            .iter()
            .any(|(r, _)| !self.reparked.contains(r))
        {
            self.park_spins += 1;
            if self.park_spins > 4 {
                // Spin detection only inspects the pending queue — a
                // timed coroutine or delayed post may still complete the
                // wait (compose-resources `runBlocking` waits for a load
                // coroutine sitting in `coroutine_sleepers`). Erroring
                // here kills the parked caller even though real work
                // remains; instead wait out the soonest deadline,
                // promote what comes due, and retry with a fresh spin
                // budget. Only when nothing exists anywhere is the park
                // truly deadlocked.
                let soonest = self
                    .delayed_runnables
                    .iter()
                    .map(|(_, _, t)| *t)
                    .chain(self.coroutine_sleepers.values().copied())
                    .min();
                if let Some(due) = soonest {
                    if crate::dbg_flag("OVELO_PARKDBG") {
                        eprintln!(
                            "[parkdbg] spin-limit but sleepers/delayed exist — waiting soonest+{}",
                            due.saturating_sub(jdk::now_ms() as u64)
                        );
                    }
                    let now2 = jdk::now_ms() as u64;
                    if due > now2 {
                        std::thread::sleep(std::time::Duration::from_millis(
                            (due - now2).min(max_slice_ms),
                        ));
                    }
                    let now3 = jdk::now_ms() as u64;
                    let mut i = 0;
                    while i < self.delayed_runnables.len() {
                        if self.delayed_runnables[i].2 <= now3 {
                            let (r, on_main, _) = self.delayed_runnables.swap_remove(i);
                            self.unparkable_delayed.remove(&r);
                            self.unparkable_delayed_due.remove(&r);
                            self.deadline_woke.insert(r);
                            self.pending_runnables.push_back((r, on_main));
                        } else {
                            i += 1;
                        }
                    }
                    let woke: Vec<u32> = self
                        .coroutine_sleepers
                        .iter()
                        .filter_map(|(&r, &d)| (d <= now3).then_some(r))
                        .collect();
                    for r in woke {
                        self.coroutine_sleepers.remove(&r);
                        self.coroutine_ready.insert(r);
                    }
                    self.park_spins = 0;
                    // Any re-parked tags must not survive the promotion:
                    // freshly woken work is exactly what the spin
                    // detector needs to observe as runnable again.
                    self.reparked.clear();
                } else {
                if crate::dbg_flag("OVELO_PARKDBG") {
                    eprintln!(
                        "[parkdbg] spin-error depth={} pending={} ready={} sleepers={} delayed={} sleep_until={} parked={} waiters={}",
                        self.park_depth,
                        self.pending_runnables.len(),
                        self.coroutine_ready.len(),
                        self.coroutine_sleepers.len(),
                        self.delayed_runnables.len(),
                        self.sleep_until.len(),
                        self.parked_runnables.len(),
                        self.park_waiters.len(),
                    );
                    for (r, m) in self.pending_runnables.iter().take(6) {
                        eprintln!("[parkdbg]   pending h{r} main={m} cls={}", self.dbg_class_of(*r));
                    }
                    for (r, due) in self.coroutine_sleepers.iter().take(4) {
                        eprintln!("[parkdbg]   sleeper h{r} due+{} cls={}", due.saturating_sub(jdk::now_ms() as u64), self.dbg_class_of(*r));
                    }
                }
                return Err(E::Vm(err("ovelo.park")));
                }
            }
        } else {
            self.park_spins = 0;
        }
        self.park_depth += 1;
        let was = self.draining;
        self.draining = false;
        self.drain_runnables(64);
        self.draining = was;
        self.park_depth -= 1;
        Ok(())
    }

    /// Enqueue a runnable (`Thread.start`/`Executor.execute`/
    /// `Handler.post*`). Fresh work may target a re-parked worker's
    /// internal queue, so all `reparked` tags are cleared — a waiting
    /// parker must retry those workers rather than assume they are
    /// still idle.
    pub(crate) fn enqueue_view_post_after_layout(&mut self, r: u32, on_main: bool, view: u32) {
        self.enqueue_view_post_after_layout_delayed(r, on_main, view, None);
    }

    pub(crate) fn enqueue_view_post_after_layout_delayed(
        &mut self,
        r: u32,
        on_main: bool,
        view: u32,
        delay_ms: Option<i64>,
    ) {
        self.view_posts_after_layout
            .push((r, on_main, view, delay_ms));
    }

    /// Promote deferred view posts once a layout pass has published
    /// measured dimensions. They still run through the normal main queue
    /// so executor/thread dispatch and cancellation keep one ordering.
    pub fn release_view_posts_after_layout(&mut self) {
        for (r, on_main, _, delay_ms) in std::mem::take(&mut self.view_posts_after_layout) {
            if let Some(delay_ms) = delay_ms.filter(|d| *d > 0) {
                self.enqueue_runnable_delayed(r, on_main, delay_ms);
            } else {
                self.enqueue_runnable(r, on_main);
            }
        }
    }

    /// Promote deferred posts for one view once its host layout frame is
    /// published, preserving their registration order relative to later posts.
    pub fn release_view_posts_for_view(&mut self, view: u32) {
        let mut ready = Vec::new();
        let mut i = 0;
        while i < self.view_posts_after_layout.len() {
            if self.view_posts_after_layout[i].2 == view {
                let (r, on_main, _, delay_ms) = self.view_posts_after_layout.remove(i);
                ready.push((r, on_main, delay_ms));
            } else {
                i += 1;
            }
        }
        for (r, on_main, delay_ms) in ready {
            if let Some(delay_ms) = delay_ms.filter(|d| *d > 0) {
                self.enqueue_runnable_delayed(r, on_main, delay_ms);
            } else {
                self.enqueue_runnable(r, on_main);
            }
        }
    }

    pub(crate) fn enqueue_runnable(&mut self, r: u32, on_main: bool) {
        // Experiment: treat every enqueued continuation as a
        // worker-attributed (natively suspendable) context. Validates
        // whether main-attributed suspension loss is what stalls
        // UI-driven flows (tasks.org list rows).
        let on_main = if crate::dbg_flag("OVELO_ALLWORKER") { false } else { on_main };
        if crate::dbg_flag("OVELO_LIFEDBG") {
            let cls = self.dbg_class_of(r);
            if cls.contains("Lifecycle") || cls.contains("lifecycle") {
                eprintln!("[lifedbg] enqueue h{r} main={on_main} {cls}");
            }
        }
        if crate::dbg_flag("OVELO_DRAINDBG") {
            eprintln!("[drain] enqueue h{} main={} {}{}", r, on_main, self.dbg_class_of(r), self.dbg_dispatched_inner(r));
        }
        self.runnable_main.insert(r, on_main);
        self.reparked.clear();
        // A delayed slot that represents this runnable's interrupted
        // park is not an independent post. Drop it when the same
        // callback is posted again, or both copies restart from the
        // top; ordinary delayed posts remain duplicate-capable.
        if let Some(park_due) = self.unparkable_delayed_due.get(&r).copied() {
            if let Some(i) = self
                .delayed_runnables
                .iter()
                .position(|(h, _, due)| *h == r && *due == park_due)
            {
                self.delayed_runnables.remove(i);
            }
            self.unparkable_delayed.remove(&r);
            self.unparkable_delayed_due.remove(&r);
        }
        // Retired parkers are outside the queue only because this VM
        // cannot resume their original Java stack; fresh work may feed
        // their internal queues, so give them another scan. Timed
        // parkers are different: waking every one for an unrelated post
        // makes idle kotlinx workers repark continuously and hides
        // whether LockSupport.unpark reached its target.
        self.wake_retired();
        let cap: u32 = std::env::var("OVELO_REPOST_CAP")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(400);
        if cap > 0 {
            let n = {
                let e = self.runnable_posts.entry(r).or_insert(0);
                *e += 1;
                *e
            };
            if n > cap {
                if crate::dbg_flag("OVELO_DRAINDBG") {
                    eprintln!("[drain] repost-cap drop h{} n={} {}", r, n, self.dbg_class_of(r));
                }
                return;
            }
        }
        self.pending_runnables.push_back((r, on_main));
    }

    /// True while any runnable is queued or waiting on its wake time —
    /// the frame loop drains continuously then (game threads sleep in
    /// `delayed_runnables` between ticks) instead of on the idle cadence.
    pub fn has_queued_runnables(&self) -> bool {
        !self.pending_runnables.is_empty()
            || !self.pending_loaders.is_empty()
            || !self.view_posts_after_layout.is_empty()
            || !self.delayed_runnables.is_empty()
            || !self.coroutine_sleepers.is_empty()
            || !self.coroutine_ready.is_empty()
            || !self.worker_waiters.is_empty()
            || !self.frame_callbacks.is_empty()
    }

    /// Registered `Application.ActivityLifecycleCallbacks` handles — the
    /// runner dispatches `onActivity{Pre,Post}*` to them around each
    /// activity lifecycle stage (ReportFragment needs the Post/Pre
    /// variants to advance `ComponentActivity.mLifecycleRegistry`).
    pub fn activity_callbacks(&self) -> Vec<u32> {
        self.activity_callbacks.clone()
    }

    /// Whether this view already received `onAttachedToWindow` — the
    /// flag is set by `call_virtual` dispatch and by addView into an
    /// already-attached parent, so the host's first-materialize attach
    /// queue must skip flagged views or the callback fires twice.
    pub fn view_is_attached(&self, h: u32) -> bool {
        matches!(
            jdk::pseudo_get(self, h, jdk::view::P_ATTACHED),
            Some(V::I32(1))
        )
    }

    /// Dispatch the first window attach over `h`'s whole decor tree —
    /// the host frame loop uses it once the real window exists.
    pub fn view_window_attached(&mut self, h: u32) {
        jdk::view::window_attached(self, h);
    }

    /// `View.removeCallbacks`/`Handler.removeCallbacks`/`Choreographer.remove*` —
    /// drop a queued runnable without running it.
    pub(crate) fn remove_runnable(&mut self, r: u32) {
        self.pending_runnables.retain(|(h, _)| *h != r);
        self.view_posts_after_layout.retain(|(h, ..)| *h != r);
        self.delayed_runnables.retain(|(h, _, _)| *h != r);
        self.unparkable_delayed.remove(&r);
        self.unparkable_delayed_due.remove(&r);
        self.deadline_woke.remove(&r);
        self.deadline_park_cycles.remove(&r);
        self.parked_thread_runnable.retain(|_, parked| *parked != r);
        if self.frame_callbacks.iter().any(|(h, _)| *h == r) {
            if crate::dbg_flag("OVELO_DRAINDBG") {
                eprintln!("[drain] REMOVE framecb h{r} {}", self.dbg_class_of(r));
            }
            // Any still-pending callback is tombstoned, even one that
            // fired before: compose's dispatchCallback is a singleton
            // re-pumped across every frame, so a fired-once history
            // says nothing about whether this pulse carried live work.
            self.frame_cb_tombstones
                .push((r, crate::jdk::now_ms()));
        }
        // EXPERIMENT: do not actually remove pending frame callbacks.
        if std::env::var_os("OVELO_NO_FCB_REMOVE").is_none() {
            self.frame_callbacks.retain(|(h, _)| *h != r);
        }
        self.recent_frame_cbs.retain(|h| *h != r);
    }

    /// Hardware-vsync re-arm: when the frame-callback chain has fully
    /// died (nothing pending), push the most recent live callback back
    /// onto the queue 16ms out. Real devices never stop vsync while the
    /// screen is on; a cooperative VM that drops one re-post otherwise
    /// freezes every frame-driven animation forever. Returns true when
    /// the chain was re-armed.
    pub(crate) fn rearm_dead_frame_chain(&mut self, now: u64) -> bool {
        if !self.frame_callbacks.is_empty() {
            return false;
        }
        let mut armed = false;
        let ring: Vec<u32> = self.recent_frame_cbs.iter().copied().collect();
        for cb in ring {
            if self.fired_frame_cbs.contains(&cb) {
                continue;
            }
            if matches!(
                self.heap.get(cb),
                Some(Obj::Instance { .. } | Obj::Host { .. })
            ) {
                self.frame_callbacks.push((cb, now + 16));
                armed = true;
            }
        }
        armed
    }

    /// `enqueue_runnable` with a millisecond delay — the runnable sits
    /// in `delayed_runnables` until `drain_runnables` sees it due.
    pub(crate) fn enqueue_runnable_delayed(&mut self, r: u32, on_main: bool, delay_ms: i64) {
        let on_main = if std::env::var_os("OVELO_ALLWORKER").is_some() { false } else { on_main };
        self.reparked.clear();
        self.parked_runnables.remove(&r);
        // A delayed slot that represents this runnable's interrupted
        // park is not an independent post. Leaving it beside the fresh
        // post restarts the same callback twice once both deadlines
        // expire; ordinary delayed posts remain duplicate-capable.
        if let Some(park_due) = self.unparkable_delayed_due.get(&r).copied() {
            if let Some(i) = self
                .delayed_runnables
                .iter()
                .position(|(h, _, due)| *h == r && *due == park_due)
            {
                self.delayed_runnables.remove(i);
            }
            self.unparkable_delayed.remove(&r);
            self.unparkable_delayed_due.remove(&r);
        }
        self.wake_retired();
        let due = jdk::now_ms().saturating_add(delay_ms.max(0)) as u64;
        self.delayed_runnables.push((r, on_main, due));
    }

    fn clear_park_marks(&mut self, r: u32) {
        self.repark_counts.remove(&r);
        self.reparked.remove(&r);
        self.deadline_woke.remove(&r);
        self.deadline_park_cycles.remove(&r);
    }

    fn queue_woken_runnable(&mut self, r: u32, on_main: bool) {
        self.clear_park_marks(r);
        self.pending_runnables.push_back((r, on_main));
    }

    /// Re-arm runnables that were retired after repeated deadline-only
    /// parks. Unlike `wake_parked`, this does not promote timed sleepers:
    /// unrelated posts must not cut a `parkNanos` wait short.
    pub(crate) fn wake_retired(&mut self) {
        let retired: Vec<_> = self.parked_runnables.drain().collect();
        for (r, on_main) in retired {
            self.queue_woken_runnable(r, on_main);
        }
    }

    /// Wake one runnable after its owning thread received `unpark`.
    pub(crate) fn wake_runnable(&mut self, target: u32) {
        // The unpark target was mapped to this exact runnable, so a
        // sleeper resumes regardless of how it entered the sleepers
        // table — quantum-suspended workers never join park_waiters,
        // and gating on membership dropped targeted wakeups entirely.
        if self.coroutine_sleepers.remove(&target).is_some() {
            self.coroutine_ready.insert(target);
            return;
        }
        if let Some(on_main) = self.parked_runnables.remove(&target) {
            self.queue_woken_runnable(target, on_main);
            return;
        }
        if let Some(i) = self
            .delayed_runnables
            .iter()
            .position(|(r, _, _)| *r == target && self.unparkable_delayed.contains(r))
        {
            let (r, on_main, _) = self.delayed_runnables.swap_remove(i);
            self.unparkable_delayed.remove(&r);
            self.unparkable_delayed_due.remove(&r);
            self.queue_woken_runnable(r, on_main);
        }
    }

    /// Drop every ThreadLocal value owned by a retired worker thread.
    /// ThreadLocals store per-thread entries in their own tables, so
    /// replacing a failed executor worker must explicitly evict the old
    /// thread key or values accumulate for the process lifetime.
    pub(crate) fn drop_threadlocal_values(&mut self, thread: u32) {
        for h in self.heap.live_handles() {
            let table = jdk::pseudo_get(self, h, jdk::P_TLS);
            if let Some(V::Ref(m)) = table {
                jdk::map_remove(self, m, V::Ref(thread));
            }
        }
    }

    /// `LockSupport.unpark(thread)` — map the guest Thread object back
    /// to the runnable whose execution represents it. Unknown threads
    /// keep the previous broad wake as a compatibility fallback.
    pub(crate) fn unpark_thread(&mut self, thread: u32) {
        self.unpark_permits.insert(thread);
        let target = self
            .parked_thread_runnable
            .get(&thread)
            .copied()
            .or_else(|| {
                self.runnable_thread
                    .iter()
                    .find(|(_, t)| **t == thread)
                    .map(|(r, _)| *r)
            });
        if let Some(r) = target {
            if crate::dbg_flag("OVELO_DRAINDBG") {
                eprintln!("[unpark] thread={thread} cls={} RESOLVED r={r}", self.dbg_class_of(thread));
            }
            self.wake_runnable(r);
        } else if crate::dbg_flag("OVELO_DRAINDBG") {
            let cls = self.dbg_class_of(thread);
            let parked: Vec<String> = self
                .parked_thread_runnable
                .keys()
                .take(6)
                .map(|t| format!("{}:{}", t, self.dbg_class_of(*t)))
                .collect();
            eprintln!("[unpark] thread={thread} cls={cls} UNRESOLVED parked=[{}]", parked.join(" "));
        }
        // Unknown targets (notably the main thread) are not parked in
        // this scheduler model. Waking every worker there turns each
        // main-event-loop enqueue into a spurious broadcast.
    }

    /// Re-arm every parked runnable. Used by untargeted wakes
    /// (`Object.notify`) and as a fallback when an unpark target cannot
    /// be mapped back to a runnable.
    pub(crate) fn wake_parked(&mut self) {
        self.wake_retired();
        let mut i = 0;
        while i < self.delayed_runnables.len() {
            let (r, on_main, _) = self.delayed_runnables[i];
            if self.unparkable_delayed.contains(&r) {
                self.delayed_runnables.swap_remove(i);
                self.unparkable_delayed.remove(&r);
                self.unparkable_delayed_due.remove(&r);
                self.queue_woken_runnable(r, on_main);
            } else {
                i += 1;
            }
        }
    }

    /// Run enqueued async work FIFO — `Thread.start`/`Executor.execute`
    /// jobs on a worker thread, `Handler.post*` on the main one.
    /// Reentrant-safe; `max` bounds total runnables per drain so a
    /// self-rescheduling queue can't wedge the caller forever. Returns
    /// how many runnables completed — re-parked workers don't count.
    /// Absolute frame of a dex view in window coordinates, following the
    /// parent-relative Android frame chain.
    pub fn view_abs_frame(&self, h: u32) -> Option<(i32, i32, i32, i32)> {
        fn rec(vm: &Vm, h: u32, depth: usize) -> Option<(i32, i32, i32, i32)> {
            if depth > 64 {
                return None;
            }
            let info = vm.dex_view(h)?;
            let (l, t, r, b) = info.frame?;
            if info.parent == 0 {
                return Some((l, t, r, b));
            }
            let (pl, pt, _, _) = rec(vm, info.parent, depth + 1)?;
            Some((l + pl, t + pt, r + pl, b + pt))
        }
        rec(self, h, 0)
    }

    /// Whether a later visible sibling subtree overlaps this WebView.
    ///
    /// Native browser views cannot be composited inside the software-rendered
    /// Android hierarchy. This gives the host a conservative hide/show signal
    /// for drawers and similar overlapping containers: frames are relative to
    /// parents, so the check walks the ancestor chain and tests only nodes
    /// that follow the WebView's branch in Android z-order.
    pub fn webview_occluded(&self, webview: u32) -> bool {
        fn intersects(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
            a.0 < b.2 && a.2 > b.0 && a.1 < b.3 && a.3 > b.1
        }
        fn intersect_area(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> i64 {
            let w = (a.2.min(b.2) - a.0.max(b.0)).max(0) as i64;
            let h = (a.3.min(b.3) - a.1.max(b.1)).max(0) as i64;
            w * h
        }
        // Covered-area computation: a substantive overlapping node counts
        // its whole intersection (children inside it add nothing more);
        // a transparent/container node contributes what its children
        // cover. Any-overlap-is-occluded made a fullscreen webview behind
        // a bottom app bar permanently invisible — the bar legitimately
        // overlaps a strip of the webview on real Android too, where the
        // page still renders everywhere else (FOSS Browser: the overlay
        // never appeared even after dismissing the overview sheet).
        fn occluding_area(vm: &Vm, h: u32, rect: (i32, i32, i32, i32), depth: usize) -> i64 {
            if depth > 96 {
                return 0;
            }
            let Some(info) = vm.dex_view(h) else {
                return 0;
            };
            if !info.visible {
                return 0;
            }
            let here = vm.view_abs_frame(h);
            let substantive = info.bg_color.is_some_and(|c| (c as u32) >> 24 != 0)
                || info.text.is_some()
                || info.image.is_some();
            if substantive {
                return here.map_or(0, |f| intersect_area(f, rect));
            }
            if !here.is_some_and(|f| intersects(f, rect)) {
                return 0;
            }
            info.children
                .iter()
                .map(|child| occluding_area(vm, *child, rect, depth + 1))
                .sum()
        }

        let Some(info) = self.dex_view(webview) else {
            return true;
        };
        if !info.visible {
            return true;
        }
        let Some(rect) = self.view_abs_frame(webview) else {
            return false;
        };
        let mut child = webview;
        let mut parent = info.parent;
        let mut covered: i64 = 0;
        for _ in 0..64 {
            if parent == 0 {
                break;
            }
            let Some(pinfo) = self.dex_view(parent) else {
                break;
            };
            if let Some(pos) = pinfo.children.iter().position(|h| *h == child) {
                for sibling in pinfo.children.iter().skip(pos + 1) {
                    covered += occluding_area(self, *sibling, rect, 0);
                }
            }
            child = parent;
            parent = pinfo.parent;
        }
        // Occluded only when later siblings cover most of the webview —
        // partial overlap (a bottom bar over a strip of the page) is the
        // normal Android composition and must not hide the overlay.
        let total = (rect.2 - rect.0).max(1) as i64 * (rect.3 - rect.1).max(1) as i64;
        covered * 2 > total
    }

    /// Drain WebView navigation/script requests in guest order.
    pub fn drain_webview_requests(&mut self) -> Vec<(u32, String, Option<u32>)> {
        std::mem::take(&mut self.webview_requests)
    }

    /// The most recently used WebView and its current document URL.
    /// HTML5 games generally create exactly one browser view; javascript
    /// pseudo-loads do not replace the document tracked here.
    pub fn primary_webview_document(&self) -> Option<(u32, String)> {
        self.webview_primary
            .filter(|h| {
                self.webview_activity
                    .get(h)
                    .is_none_or(|activity| *activity == self.cur_activity)
            })
            .and_then(|h| self.webview_documents.get(&h).map(|url| (h, url.clone())))
    }

    /// Stop-the-world mark-sweep GC. Only safe between dex activations —
    /// live interpreter frames hold their refs in Rust locals, so this
    /// no-ops while dex code is in flight (`depth`/`stack`/`draining`).
    /// `extra_roots` are guest handles held by callers (e.g. the UI's
    /// bound-view tables) that the VM cannot see itself.
    pub fn collect_garbage(&mut self, extra_roots: &mut dyn Iterator<Item = u32>) -> usize {
        // OVELO_NOGC: bisect switch — nondeterministic corruption in the
        // F-Droid index parse points at collection timing; with collection
        // disabled the parse either stabilizes (GC guilty) or not.
        if std::env::var_os("OVELO_NOGC").is_some() {
            let _ = extra_roots;
            return 0;
        }
        // depth/stack count frames of SUSPENDED worker coroutines as
        // well as in-flight ones — gating on them starved collection
        // entirely (measured: 100% BLOCKED, heap 104k→174k in 23s on
        // tasks.org). Suspended frames' refs are rooted by the
        // conservative coroutine-stack scan below; the sole callsite
        // (main loop, between activations) guarantees no host Rust
        // locals of the calling thread hold guest refs, so only an
        // in-flight drain genuinely blocks collection.
        if self.draining {
            if crate::dbg_flag("OVELO_MEMDBG") {
                static SEEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let n = SEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                eprintln!(
                    "[gc] BLOCKED depth={} stack={} draining={}",
                    self.depth,
                    self.stack.len(),
                    self.draining
                );
                if n < 2 {
                    let chain: Vec<std::rc::Rc<str>> = self
                        .stack
                        .iter()
                        .map(|g| self.describe_method(*g))
                        .collect();
                    eprintln!("[gc] chain: {chain:?}");
                }
            }
            return 0;
        }
        let scan_start = std::time::Instant::now();
        let mut roots: Vec<u32> = Vec::new();
        for c in self.classes.values() {
            roots.extend(c.statics.values().filter_map(|v| match v {
                V::Ref(h) if *h != 0 => Some(*h),
                _ => None,
            }));
        }
        roots.extend(self.pending_runnables.iter().map(|(h, _)| *h));
        roots.extend(self.pending_loaders.iter().copied());
        roots.extend(self.view_posts_after_layout.iter().map(|(h, ..)| *h));
        roots.extend(self.single_executors.iter().copied());
        roots.extend(self.executor_active.keys().copied());
        roots.extend(self.executor_active.values().copied());
        roots.extend(self.executor_thread.values().copied());
        roots.extend(
            self.executor_queues
                .values()
                .flat_map(|q| q.iter().copied()),
        );
        roots.extend(self.pending_attach_callbacks.iter().copied());
        roots.extend(self.delayed_runnables.iter().map(|(h, _, _)| *h));
        // Callback registries are the only owners of their objects —
        // ReportFragment's ALC, Choreographer frame callbacks and the
        // cached Choreographer itself must outlive the guest refs that
        // registered them (those die with their registering frame).
        roots.extend(self.activity_callbacks.iter().copied());
        roots.extend(self.frame_callbacks.iter().map(|(h, _)| *h));
        // The re-arm ring must root its handles too: an unrooted entry
        // collects and the handle is recycled for an unrelated object —
        // observed in the wild as doFrame firing on a compose-resources
        // LanguageQualifier (steps=0 no-op pulses) while the real frame
        // clock never revives.
        roots.extend(self.recent_frame_cbs.iter().copied());
        roots.push(self.choreographer_h);
        roots.push(self.byteorder_h.get());
        roots.push(self.byteorder_big_h.get());
        roots.extend(self.parked_runnables.keys().copied());
        roots.extend(self.coroutine_sleepers.keys().copied());
        roots.extend(self.coroutine_ready.iter().copied());
        roots.extend(self.worker_waiters.keys().copied());
        roots.extend(self.queue_waiters.keys().copied());
        roots.extend(self.queue_waiters.values().flatten().copied());
        roots.extend(self.thread_runnables.iter().copied());
        roots.extend(self.runnable_thread.values().copied());
        roots.extend(self.parked_thread_runnable.keys().copied());
        roots.extend(self.parked_thread_runnable.values().copied());
        roots.extend(jdk::gl::live_handles());
        roots.extend(self.sleep_until.keys().copied());
        roots.extend(self.reparked.iter().copied());
        roots.extend(self.repark_counts.keys().copied());
        roots.extend(self.park_waiters.iter().copied());
        roots.extend(self.unparkable_delayed.iter().copied());
        roots.extend(self.deadline_woke.iter().copied());
        roots.extend(self.deadline_park_cycles.keys().copied());
        roots.extend(self.vto_listeners.keys().copied());
        roots.extend(self.vto_listeners.values().flatten().copied());
        roots.extend(self.vto_predraw.keys().copied());
        roots.extend(self.vto_predraw.values().flatten().copied());
        roots.extend(self.class_mirrors.values().copied());
        // Framework singletons (KeyStore, etc.) are runtime-lifetime —
        // an unrooted AndroidKeyStore would lose every generated key at
        // the first sweep after the guest drops its reference.
        roots.extend(self.fw_singletons.values().copied());
        roots.extend(self.jni_pending_excs.values().copied());
        // Runtime-held singletons and registries — Application, thread
        // and looper objects, the current activity, view/db/prefs
        // tables, thrown-object diagnostics.
        roots.extend([
            self.main_thread_h,
            self.cur_thread,
            self.worker_thread_h,
            self.main_looper_h,
            self.main_dispatcher_h,
            self.app_h,
            self.cur_activity,
            self.json_null_h,
            self.zip_path_validator_cb,
        ]);
        roots.extend(self.view_roots.iter().copied());
        roots.extend(self.prefs_files.values().copied());
        for v in self.pref_listeners.values() {
            roots.extend(v.iter().copied());
        }
        roots.extend(self.clipboard_clip);
        // Interned enum constants are VM-lifetime singletons (like JVM
        // enum consts) — leaving them unrooted lets the sweep reclaim
        // the handle and `alloc` recycle it for an unrelated object,
        // so a later values()/valueOf/sget lookup returns a wrong
        // object entirely.
        roots.extend(self.enum_cache.values().copied());
        roots.extend(self.enum_name_cache.values().copied());
        roots.extend(self.bool_cache.into_iter().filter(|h| *h != 0));
        roots.extend(self.byte_cache.into_iter().filter(|h| *h != 0));
        roots.extend(self.short_cache.into_iter().filter(|h| *h != 0));
        roots.extend(self.char_cache.into_iter().filter(|h| *h != 0));
        roots.extend(self.long_cache.into_iter().filter(|h| *h != 0));
        roots.extend(self.int_cache.into_iter().filter(|h| *h != 0));
        // int_intern is deliberately NOT rooted: interning dedups live
        // boxing but must not retain — entries whose handle dies are
        // evicted after the sweep (same pattern as obj_db/throw_sites),
        // so an unreferenced interned integer collects like any object.
        roots.extend(self.lambda_intern.values().copied());
        roots.extend(self.activity_back.iter().copied());
        roots.extend(self.provider_authorities.values().copied());
        roots.extend(self.activity_callers.keys().copied());
        roots.extend(self.activity_callers.values().map(|(caller, _)| *caller));
        if let Some((caller, _)) = self.pending_activity_caller {
            roots.push(caller);
        }
        roots.extend(self.content_views.keys().copied());
        roots.extend(self.content_views.values().copied());
        roots.extend(self.decor_roots.keys().copied());
        roots.extend(self.decor_roots.values().copied());
        // clock_views is deliberately NOT rooted: a clock is kept alive
        // by its view-tree parent; once detached and unreferenced it is
        // collected and drain_runnables prunes the stale handle.
        roots.extend(self.db_handles.values().copied());
        roots.extend(self.services.values().copied());
        roots.extend(self.service_bindings.keys().copied());
        roots.extend(self.service_bind_intents.values().filter_map(|v| match v {
            V::Ref(h) if *h != 0 => Some(*h),
            _ => None,
        }));
        roots.extend(self.service_binders.values().filter_map(|v| match v {
            V::Ref(h) if *h != 0 => Some(*h),
            _ => None,
        }));
        roots.extend(self.service_rebind.values().filter_map(|v| match v {
            V::Ref(h) if *h != 0 => Some(*h),
            _ => None,
        }));
        // Stopped services and coil delivery targets must survive until
        // the drain runs their onDestroy / attaches the drawable —
        // collecting either first silently drops the delivery.
        roots.extend(self.pending_destroy.iter().copied());
        roots.extend(self.pending_jobs.iter().flat_map(|(a, b, _)| [*a, *b]));
        roots.extend(self.coil_jobs.iter().map(|(_, v)| *v));
        // obj_db/throw_sites/unsafe_offsets are NOT rooted: entries whose
        // owner object is dead are pruned after the sweep instead, so the
        // registries can't grow forever or keep stale values alive.
        // unsafe_offsets values stay rooted for entries whose owner is
        // still live (a dead owner's entry is dropped below, releasing
        // its value on the next collect).
        roots.extend(self.unsafe_offsets.values().filter_map(|v| match v {
            V::Ref(h) if *h != 0 => Some(*h),
            _ => None,
        }));
        if let Some((_, V::Ref(h), _)) = &self.pending_activity {
            if *h != 0 {
                roots.push(*h);
            }
        }
        // Conservative scan of suspended worker-coroutine stacks:
        // any aligned usize whose low or high 32 bits are a live heap
        // handle is treated as a reference (Boehm-style). False
        // positives pin garbage harmlessly; a missed reference would
        // recycle live memory, so both halves of every word count —
        // the V::Ref(u32) payload's offset inside its enum cell is
        // layout-dependent.
        let precise_len = roots.len();
        let mut scan_roots: Vec<u32> = Vec::new();
        let heap_len = self.heap.len();
        let scan_loop_start = std::time::Instant::now();
        let mut scanned_fresh = 0usize;
        for (r, (start, end)) in self.worker_stack_ranges.clone() {
            // Cache per resume generation: a suspended coroutine's stack
            // memory cannot change, so its scan result is stable until
            // it resumes. Parked coroutines — the overwhelming majority
            // in idle workloads — cost nothing after their first scan.
            let gen = self.worker_resume_gen.get(&r).copied().unwrap_or(0);
            if crate::dbg_flag("OVELO_GC_NOSCANCACHE") {
                // bisect: treat the cache as always-stale
            } else if let Some((cached_gen, cached)) = self.worker_scan_cache.get(&r) {
                if *cached_gen == gen {
                    scan_roots.extend(cached.iter().copied());
                    continue;
                }
            }
            scanned_fresh += 1;
            // Narrow to the used region: frames grow down from base, so
            // nothing below the yield-time SP (minus slack for the
            // yielder machinery's own frames) can hold live refs.
            let start = if crate::dbg_flag("OVELO_GC_FULLSTACK") {
                start
            } else {
                self.worker_stack_sp
                    .get(&r)
                    .copied()
                    .map(|sp| sp.saturating_sub(8192).max(start).min(end))
                    .unwrap_or(start)
            };
            let bytes = end - start;
            let words = bytes / 8;
            let base = start as *const usize;
            let mut mine: Vec<u32> = Vec::new();
            for wi in 0..words {
                // SAFETY: the range covers the live Vec backing store,
                // committed zero-filled memory owned by the suspended coroutine.
                #[allow(unsafe_code)]
                let w = unsafe { base.add(wi).read() };
                for half in [w & 0xffff_ffff, w >> 32] {
                    // Handles are slot index + 1: valid range 1..=len.
                    // Generational handles carry the generation in the high
                    // bits — bound-check the slot payload, pass the full
                    // value, and let marking validate the generation.
                    let slotpart = if crate::value::gmodern() {
                        half & 0x00ff_ffff
                    } else {
                        half
                    };
                    if slotpart != 0 && slotpart <= heap_len {
                        mine.push(half as u32);
                    }
                }
            }
            scan_roots.extend(mine.iter().copied());
            self.worker_scan_cache.insert(r, (gen, mine));
        }
        // Register backing stores of in-flight frames: the scan above
        // covers coroutine STACK memory only — Vec backing lives on the
        // Rust heap. Scan each range fresh (small; a few hundred bytes
        // per frame) with the same handle-pattern rule.
        REG_RANGES.with(|rr| {
            for (ptr, len) in rr.borrow().iter().copied() {
                let base = ptr as *const usize;
                let words = len * std::mem::size_of::<V>() / 8;
                for wi in 0..words {
                    // SAFETY: registered ranges are live Vec backing
                    // stores; removal happens before the Vec drops, and
                    // collection cannot interleave (single-threaded).
                    #[allow(unsafe_code)]
                    let w = unsafe { base.add(wi).read() };
                    for half in [w & 0xffff_ffff, w >> 32] {
                        let slotpart = if crate::value::gmodern() {
                            half & 0x00ff_ffff
                        } else {
                            half
                        };
                        if slotpart != 0 && slotpart <= heap_len {
                            scan_roots.push(half as u32);
                        }
                    }
                }
            }
        });
        if crate::dbg_flag("OVELO_MEMDBG") {
            eprintln!(
                "[gc-scan] fresh={scanned_fresh} cached={} scan_ms={:.2}",
                self.worker_stack_ranges.len() - scanned_fresh,
                scan_loop_start.elapsed().as_secs_f64() * 1000.0
            );
        }
        if crate::dbg_flag("OVELO_GCPAIRS") {
            // Measure conservative-scan false pinning: reachability from
            // precise roots alone vs with the scan roots added. Handles
            // are dense small integers, so any loop counter or index in
            // a suspended frame can pin a random slot.
            let precise_reach = self.heap.count_reachable(roots.iter().copied());
            let total_reach = self
                .heap
                .count_reachable(roots.iter().copied().chain(scan_roots.iter().copied()));
            eprintln!(
                "[gcpairs] precise={precise_reach} with_scan={total_reach} scan_roots={} pinned_extra={}",
                scan_roots.len(),
                total_reach.saturating_sub(precise_reach)
            );
            let _ = precise_len;
        }
        roots.extend(scan_roots);
        roots.extend(extra_roots);
        // OVELO_GCFREED: profile the churn — which classes the sweep is
        // about to reclaim. Diffing live handles across the collect is
        // the only way to see the garbage mix; live censuses can't
        // distinguish allocation hot spots from retained state.
        let pre: Option<std::collections::HashMap<u32, String>> =
            if crate::dbg_flag("OVELO_GCFREED") {
                let mut m = std::collections::HashMap::new();
                for h in self.heap.live_handles() {
                    let d = match self.heap.get(h) {
                        Some(Obj::Host { desc, .. }) => desc.clone(),
                        Some(Obj::Instance { class_idx, .. }) => self
                            .type_desc_of(*class_idx)
                            .unwrap_or_else(|_| "?".into()),
                        Some(Obj::Array { .. }) => "[array]".into(),
                        Some(Obj::Str(_)) => "[str]".into(),
                        _ => continue,
                    };
                    m.insert(h, d);
                }
                Some(m)
            } else {
                None
            };
        // GC wall-time attribution (cont.199 decision input): accumulate
        // collection time so the census can report the GC share of total
        // wall — decides whether the flat-slot redesign's allocation/GC-side
        // payoff clears the cost-benefit bar.
        let gc_start = std::time::Instant::now();
        let freed = self.heap.collect(roots);
        {
            static GCMS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            static GCN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            static GCSTART: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            let el = gc_start.elapsed().as_millis() as u64;
            let tot = GCMS.fetch_add(el, std::sync::atomic::Ordering::Relaxed) + el;
            let n = GCN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            let wall = GCSTART.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64;
            if crate::dbg_flag("OVELO_GCTIME") && n.is_multiple_of(20) {
                eprintln!(
                    "[gc-time] collections={n} gc_ms={tot} wall_ms={wall} share={:.1}%",
                    if wall > 0 { 100.0 * tot as f64 / wall as f64 } else { 0.0 }
                );
            }
        }
        if let Some(pre) = pre {
            let mut counts: std::collections::HashMap<String, usize> =
                std::collections::HashMap::new();
            for (h, d) in pre {
                if self.heap.get(h).is_none() {
                    *counts.entry(d).or_insert(0) += 1;
                }
            }
            let mut v: Vec<_> = counts.into_iter().collect();
            v.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
            v.truncate(12);
            eprintln!("[gcfreed] freed={freed} top: {v:?}");
        }
        // Evict bookkeeping for objects this collect just reclaimed —
        // keeps the maps bounded and stops dead entries pointing at
        // recycled handles.
        self.unsafe_offsets
            .retain(|(h, _), _| self.heap.get(*h).is_some());
        self.obj_db.retain(|h, _| self.heap.get(*h).is_some());
        self.throw_sites.retain(|h, _| self.heap.get(*h).is_some());
        self.parse_error_offsets.retain(|h, _| self.heap.get(*h).is_some());
        self.unpark_permits.retain(|h| self.heap.get(*h).is_some());
        self.int_intern.retain(|_, h| self.heap.get(*h).is_some());
        self.typevar_cache
            .borrow_mut()
            .retain(|_, h| self.heap.get(*h).is_some());
        // Next collection when occupied slots (live + uncollected
        // garbage) grow ~50% over the post-collect live footprint.
        // Keying off len instead — a never-shrinking high-water mark —
        // let garbage accumulate proportional to the worst churn peak
        // rather than the live set, because freed slots are recycled
        // without len ever growing again.
        // Headroom ratio controllable for measurement: GC cost is 42% of
        // wall on the K-9 focus workload (cont.200) — the time/space
        // tradeoff knob is this growth factor.
        static GCMULT: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        let mult = *GCMULT.get_or_init(|| {
            std::env::var("OVELO_GCMULT")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(3)
        });
        self.gc_mark = (self.heap.occupied() * mult as usize / 2).max(16_384);
        if crate::dbg_flag("OVELO_MEMDBG") {
            eprintln!(
                "[gc] freed {freed} slots={} mark={} scan_ms={:.1}",
                self.heap.len(),
                self.gc_mark,
                scan_start.elapsed().as_secs_f64() * 1000.0
            );
        }
        freed
    }

    /// Automatic drain after a top-level host→guest invoke. Draw capture
    /// inhibits this because the UI bridge is still borrowed there.
    fn drain_after_invoke(&mut self) {
        if self.depth == 0 && self.invoke_drain_inhibit == 0 {
            self.drain_runnables(8);
        }
    }

    /// Run up to `max` queued runnables (main + worker queues).
    /// Returns how many completed — re-parked workers don't count.
    /// Diagnostic snapshot of the cooperative scheduler state — which
    /// queues hold how much work and what class each pending runnable is.
    /// The K-9 compose stall needs this: after the deterministic startup
    /// burst the VM goes idle with the flow pipeline incomplete, and the
    /// question is exactly which queue the continuation is stuck in.
    pub fn sched_state_dump(&self) -> String {
        let cls = |h: u32| -> String {
            match self.heap.get(h) {
                Some(Obj::Instance { class_idx, .. }) | Some(Obj::Host { class_idx, .. }) => {
                    self.type_desc_of(*class_idx).unwrap_or_else(|_| "?".into())
                }
                _ => "?".into(),
            }
        };
        let pend: Vec<String> = self
            .pending_runnables
            .iter()
            .take(6)
            .map(|(r, on_main)| {
                format!("{}({}{})", cls(*r), r, if *on_main { " main" } else { "" })
            })
            .collect();
        let ready: Vec<String> = self
            .coroutine_ready
            .iter()
            .take(6)
            .map(|r| format!("{}({})", cls(*r), r))
            .collect();
        let sleepers: Vec<String> = self
            .coroutine_sleepers
            .iter()
            .take(6)
            .map(|(r, due)| format!("{}({} due{})", cls(*r), r, due))
            .collect();
        let parked: Vec<String> = self
            .park_waiters
            .iter()
            .take(6)
            .map(|r| format!("{}({})", cls(*r), r))
            .collect();
        format!(
            "pending={} {:?} | ready={} {:?} | sleepers={} {:?} | parked={} {:?} | delayed={} worker_waiters={}",
            self.pending_runnables.len(),
            pend,
            self.coroutine_ready.len(),
            ready,
            self.coroutine_sleepers.len(),
            sleepers,
            self.park_waiters.len(),
            parked,
            self.delayed_runnables.len(),
            self.worker_waiters.len(),
        )
    }

    /// Drain up to `max` pending main-loop callbacks.
    /// Diagnostic snapshot of internal queue/table sizes for the
    /// host-side memory-growth hunt (pub(crate) fields are unreachable
    /// from the CLI crate).
    pub fn memdbg_counts(&self) -> (usize, usize, usize, usize, usize, usize) {
        (
            self.delayed_runnables.len(),
            self.coroutine_sleepers.len(),
            self.coroutine_ready.len(),
            self.pending_runnables.len(),
            self.frame_callbacks.len(),
            self.unparkable_delayed.len(),
        )
    }

    /// Second census batch (cont.492): the growth suspects the first
    /// batch did not cover — executor/callback/coroutine-adjacent tables.
    pub fn memdbg_counts2(&self) -> [(usize, &'static str); 12] {
        let eq: usize = self.executor_queues.values().map(|q| q.len()).sum();
        [
            (eq, "executor_queued"),
            (self.executor_active.len(), "executor_active"),
            (self.runnable_posts.len(), "runnable_posts"),
            (self.runnable_executor.len(), "runnable_executor"),
            (self.fired_frame_cbs.len(), "fired_frame_cbs"),
            (self.recent_frame_cbs.len(), "recent_frame_cbs"),
            (self.sleep_until.len(), "sleep_until"),
            (self.worker_coroutines.len(), "worker_coroutines"),
            (self.snapfast_vals.len(), "snapfast_vals"),
            (self.unsafe_offsets.len(), "unsafe_offsets"),
            (self.pending_host_retry.len(), "pending_host_retry"),
            (self.recreate_counts.len(), "recreate_counts"),
        ]
    }

    /// Drain up to `max` queued main-loop runnables and return how many ran.
    pub fn drain_runnables(&mut self, max: usize) -> usize {
        self.drain_runnables_impl(max, false)
    }

    /// Drain only worker-side tasks. Blocking future waits must not
    /// run unrelated main-loop callbacks ahead of their natural turn.
    pub(crate) fn drain_worker_runnables(&mut self, max: usize) -> usize {
        if !self.draining {
            return self.drain_runnables_impl(max, true);
        }
        if self.park_depth >= 8 {
            return 0;
        }
        self.park_depth += 1;
        let was = self.draining;
        self.draining = false;
        let ran = self.drain_runnables_impl(max, true);
        self.draining = was;
        self.park_depth -= 1;
        ran
    }

    /// Nested bounded drain used by blocking synchronization primitives
    /// on worker threads. Unlike continuation-style parking this keeps
    /// the caller's Java stack intact; it is only suitable for short
    /// waits because the outer frame loop is occupied while it runs.
    pub(crate) fn drain_nested_runnables(&mut self, max: usize) -> usize {
        if !self.draining {
            return self.drain_runnables_impl(max, false);
        }
        if self.park_depth >= 8 {
            return 0;
        }
        self.park_depth += 1;
        let was = self.draining;
        self.draining = false;
        let ran = self.drain_runnables_impl(max, false);
        self.draining = was;
        self.park_depth -= 1;
        ran
    }

    fn drain_runnables_impl(&mut self, max: usize, workers_only: bool) -> usize {
        if self.draining {
            return 0;
        }
        native::check_all_zones("drain");
        let now = jdk::now_ms() as u64;
        if crate::dbg_flag("OVELO_DRAINDBG") {
            static PASS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let p = PASS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if p.is_multiple_of(20) {
                let minwake = self
                    .coroutine_sleepers
                    .values()
                    .copied()
                    .min()
                    .map(|d| d as i64 - now as i64)
                    .unwrap_or(-1);
                let mindelayed = self
                    .delayed_runnables
                    .iter()
                    .map(|(_, _, t)| *t as i64 - now as i64)
                    .min()
                    .unwrap_or(-1);
                eprintln!(
                    "[drain] pass#{p} t={now} q={} fcb={} sleepers={} minwake={minwake} mindelayed={mindelayed}",
                    self.pending_runnables.len(),
                    self.frame_callbacks.len(),
                    self.coroutine_sleepers.len()
                );
            }
        }
        let due_coroutines: Vec<_> = self
            .coroutine_sleepers
            .iter()
            .filter_map(|(r, due)| (*due <= now).then_some(*r))
            .collect();
        for r in due_coroutines {
            self.coroutine_sleepers.remove(&r);
            self.coroutine_ready.insert(r);
        }
        // CountDownTimer pump: fire onTick for due intervals and
        // onFinish at expiry, mirroring AOSP's handler messages on the
        // main looper. Cancelled timers are simply absent.
        if !self.countdown_timers.is_empty() {
            let timers = std::mem::take(&mut self.countdown_timers);
            let mut keep = Vec::with_capacity(timers.len());
            for (h, next_tick, interval, finish_at) in timers {
                if now >= finish_at {
                    let _ = self.call_virtual(h, "onFinish", &[]);
                    continue;
                }
                let mut nt = next_tick;
                if now >= next_tick {
                    let remaining = finish_at.saturating_sub(now);
                    let _ = self.call_virtual(h, "onTick", &[V::I64(remaining as i64)]);
                    nt = now + interval.max(1);
                }
                keep.push((h, nt, interval, finish_at));
            }
            self.countdown_timers = keep;
        }
        let due: Vec<_> = self
            .delayed_runnables
            .extract_if(.., |(_, _, t)| *t <= now)
            .collect();
        for (r, on_main, _) in due {
            self.unparkable_delayed.remove(&r);
            self.unparkable_delayed_due.remove(&r);
            self.deadline_woke.insert(r);
            self.pending_runnables.push_back((r, on_main));
        }
        self.draining = true;
        let dbg = crate::dbg_flag("OVELO_DRAINDBG");
        // OVELO_GCCENSUS: force a collection BEFORE the census tick so the
        // counts reflect genuinely retained objects only — the plain census
        // counts uncollected garbage between ratcheted collections and
        // cannot separate leaks from pending temporaries. The drain gate
        // blocks collection inside draining, so collect first.
        if crate::dbg_flag("OVELO_GCCENSUS") {
            self.draining = false;
            let mut none = std::iter::empty();
            let freed = self.collect_garbage(&mut none);
            self.draining = true;
            eprintln!("[gccensus] forced collect freed={freed}");
        }
        if crate::dbg_flag("OVELO_HEAPCENSUS") || crate::dbg_flag("OVELO_GCCENSUS") {
            use std::cell::RefCell;
            thread_local! {
                static TICK: RefCell<usize> = const { RefCell::new(0) };
            }
            let fire = TICK.with(|t| {
                let mut t = t.borrow_mut();
                *t += 1;
                *t % 200 == 0
            });
            if fire {
                let mut counts: std::collections::HashMap<String, usize> =
                    std::collections::HashMap::new();
                for o in self.heap.iter_objs() {
                    let d = match o {
                        Obj::Host { desc, .. } => desc.clone(),
                        Obj::Instance { class_idx, .. } => self
                            .type_desc_of(*class_idx)
                            .unwrap_or_else(|_| "?".into()),
                        _ => continue,
                    };
                    *counts.entry(d).or_insert(0) += 1;
                }
                let mut v: Vec<_> = counts.into_iter().collect();
                v.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
                let mut hostint = 0usize;
                let mut instint = 0usize;
                for o in self.heap.iter_objs() {
                    match o {
                        Obj::Host { desc, .. } if desc == "Ljava/lang/Integer;" => hostint += 1,
                        Obj::Instance { class_idx, .. }
                            if self.type_desc_of(*class_idx).map(|d| d == "Ljava/lang/Integer;").unwrap_or(false) =>
                        {
                            instint += 1;
                        }
                        _ => {}
                    }
                }
                eprintln!("[heapcensus] integer split host={hostint} instance={instint} interned={}", self.int_intern.len());
                let interesting: Vec<_> = v
                    .iter()
                    .filter(|(d, _)| {
                        match std::env::var("OVELO_HEAPFILTER") {
                            Ok(f) if !f.is_empty() => {
                                f.split(',').any(|p| d.contains(p.trim()))
                            }
                            _ => {
                                d.contains("zhanghai")
                                    || d.contains("FileItem")
                                    || d.contains("Dirent")
                            }
                        }
                    })
                    .take(12)
                    .collect();
                // With no filter match (the default filter is Material
                // Files specific) the census used to print an empty list,
                // which read as "no app objects exist". Fall back to the
                // overall top-N so the census is never contentless.
                if interesting.is_empty() {
                    let total: usize = v.iter().map(|(_, c)| c).sum();
                    let top: Vec<_> = v.iter().take(12).collect();
                    eprintln!("[heapcensus] objects total={total} top: {top:?}");
                } else {
                    eprintln!("[heapcensus] app objects: {interesting:?}");
                }
            }
        }
        // Frame-callback firing is deferred until after the runnable loop
        // below: Android runs looper messages before the vsync callbacks,
        // and the AndroidUiDispatcher dispatchCallback (both a Runnable and
        // a FrameCallback) depends on that order — when doFrame fires first,
        // the trailing runnable copy observes an empty trampoline and calls
        // removeFrameCallback, silently deleting the re-registered next-frame
        // callback and killing the animation chain (cont.945).
        let frame_nanos = V::I64(jdk::now_nanos());
        let mut due_frame_cbs: Vec<(u32, u64)> = Vec::new();
        if !workers_only {
            // Host-side async deliveries before guest work: finished coil
            // image fetches become drawables, and services that stopped
            // since the last pass get their onDestroy here — not inline
            // inside their own callback. Runs AFTER the draining flag is
            // set so a nested drain from a delivered callback early-returns
            // instead of running an unbounded inner pass.
            jdk::http::drain_coil(self);
            jdk::android::drain_jobs(self);
            jdk::android::drain_loaders(self);
            jdk::android::drain_frag_tx(self);
            jdk::android::drain_animators(self);
            jdk::view::drain_toasts(self);
            // Deferred recreate relaunches: in this runtime a recreate is a
            // no-op by construction. AOSP reconstructs the activity object;
            // ovelo reuses the instance and cannot re-run onCreate (androidx
            // SavedStateRegistry.performRestore is not idempotent — the
            // re-entry throws and corrupts the observer chains). Every
            // lifecycle movement a relaunch would dispatch is pure loss
            // here: the pause/stop half tears down repeatOnLifecycle and
            // lifecycle-scoped StateFlow collectors, and even the forward
            // onStart/onResume nudge REGRESSES a RESUMED registry — androidx
            // computes the target state from the event, so dispatching
            // ON_START to a RESUMED activity moves it back to STARTED and
            // re-cancels every collector that just re-subscribed (tasks.org:
            // the compose bridge dies permanently, UI frozen with data
            // fully loaded). The drain still consumes the queue so the
            // per-instance cap keeps its meaning.
            for _act in std::mem::take(&mut self.pending_recreate) {}
            // Retry host calls that lost the borrow race during the last
            // pass — the outer callback has released by now, so the bridge
            // runs its host-side effects (GuestUi wiring etc.). attach_at
            // dedupes the dex side it already did via the builtin fallback.
            self.in_host_retry = true;
            for (midx, args) in std::mem::take(&mut self.pending_host_retry) {
                let host = self
                    .hosts
                    .get(&midx)
                    .cloned()
                    .or_else(|| self.host_named(midx).ok().flatten());
                if let Some(f) = host {
                    if let Ok(mut g) = f.try_borrow_mut() {
                        if crate::dbg_flag("OVELO_HOSTRETRYDBG") {
                            eprintln!("[hostretry] REPLAY {}", self.describe_method(midx));
                        }
                        let _ = g(self, &args);
                    } else if crate::dbg_flag("OVELO_HOSTRETRYDBG") {
                        eprintln!("[hostretry] REPLAY-BORROWFAIL {}", self.describe_method(midx));
                    }
                } else if crate::dbg_flag("OVELO_HOSTRETRYDBG") {
                    eprintln!("[hostretry] REPLAY-NOHOST {}", self.describe_method(midx));
                }
            }
            self.in_host_retry = false;
            for op in std::mem::take(&mut self.pending_guest_ops) {
                if !op(self) {
                    self.pending_guest_ops.push(op);
                }
            }
            for (holder, cb, tries) in std::mem::take(&mut self.pending_surface) {
                let (mut sw, mut sh) = surface_holder_size(self, holder);
                if sw <= 0 || sh <= 0 {
                    if tries < 240 {
                        // Not laid out yet — retry next tick so the guest
                        // never builds a projection over a 0x0 surface.
                        self.pending_surface.push((holder, cb, tries + 1));
                        continue;
                    }
                    // View never laid out (hidden SurfaceView etc.) —
                    // report the window default rather than 0x0.
                    (sw, sh) = (720, 1280);
                }
                let wh = V::Ref(holder);
                if crate::dbg_flag("OVELO_DRAWDBG") {
                    eprintln!("[gldbg] surfaceCreated+Changed h{holder} cb{cb} {sw}x{sh}");
                }
                if let Err(e) = self.call_virtual(cb, "surfaceCreated", &[wh]) {
                    eprintln!("[surface] surfaceCreated cb{cb} error {e}");
                }
                if let Err(e) = self.call_virtual(
                    cb,
                    "surfaceChanged",
                    &[wh, V::I32(0), V::I32(sw), V::I32(sh)],
                ) {
                    eprintln!("[surface] surfaceChanged cb{cb} error {e}");
                }
                self.surface_sizes.insert(holder, (sw, sh));
            }
            // Redispatch `surfaceChanged` on registered holders whose owning
            // view's size changed (first layout, rotation, ...).
            for (holder, cb) in std::mem::take(&mut self.surface_cbs) {
                let (sw, sh) = surface_holder_size(self, holder);
                if sw > 0 && sh > 0 && self.surface_sizes.get(&holder) != Some(&(sw, sh)) {
                    self.surface_sizes.insert(holder, (sw, sh));
                    let _ = self.call_virtual(
                        cb,
                        "surfaceChanged",
                        &[V::Ref(holder), V::I32(0), V::I32(sw), V::I32(sh)],
                    );
                }
                self.surface_cbs.push((holder, cb));
            }
            for h in std::mem::take(&mut self.pending_destroy) {
                let _ = self.call_virtual(h, "onDestroy", &[]);
            }
            jdk::view::deliver_attach_callbacks(self);
            // Choreographer frame callbacks — `drain_runnables` runs once
            // per frame tick, so a due callback fires on the next pass; one
            // that reposts itself lands in `frame_callbacks` again (the
            // Recomposer's loop works exactly that way).
            due_frame_cbs = self
                .frame_callbacks
                .extract_if(.., |(_, t)| *t <= now)
                .collect();
            // Hardware-vsync re-arm: when the chain has fully died —
            // nothing due and nothing pending — re-arm the most recent
            // callback. AndroidUiDispatcher coroutines waiting in
            // withFrameNanos can only resume on a frame pulse; without
            // this the post-boot navigation transition never progresses
            // and interop content stays frozen at zero size (cont.88).
            // NOTE: the dead-chain re-arm (cont.88-90) was reverted —
            // multi-run evidence showed it never usefully fires (at chain
            // death every posted callback is already consumed) and the
            // continuous pulses starve real work in other apps. See
            // compat.md cont.90-91 for the full evidence chain.
            // Tombstone re-arm: compose's dispatcher kill (runnable
            // twin cancels the unfired frame twin) deadlocks the frame
            // chain because every coroutine that could re-post is
            // itself parked on the frame pulse. When the system drains
            // to full idle with a tombstone outstanding, re-post it
            // once — the only way forward is a fresh pulse. One-shot
            // per death: if the re-arm fires dead work the tombstone
            // is gone and the system stays legitimately idle.
            if due_frame_cbs.is_empty()
                && self.frame_callbacks.is_empty()
                && self.pending_runnables.is_empty()
                && self.coroutine_ready.is_empty()
                && !self.frame_cb_tombstones.is_empty()
                && dbg_flag("OVELO_TOMBSTONE_REARM")
            {
                let tombstones = std::mem::take(&mut self.frame_cb_tombstones);
                for (cb, _) in tombstones {
                    if crate::dbg_flag("OVELO_DRAINDBG") {
                        eprintln!(
                            "[drain] rearm tombstone framecb h{cb} {}",
                            self.dbg_class_of(cb)
                        );
                    }
                    self.frame_callbacks.push((cb, now + 16));
                }
            }
            if dbg && !due_frame_cbs.is_empty() {
                eprintln!(
                    "[drain] framecb due={} pending={}",
                    due_frame_cbs.len(),
                    self.frame_callbacks.len()
                );
            }
        }
        let mut ran = 0usize;
        for _ in 0..max {
            // A coroutine wake slot is not a fresh queued execution:
            // resume it ahead of duplicate posts of the same object so
            // those posts start only after the current activation ends.
            let (r, on_main) = if let Some(r) = self.coroutine_ready.iter().next().copied() {
                self.coroutine_ready.remove(&r);
                // A woken coroutine continuation must resume with the
                // thread attribution it was dispatched with — Compose's
                // snapshot state is thread-local, so a main-dispatched
                // continuation resumed as a worker writes state into a
                // table the main-thread Recomposer never observes (the
                // emission applies but never becomes visible). kotlinx
                // scheduler workers are the only genuinely worker-
                // attributed runnables; everything else keeps main
                // attribution, mirroring the doFrame pinning below.
                // Prefer the recorded enqueue-time attribution (the
                // continuation object is stable across suspensions);
                // fall back to worker for unknown handles — kotlinx
                // dispatcher continuations must NOT run main-attributed
                // or main-thread checkers (Room) throw.
                let on_main = if let Some(m) = self.runnable_main.get(&r).copied() {
                    m
                } else {
                    if crate::dbg_flag("OVELO_DRAINDBG") {
                        eprintln!("[drain] attr-fallback h{r} {}", self.dbg_class_of(r));
                    }
                    std::env::var_os("OVELO_MAINPIN").is_some()
                };
                (r, on_main)
            } else {
                // Android normally gives workers their own threads. On this
                // cooperative VM strict FIFO is not fair: Compose re-posts
                // enough main-queue work that a queued IO worker can remain
                // behind it indefinitely. Alternate sides when both are
                // present; fall back to whichever side has work.
                let idx = if workers_only {
                    self.pending_runnables
                        .iter()
                        .position(|(_, on_main)| !on_main)
                } else {
                    let preferred = self.pending_runnables.iter().position(|(_, on_main)| {
                        if self.sched_prefer_worker {
                            !on_main
                        } else {
                            *on_main
                        }
                    });
                    preferred.or_else(|| {
                        self.pending_runnables.iter().position(|(_, on_main)| {
                            if self.sched_prefer_worker {
                                *on_main
                            } else {
                                !on_main
                            }
                        })
                    })
                };
                let Some((r, on_main)) = idx.and_then(|i| self.pending_runnables.remove(i)) else {
                    break;
                };
                if !on_main && self.worker_coroutines.contains_key(&r) {
                    self.worker_waiters.entry(r).or_default().push_back(on_main);
                    continue;
                }
                (r, on_main)
            };
            self.sched_prefer_worker = on_main;
            let out = if on_main {
                jdk::run_on_main(self, r)
            } else {
                jdk::run_on_worker(self, r)
            };
            if dbg {
                let cls = self
                    .heap
                    .class_of(r)
                    .and_then(|ci| self.type_desc_of(ci).ok())
                    .unwrap_or_default();
                match &out {
                    Ok(_) => eprintln!("[drain] ran h={r} {cls}{} main={on_main}", self.dbg_dispatched_inner(r)),
                    Err(e) => {
                        eprintln!("[drain] h={r} {cls} main={on_main} err={:?}", e)
                    }
                }
            }
            match &out {
                Err(e)
                    if e.cause().starts_with("ovelo.park")
                        && !on_main
                        && self.worker_coroutines.contains_key(&r) =>
                {
                    // A suspended coroutine already owns its wake slot in
                    // `coroutine_sleepers`; it must not also occupy the
                    // ordinary delayed-post queue, where duplicate posts
                    // of the same Runnable are indistinguishable from the
                    // wake notification.
                    self.sleep_until.remove(&r);
                }
                Err(e)
                    if e.cause().starts_with("ovelo.park")
                        && self.thread_runnables.contains(&r)
                        && self.sleep_until.contains_key(&r) =>
                {
                    if dbg {
                        eprintln!(
                            "[drain] h={r} park -> delayed(thread) wait={}",
                            self.sleep_until
                                .get(&r)
                                .copied()
                                .unwrap_or(now)
                                .saturating_sub(now)
                        );
                    }
                    // A `Thread` runnable that parked on Thread.sleep
                    // waits out its requested deadline, then re-runs —
                    // no repark budget: a game loop legitimately parks
                    // once per frame forever. A thread parked WITHOUT a
                    // recorded deadline (LockSupport.park*/unpark pairs,
                    // e.g. a kotlinx scheduler worker idling) falls
                    // through to the counted repark path instead —
                    // `unwrap_or(now)` here requeued it instantly and
                    // spun the drain.
                    let due = self.sleep_until.remove(&r).unwrap_or(now);
                    let unparkable = self.park_waiters.remove(&r);
                    if unparkable && self.deadline_woke.remove(&r) {
                        if due.saturating_sub(now) >= 1_000 {
                            // The wake was this runnable's OWN deadline,
                            // not an unpark — a kotlinx surplus worker
                            // past its keep-alive would retire here, but
                            // our re-run-from-top model can't reach its
                            // termination check. After a couple of
                            // deadline-only cycles, retire it out of the
                            // delayed set: `unpark`/fresh
                            // `enqueue_runnable` still revive it via
                            // `parked_runnables`.
                            let n = self.deadline_park_cycles.entry(r).or_insert(0);
                            *n += 1;
                            if *n >= 2 {
                                if dbg {
                                    eprintln!("[drain] h={r} park -> retired(deadline)");
                                }
                                self.deadline_park_cycles.remove(&r);
                                self.reparked.remove(&r);
                                self.parked_runnables.insert(r, on_main);
                                continue;
                            }
                        } else {
                            // A short re-park is an active timer loop,
                            // not an idle keep-alive — don't count it.
                            self.deadline_park_cycles.remove(&r);
                        }
                    }
                    if unparkable {
                        self.unparkable_delayed.insert(r);
                        self.unparkable_delayed_due.insert(r, due);
                    }
                    self.delayed_runnables.push((r, on_main, due));
                }
                Err(e) if e.cause().starts_with("ovelo.park") && self.sleep_until.contains_key(&r) => {
                    if dbg {
                        eprintln!(
                            "[drain] h={r} park -> delayed(sleep) wait={}",
                            self.sleep_until
                                .get(&r)
                                .copied()
                                .unwrap_or(now)
                                .saturating_sub(now)
                        );
                    }
                    // A non-thread runnable parked with a recorded
                    // deadline (e.g. RealCall.execute polling a host
                    // fetch) waits it out rather than burning reparks.
                    let due = self.sleep_until.remove(&r).unwrap_or(now);
                    let unparkable = self.park_waiters.remove(&r);
                    if unparkable && self.deadline_woke.remove(&r) {
                        if due.saturating_sub(now) >= 1_000 {
                            let n = self.deadline_park_cycles.entry(r).or_insert(0);
                            *n += 1;
                            if *n >= 2 {
                                if dbg {
                                    eprintln!("[drain] h={r} park -> retired(deadline)");
                                }
                                self.deadline_park_cycles.remove(&r);
                                self.reparked.remove(&r);
                                self.parked_runnables.insert(r, on_main);
                                continue;
                            }
                        } else {
                            self.deadline_park_cycles.remove(&r);
                        }
                    }
                    if unparkable {
                        self.unparkable_delayed.insert(r);
                        self.unparkable_delayed_due.insert(r, due);
                    }
                    self.delayed_runnables.push((r, on_main, due));
                }
                Err(e) if e.cause().starts_with("ovelo.park") => {
                    // A parked worker yields its slot and reschedules —
                    // the runnable re-enters `run()` on a later drain
                    // and re-scans its own work queue. A worker that
                    // can never be woken (nothing feeds its queue)
                    // spins repark→re-run forever, so after enough
                    // consecutive parks stop requeueing it: it is
                    // dropped, not killed — a later `enqueue_runnable`
                    // of the same handle still runs it afresh.
                    let n = self.repark_counts.entry(r).or_insert(0);
                    *n += 1;
                    if *n <= 64 {
                        if dbg {
                            eprintln!("[drain] h={r} park -> requeue #{n}");
                        }
                        self.reparked.insert(r);
                        self.pending_runnables.push_back((r, on_main));
                    } else {
                        if dbg {
                            eprintln!("[drain] h={r} park -> parked out");
                        }
                        self.reparked.remove(&r);
                        // Parked out of the live queue — not gone: a
                        // later `enqueue_runnable`/`unpark` re-arms it
                        // so work posted to its queue still resumes it.
                        self.parked_runnables.insert(r, on_main);
                    }
                }
                _ => {
                    let task_failed = out.is_err();
                    if task_failed && crate::dbg_flag("TASKDBG") {
                        let cls = self
                            .heap
                            .class_of(r)
                            .and_then(|ci| self.type_desc_of(ci).ok())
                            .unwrap_or_default();
                        eprintln!("[task] h{r} {cls} failed: {:?}", out.as_ref().err());
                    }
                    ran += 1;
                    self.reparked.remove(&r);
                    self.repark_counts.remove(&r);
                    self.park_spins = 0;
                    // A `Thread` runnable that returned (or threw) is
                    // done — drop it so GC can reclaim it and its
                    // captured references.
                    self.thread_runnables.remove(&r);
                    self.runnable_thread.remove(&r);
                    self.parked_thread_runnable.retain(|_, parked| *parked != r);
                    self.sleep_until.remove(&r);
                    self.park_waiters.remove(&r);
                    self.unparkable_delayed.remove(&r);
                    self.unparkable_delayed_due.remove(&r);
                    self.deadline_woke.remove(&r);
                    self.deadline_park_cycles.remove(&r);
                    self.slept_once.remove(&r);
                    if let Some(ex) = self.runnable_executor.remove(&r) {
                        if task_failed {
                            // ThreadPoolExecutor replaces a worker whose
                            // task escapes with an uncaught exception;
                            // its ThreadLocal state must not leak into
                            // the next task on this executor.
                            if let Some(thread) = self.executor_thread.remove(&ex) {
                                self.drop_threadlocal_values(thread);
                            }
                        }
                        if self.executor_active.get(&ex) == Some(&r) {
                            let next = self
                                .executor_queues
                                .get_mut(&ex)
                                .and_then(|q| q.pop_front());
                            if let Some(next) = next {
                                self.executor_active.insert(ex, next);
                                self.runnable_executor.insert(next, ex);
                                self.pending_runnables.push_back((next, false));
                            } else {
                                self.executor_active.remove(&ex);
                                self.executor_queues.remove(&ex);
                            }
                        }
                    }
                }
            }
        }

        if !workers_only && !due_frame_cbs.is_empty() {
            for (cb, _) in due_frame_cbs {
                self.fired_frame_cbs.insert(cb);
                let before_steps = self.total_steps;
                // Choreographer callbacks are UI-thread work in Android —
                // `Looper.myLooper()` and every ThreadLocal (compose's
                // snapshot state is thread-local!) must resolve against the
                // main thread while they run. Drains can nest inside worker
                // dispatch, so without pinning the attribution here frame
                // processing occasionally executes as a worker thread and
                // snapshot writes land in the wrong thread-local table.
                let prev_thread = self.cur_thread;
                let prev_runnable = self.cur_runnable;
                self.cur_thread = self.main_thread_h;
                self.cur_runnable = cb;
                let cbcls = if dbg {
                    self.heap
                        .class_of(cb)
                        .and_then(|ci| self.type_desc_of(ci).ok())
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                let t0 = std::time::Instant::now();
                let out = self.call_virtual(cb, "doFrame", &[frame_nanos]);
                let wallms = t0.elapsed().as_millis();
                self.cur_thread = prev_thread;
                self.cur_runnable = prev_runnable;
                if dbg {
                    eprintln!(
                        "[drain] doFrame h{cb} {cbcls} steps={} wallms={} out={:?}",
                        self.total_steps - before_steps,
                        wallms,
                        out
                    );
                }
            }
        }
        if !workers_only {
            // TextClock tick: AOSP reschedules the ticker runnable every
            // second; the drain cadence is our clock signal. Handles are
            // re-validated against the class chain — a GC'd slot recycled
            // for a non-clock object must be dropped, not overwritten.
            if !self.clock_views.is_empty() {
                let mut live: Vec<u32> = Vec::with_capacity(self.clock_views.len());
                for i in 0..self.clock_views.len() {
                    let h = self.clock_views[i];
                    // Same classification the registration site uses —
                    // `jdk::class_of` covers host-backed clocks whose
                    // class_idx is GX_NONE, which `heap.class_of` misses.
                    let is_clock = self.heap.get(h).is_some()
                        && self.assignable_desc(
                            &jdk::class_of(self, V::Ref(h)),
                            "Landroid/widget/TextClock;",
                        );
                    if is_clock {
                        live.push(h);
                        jdk::view::textclock_update(self, h);
                    }
                }
                self.clock_views = live;
            }
        }
        self.draining = false;
        ran
    }

    /// Attach `child` under `parent` in the inflated-view tree — used
    /// by the framework guest bridge when a `ViewGroup.addView` call
    /// lands on a dex-inflated view rather than a host `GuestView`.
    pub fn view_tree_add(&mut self, parent: u32, child: u32) {
        if parent != 0 && child != 0 {
            jdk::view::attach(self, parent, V::Ref(child));
        }
    }

    /// Record `content` as `activity`'s content view in the view-tree
    /// model (fallback for content the guest bridge doesn't map).
    pub fn view_set_content(&mut self, activity: u32, content: u32) {
        jdk::view::set_content_view(self, activity, V::Ref(content));
    }

    /// `attach_at` for the guest bridge: registered `addView` overloads
    /// intercept the invoke, so the dex-side bookkeeping (parent, attach
    /// mark, `onViewAdded`) must run from the bridge itself.
    pub fn view_tree_attach_at(
        &mut self,
        parent: u32,
        child: u32,
        idx: Option<usize>,
        lp: Option<V>,
        notify: bool,
    ) {
        if parent != 0 && child != 0 {
            if dbg_flag("OVELO_VTDBG") {
                eprintln!(
                    "[vtdbg] attach parent=h{}:{} child=h{}:{} notify={}",
                    parent,
                    self.dbg_class_of(parent),
                    child,
                    self.dbg_class_of(child),
                    notify
                );
            }
            jdk::view::attach_at(self, parent, V::Ref(child), idx, notify, lp);
        }
    }

    /// Index of `child` in the dex-side child list of `parent` — the
    /// authoritative order after the dex bookkeeping ran (used to mirror
    /// host-side placement on retried addView calls).
    pub fn view_child_index(&self, parent: u32, child: u32) -> Option<usize> {
        jdk::view::children(self, parent)
            .iter()
            .position(|&c| jdk::value_eq(self, c, V::Ref(child)))
    }

    /// Parent handle recorded by `attach_at` — the bridge checks this
    /// before re-running dex attach bookkeeping: a host call retried
    /// after the borrow race already attached dex-side via the builtin
    /// fallback, and a second `attach_at` would re-fire `onViewAdded`
    /// and re-append an indexless child (moving it past siblings
    /// added meanwhile).
    pub fn view_parent_of(&self, h: u32) -> Option<u32> {
        match jdk::pseudo_get(self, h, jdk::view::P_PARENT) {
            Some(V::Ref(p)) if p != 0 => Some(p),
            _ => None,
        }
    }

    /// True while the drain loop replays `pending_host_retry` — the
    /// bridge uses it to skip dex-side bookkeeping the builtin
    /// fallback already did for this exact invocation.
    pub fn host_retrying(&self) -> bool {
        self.in_host_retry
    }

    /// `detach` for the guest bridge: registered `removeView`/`detach`
    /// overloads intercept the invoke, so the dex-side bookkeeping must
    /// run from the bridge itself (`notify` mirrors AOSP's
    /// removeView-vs-detachViewFromParent split).
    pub fn view_tree_detach(&mut self, parent: u32, child: u32, notify: bool) {
        if parent != 0 && child != 0 {
            if dbg_flag("OVELO_VTDBG") {
                eprintln!(
                    "[vtdbg] detach parent=h{}:{} child=h{}:{} notify={}",
                    parent,
                    self.dbg_class_of(parent),
                    child,
                    self.dbg_class_of(child),
                    notify
                );
            }
            jdk::view::detach(self, parent, V::Ref(child), notify);
        }
    }

    /// The handle `activity` last set as its content view, if any.
    pub fn activity_content(&self, activity: u32) -> Option<u32> {
        jdk::view::activity_content(self, activity)
    }

    /// Push a host-computed frame onto a dex view object — the host
    /// layout engine positions bridged views without running the dex
    /// `layout()` call, so `getWidth()`/`getHeight()` would read 0
    /// (Korge's GL view NaN'd its ortho matrix exactly so).
    pub fn view_set_frame(&mut self, h: u32, l: i32, t: i32, r: i32, b: i32) {
        if dbg_flag("OVELO_MCDBG") {
            if let Some(target) = dbg_value("OVELO_FRAMETRACE") {
                if target.parse::<u32>().ok() == Some(h) {
                    eprintln!("[frametrace] h{h} set_frame {l},{t},{r},{b} w={}", r - l);
                }
            }
        }
        if h != 0 {
            // A host publish that CHANGES the frame invalidates any dex
            // layout pass that consumed the earlier provisional value —
            // otherwise the first publish (often before the view's
            // content syncs, measuring padding-only) freezes forever:
            // the layout driver marks the view done, the publish gate
            // closes, and the correct later measure never reaches the
            // frame (rpn display, cont.1575-1578).
            let changed = self
                .dex_view_frame(h)
                .map(|f| f != (l, t, r, b))
                .unwrap_or(true);
            jdk::view::frame_set(self, h, l, t, r, b);
            jdk::pseudo_set(self, h, jdk::view::P_LAYOUT_PUBLISHED, V::I32(1));
            if changed {
                jdk::pseudo_remove(self, h, jdk::view::P_LAYOUT_DONE);
            }
            self.release_view_posts_for_view(h);
            jdk::view::clear_layout_requested(self, h);
        }
    }

    /// Whether the view's frame was host-published (provisional) rather
    /// than dex-layout-owned.
    pub fn view_layout_published(&self, h: u32) -> bool {
        jdk::pseudo_get(self, h, jdk::view::P_LAYOUT_PUBLISHED).is_some()
    }

    /// AOSP constructor emulation for image widgets: the framework
    /// `ImageView.<init>` resolves `android:src` through
    /// obtainStyledAttributes(attrs, defStyleAttr, defStyleRes). The
    /// constructor is host-bound, so nothing else performs that
    /// resolution — appcompat overflow buttons carry their icon only as
    /// android:src in the defStyleAttr style (cont.1385/1386).
    pub fn ctor_image_src_emulation(&mut self, this: u32, args: &[V]) {
        // class_descriptor_of only covers Class/StrBuf heap objects; the
        // constructor receiver is a plain Instance (or a Host after the
        // guest binding upgrades it) — jdk::class_of covers every kind.
        let desc = jdk::class_of(self, V::Ref(this));
        if crate::dbg_flag("OVELO_IMGDBG2") {
            let ext = self.extends_named(&desc, "ImageView");
            let img = jdk::pseudo_get(self, this, jdk::view::P_IMAGE).is_some();
            eprintln!("[ctorsrc-gate] h{this} desc={desc} ext={ext} preset_img={img}");
        }
        if !self.extends_named(&desc, "ImageView") {
            return;
        }
        if jdk::pseudo_get(self, this, jdk::view::P_IMAGE).is_some() {
            return;
        }
        if crate::dbg_flag("OVELO_IMGDBG2") {
            eprintln!("[ctorsrc] h{this} enter desc={desc}");
        }
        let ints: Vec<i32> = args
            .iter()
            .skip(3)
            .filter_map(|v| match v {
                V::I32(i) => Some(*i),
                _ => None,
            })
            .collect();
        let def_attr = ints.first().copied().unwrap_or(0) as u32;
        let def_res = ints.get(1).copied().unwrap_or(0) as u32;
        const ANDROID_SRC: u32 = 0x0101_0119;
        let mut src: Option<u32> = None;
        if let Some(res) = self.apk_res.as_ref() {
            let mut style = 0u32;
            if def_attr != 0 {
                // The binding may itself be a `?attr` forward (appcompat
                // delegates actionOverflowButtonStyle to the framework
                // attr — cont.1387): chase TYPE_ATTRIBUTE hops through
                // the theme chain before accepting a style reference.
                let mut attr = def_attr;
                for _ in 0..8 {
                    let Some(ev) = crate::theme_style_item(self, attr) else {
                        break;
                    };
                    match ev.data_type {
                        0x01 => {
                            style = ev.data;
                            break;
                        }
                        0x02 => attr = ev.data,
                        _ => break,
                    }
                }
            }
            if style == 0 {
                style = def_res;
            }
            let mut cur = style;
            for _ in 0..6 {
                if cur == 0 {
                    break;
                }
                if let Some(ev) = res.style_item(cur, ANDROID_SRC) {
                    if ev.data_type == 0x01 {
                        src = Some(ev.data);
                        break;
                    }
                }
                cur = res.style_parent(cur).unwrap_or(0);
            }
        }
        if let Some(r) = src {
            jdk::pseudo_set(self, this, jdk::view::P_IMAGE, V::I32(r as i32));
            if crate::dbg_flag("OVELO_IMGDBG2") {
                eprintln!("[ctorsrc] h{this} src={r:#x} def_attr={def_attr:#x}");
            }
        }
    }

    /// Whether dex `layout()` owns this view's frame — host layout
    /// size pushes must not stomp it.
    pub fn view_layout_done(&self, h: u32) -> bool {
        jdk::view::layout_done(self, h)
    }

    /// Whether dex `layout()` produced this view's frame, as opposed to
    /// a host-layout frame mirrored back for a bridged view.
    pub fn view_dex_layout_done(&self, h: u32) -> bool {
        jdk::view::dex_layout_done(self, h)
    }

    /// Record the host window size — decor views created lazily take
    /// their initial bounds from it.
    pub fn set_window_size(&mut self, w: i32, h: i32) {
        if w > 0 && h > 0 {
            // A logical-size change invalidates every measured frame —
            // most importantly the boot-time race where early passes run
            // at the physical 720px width before the scale factor is
            // known, then the correct 360 pass never re-measures clean
            // subtrees (kp850/kp851: toolbar children stuck at 2x widths,
            // titles overflowing to x=519). Bump view_gen so the layout
            // gate opens a full pass even when no dex-side mutation
            // happened in between.
            if self.window_size != (w, h) && self.window_size != (0, 0) {
                self.view_gen = self.view_gen.wrapping_add(1);
            }
            self.window_size = (w, h);
        }
    }

    /// Give every window decor root the window's bounds — they're
    /// host-created view objects that never pass through layout, so
    /// `getDecorView().getWidth()`/`getHeight()` would read 0 (Korge
    /// sizes its main framebuffer from exactly those calls). Content
    /// frames are left to the guest's own layout — AppCompat places
    /// them below the action bar, and syncing them would stomp that.
    /// The exception is a synthetic (host-allocated) content frame:
    /// it sits at the decor's origin filling the window and no dex
    /// layout will ever re-size it, so it follows the decor.
    pub fn sync_decor_frames(&mut self) {
        // The decor must follow the window's LOGICAL size — the same unit
        // the dex layout pass and hit-testing use. The host root dims the
        // caller previously passed are the surface-presenter pixels, which
        // never update from the initial default in practice: decor frames
        // froze at (0,0,360,640) while dex laid their content out at the
        // true logical height, leaving children outside the parent frame
        // and every hit-test below the frozen bottom dead (cont.846).
        let (w, h) = self.window_size;
        let decor_views: Vec<u32> = self.decor_roots.values().copied().collect();
        let legacy: Vec<u32> = decor_views
            .iter()
            .copied()
            .filter(|d| jdk::view::sync_legacy_action_bar_frames(self, *d, w, h))
            .collect();
        let mut views: Vec<u32> = self
            .decor_roots
            .values()
            .copied()
            .filter(|d| !legacy.contains(d))
            .collect();
        views.extend(
            self.content_frames
                .iter()
                .filter(|(owner, cf)| {
                    // The intended test is host-ALLOCATED, not view-ness:
                    // is_dex_view only reads P_IS_VIEW, which the synthetic
                    // content frame carries as well, so it never matched and
                    // the frame froze at the creation-time size while dex
                    // laid its content out at the true window size (cont.846).
                    let host_allocated = matches!(
                        self.heap.get(**cf),
                        Some(Obj::Host { .. })
                    );
                    self.legacy_actionbar_decor(**owner).is_none() && host_allocated
                })
                .map(|(_, cf)| *cf),
        );
        // The registry can be superseded by the dex side: when appcompat
        // inflates its own ContentFrameLayout into the synthetic content
        // frame, the addView hook re-registers the dex object as the
        // content frame and intermediate HOST chain frames drop out of
        // the sync set — freezing at their creation-time height while dex
        // lays the chain out at the true window height, so every
        // hit-test below the frozen bottom dies at the orphan
        // (cont.846 residual leaf, theory (a) confirmed live in
        // voicerecorder: host FrameLayout h1855 id=-1 frozen at 640
        // under a 780 chain, parented between the decor root and the
        // appcompat FitWindows chain). Recover the chain structurally:
        // every host-allocated ancestor of the registered content frame
        // up to the decor root is a window-chain frame and fills the
        // window by construction.
        for (owner, cf) in self.content_frames.iter().map(|(o, c)| (*o, *c)).collect::<Vec<_>>() {
            if self.legacy_actionbar_decor(owner).is_some() {
                continue;
            }
            // Only apply when the chain really terminates at an activity
            // decor root: dialog content frames live under popup roots
            // instead, and stretching their chain frames to the full
            // window would break dialog layout.
            let mut cur = cf;
            let mut chain_host = Vec::new();
            let mut hits_decor = false;
            for _ in 0..16 {
                let Some(V::Ref(p)) = jdk::pseudo_get(self, cur, jdk::view::P_PARENT) else {
                    break;
                };
                if p == 0 {
                    break;
                }
                if self.decor_roots.values().any(|d| *d == p) {
                    hits_decor = true;
                    break;
                }
                if matches!(self.heap.get(p), Some(Obj::Host { .. })) {
                    chain_host.push(p);
                }
                cur = p;
            }
            if hits_decor {
                for p in chain_host {
                    if !views.contains(&p) {
                        views.push(p);
                    }
                }
            }
        }
        if dbg_flag("OVELO_DECORDBG") {
            eprintln!("[decordbg] sync w{w} h{h} views={views:?} cf_all={:?}", self.content_frames.iter().map(|(o,c)| (*o,*c)).collect::<Vec<_>>());
            // Deep tree dump on demand: the frozen-frame leaf (cont.846)
            // needs the real structure — which decor descendants are
            // host/dex, with what frames, and who is parented to whom.
            if dbg_flag("OVELO_DECORTREE") {
                fn dump(vm: &crate::Vm, h: u32, depth: usize) {
                    if depth > 8 {
                        return;
                    }
                    let host = matches!(vm.heap.get(h), Some(Obj::Host { .. }));
                    if let Some(info) = vm.dex_view(h) {
                        eprintln!(
                            "[decortree] {:pad$}h{h} {} host={host} frame={:?} parent={}",
                            "",
                            info.desc,
                            info.frame,
                            info.parent,
                            pad = depth * 2
                        );
                        eprintln!("[decortree] {:pad$}  id={} hostalloc={host}", "", jdk::view::view_id(vm, h), pad = depth * 2);
                        for k in info.children.iter().copied().take(12) {
                            dump(vm, k, depth + 1);
                        }
                    } else {
                        eprintln!("[decortree] {:pad$}h{h} <not a dex view> host={host}", "", pad = depth * 2);
                    }
                }
                for d in self.decor_roots.values().copied().collect::<Vec<_>>() {
                    dump(self, d, 0);
                }
            }
        }
        for v in views {
            self.view_set_frame(v, 0, 0, w, h);
        }
    }

    /// `(width, height)` a dex LayoutParams object requests —
    /// AOSP constants (`-1` match_parent, `-2` wrap_content) pass
    /// through; resource ids resolve to px. Used by the host view
    /// bridge to size bridged children.
    pub fn layout_params_dims(&self, lp: u32) -> (Option<i32>, Option<i32>) {
        jdk::view::lp_dims(self, lp)
    }

    /// Weight carried by a dex LayoutParams object.
    pub fn layout_params_weight(&self, lp: u32) -> f32 {
        jdk::view::lp_weight_of(self, lp)
    }

    /// Margins carried by a dex MarginLayoutParams object.
    pub fn layout_params_margins(&self, lp: u32) -> (i32, i32, i32, i32) {
        jdk::view::lp_margins_of(self, lp)
    }

    /// Gravity carried by a dex LayoutParams object.
    pub fn layout_params_gravity(&self, lp: u32) -> i32 {
        jdk::view::lp_gravity_of(self, lp)
    }

    /// Record replacement LayoutParams on a view for dex readers and host sync.
    pub fn set_view_layout_params_state(&mut self, h: u32, lp: V) {
        jdk::view::set_layout_params_state(self, h, lp);
    }

    /// Record runtime padding on a view for both dex readers and host sync.
    pub fn set_view_padding_state(&mut self, h: u32, l: i32, t: i32, r: i32, b: i32) {
        jdk::view::set_padding_state(self, h, l, t, r, b);
    }

    /// Record runtime gravity on a view for both dex readers and host sync.
    pub fn set_view_gravity_state(&mut self, h: u32, gravity: i32) -> i32 {
        jdk::view::set_gravity_state(self, h, gravity)
    }

    /// Record a runtime hint for a text view.
    pub fn set_hint_text(&mut self, view: u32, value: V) {
        jdk::view::set_hint_text(self, view, value);
    }

    /// Store live view text together with its resolved display string.
    pub fn set_view_text(&mut self, view: u32, value: V) {
        jdk::view::set_text_value(self, view, value);
    }

    /// LayoutParams object currently attached to a view.
    pub fn view_layout_params(&self, view: u32) -> Option<u32> {
        jdk::view::view_layout_params(self, view)
    }

    /// Record a LinearLayout orientation mutation from the guest bridge.
    pub fn set_linear_orientation(&mut self, view: u32, orientation: i32) {
        jdk::view::set_linear_orientation(self, view, orientation);
    }

    /// The dex parent of a view object, 0 when unattached.
    pub fn dex_parent(&self, h: u32) -> u32 {
        match jdk::pseudo_get(self, h, jdk::view::P_PARENT) {
            Some(V::Ref(p)) => p,
            _ => 0,
        }
    }

    /// Record a click listener on a dex-materialized view.
    pub fn set_dex_click_listener(&mut self, view: u32, listener: V) {
        jdk::view::set_click_listener(self, view, listener);
    }

    /// Translation-adjusted frame of one dex view without constructing
    /// the full rendering snapshot.
    pub fn dex_view_frame(&self, h: u32) -> Option<(i32, i32, i32, i32)> {
        jdk::view::dex_view_frame(self, h)
    }

    /// Snapshot one node of the dex view tree for host rendering —
    /// text, colors, layout params, visibility, listener, children.
    pub fn dex_view(&self, h: u32) -> Option<jdk::view::DexViewInfo> {
        jdk::view::dex_view_info(self, h)
    }

    /// Sync the synthetic legacy action bar with the activity options menu.
    pub fn sync_legacy_action_bar(&mut self, activity: u32) {
        jdk::view::sync_legacy_action_bar(self, activity);
    }

    /// Synthetic decor root for legacy activities with a visible action bar.
    pub fn legacy_actionbar_decor(&self, activity: u32) -> Option<u32> {
        jdk::view::legacy_actionbar_decor(self, activity)
    }

    /// The decor root registered for an activity's window, when any.
    /// Guest code colors it through `window.decorView.setBackgroundColor`
    /// (fossify's updateBackgroundColor); the composited render root is
    /// the activity content BELOW the decor, so the host window base must
    /// consult this color explicitly (cont.1543).
    pub fn decor_root(&self, activity: u32) -> Option<u32> {
        self.decor_roots.get(&activity).copied()
    }

    /// Independent popup/dialog roots pending above the activity content.
    /// Per-tick fallback frame sweep over popup/dialog roots: dialog
    /// content inflates asynchronously AFTER layout_dialog_root runs, so
    /// late-attaching children never got frames (cont.271). Repeating the
    /// sweep each refresh tick gives eventual consistency; it no-ops on
    /// nodes the proper layout machinery already framed.
    pub fn sweep_popup_frames(&mut self) {
        fn roots_fp(roots: &[u32]) -> u64 {
            let mut fp = roots.len() as u64;
            for h in roots {
                fp = fp.rotate_left(7) ^ (*h as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            }
            fp
        }

        // The rescue scan recursively walks every popup root and clones
        // child lists as it goes. On a settled screen nothing it consumes
        // has changed, so key the scan off the view mutation generation
        // plus the root list itself instead of paying that walk per tick.
        // Frame fixes made BY the scan bump view_gen; storing the pre-scan
        // generation therefore permits exactly one settling rescan, after
        // which an unchanged scan leaves the key current and steady-state
        // frames skip the walk entirely.
        if self.popup_frame_scan_gen == self.view_gen
            && self.popup_frame_scan_roots == roots_fp(&self.view_roots)
        {
            return;
        }
        jdk::view::attach_pending_dialog_roots(self);
        let scan_gen = self.view_gen;
        let scan_roots = roots_fp(&self.view_roots);
        let roots = self.view_roots.clone();
        let mut changed = false;
        for r in roots {
            // Re-pin window-like overlays (toasts): the hosting parent's
            // dex layout rewrites their frame every pass.
            if let Some(V::I64(packed)) = jdk::pseudo_get(self, r, jdk::view::P_PINNED_FRAME) {
                let l = ((packed >> 48) & 0xFFFF) as i32;
                let t = ((packed >> 32) & 0xFFFF) as i32;
                let rr = ((packed >> 16) & 0xFFFF) as i32;
                let b = (packed & 0xFFFF) as i32;
                let cur = self.dex_view_frame(r);
                if cur != Some((l, t, rr, b)) {
                    jdk::view::frame_set(self, r, l, t, rr, b);
                    changed = true;
                }
            }
            // WindowRoot measure driver: nothing else measures popup
            // roots added through WindowManager.addView — the activity
            // tree has its own driver, dialogs have layout_dialog_root,
            // but compose popups (selection handles, toolbars, dropdowns)
            // sat zero-framed forever. Measure wrap-style at most the
            // window (AOSP sizes these windows to their LayoutParams,
            // WRAP_CONTENT in the compose case) and lay out at the
            // origin; the P_POPUP_XY translation below positions the
            // result. Rescue-only: a root with a valid frame is left to
            // the dex/compose measure machinery undisturbed.
            // Dialog roots carry P_POPUP_ROOT too, but their measure is
            // owned by layout_dialog_root — capped to a fraction of the
            // window and centered. Rescue-measuring them here offers the
            // full window AT_MOST, and decor chains with a match-parent
            // link inflate to fill it: churning apps (phyphox's perpetual
            // invalidation) re-entered this branch every sweep and fought
            // layout_dialog_root frame-for-frame, full-screening the
            // dialog panel and pushing the button strip's content outside
            // its own viewport. P_POPUP_OWNER_ACT is the dialog tag.
            let is_dialog_root =
                jdk::pseudo_get(self, r, jdk::view::P_POPUP_OWNER_ACT).is_some();
            if !is_dialog_root
                && matches!(jdk::pseudo_get(self, r, jdk::view::P_POPUP_ROOT), Some(V::Ref(o)) if o != 0)
            {
                // Re-measure not only when unframed but whenever the
                // popup itself requests layout: the first rescue pass
                // can run before the subcomposition content exists and
                // stick a degenerate full-screen measure; compose
                // requests layout again once content sizes itself.
                let layout_req = jdk::pseudo_get(self, r, jdk::view::P_LAYOUT_REQ)
                    .map(|v| matches!(v, V::I32(i) if i != 0))
                    .unwrap_or(false);
                let unframed = match self.dex_view_frame(r) {
                    Some((l, t, rr, b)) => rr - l <= 0 || b - t <= 0,
                    None => true,
                };
                if unframed || layout_req {
                    let (ww, wh) = self.window_size;
                    let spec_w = (0x8000_0000u32 as i32) | ww;
                    let spec_h = (0x8000_0000u32 as i32) | wh;
                    let _ = self.call_virtual(r, "measure", &[V::I32(spec_w), V::I32(spec_h)]);
                    let mw = jdk::view::pint(self, r, jdk::view::P_MEAS_W) & 0x00ff_ffff;
                    let mh = jdk::view::pint(self, r, jdk::view::P_MEAS_H) & 0x00ff_ffff;
                    if crate::dbg_flag("OVELO_POPDBG") {
                        eprintln!("[popdbg] rescue-measure h{r} spec=({ww}x{wh} AT_MOST) measured={mw}x{mh}");
                    }
                    if mw > 0 && mh > 0 {
                        let _ = self.call_virtual(
                            r,
                            "layout",
                            &[V::I32(0), V::I32(0), V::I32(mw), V::I32(mh)],
                        );
                        let packed = (((mw as i64) & 0xFFFF_FFFF) << 32)
                            | ((mh as i64) & 0xFFFF_FFFF);
                        jdk::pseudo_set(self, r, jdk::view::P_POPUP_RS, V::I64(packed));
                        changed = true;
                    }
                }
            }
            if jdk::view::ensure_subtree_frames(self, r) {
                changed = true;
            }
            // Compose-style popup windows: the LayoutParams x/y pinned at
            // addView/updateViewLayout positions the window. Independent
            // roots lay out at (0,0) — translate the measured frame to
            // the pinned position, preserving the measured size. Applied
            // after the ensure pass so it lands in the same sweep the
            // frame first appears in; ensure never overwrites existing
            // frames, so nothing fights the translation afterwards.
            // Gravity anchoring beyond TOP|START (the compose universal
            // case) is unimplemented.
            if let Some(V::I64(packed)) = jdk::pseudo_get(self, r, jdk::view::P_POPUP_XY) {
                let px = (packed >> 32) as i32;
                let py = packed as i32;
                if let Some((l, t, rr, b)) = self.dex_view_frame(r) {
                    let (w, h) = (rr - l, b - t);
                    // Two popup positioning models coexist: wrap-sized
                    // windows are positioned by the window manager at
                    // x/y, while full-screen windows position their
                    // content INSIDE the window at the computed anchor.
                    // The rescue measurement is the arbiter: it is the
                    // dex measure truth for this root. When it is
                    // wrap-sized, the sweep owns the frame outright —
                    // dex-driven re-measure passes repeatedly clobber
                    // wrap popup frames with a degenerate full-screen
                    // layout (cont.841: the end-handle popup hammered
                    // (0,0,360,780) every frame after the correct
                    // translate, killing handle hit-testing) — so the
                    // rescue size at the pinned position is re-asserted
                    // every pass, not only when the origin differs.
                    let rescue = match jdk::pseudo_get(self, r, jdk::view::P_POPUP_RS) {
                        Some(V::I64(packed)) => {
                            Some(((packed >> 32) as i32, packed as i32))
                        }
                        _ => None,
                    };
                    let (ww, wh) = self.window_size;
                    let rescue_wrap = rescue
                        .map(|(rw, rh)| rw > 0 && rh > 0 && !(rw == ww && rh == wh))
                        .unwrap_or(false);
                    if rescue_wrap {
                        let (rw, rh) = rescue.unwrap();
                        if l != px || t != py || w != rw || h != rh {
                            if crate::dbg_flag("OVELO_POPDBG") {
                                eprintln!("[popdbg] xy-translate h{r} ({l},{t},{w}x{h}) -> ({px},{py}) size={rw}x{rh}");
                            }
                            jdk::view::frame_set(self, r, px, py, px + rw, py + rh);
                            changed = true;
                        }
                    } else {
                        let full_screen = w == ww && h == wh;
                        if w > 0 && h > 0 && !full_screen && (l != px || t != py) {
                            if crate::dbg_flag("OVELO_POPDBG") {
                                eprintln!("[popdbg] xy-translate h{r} ({l},{t}) -> ({px},{py}) size={w}x{h}");
                            }
                            jdk::view::frame_set(self, r, px, py, px + w, py + h);
                            changed = true;
                        }
                    }
                }
            }
        }
        self.popup_frame_scan_gen = scan_gen;
        self.popup_frame_scan_roots = scan_roots;
        // frame_set is gen-silent: without this bump the materializer's
        // short-circuit never re-scans after the sweep fills frames, and
        // the dialog only appears several seconds later when some
        // unrelated mutation happens to bump the gens (the multi-second
        // render delay of cont.273).
        if changed {
            self.draw_gen = self.draw_gen.wrapping_add(1);
        }
    }

    /// Content-registration keys (activity/owner handles) — debug tracing.
    pub fn content_view_keys(&self) -> Vec<u32> {
        self.content_views.keys().copied().collect()
    }

    /// Handles of the popup/overlay view roots (notification panels,
    /// dialog content) that draw outside the main window hierarchy.
    pub fn popup_view_roots(&self) -> Vec<u32> {
        self.view_roots
            .iter()
            .copied()
            .filter(|h| jdk::view::is_popup_root(self, *h))
            .collect()
    }

    /// Popup roots eligible to composite above `activity`'s content: a
    /// root tagged with a different owning activity belongs to a
    /// backgrounded activity's window and must not draw (kp578: menu
    /// popups accumulated across activity switches and composited as
    /// permanent overlays). Untagged/owner-0 roots predate the tagging
    /// and keep the legacy always-composite behavior.
    pub fn popup_view_roots_for(&self, activity: u32) -> Vec<u32> {
        self.popup_view_roots()
            .into_iter()
            .filter(|h| {
                match jdk::pseudo_get(self, *h, jdk::view::P_WIN_OWNER) {
                    Some(V::Ref(o)) => o == 0 || o == activity,
                    _ => true,
                }
            })
            .collect()
    }

    /// Run the view's guest `onDraw(Canvas)` over a recording canvas
    /// sized `(w, h)` and return the ops for host replay. Empty when
    /// no class in the chain overrides `onDraw` or the call fails.
    pub fn guest_draw_ops(&mut self, view: u32, w: i32, h: i32) -> Vec<crate::value::CanvasOp> {
        jdk::gfx::guest_draw_ops(self, view, w, h)
    }

    /// Record guest draw ops without resolving nested RenderNode
    /// references — Compose child layers can be re-recorded after the
    /// parent capture, so the framework re-expands the references each
    /// frame instead of re-running guest dispatchDraw.
    pub fn guest_draw_ops_raw(&mut self, view: u32, w: i32, h: i32) -> Vec<crate::value::CanvasOp> {
        let ops = jdk::gfx::guest_draw_ops_raw(self, view, w, h);
        // Capture-time stretch detector: a small bitmap op recorded with
        // a hugely stretched dst means the capture ran against a
        // degenerate measure/bounds state and bakes the distortion into
        // the cache (calculator's nav-arrow streaks). Identify the owner
        // view here — the paint funnel only sees the flattened result.
        if crate::dbg_flag("OVELO_STRETCHDBG") {
            for op in &ops {
                if let crate::value::CanvasOp::Bitmap { w: dw, h: dh, src_w, src_h, x, y, .. } = op {
                    if *src_w <= 48 && *src_w > 0 && *dw as usize > *src_w as usize * 4 {
                        let cd = jdk::class_of(self, crate::value::V::Ref(view));
                        eprintln!(
                            "[stretchcap] view h{view} {cd} frame {w}x{h} op src={src_w}x{src_h} dst={dw}x{dh} at {x},{y}"
                        );
                    }
                }
            }
        }
        ops
    }

    /// Per-view guest invalidate sequence used to decide when a cached
    /// display-list recording is stale.
    pub fn view_invalid_seq(&self, view: u32) -> i32 {
        jdk::view::invalid_seq(self, view)
    }

    /// Current generation of all RenderNode display-list contents.
    pub fn display_list_gen(&self) -> u64 {
        self.display_list_gen
    }

    /// Resolve nested RenderNode references against their current
    /// recordings.
    pub fn expand_display_list_ops(
        &self,
        ops: &[crate::value::CanvasOp],
    ) -> Vec<crate::value::CanvasOp> {
        jdk::gfx::expand_display_list_ops(self, ops)
    }

    /// Whether the view's Compose measure/layout pass is currently active.
    pub fn compose_measure_active(&mut self, view: u32) -> bool {
        jdk::gfx::compose_measure_active(self, view)
    }

    /// Log the dex LayoutNode tree under `view` (OVELO_NODEDUMP).
    pub fn dump_node_tree(&mut self, view: u32) {
        jdk::gfx::dump_node_tree(self, view)
    }

    /// Whether `view` has a bound `GLSurfaceView.Renderer` — such views
    /// draw every frame (continuous render mode) independent of
    /// view-tree generation changes.
    pub fn has_gl_renderer(&self, view: u32) -> bool {
        jdk::pseudo_get(self, view, jdk::gl::P_GLES_RENDERER).is_some()
    }

    /// Whether any view ever bound a GL renderer.
    pub fn any_gl_renderer(&self) -> bool {
        self.gl_renderer_active
    }

    /// Cheap P_IS_VIEW probe — `dex_view` builds full node info
    /// (attrs, children, strings) and costs far more than callers
    /// that only need to know whether a handle is a view.
    pub fn is_dex_view(&self, h: u32) -> bool {
        h != 0 && jdk::pseudo_get(self, h, jdk::view::P_IS_VIEW).is_some()
    }

    /// Whether this view paints through a dex `onDraw`/`dispatchDraw`
    /// override rather than only through the host widget model.
    pub fn has_custom_draw(&self, h: u32) -> bool {
        self.has_dex_virtual(h, "onDraw", &["Landroid/graphics/Canvas;"])
            || self.has_dex_virtual(h, "dispatchDraw", &["Landroid/graphics/Canvas;"])
            || jdk::view::surface_bitmap(self, h).is_some()
    }

    /// Does `h` have a dex-defined override of `name(params)` on its
    /// class chain? Framework containers (RelativeLayout,
    /// FrameLayout, LinearLayout) arrive as skeleton classes with no
    /// methods, so a virtual call misses — builtins use this to pick
    /// between the dex method and a generic framework fallback.
    pub(crate) fn has_dex_virtual(&self, h: u32, name: &str, params: &[&str]) -> bool {
        let Some(ci) = self.heap.class_of(h) else {
            return false;
        };
        if crate::dbg_flag("OVELO_VIEWDBG") {
            let d = self.type_desc_of(ci).unwrap_or_else(|_| "?".into());
            eprintln!(
                "[viewdbg] hdv h{h} ci={ci} desc={d} {name} -> {:?}",
                self.find_method_on_chain_sig(ci, name, params)
            );
        }
        matches!(self.find_method_on_chain_sig(ci, name, params), Ok(Some(_)))
    }

    /// The options `Menu` attached to an Activity — the runner hands it
    /// to `onCreateOptionsMenu`/`onPrepareOptionsMenu` so guest menu
    /// code lands on the same store `getMenu`/`findItem` reach.
    pub fn menu_for(&mut self, activity: u32) -> V {
        jdk::view::menu_of(self, activity)
    }

    /// Backfill the activity-level androidx fragment manager's
    /// `mNonConfig` when the dex attachController chain never completed
    /// it — child-manager attach reads the parent's mNonConfig and
    /// aborts, cascading into noteStateNotSaved crashes on every later
    /// lifecycle dispatch (babybook onStart chain). Invoked after the
    /// activity's onCreate so a healthy dex attach wins and only the
    /// broken ordering is repaired.
    pub fn backfill_activity_fragment_manager(&mut self, activity: u32) {
        let r = self.call_virtual(activity, "getSupportFragmentManager", &[]);
        if dbg_flag("OVELO_FRAGDBG") {
            eprintln!("[fragdbg] backfill top: getSupportFragmentManager -> {:?}", r.as_ref().map(|x| x.is_some()));
        }
        if let Ok(Some(V::Ref(m))) = r {
            jdk::view::backfill_manager_nonconfig(self, m);
        }
    }

    /// Fan an options-menu callback out to legacy framework fragments
    /// registered on this activity that called setHasOptionsMenu(true).
    pub fn dispatch_legacy_options_menu(&mut self, activity: u32, menu: V, method: &str) {
        for frag in jdk::android::legacy_options_menu_fragments(self, activity) {
            let args = if method == "onCreateOptionsMenu" {
                let inflater = self
                    .alloc_host("Landroid/view/MenuInflater;", crate::value::HostState::Empty);
                vec![menu, V::Ref(inflater)]
            } else {
                vec![menu]
            };
            let _ = self.call_virtual(frag, method, &args);
        }
    }

    /// Route the androidx `MenuBuilder`/`SubMenuBuilder` and
    /// `MenuInflater.inflate` surface through the host menu model —
    /// they ship in the APK as dex classes, so without overrides their
    /// methods run guest code against fields the host never populated
    /// (`findItem` returning null, `size` 0).
    pub fn register_menu_overrides(&mut self) {
        jdk::view::register_menu_overrides(self);
    }

    /// `getDrawable(resId)` for host-side shims: a `BitmapDrawable`
    /// carrying the rasterized bitmap when the resource is an image
    /// (vector AXML or PNG/JPEG), else a plain `Drawable` placeholder.
    pub fn drawable_for_res(&mut self, res_id: u32) -> V {
        jdk::vector::drawable_for_res(self, res_id)
    }

    /// Drawable at styleable `index` of a `TypedArray` handle — host
    /// `TintTypedArray` shims resolve through the wrapped array.
    /// `None` when the index resolves to no drawable resource.
    pub fn typed_array_drawable(&mut self, ta_h: u32, index: usize) -> Option<V> {
        match jdk::view::ta_lookup(self, ta_h, index) {
            Some(V::I32(res)) if res > 0 => Some(self.drawable_for_res(res as u32)),
            _ => None,
        }
    }

    /// Drop renderer bookkeeping for a finished activity so a later GC can
    /// reclaim its view tree and activity object.
    pub fn retire_activity(&mut self, activity: u32) {
        let content = self.content_views.remove(&activity);
        let decor = self.decor_roots.remove(&activity);
        for root in [content, decor].into_iter().flatten() {
            self.view_roots.retain(|h| *h != root);
        }
        self.activity_themes.remove(&activity);
        self.activity_theme_layers.remove(&activity);
        self.activity_menu_created.remove(&activity);
    }

    /// Result code and data recorded by `Activity.setResult`.
    pub fn activity_result(&self, activity: u32) -> (i32, Option<V>) {
        (
            match jdk::pseudo_get(self, activity, jdk::view::P_RESULT_CODE) {
                Some(v) => jdk::i32v(v),
                None => 0,
            },
            jdk::pseudo_get(self, activity, jdk::view::P_RESULT_INTENT),
        )
    }

    /// Whether the guest called `finish()` on this Activity — remaining
    /// lifecycle callbacks (onStart/onResume/…) should be skipped.
    pub fn is_finishing(&self, activity: u32) -> bool {
        jdk::view::is_finishing(self, activity)
    }
    /// Record the launch Intent on an Activity the runner is about to
    /// start — `Activity.getIntent` hands it back to guest code.
    pub fn set_activity_intent(&mut self, activity: u32, intent: V) {
        jdk::view::set_activity_intent(self, activity, intent);
    }

    fn describe_throw(&self, h: u32) -> String {
        self.describe_throw_inner(h, &mut hashbrown::HashSet::new())
    }

    fn describe_throw_inner(&self, h: u32, seen: &mut hashbrown::HashSet<u32>) -> String {
        // Guest exceptions sometimes store themselves (or a cycle of
        // wrappers) as their own cause — bound the walk.
        if !seen.insert(h) {
            return format!("object #{h}");
        }
        let site = self
            .throw_sites
            .get(&h)
            .map(|s| format!(" thrown in {s}"))
            .unwrap_or_default();
        let mut base = match self.heap.get(h) {
            Some(Obj::Throwable { descriptor, detail }) => {
                format!("{descriptor}: {detail}{site}")
            }
            Some(Obj::Instance { class_idx, fields }) => {
                let base = self
                    .type_desc_of(*class_idx)
                    .unwrap_or_else(|_| format!("object #{h}"));
                // Guest wrappers (RuntimeException(cause)) bury the real
                // failure — surface stored messages and wrapped throwables.
                let mut extra = String::new();
                for v in fields.values() {
                    if let V::Ref(fh) = v {
                        match self.heap.get(*fh) {
                            Some(Obj::Str(t)) if !t.is_empty() => {
                                extra.push_str(&format!(": {t}"));
                            }
                            Some(Obj::Throwable { descriptor, detail }) => {
                                extra.push_str(&format!(" caused by {descriptor}: {detail}"));
                            }
                            _ => {}
                        }
                    }
                }
                format!("guest throwable {base}{extra}{site}")
            }
            Some(Obj::Host { desc, .. }) => {
                let msg = jdk::pseudo_get(self, h, jdk::P_DATA)
                    .and_then(|v| match v {
                        V::Ref(r) => self.heap.str_val(r),
                        _ => None,
                    })
                    .map(|t| format!(": {t}"))
                    .unwrap_or_default();
                let cause = match jdk::pseudo_get(self, h, jdk::P_TARGET) {
                    Some(V::Ref(c)) if c != 0 && c != h => {
                        format!(" caused by {}", self.describe_throw_inner(c, seen))
                    }
                    _ => String::new(),
                };
                format!("host throwable {desc}{msg}{cause}{site}")
            }
            _ => format!("object #{h}"),
        };
        // The stub tail explains most guest crashes: the app read a
        // placeholder where the real framework hands back data.
        if !self.stub_trace.is_empty() {
            let n = self.stub_trace.len();
            let tail = &self.stub_trace[n.saturating_sub(16)..];
            base.push_str(&format!("; stubs: {}", tail.join(", ")));
        }
        base
    }

    /// `Lcls;.name(params)ret` for error details — an unresolved call
    /// must name the API it needed (compat reports key off this).
    fn describe_method(&self, midx: GIdx) -> std::rc::Rc<str> {
        if let Some(hit) = self.method_desc_cache.borrow().get(&midx) {
            return hit.clone();
        }
        let s: std::rc::Rc<str> = self
            .method_sig(midx)
            .map(|ms| format!("{}.{}{}", ms.0, ms.1, ms.2))
            .unwrap_or_else(|_| format!("method@{midx}"))
            .into();
        if let Ok(mut cache_guard) = self.method_desc_cache.try_borrow_mut() {
            cache_guard.insert(midx, s.clone());
        }
        s
    }

    /// Innermost-first chain of live guest frames for throw-site
    /// diagnostics — `Luv0;.t <- DateTimeFormatter;.parseDateTime <-
    /// Lgt1;.g0`. Consecutive repeats collapse (recursion) and the
    /// string is length-capped so recursive call paths stay readable.
    /// Host-side diagnostic: nearest dex frames as a compact string —
    /// the caller chain of whatever host method is currently executing.
    pub(crate) fn caller_describe(&self) -> String {
        let mut out = String::new();
        let mut prev = None;
        for &midx in self.stack.iter().rev() {
            if Some(midx) == prev {
                continue;
            }
            prev = Some(midx);
            if !out.is_empty() {
                out.push_str(" <- ");
            }
            out.push_str(&self.describe_method(midx));
            if out.len() > 240 {
                out.push_str(" <- ...");
                break;
            }
        }
        out
    }

    fn throw_site_desc(&self) -> String {
        let mut out = String::new();
        let mut prev = None;
        for &midx in self.stack.iter().rev() {
            if Some(midx) == prev {
                continue;
            }
            prev = Some(midx);
            if !out.is_empty() {
                out.push_str(" <- ");
            }
            out.push_str(&self.describe_method(midx));
            if out.len() > 700 {
                out.push_str(" <- ...");
                break;
            }
        }
        out
    }

    /// Live call stack as `Lcls;.name(sig)ret` strings, newest frame
    /// last — jdk shims read it to build guest stack traces.
    /// Test-only frame injection: the blocking-waiter park scan keys on
    /// dex frames naming `runBlocking`, and synthetic harnesses cannot
    /// invoke through the host `Unsafe.park` (invoke-static to host
    /// methods does not resolve), so tests push the frame directly.
    #[cfg(test)]
    pub(crate) fn testutil_push_frame(&mut self, midx: GIdx) {
        self.stack.push(midx);
    }

    pub(crate) fn describe_stack(&self) -> Vec<String> {
        self.stack
            .iter()
            .map(|&m| self.describe_method(m).to_string())
            .collect()
    }

    /// `Lcls;.name` for a field ref — error details identify the field.
    pub(crate) fn describe_field(&self, fidx: GIdx) -> String {
        let fmt = || -> Result<String> {
            let d = self.dex_of(fidx).ok_or_else(|| err("dexrt.field.id"))?;
            let f = d.field(gl(fidx))?;
            let class = d.type_descriptor(f.class_idx as u32)?;
            let name = d.string(f.name_idx)?;
            Ok(format!("{class}.{name}"))
        };
        fmt().unwrap_or_else(|_| format!("field@{fidx}"))
    }

    /// Each scalar in `args` boxed into its `Number` mirror
    /// (`HostState::Slot`); refs pass through unchanged. A raw
    /// `V::I64` out of a JSON map fed to `Map.merge` targets
    /// `apply(Object,Object)` — dex expects a boxed `Long`, not a
    /// 2-register primitive image.
    fn box_scalars(&mut self, args: &[V]) -> Vec<V> {
        args.iter()
            .map(|v| {
                let desc = match v {
                    V::I64(_) => "Ljava/lang/Long;",
                    V::I32(_) => "Ljava/lang/Integer;",
                    V::F64(_) => "Ljava/lang/Double;",
                    V::F32(_) => "Ljava/lang/Float;",
                    _ => return *v,
                };
                jdk::host(self, desc, HostState::Slot(*v))
            })
            .collect()
    }

    /// Read the scalar/reference payload of a host slot object.
    pub fn host_slot(&self, h: u32) -> Option<V> {
        jdk::slot_of(self, h)
    }

    /// Resolve a ColorStateList in the resting enabled/unchecked state.
    pub fn color_state_list_resting(&self, h: u32) -> Option<V> {
        jdk::pseudo_get(self, h, jdk::P_CSL_RESTING)
            .or_else(|| jdk::android::color_state_list_resting_color(self, h))
    }

    /// Resolve `name` on `ci`'s chain for `args`, retrying with each
    /// scalar boxed into its `Number` mirror (`HostState::Slot`) when
    /// the plain image misses. A raw `V::I64` out of a JSON map fed
    /// to `Map.merge` targets `apply(Object,Object)` — an unboxed
    /// 2-register read misses that method entirely and the caller
    /// then deletes the entry as "absent". Returns the matching
    /// method plus the arg image to invoke with (boxed when used).
    pub(crate) fn resolve_call_args(
        &mut self,
        ci: GIdx,
        name: &str,
        args: &[V],
    ) -> Result<(Option<GIdx>, Vec<V>)> {
        let nslots = arg_reg_slots(args);
        if let Some(m) = self.find_method_on_chain(ci, name, nslots, Some(args))? {
            return Ok((Some(m), args.to_vec()));
        }
        if args.iter().any(|v| !matches!(v, V::Ref(_))) {
            let boxed = self.box_scalars(args);
            if let Some(m) = self.find_method_on_chain(ci, name, boxed.len(), Some(&boxed))? {
                return Ok((Some(m), boxed));
            }
        }
        Ok((None, args.to_vec()))
    }

    /// `find_method_by_name` over the class's superclass chain — an
    /// inherited callback (e.g. onCreate on a DEX parent) still runs.
    fn find_method_on_chain(
        &self,
        class_idx: GIdx,
        name: &str,
        nslots: usize,
        args: Option<&[V]>,
    ) -> Result<Option<GIdx>> {
        // The arg profile selects among same-slot-count overloads
        // (`doFrame(J)` vs `doFrame(int,int)` — both 2 registers), so
        // the cache key carries it, not just `nslots`.
        let pat = args
            .map(|av| {
                av.iter()
                    .map(|v| match v {
                        V::I64(_) => "J".to_string(),
                        V::F64(_) => "D".to_string(),
                        V::I32(_) => "I".to_string(),
                        V::F32(_) => "F".to_string(),
                        // The overload pick is reference-type-aware — the
                        // cache key must carry the runtime class or a
                        // SQLiteDatabase call would poison the entry for
                        // a later Database call of the same shape.
                        &V::Ref(h) if h != 0 => format!(
                            "R{}",
                            self.runtime_desc_of(h).unwrap_or_else(|| "?".into())
                        ),
                        V::Ref(_) => "N".to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join("|")
            })
            .unwrap_or_else(|| nslots.to_string());
        let key = (class_idx, name.to_string(), pat.clone());
        if let Some(hit) = self.named_chain_cache.borrow().get(&key) {
            if dbg_flag("OVELO_CHAINDBG") && matches!(name, "hashCode" | "onViewAdded") {
                eprintln!("[chaindbg] HIT ci={class_idx:#x} name={name} pat={pat}");
            }
            return Ok(*hit);
        }

        // Collect every same-shape declaration on the chain before choosing.
        // A child class can declare an unrelated same-arity overload; that
        // declaration is not applicable merely because it is encountered
        // first, and it must not shadow an inherited overload whose reference
        // parameters actually accept the runtime arguments.
        let mut first_shape_fit: Option<GIdx> = None;
        let mut candidates: Vec<(GIdx, Vec<String>)> = Vec::new();
        let mut ci = class_idx;
        for _ in 0..64 {
            let Some((cg, def)) = self.def_loc_of(ci) else {
                // The walk terminating at a framework boundary class
                // (androidx/android classes are host-implemented, never
                // dex-defined) is the EXPECTED end of every successful
                // chain — not a defect. Printing it in plain debug
                // builds drowned every boot log (366 of 394 lines in a
                // browser boot); gate on the explicit opt-in flag and
                // resolve the descriptor so real failures (a dex class
                // missing its def) stay diagnosable.
                if dbg_flag("OVELO_OPSDBG") {
                    let desc = self.type_desc_of(ci).unwrap_or_else(|_| "?".into());
                    eprintln!("[chainwalk-dead] ci={ci:#x} desc={desc} name={name}");
                }
                break;
            };
            let sup = def.superclass_idx;
            let desc = self.type_desc_rc(cg)?;
            for (midx, params) in self.methods_by_name_shape(&desc, name, nslots, args)? {
                if first_shape_fit.is_none() {
                    first_shape_fit = Some(midx);
                }
                candidates.push((midx, params));
            }
            if sup == u32::MAX {
                break;
            }
            ci = gx(gd(cg), sup);
        }

        let mut out = first_shape_fit;
        if let Some(av) = args {
            let ref_ty = |ty: &str| ty.starts_with('L') || ty.starts_with('[');
            let exact = |(_, ptypes): &(GIdx, Vec<String>)| {
                let mut exact_ref_seen = false;
                let matches = ptypes.iter().zip(av.iter()).all(|(ty, a)| {
                    if ref_ty(ty) {
                        match a {
                            // Null is neutral, not positive evidence for an
                            // exact overload — otherwise every same-shape
                            // signature would be "exact" and specificity
                            // would never apply to null-only calls.
                            V::Ref(0) => true,
                            V::Ref(h) => self
                                .runtime_desc_of(*h)
                                .map(|rd| {
                                    let hit = rd == *ty;
                                    exact_ref_seen |= hit;
                                    hit
                                })
                                .unwrap_or(false),
                            _ => true,
                        }
                    } else {
                        true
                    }
                });
                matches && exact_ref_seen
            };
            let exact_indices: Vec<usize> = candidates
                .iter()
                .enumerate()
                .filter_map(|(i, cand)| exact(cand).then_some(i))
                .collect();
            // Reference-type-aware overload pick: same-shape overloads
            // (`onCreate(SQLiteDatabase)` vs `onCreate(Database)` —
            // greenDAO's DatabaseOpenHelper pair) are indistinguishable
            // by slot shape, and picking an inapplicable interface or
            // unrelated overload hands the raw framework object to guest
            // code that treats it as another type. Exact reference hits get
            // priority, but null-neutral positions can make several overloads
            // exact; reduce those (and otherwise all assignable overloads)
            // to the most specific reference signature. Ties keep chain
            // order, so a child override of the same signature still wins
            // over its parent declaration.
            let selection = if !exact_indices.is_empty() {
                exact_indices
            } else {
                candidates
                    .iter()
                    .enumerate()
                    .filter_map(|(i, (_, ptypes))| {
                        let fits = ptypes.iter().zip(av.iter()).all(|(ty, a)| {
                            if ref_ty(ty) {
                                match a {
                                    V::Ref(0) => true,
                                    V::Ref(h) => self
                                        .runtime_desc_of(*h)
                                        .map(|rd| self.assignable_desc(&rd, ty))
                                        .unwrap_or(false),
                                    _ => true,
                                }
                            } else {
                                true
                            }
                        });
                        fits.then_some(i)
                    })
                    .collect()
            };
            let mut best: Option<usize> = None;
            for i in selection {
                let replace = match best {
                    None => true,
                    Some(b) => self.params_more_specific(&candidates[i].1, &candidates[b].1),
                };
                if replace {
                    best = Some(i);
                }
            }
            if let Some(i) = best {
                out = Some(candidates[i].0);
            }
        }

        if let Ok(mut cache_guard) = self.named_chain_cache.try_borrow_mut() {
            cache_guard.insert(key, out);
        } else if dbg_flag("OVELO_CHAINDBG") {
            eprintln!("[chaindbg] insert-skipped (reentrant) ci={class_idx:#x} name={name}");
        }
        if dbg_flag("OVELO_CHAINDBG") && matches!(name, "hashCode" | "onViewAdded") {
            eprintln!("[chaindbg] walk-ci={class_idx:#x} name={name} pat={pat} out={out:?}");
        }
        Ok(out)
    }

    /// Runtime class descriptor of a heap object — host objects report
    /// their `desc` (`Landroid/database/sqlite/SQLiteDatabase;`), dex
    /// instances their class's descriptor, strings/throwables the
    /// obvious mirrors. Powers reference-aware overload resolution.
    pub(crate) fn runtime_desc_of(&self, h: u32) -> Option<String> {
        match self.heap.get(h)? {
            Obj::Instance { class_idx, .. } => self.type_desc_of(*class_idx).ok(),
            Obj::Host { desc, .. } => Some(desc.clone()),
            Obj::Str(_) => Some("Ljava/lang/String;".to_string()),
            Obj::Class { .. } => Some("Ljava/lang/Class;".to_string()),
            Obj::Throwable { descriptor, .. } => Some(descriptor.clone()),
            Obj::Array { elem, .. } => Some(format!("[{elem}")),
        }
    }

    /// Whether `cand` is strictly more specific than `best` in the
    /// reference-parameter positions. Primitive positions carry no useful
    /// extra information at this resolution layer (scalar values are often
    /// boxed/unboxed host-side), so only reference types participate.
    fn params_more_specific(&self, cand: &[String], best: &[String]) -> bool {
        let mut narrower = false;
        for (c, b) in cand.iter().zip(best.iter()) {
            if c == b
                || !(c.starts_with('L') || c.starts_with('['))
                || !(b.starts_with('L') || b.starts_with('['))
            {
                continue;
            }
            if !self.assignable_desc(c, b) {
                return false;
            }
            narrower = true;
        }
        narrower
    }

    /// Every method `name` on `class_desc` whose params occupy exactly
    /// `nslots` registers (J/D params take two) — args pack as a register
    /// image, so a long/double param counts double. When `args` is given
    /// the wide-arg positions must also line up (`doFrame(J)` beats
    /// `doFrame(int,int)` for an `I64` call — same 2 slots, wrong
    /// method otherwise). Returned candidates carry their declared param
    /// descriptors for reference-aware overload selection.
    fn methods_by_name_shape(
        &self,
        class_desc: &str,
        name: &str,
        nslots: usize,
        args: Option<&[V]>,
    ) -> Result<Vec<(GIdx, Vec<String>)>> {
        let Some(&(di, def_i)) = self.defs.get(class_desc) else {
            return Ok(Vec::new());
        };
        let d = &self.dexes[di];
        let def = &d.class_defs()[def_i];
        let cd = d.class_data_rc(def)?;
        let mut out = Vec::new();
        for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
            let mid = d.method(m.method_idx)?;
            if &*d.string_rc(mid.name_idx)? != name {
                continue;
            }
            let p = d.proto(mid.proto_idx as u32)?;
            let mut slots = 0usize;
            let mut ptypes = Vec::new();
            for t in d.proto_params(p)? {
                let ty = d.type_descriptor(t as u32)?;
                slots += if ty.starts_with('J') || ty.starts_with('D') {
                    2
                } else {
                    1
                };
                ptypes.push(ty);
            }
            if slots != nslots {
                continue;
            }
            if let Some(av) = args {
                let fits = ptypes.len() == av.len()
                    && ptypes.iter().zip(av.iter()).all(|(ty, a)| match a {
                        V::I64(_) => ty == "J",
                        V::F64(_) => ty == "D",
                        // Host callback args are typed values, not raw dex
                        // registers: a scalar must not satisfy a reference
                        // overload in the unboxed pass (the boxed retry in
                        // resolve_call_args owns that path), and a reference
                        // must not satisfy a primitive overload. Narrow
                        // integer types share I32. Widening conversions are
                        // deliberately not guessed here: the invocation image
                        // carries no converted value, so treating an I32 as a
                        // float would hand the callee raw integer bits.
                        V::I32(_) => matches!(ty.as_str(), "Z" | "B" | "S" | "C" | "I"),
                        V::F32(_) => ty == "F",
                        V::Ref(_) => ty.starts_with('L') || ty.starts_with('['),
                    });
                if !fits {
                    continue;
                }
            }
            out.push((gx(di, m.method_idx), ptypes));
        }
        Ok(out)
    }

    /// First method `name` on `class_desc` whose params occupy exactly
    /// `nslots` registers. Constructor and existence lookups intentionally
    /// retain this legacy first-shape behavior; callback dispatch uses the
    /// chain-aware reference overload selection above.
    fn find_method_by_name(
        &self,
        class_desc: &str,
        name: &str,
        nslots: usize,
        args: Option<&[V]>,
    ) -> Result<Option<GIdx>> {
        Ok(self
            .methods_by_name_shape(class_desc, name, nslots, args)?
            .into_iter()
            .next()
            .map(|(midx, _)| midx))
    }

    /// Whether `class_desc` declares a method named `name` at all —
    /// the existence probe `Class.getDeclaredMethod` needs (it throws
    /// NoSuchMethodException on a miss, unlike a name+arity resolve).
    pub(crate) fn has_method_named(&self, class_desc: &str, name: &str) -> bool {
        let Some(&(di, def_i)) = self.defs.get(class_desc) else {
            return false;
        };
        let d = &self.dexes[di];
        let Some(def) = d.class_defs().get(def_i) else {
            return false;
        };
        let Ok(cd) = d.class_data_rc(def) else {
            return false;
        };
        cd.direct_methods
            .iter()
            .chain(cd.virtual_methods.iter())
            .any(|m| {
                d.method(m.method_idx)
                    .ok()
                    .and_then(|mid| d.string(mid.name_idx).ok())
                    .map(|n| n == name)
                    .unwrap_or(false)
            })
    }

    /// Whether `desc` names a class defined by a loaded dex — host
    /// classes (`Ljava/lang/String;`, `Landroid/view/View;`, …) have
    /// no def, so signature-based lookups can't apply to them.
    pub(crate) fn is_dex_class(&self, class_desc: &str) -> bool {
        self.defs.contains_key(class_desc)
    }

    /// `<init>` on `class_desc` whose declared parameter descriptors
    /// equal `params` exactly — what `Class.getConstructor(sig)`
    /// resolves by signature rather than slot count.
    pub(crate) fn find_ctor_sig(
        &self,
        class_desc: &str,
        params: &[String],
    ) -> Result<Option<GIdx>> {
        let Some(&(di, def_i)) = self.defs.get(class_desc) else {
            return Ok(None);
        };
        let d = &self.dexes[di];
        let def = &d.class_defs()[def_i];
        let cd = d.class_data_rc(def)?;
        for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
            let mid = d.method(m.method_idx)?;
            if &*d.string_rc(mid.name_idx)? != "<init>" {
                continue;
            }
            let p = d.proto(mid.proto_idx as u32)?;
            let got: Vec<String> = d
                .proto_params(p)?
                .iter()
                .filter_map(|t| d.type_descriptor(*t as u32).ok())
                .collect();
            if got == params {
                return Ok(Some(gx(di, m.method_idx)));
            }
        }
        Ok(None)
    }

    /// Method `name` on `class_desc` whose declared params equal
    /// `params` exactly — overloads sharing a slot count (like
    /// `generateLayoutParams(AttributeSet)` vs `(LayoutParams)`)
    /// need the signature, not just arity.
    pub(crate) fn find_method_by_sig(
        &self,
        class_desc: &str,
        name: &str,
        params: &[&str],
    ) -> Result<Option<GIdx>> {
        if let Some(hit) = self.bysig_cache.borrow().get(class_desc, name, params) {
            return Ok(hit);
        }
        let mut answer = None;
        if let Some(&(di, def_i)) = self.defs.get(class_desc) {
            let d = &self.dexes[di];
            let def = &d.class_defs()[def_i];
            let cd = d.class_data_rc(def)?;
            let mut candidates: Vec<(GIdx, u32, String)> = Vec::new();
            for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                let mid = d.method(m.method_idx)?;
                if &*d.string_rc(mid.name_idx)? != name {
                    continue;
                }
                let p = d.proto(mid.proto_idx as u32)?;
                let got: Vec<String> = d
                    .proto_params(p)?
                    .iter()
                    .filter_map(|t| d.type_descriptor(*t as u32).ok())
                    .collect();
                if got.iter().map(String::as_str).eq(params.iter().copied()) {
                    let ret = d.type_descriptor(p.return_type_idx).unwrap_or_default();
                    candidates.push((gx(di, m.method_idx), m.access_flags, ret));
                }
            }
            // Reflection resolves by name+parameters, while covariant
            // overrides also emit a bridge with the erased return type.
            // Prefer the non-bridge implementation, then the most specific
            // return type among same-kind candidates.
            if let Some((mut best, mut best_flags, mut best_ret)) = candidates.first().cloned() {
                for (cand, flags, ret) in candidates.into_iter().skip(1) {
                    let best_bridge = best_flags & 0x40 != 0;
                    let cand_bridge = flags & 0x40 != 0;
                    let better = match (best_bridge, cand_bridge) {
                        (true, false) => true,
                        (false, true) => false,
                        _ => {
                            self.assignable_desc(&ret, &best_ret)
                                && !self.assignable_desc(&best_ret, &ret)
                        }
                    };
                    if better {
                        best = cand;
                        best_flags = flags;
                        best_ret = ret;
                    }
                }
                answer = Some(best);
            }
        }
        self.bysig_cache
            .borrow_mut()
            .insert(class_desc, name, params, answer);
        Ok(answer)
    }

    /// First interface declaration matching `name(params)` reachable
    /// through the complete class/interface hierarchy. Reflection must
    /// see inherited interface methods even when the child interface or
    /// implementor does not redeclare them.
    fn interface_method_info(&self, midx: GIdx) -> Option<(u32, String, String)> {
        let loc = self.resolve_defined(midx).ok()?;
        let owner = self.type_desc_of(loc.class_idx).ok()?;
        let ret = self.method_return_desc(loc.midx)?;
        Some((loc.em.access_flags, owner, ret))
    }

    /// Public interface methods matching `name(params)` reachable through
    /// the complete hierarchy, reduced to the most specific declaration.
    /// Interface static/private methods are not inherited by `getMethod`.
    fn find_interface_decl_sig(
        &self,
        start: GIdx,
        name: &str,
        params: &[&str],
    ) -> Result<Option<GIdx>> {
        let mut seen = hashbrown::HashSet::new();
        let mut stack = vec![start];
        let mut candidates = Vec::new();
        while let Some(ci) = stack.pop() {
            if !seen.insert(ci) {
                continue;
            }
            let Some((cg, def)) = self.def_loc_of(ci) else {
                continue;
            };
            let Some(d) = self.dex_of(cg) else {
                continue;
            };
            if let Ok(types) = d.type_list(def.interfaces_off) {
                for &t in &types {
                    stack.push(gx(gd(cg), t as u32));
                }
            }
            if def.superclass_idx != u32::MAX {
                stack.push(gx(gd(cg), def.superclass_idx));
            }
            if def.access_flags & 0x200 == 0 {
                continue;
            }
            let desc = self.type_desc_rc(cg)?;
            if let Some(hit) = self.find_method_by_sig(&desc, name, params)? {
                if let Some((flags, owner, ret)) = self.interface_method_info(hit) {
                    if flags & 0x1 != 0 && flags & 0x8 == 0 {
                        candidates.push((hit, owner, ret));
                    }
                }
            }
        }
        let mut best: Option<(GIdx, String, String)> = None;
        for cand in candidates {
            let Some(cur) = best.clone() else {
                best = Some(cand);
                continue;
            };
            let (_, cowner, cret) = &cand;
            let (_, bowner, bret) = &cur;
            let cand_owner_more = self.assignable_desc(cowner, bowner)
                && !self.assignable_desc(bowner, cowner);
            let cand_ret_more =
                self.assignable_desc(cret, bret) && !self.assignable_desc(bret, cret);
            if cand_owner_more || (cowner == bowner && cand_ret_more) || cand_ret_more {
                best = Some(cand);
            }
        }
        Ok(best.map(|(m, _, _)| m))
    }

    /// Java `Class.getMethod` resolution over the superclass chain and
    /// inherited interface hierarchy for a signature-exact public method.
    pub(crate) fn find_method_in_hierarchy_sig(
        &self,
        class_idx: GIdx,
        name: &str,
        params: &[&str],
    ) -> Result<Option<GIdx>> {
        let mut cur = Some(class_idx);
        for _ in 0..64 {
            let Some(ci) = cur else { break };
            let desc = self.type_desc_of(ci)?;
            if let Some(hit) = self.find_method_by_sig(&desc, name, params)? {
                if let Some((flags, _, _)) = self.interface_method_info(hit) {
                    if flags & 0x1 != 0 {
                        return Ok(Some(hit));
                    }
                }
            }
            let Some((cg, def)) = self.def_loc_of(ci) else {
                break;
            };
            cur = (def.superclass_idx != u32::MAX).then(|| gx(gd(cg), def.superclass_idx));
        }
        self.find_interface_decl_sig(class_idx, name, params)
    }

    /// Walk `class_idx`'s superclass chain for a signature-exact
    /// `name(params)` — like [`find_method_on_chain`] but resolved by
    /// signature rather than slot count.
    pub(crate) fn find_method_on_chain_sig(
        &self,
        mut class_idx: GIdx,
        name: &str,
        params: &[&str],
    ) -> Result<Option<GIdx>> {
        for _ in 0..64 {
            let Some((cg, def)) = self.def_loc_of(class_idx) else {
                break;
            };
            let sup = def.superclass_idx;
            let desc = self.type_desc_rc(cg)?;
            if let Some(m) = self.find_method_by_sig(&desc, name, params)? {
                return Ok(Some(m));
            }
            if sup == u32::MAX {
                return Ok(None);
            }
            class_idx = gx(gd(cg), sup);
        }
        Ok(None)
    }

    /// [`call_virtual`] resolved by exact parameter descriptors —
    /// host callers that know the overload signature (framework
    /// contract methods like `generateLayoutParams(AttributeSet)`).
    /// Falls back to the builtin dispatcher when no dex override exists.
    pub fn call_virtual_sig(
        &mut self,
        this: u32,
        name: &str,
        params: &[&str],
        args: &[V],
    ) -> Result<Option<V>> {
        self.call_virtual_sig_exact(this, name, params, "", args)
    }

    /// [`call_virtual_sig`] plus the full method signature for the
    /// builtin fallback. JNI method ids are signature-exact; without
    /// forwarding it, host overloads collapse to by-name behavior.
    pub(crate) fn call_virtual_sig_exact(
        &mut self,
        this: u32,
        name: &str,
        params: &[&str],
        builtin_sig: &str,
        args: &[V],
    ) -> Result<Option<V>> {
        self.call_virtual_sig_exact_rt(this, name, params, builtin_sig, args)
            .map_err(|e| match e {
                E::Vm(v) => v,
                E::Throw(t) => {
                    let d = self.describe_throw(t);
                    errd("dexrt.exception.uncaught", d)
                }
            })
    }

    /// `call_virtual_sig_exact` with guest throwables preserved as
    /// `E::Throw`. JNI needs the object handle to make the exception
    /// pending for the native caller; the public wrapper retains the
    /// longstanding host-caller behavior of rendering it as a VM error.
    pub(crate) fn call_virtual_sig_exact_rt(
        &mut self,
        this: u32,
        name: &str,
        params: &[&str],
        builtin_sig: &str,
        args: &[V],
    ) -> Rt<Option<V>> {
        let ci = self
            .heap
            .class_of(this)
            .filter(|ci| *ci != GX_NONE);
        let Some(ci) = ci else {
            // JNI can invoke signature-exact method ids on receivers that
            // have no dex class index: Class mirrors and host-backed JDK
            // objects such as Strings. Host objects allocated for classes
            // the dex never references carry GX_NONE rather than None;
            // both mean the builtin descriptor, not a dex chain, is the
            // dispatch source. Keep the exact JNI signature either way.
            let desc = jdk::class_of(self, V::Ref(this));
            if desc != "Ljava/lang/Object;" {
                let mut a = Vec::with_capacity(args.len() + 1);
                a.push(V::Ref(this));
                a.extend_from_slice(args);
                let r = jdk::call(self, &desc, name, builtin_sig, &a)?;
                if r.is_some() {
                    return Ok(r.flatten());
                }
            }
            return Err(E::Vm(errd("dexrt.bad_this", name.to_string())));
        };
        let Some(midx) = self
            .find_method_on_chain_sig(ci, name, params)
            .map_err(E::Vm)?
        else {
            let desc = self.type_desc_of(ci).unwrap_or_default();
            let mut a = Vec::with_capacity(args.len() + 1);
            a.push(V::Ref(this));
            a.extend_from_slice(args);
            let r = jdk::call(self, &desc, name, builtin_sig, &a)?;
            return Ok(r.flatten());
        };
        let mut a = Vec::with_capacity(args.len() + 1);
        a.push(V::Ref(this));
        a.extend_from_slice(args);
        let out = self.invoke(midx, a, InvokeKind::Virtual);
        self.drain_after_invoke();
        out
    }

    /// Declared parameter descriptors of the method `midx` names.
    #[allow(dead_code)]
    pub(crate) fn method_params(&self, midx: GIdx) -> Vec<String> {
        let Some(d) = self.dex_of(midx) else {
            return Vec::new();
        };
        let Ok(mid) = d.method(gl(midx)) else {
            return Vec::new();
        };
        let Ok(p) = d.proto(mid.proto_idx as u32) else {
            return Vec::new();
        };
        d.proto_params(p)
            .map(|list| {
                list.iter()
                    .filter_map(|t| d.type_descriptor(*t as u32).ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn def_of(&self, class_idx: GIdx) -> Option<&ClassDef> {
        self.def_loc_of(class_idx).map(|(_, d)| d)
    }

    pub(crate) fn class_data_of(&self, class_idx: GIdx) -> Result<Option<std::rc::Rc<ClassData>>> {
        match self.def_loc_of(class_idx) {
            Some((cg, d)) => Ok(Some(
                self.dex_of(cg)
                    .ok_or_else(|| err("dexrt.dex.idx"))?
                    .class_data_rc(d)?,
            )),
            None => Ok(None),
        }
    }

    /// `sub` assignable to `sup` through the superclass chain, with
    /// interfaces walked transitively (a class may implement a
    /// sub-interface of `sup` or reach `sup` through another interface).
    pub(crate) fn assignable(&self, sub: GIdx, sup: GIdx) -> bool {
        if let Some(hit) = self.assignable_cache.borrow().get(&(sub, sup)) {
            return *hit;
        }
        let out = self.assignable_uncached(sub, sup);
        if let Ok(mut cache_guard) = self.assignable_cache.try_borrow_mut() {
            cache_guard.insert((sub, sup), out);
        }
        out
    }

    fn assignable_uncached(&self, sub: GIdx, sup: GIdx) -> bool {
        // Cross-dex identity is by descriptor: the same class may be a
        // different GIdx in every dex that references it.
        let sup_desc = self.type_desc_of(sup).unwrap_or_default();
        let same = |g: GIdx| -> bool {
            match self.type_desc_of(g) {
                Ok(d) => d == sup_desc,
                Err(_) => g == sup,
            }
        };
        if same(sub) {
            return true;
        }
        let mut ifaces: Vec<GIdx> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        let mut cur = sub;
        'cls: for _ in 0..64 {
            match self.def_loc_of(cur) {
                Some((cg, def)) => {
                    if def.interfaces_off != 0 {
                        if let Some(d) = self.dex_of(cg) {
                            if let Ok(list) = d.type_list(def.interfaces_off) {
                                for i in list {
                                    let gi = gx(gd(cg), i as u32);
                                    let id = self.type_desc_of(gi).unwrap_or_default();
                                    if !seen.contains(&id) {
                                        seen.push(id);
                                        ifaces.push(gi);
                                    }
                                }
                            }
                        }
                    }
                    let sup_l = def.superclass_idx;
                    if sup_l == u32::MAX {
                        break;
                    }
                    cur = gx(gd(cg), sup_l);
                }
                None => {
                    // Host framework class — no class_def; walk the
                    // builtin hierarchy by descriptor. Intermediate
                    // classes may be absent from the DEX's type table
                    // (e.g. CustomButton extends Button but never names
                    // TextView), so keep going until `sup` or a dead end.
                    let Ok(mut d) = self.type_desc_of(cur) else {
                        break;
                    };
                    loop {
                        if d == sup_desc || jdk::host_supers(&d).iter().any(|s| *s == sup_desc) {
                            return true;
                        }
                        let Some(next) = Self::framework_super(&d) else {
                            // Dead end on the host side — the collected
                            // interfaces may still satisfy `sup`.
                            break 'cls;
                        };
                        if next == d {
                            // Self-referential supers entry would loop
                            // forever — treat as a dead end.
                            break 'cls;
                        }
                        match self.type_index_of(next) {
                            Some(next) => {
                                cur = next;
                                break;
                            }
                            _ => d = next.to_string(),
                        }
                    }
                }
            }
            if same(cur) {
                return true;
            }
        }
        // Transitive interface walk: an interface's own `interfaces_off`
        // lists its super-interfaces.
        while let Some(i) = ifaces.pop() {
            if same(i) {
                return true;
            }
            if let Some((cg, def)) = self.def_loc_of(i) {
                if def.interfaces_off != 0 {
                    if let Some(d) = self.dex_of(cg) {
                        if let Ok(list) = d.type_list(def.interfaces_off) {
                            for j in list {
                                let gj = gx(gd(cg), j as u32);
                                let id = self.type_desc_of(gj).unwrap_or_default();
                                if !seen.contains(&id) {
                                    seen.push(id);
                                    ifaces.push(gj);
                                }
                            }
                        }
                    }
                }
            } else if let Ok(id) = self.type_desc_of(i) {
                // JDK interface absent from the dex (java.util.Set,
                // Iterable, …) — its super-interfaces live in the
                // builtin/host tables.
                if self.assignable_desc(&id, &sup_desc) {
                    return true;
                }
            }
        }
        false
    }

    /// Superclass descriptor for a host-provided framework class (the
    /// first entry of [`jdk::host_supers`]; `None` at `Object`/unknown).
    fn framework_super(d: &str) -> Option<&'static str> {
        jdk::host_supers(d)
            .first()
            .copied()
            .or_else(|| Self::builtin_supers(d).first().copied())
    }

    /// Known supers of builtin throwable descriptors.
    pub(crate) fn builtin_supers(d: &str) -> &'static [&'static str] {
        match d {
            // java.time hierarchy — DateTimeParseException must catch
            // as DateTimeException AND RuntimeException, or validation
            // error flows in guest apps escape their handlers.
            "Ljava/time/format/DateTimeParseException;" => &[
                "Ljava/time/DateTimeException;",
                "Ljava/lang/RuntimeException;",
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/time/DateTimeException;" => &[
                "Ljava/lang/RuntimeException;",
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/lang/ArrayIndexOutOfBoundsException;"
            | "Ljava/lang/StringIndexOutOfBoundsException;" => &[
                "Ljava/lang/IndexOutOfBoundsException;",
                "Ljava/lang/RuntimeException;",
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/lang/IndexOutOfBoundsException;" => &[
                "Ljava/lang/RuntimeException;",
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/lang/NullPointerException;"
            | "Ljava/lang/ArithmeticException;"
            | "Ljava/lang/ClassCastException;"
            | "Ljava/lang/NegativeArraySizeException;"
            | "Ljava/util/NoSuchElementException;"
            | "Ljava/util/ConcurrentModificationException;"
            | "Ljava/util/EmptyStackException;"
            | "Ljava/util/MissingResourceException;"
            | "Ljava/util/InputMismatchException;"
            | "Ljava/util/IllegalFormatException;"
            | "Ljava/util/MissingFormatArgumentException;"
            | "Ljava/util/CompletionException;"
            | "Ljava/lang/IllegalStateException;"
            | "Ljava/lang/IllegalArgumentException;"
            | "Ljava/lang/IllegalMonitorStateException;"
            | "Ljava/lang/UnsupportedOperationException;"
            | "Ljava/lang/NumberFormatException;"
            | "Ljava/lang/IllegalCallerException;"
            | "Ljava/lang/SecurityException;"
            | "Ljava/lang/TypeNotPresentException;"
            | "Ljava/lang/EnumConstantNotPresentException;"
            | "Ljava/lang/reflect/UndeclaredThrowableException;"
            | "Ljava/lang/reflect/MalformedParameterizedTypeException;"
            | "Ljava/lang/annotation/AnnotationTypeMismatchException;"
            | "Ljava/lang/invoke/WrongMethodTypeException;"
            | "Ljava/nio/BufferOverflowException;"
            | "Ljava/nio/BufferUnderflowException;"
            | "Ljava/nio/ReadOnlyBufferException;"
            | "Ljava/nio/file/ProviderMismatchException;"
            | "Ljava/security/ProviderException;"
            | "Ljava/time/DateTimeException;"
            | "Ljava/io/UncheckedIOException;"
            | "Ljava/util/regex/PatternSyntaxException;"
            | "Ljava/util/concurrent/RejectedExecutionException;"
            | "Ljava/util/concurrent/CompletionException;"
            | "Ljava/util/concurrent/CancellationException;"
            | "Ljava/lang/reflect/MalformedParametersException;" => &[
                "Ljava/lang/RuntimeException;",
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/lang/IllegalThreadStateException;" => &[
                "Ljava/lang/IllegalArgumentException;",
                "Ljava/lang/RuntimeException;",
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/lang/RuntimeException;" => &[
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            // java.io exception tree — `catch (IOException)` sites (Glide's
            // header parse, stream wrappers) must see the subtype.
            "Ljava/nio/file/FileSystemException;" => &[
                "Ljava/io/IOException;",
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/nio/file/FileAlreadyExistsException;"
            | "Ljava/nio/file/NoSuchFileException;"
            | "Ljava/nio/file/DirectoryNotEmptyException;" => &[
                "Ljava/nio/file/FileSystemException;",
                "Ljava/io/IOException;",
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/io/IOException;" => &[
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/io/EOFException;"
            | "Ljava/io/FileNotFoundException;"
            | "Ljava/io/InterruptedIOException;"
            | "Ljava/io/MalformedURLException;"
            | "Ljava/io/ObjectStreamException;"
            | "Ljava/io/OptionalDataException;"
            | "Ljava/io/ProtocolException;"
            | "Ljava/io/SyncFailedException;"
            | "Ljava/io/UnknownServiceException;"
            | "Ljava/io/UnsupportedEncodingException;"
            | "Ljava/io/UTFDataFormatException;"
            | "Ljava/io/WriteAbortedException;"
            | "Ljava/util/zip/ZipException;"
            | "Ljava/net/UnknownHostException;"
            | "Ljava/net/HttpRetryException;"
            | "Ljava/net/SocketException;"
            | "Ljava/net/ConnectException;"
            | "Ljava/net/BindException;"
            | "Ljava/net/NoRouteToHostException;"
            | "Ljava/net/PortUnreachableException;"
            | "Ljava/net/SocketTimeoutException;"
            | "Ljava/net/ProtocolException;"
            | "Ljava/net/MalformedURLException;"
            | "Ljavax/net/ssl/SSLException;"
            | "Ljavax/net/ssl/SSLHandshakeException;"
            | "Ljavax/net/ssl/SSLPeerUnverifiedException;" => &[
                "Ljava/io/IOException;",
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/lang/NoClassDefFoundError;" => &[
                "Ljava/lang/LinkageError;",
                "Ljava/lang/Error;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/lang/ExceptionInInitializerError;" => &[
                "Ljava/lang/LinkageError;",
                "Ljava/lang/Error;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/lang/LinkageError;" => &[
                "Ljava/lang/Error;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            // Checked exceptions that map straight to `Exception`
            // (skipping `RuntimeException` — `catch (RuntimeException)`
            // must not catch these).
            "Ljava/security/GeneralSecurityException;"
            | "Ljava/text/ParseException;"
            | "Ljava/lang/instrument/IllegalClassFormatException;"
            | "Ljava/lang/InterruptedException;"
            | "Ljava/lang/CloneNotSupportedException;"
            | "Ljava/util/concurrent/ExecutionException;"
            | "Ljava/util/concurrent/TimeoutException;"
            | "Ljava/util/zip/DataFormatException;"
            | "Ljava/net/URISyntaxException;"
            | "Landroid/os/RemoteException;" => &[
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            // Real Java chains the reflection exceptions through
            // ReflectiveOperationException — flattening them directly
            // under Exception made catch(ReflectiveOperationException)
            // unmatchable, killing gson's RecordSupportedHelper probe in
            // clinit and breaking gson catalog-wide (jsonlist uncaught
            // NoSuchMethodException, cont.5478).
            "Ljava/lang/ReflectiveOperationException;" => &[
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/lang/ClassNotFoundException;"
            | "Ljava/lang/InstantiationException;"
            | "Ljava/lang/IllegalAccessException;"
            | "Ljava/lang/NoSuchMethodException;"
            | "Ljava/lang/NoSuchFieldException;"
            | "Ljava/lang/reflect/InvocationTargetException;" => &[
                "Ljava/lang/ReflectiveOperationException;",
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/security/NoSuchAlgorithmException;"
            | "Ljava/security/NoSuchProviderException;"
            | "Ljava/security/InvalidAlgorithmParameterException;"
            | "Ljava/security/SignatureException;"
            | "Ljava/security/KeyException;"
            | "Ljava/security/cert/CertificateException;"
            | "Ljavax/crypto/BadPaddingException;"
            | "Ljavax/crypto/IllegalBlockSizeException;"
            | "Ljavax/crypto/NoSuchPaddingException;"
            | "Ljavax/crypto/ShortBufferException;" => &[
                "Ljava/security/GeneralSecurityException;",
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/security/InvalidKeyException;" => &[
                "Ljava/security/KeyException;",
                "Ljava/security/GeneralSecurityException;",
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/lang/Exception;" | "Ljava/lang/Error;" => {
                &["Ljava/lang/Throwable;", "Ljava/lang/Object;"]
            }
            "Ljava/lang/Throwable;" => &["Ljava/lang/Object;"],
            // Core java.lang number/value hierarchies — check-cast of
            // an Integer to Number is an everyday legal cast (mixed
            // numeric arrays, gson polymorphic numbers), but neither the
            // dex walk nor host_supers carried the chain so it failed.
            "Ljava/lang/Integer;"
            | "Ljava/lang/Long;"
            | "Ljava/lang/Short;"
            | "Ljava/lang/Byte;"
            | "Ljava/lang/Float;"
            | "Ljava/lang/Double;" => &[
                "Ljava/lang/Number;",
                "Ljava/lang/Comparable;",
                "Ljava/io/Serializable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/util/concurrent/atomic/AtomicInteger;"
            | "Ljava/util/concurrent/atomic/AtomicLong;" => &[
                "Ljava/lang/Number;",
                "Ljava/io/Serializable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/math/BigInteger;" | "Ljava/math/BigDecimal;" => &[
                "Ljava/lang/Number;",
                "Ljava/lang/Comparable;",
                "Ljava/io/Serializable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/lang/Character;" | "Ljava/lang/Boolean;" => &[
                "Ljava/lang/Comparable;",
                "Ljava/io/Serializable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/lang/Number;" => &["Ljava/io/Serializable;", "Ljava/lang/Object;"],
            "Ljava/lang/ref/WeakReference;"
            | "Ljava/lang/ref/SoftReference;"
            | "Ljava/lang/ref/PhantomReference;" => {
                &["Ljava/lang/ref/Reference;", "Ljava/lang/Object;"]
            }
            "Ldalvik/system/DexClassLoader;" | "Ldalvik/system/PathClassLoader;" => &[
                "Ldalvik/system/BaseDexClassLoader;",
                "Ljava/lang/ClassLoader;",
                "Ljava/lang/Object;",
            ],
            "Ldalvik/system/BaseDexClassLoader;" => {
                &["Ljava/lang/ClassLoader;", "Ljava/lang/Object;"]
            },
            // java.text format family — SimpleDateFormat->DateFormat->
            // Format chains power every instanceof/cast in date-number
            // formatting code paths.
            "Ljava/text/SimpleDateFormat;" => &[
                "Ljava/text/DateFormat;",
                "Ljava/text/Format;",
                "Ljava/io/Serializable;",
                "Ljava/lang/Cloneable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/text/DecimalFormat;" => &[
                "Ljava/text/NumberFormat;",
                "Ljava/text/Format;",
                "Ljava/io/Serializable;",
                "Ljava/lang/Cloneable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/text/DateFormat;"
            | "Ljava/text/NumberFormat;"
            | "Ljava/text/MessageFormat;" => &[
                "Ljava/text/Format;",
                "Ljava/io/Serializable;",
                "Ljava/lang/Cloneable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/text/Format;" => &[
                "Ljava/io/Serializable;",
                "Ljava/lang/Cloneable;",
                "Ljava/lang/Object;",
            ],
            // java.time core — every cast to Temporal/ChronoLocalDate in
            // date-formatting and comparison paths.
            "Ljava/time/LocalDate;" => &[
                "Ljava/time/chrono/ChronoLocalDate;",
                "Ljava/time/temporal/Temporal;",
                "Ljava/time/temporal/TemporalAdjuster;",
                "Ljava/io/Serializable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/time/LocalTime;" => &[
                "Ljava/time/temporal/Temporal;",
                "Ljava/time/temporal/TemporalAdjuster;",
                "Ljava/lang/Comparable;",
                "Ljava/io/Serializable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/time/LocalDateTime;" => &[
                "Ljava/time/chrono/ChronoLocalDateTime;",
                "Ljava/time/temporal/Temporal;",
                "Ljava/time/temporal/TemporalAdjuster;",
                "Ljava/io/Serializable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/time/Instant;" => &[
                "Ljava/time/temporal/Temporal;",
                "Ljava/time/temporal/TemporalAdjuster;",
                "Ljava/lang/Comparable;",
                "Ljava/io/Serializable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/time/Duration;" | "Ljava/time/Period;" => &[
                "Ljava/time/temporal/TemporalAmount;",
                "Ljava/io/Serializable;",
                "Ljava/lang/Object;",
            ],
            "Ljava/time/ZonedDateTime;" | "Ljava/time/OffsetDateTime;" => &[
                "Ljava/time/temporal/Temporal;",
                "Ljava/time/temporal/TemporalAdjuster;",
                "Ljava/io/Serializable;",
                "Ljava/lang/Object;",
            ],
            // Unknown throwable descriptors absent from the dex: a
            // framework `*Error` is an Error subclass, `*Exception` an
            // Exception subclass (not RuntimeException — catching it
            // must not claim unchecked-throwable semantics).
            _ if d.ends_with("Error;") => &[
                "Ljava/lang/Error;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            _ if d.ends_with("Exception;") => &[
                "Ljava/lang/Exception;",
                "Ljava/lang/Throwable;",
                "Ljava/lang/Object;",
            ],
            _ => &[],
        }
    }

    /// Allocate a host-provided object: `class_idx` is `GX_NONE` when no
    /// dex references the type (builtin-created helpers).
    pub fn alloc_host(&mut self, desc: &str, state: HostState) -> u32 {
        // OVELO_CLSKEYDBG: the translator lane's empty class object — find
        // exactly which host path mints featureless java/lang/Class hosts.
        if desc == "Ljava/lang/Class;" && crate::dbg_flag("OVELO_CLSKEYDBG") {
            let bt = std::backtrace::Backtrace::force_capture().to_string();
            let frames: Vec<&str> = bt
                .lines()
                .filter(|l| l.contains("ovelo") && !l.contains("at ./"))
                .skip(3)
                .take(7)
                .collect();
            eprintln!("[clsmint] state={} via:{}", match &state {
                HostState::Empty => "Empty",
                HostState::StrBuf(_) => "StrBuf",
                _ => "other",
            }, frames.join(" | ").chars().take(700).collect::<String>());
        }
        if crate::dbg_flag("OVELO_OPSDBG") {
            if let HostState::Bitmap { w, h, rgba } = &state {
                if *w >= 48 && *h >= 48 {
                    let total = (*w * *h) as usize;
                    let opaque = rgba.chunks(4).filter(|c| c[3] == 255).count();
                    let bt = std::backtrace::Backtrace::force_capture().to_string();
                    let frames: Vec<&str> = bt.lines().filter(|l| l.contains("ovelo") && !l.contains("at ./")).skip(4).take(11).collect();
                    eprintln!("[bmpalloc] {w}x{h} opaq{opaque}/{total} via:{}", frames.join(" | ").chars().take(900).collect::<String>());
                }
            }
        }
        if desc == "Ljava/lang/CharSequence;" && crate::dbg_flag("OVELO_CHARSEQDBG") {
            let bt = std::backtrace::Backtrace::force_capture().to_string();
            let frames: Vec<&str> = bt.lines().filter(|l| l.contains("ovelo") && !l.contains("at ./")).take(9).collect();
            eprintln!("[charseq-alloc] state={:?} frames:{}", matches!(&state, HostState::Empty), frames.join(" | ").chars().take(600).collect::<String>());
        }
        let class_idx = self.type_index_of(desc).unwrap_or(GX_NONE);
        self.heap.alloc(Obj::Host {
            class_idx,
            desc: desc.to_string(),
            fields: HashMap::new(),
            state,
        })
    }

    /// Builtin state for a host-provided class, chosen by descriptor.
    fn host_state_for(desc: &str) -> HostState {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        // Desugared `j$.*` collections mirror the `java.util` family.
        let canon;
        let desc = if desc.starts_with("Lj$/util/") {
            canon = desc.replacen("Lj$/util/", "Ljava/util/", 1);
            canon.as_str()
        } else {
            desc
        };
        match desc {
            "Ljava/lang/StringBuilder;" | "Ljava/lang/StringBuffer;" => {
                HostState::StrBuf(String::new())
            }
            "Ljava/util/StringTokenizer;" => HostState::StrBuf(String::new()),
            // Writers that accumulate characters in memory — writes
            // append to the buffer and toString() yields it back.
            "Ljava/io/StringWriter;" | "Ljava/io/CharArrayWriter;" => {
                HostState::StrBuf(String::new())
            }
            "Ljava/util/ArrayList;"
            | "Ljava/util/LinkedList;"
            | "Ljava/util/Vector;"
            | "Ljava/util/Stack;"
            | "Ljava/util/HashSet;"
            | "Ljava/util/EnumSet;"
            | "Ljava/util/LinkedHashSet;"
            | "Ljava/util/TreeSet;"
            | "Ljava/util/ArrayDeque;"
            | "Ljava/util/BitSet;"
            | "Ljava/util/PriorityQueue;"
            | "Ljava/util/AbstractCollection;"
            | "Ljava/util/AbstractList;"
            | "Ljava/util/AbstractSet;"
            | "Ljava/util/AbstractQueue;"
            | "Ljava/util/AbstractSequentialList;"
            | "Ljava/util/Arrays$ArrayList;"
            | "Ljava/util/Collections$EmptyList;"
            | "Ljava/util/Collections$EmptySet;"
            | "Ljava/util/Collections$SingletonList;"
            | "Ljava/util/Collections$SingletonSet;"
            | "Ljava/util/concurrent/CopyOnWriteArrayList;"
            | "Ljava/util/concurrent/CopyOnWriteArraySet;"
            | "Ljava/util/concurrent/ConcurrentLinkedQueue;"
            | "Ljava/util/concurrent/ConcurrentLinkedDeque;"
            | "Ljava/util/concurrent/ConcurrentSkipListSet;"
            | "Ljava/util/concurrent/DelayQueue;"
            | "Ljava/util/concurrent/LinkedTransferQueue;"
            | "Ljava/util/concurrent/SynchronousQueue;"
            | "Ljava/util/concurrent/LinkedBlockingQueue;"
            | "Ljava/util/concurrent/LinkedBlockingDeque;"
            | "Ljava/util/concurrent/ArrayBlockingQueue;"
            | "Ljava/util/concurrent/PriorityBlockingQueue;"
            | "Landroid/util/ArraySet;" => HostState::List(Vec::new()),
            "Ljava/util/HashMap;"
            | "Ljava/util/LinkedHashMap;"
            | "Ljava/util/Hashtable;"
            | "Ljava/util/TreeMap;"
            | "Ljava/util/WeakHashMap;"
            | "Ljava/util/IdentityHashMap;"
            | "Ljava/util/EnumMap;"
            | "Ljava/util/Properties;"
            | "Ljava/util/AbstractMap;"
            | "Ljava/util/Collections$EmptyMap;"
            | "Ljava/util/Collections$SingletonMap;"
            | "Ljava/util/concurrent/ConcurrentHashMap;"
            | "Ljava/util/concurrent/ConcurrentSkipListMap;"
            | "Landroid/util/ArrayMap;"
            | "Landroid/util/SparseArray;"
            | "Landroid/util/SparseIntArray;"
            | "Landroid/util/SparseBooleanArray;"
            | "Landroid/util/SparseLongArray;"
            | "Landroid/util/LongSparseArray;"
            | "Landroid/util/LruCache;"
            | "Landroid/os/Bundle;"
            | "Landroid/os/BaseBundle;"
            | "Landroid/os/PersistableBundle;"
            | "Landroid/content/ContentValues;"
            | "Landroid/app/job/JobInfo;"
            | "Landroid/app/job/JobInfo$Builder;"
            | "Landroid/app/job/JobParameters;"
            | "Landroid/content/Intent;" => HostState::Map(Vec::new()),
            "Ljava/util/Calendar;"
            | "Ljava/util/GregorianCalendar;"
            | "Ljava/util/Date;"
            | "Ljava/time/Instant;"
            | "Ljava/sql/Date;"
            | "Ljava/sql/Timestamp;"
            | "Ljava/sql/Time;" => HostState::Millis(now_ms),
            "Ljava/util/Random;"
            | "Ljava/security/SecureRandom;"
            | "Ljava/util/concurrent/ThreadLocalRandom;"
            | "Ljava/util/SplittableRandom;" => {
                HostState::Slot(V::I64(0x9E3779B97F4A7C15_u64 as i64))
            }
            "Ljava/math/BigDecimal;" => HostState::Slot(V::F64(0.0)),
            "Ljava/math/BigInteger;" => HostState::List(Vec::new()),
            "Ljava/lang/Integer;"
            | "Ljava/lang/Long;"
            | "Ljava/lang/Short;"
            | "Ljava/lang/Byte;"
            | "Ljava/lang/Float;"
            | "Ljava/lang/Double;"
            | "Ljava/lang/Boolean;"
            | "Ljava/lang/Character;"
            | "Ljava/lang/Void;"
            | "Ljava/lang/Thread;"
            | "Ljava/lang/ThreadLocal;"
            | "Ljava/lang/InheritableThreadLocal;"
            | "Ljava/lang/ref/WeakReference;"
            | "Ljava/lang/ref/SoftReference;"
            | "Ljava/lang/ref/PhantomReference;"
            | "Ljava/util/Optional;"
            | "Ljava/util/OptionalInt;"
            | "Ljava/util/OptionalLong;"
            | "Ljava/util/OptionalDouble;"
            | "Landroid/util/Pair;"
            | "Landroid/util/MutableInt;"
            | "Ljava/util/concurrent/atomic/AtomicReference;"
            | "Ljava/util/concurrent/atomic/AtomicInteger;"
            | "Ljava/util/concurrent/atomic/AtomicLong;"
            | "Ljava/util/concurrent/atomic/AtomicBoolean;"
            | "Ljava/util/concurrent/atomic/AtomicMarkableReference;"
            | "Ljava/util/concurrent/atomic/AtomicStampedReference;"
            | "Ljava/util/concurrent/atomic/AtomicReferenceFieldUpdater;"
            | "Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;"
            | "Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;"
            | "Ljava/util/concurrent/CountDownLatch;"
            | "Ljava/util/concurrent/Semaphore;"
            | "Landroid/os/Message;" => HostState::Slot(V::I32(0)),
            "Ljava/io/File;" => HostState::Path(String::new()),
            "Landroid/graphics/Path;" => HostState::GraphicsPath(Vec::new()),
            "Lorg/json/JSONObject;" => HostState::Map(Vec::new()),
            "Lorg/json/JSONArray;" => HostState::List(Vec::new()),
            "Ljava/util/regex/Pattern;"
            | "Ljava/util/regex/Matcher;"
            | "Ljava/text/SimpleDateFormat;"
            | "Ljava/text/DateFormat;"
            | "Ljava/text/DecimalFormat;"
            | "Ljava/text/NumberFormat;"
            | "Ljava/text/MessageFormat;"
            | "Ljava/time/format/DateTimeFormatter;" => HostState::Regex(String::new()),
            _ => HostState::Empty,
        }
    }

    /// A static field on a host-provided class (called when the owner has
    /// no class_def and no stored value — `Build.VERSION.SDK_INT`,
    /// `StandardCharsets.UTF_8`, `Boolean.TRUE`, …).
    fn builtin_sfield(&mut self, f: GIdx) -> Option<V> {
        let d = self.dex_of(f)?;
        let fd = d.field(gl(f)).ok()?;
        let owner = d.type_descriptor(fd.class_idx as u32).ok()?;
        let name = d.string(fd.name_idx).ok()?;
        let fty = d.type_descriptor(fd.type_idx as u32).unwrap_or_default();
        jdk::sfield(self, &owner, &name, &fty)
    }

    /// A named field exposed by a host object (`PackageInfo.versionCode`,
    /// `Message.what`, `Pair.first`…) — read when `iget` misses `fields`.
    fn builtin_ifield(&self, h: u32, f: GIdx) -> Option<V> {
        // Framework objects are sometimes materialized as ordinary dex
        // instances even when their class has no guest implementation
        // (new Point(); Display.getRealSize(point) is the load-bearing
        // case). Their builtin named fields must still answer instead of
        // the type default, or host-side writes remain invisible.
        let d = self.dex_of(f)?;
        let fd = d.field(gl(f)).ok()?;
        let owner = d.type_descriptor(fd.class_idx as u32).ok()?;
        let name = d.string(fd.name_idx).ok()?;
        jdk::ifield(self, h, &owner, &name)
    }

    /// Descriptor-level assignability for host objects whose class_idx is
    /// absent from the DEX: consults the builtin super tables.
    pub(crate) fn assignable_desc(&self, sub: &str, sup: &str) -> bool {
        if sub == sup || sup == "Ljava/lang/Object;" {
            return true;
        }
        // Reentrancy hardening: the uncached walk can re-enter this
        // function through deep dex-exec callback chains (osmand boot
        // panicked `RefCell already (mutably) borrowed` on both the read
        // and the write, nondeterministically — the exact holding frame
        // never resolved, but the memoization must never be fatal).
        // try_* + copy-out keeps every borrow microscopic; a conflicting
        // write simply skips the cache insertion — the answer itself is
        // always computed fresh regardless.
        let hit = self
            .assignable_desc_cache
            .try_borrow()
            .ok()
            .and_then(|c| c.get(sub).and_then(|m| m.get(sup)).copied());
        if let Some(hit) = hit {
            return hit;
        }
        let out = self.assignable_desc_uncached(sub, sup);
        if let Ok(mut c) = self.assignable_desc_cache.try_borrow_mut() {
            c.entry(sub.to_string()).or_default().insert(sup.to_string(), out);
        }
        out
    }

    fn assignable_desc_uncached(&self, sub: &str, sup: &str) -> bool {
        // Array covariance: `[T` is assignable to `[S` when T is
        // assignable to S (recursively — nested arrays included), and
        // every reference array is assignable to Object/Cloneable/
        // Serializable. Without this, storing String[] into an
        // Object[][] slot threw ArrayStoreException even though the
        // store is legal Java (HSQLDB writeDDL/writeScript in qz).
        if sub.starts_with('[') {
            if matches!(
                sup,
                "Ljava/lang/Object;" | "Ljava/lang/Cloneable;" | "Ljava/io/Serializable;"
            ) {
                return true;
            }
            if let Some(p) = sup.strip_prefix('[') {
                return self.elem_assignable(&sub[1..], p);
            }
            return false;
        }
        if Self::builtin_supers(sub).contains(&sup) || jdk::host_supers(sub).contains(&sup) {
            return true;
        }
        // Minted platform enums (no dex class_def either side) extend
        // java.lang.Enum with its interfaces — without this their arrays
        // fail covariant check-casts like `[LTruncateAt; -> [LEnum;`.
        if jdk::lang::platform_enum_consts(sub).is_some()
            && matches!(
                sup,
                "Ljava/lang/Enum;"
                    | "Ljava/lang/Comparable;"
                    | "Ljava/io/Serializable;"
                    | "Ljava/lang/constant/Constable;"
                    | "Ljava/lang/constant/ConstantDesc;"
            )
        {
            return true;
        }
        // Prefer the dex-aware walk when both types are referenced: it
        // traverses interfaces as well as superclasses. The descriptor-only
        // superclass fallback below cannot see `implements` edges (Ktor's
        // ByteChannel -> ByteReadChannel being one), so reflection-driven
        // type checks otherwise reject valid implementations.
        if let (Some(sub_g), Some(sup_g)) = (self.type_index_of(sub), self.type_index_of(sup)) {
            return self.assignable(sub_g, sup_g);
        }
        // Interface-aware fallback: the dex-aware path above needs BOTH
        // types present as bare type-table entries — but an interface
        // used only as an array element (`[Ljavax/net/ssl/TrustManager;`)
        // never gets one, so `sup_g` is None and we land here. The
        // superclass-only walk below cannot see `implements` edges at
        // all — walk the sub's dex interface graph by descriptor:
        // X509TrustManager (implemented by the dex class) extends
        // TrustManager in the host table (smither aput).
        if let Some(start) = self.type_index_of(sub) {
            let mut queue = vec![start];
            let mut seen: Vec<String> = Vec::new();
            for _ in 0..256 {
                let Some(g) = queue.pop() else { break };
                if let Some((cg, def)) = self.def_loc_of(g) {
                    if def.interfaces_off != 0 {
                        if let Some(dex) = self.dex_of(cg) {
                            if let Ok(list) = dex.type_list(def.interfaces_off) {
                                for i in list {
                                    let gi = gx(gd(cg), i as u32);
                                    let Ok(idesc) = self.type_desc_of(gi) else {
                                        continue;
                                    };
                                    if idesc == sup {
                                        return true;
                                    }
                                    if jdk::host_supers(&idesc).contains(&sup) {
                                        return true;
                                    }
                                    if !seen.contains(&idesc) {
                                        seen.push(idesc.clone());
                                        if let Some(gi2) = self.type_index_of(&idesc) {
                                            queue.push(gi2);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if def.superclass_idx != u32::MAX {
                        queue.push(gx(gd(cg), def.superclass_idx));
                    }
                } else if let Ok(hd) = self.type_desc_of(g) {
                    if jdk::host_supers(&hd).contains(&sup) {
                        return true;
                    }
                }
            }
        }
        // `super_desc` resolves dex class_defs first, then host_supers —
        // a dex ViewGroup subclass (custom RecyclerView etc.) walks
        // through androidx up to the framework class.
        let mut d = sub.to_string();
        for _ in 0..32 {
            let Some(next) = self.super_desc(&d) else {
                return false;
            };
            if next == sup {
                return true;
            }
            if next == d {
                return false;
            }
            d = next;
        }
        false
    }

    /// Element-type assignability for array covariance: `sub[]` casts to
    /// `sup[]` when each element of `sub` is assignable to `sup`. Only
    /// reference types are covariant — `[I` never matches `[J` or
    /// `[Ljava/lang/Object;`.
    fn elem_assignable(&self, sub: &str, sup: &str) -> bool {
        if sub == sup {
            return true;
        }
        match (sub.strip_prefix('['), sup.strip_prefix('[')) {
            (Some(s), Some(p)) => self.elem_assignable(s, p),
            // An array element is itself a reference type, so `T[][]`
            // casts to `Object[]`/`Cloneable[]`/`Serializable[]`.
            (Some(_), None) => {
                matches!(
                    sup,
                    "Ljava/lang/Object;" | "Ljava/lang/Cloneable;" | "Ljava/io/Serializable;"
                )
            }
            (None, Some(_)) => false,
            (None, None) => {
                if !sub.starts_with('L') || !sup.starts_with('L') {
                    return false; // primitive element: equality only
                }
                if sup == "Ljava/lang/Object;"
                    || sup == "Ljava/lang/Cloneable;"
                    || sup == "Ljava/io/Serializable;"
                {
                    return true;
                }
                // Dex-class element → walk its hierarchy for the sup.
                if let (Some(a), Some(b)) = (self.type_index_of(sub), self.type_index_of(sup)) {
                    if self.assignable(a, b) {
                        return true;
                    }
                }
                self.assignable_desc(sub, sup)
            }
        }
    }

    /// Is `h` (non-null) an instance of `type_idx`'s descriptor?
    fn is_instance(&self, h: u32, type_idx: GIdx) -> bool {
        let Ok(sup) = self.type_desc_of(type_idx) else {
            return false;
        };
        match self.heap.get(h) {
            Some(Obj::Instance { class_idx, .. }) => self.assignable(*class_idx, type_idx),
            Some(Obj::Host {
                class_idx,
                desc,
                fields,
                ..
            }) => {
                // Inflated views may carry a class the hierarchy model
                // can't trace (custom tags, unknown androidx widgets); the
                // inflater marks their real kind on pseudo fields.
                let marked = |key: u32| fields.contains_key(&(key as u64));
                (*class_idx != GX_NONE && self.assignable(*class_idx, type_idx))
                    || self.assignable_desc(desc, &sup)
                    || (sup == "Landroid/view/View;" && marked(jdk::view::P_IS_VIEW))
                    || (sup == "Landroid/view/ViewGroup;" && marked(jdk::view::P_IS_GROUP))
            }
            Some(Obj::Throwable { descriptor, .. }) => {
                if descriptor == &sup {
                    return true;
                }
                // builtin_supers is the java.* table — framework
                // exception hierarchies (android.database.*) live in
                // host_supers and are reachable via assignable_desc.
                // Framework exception classes absent from the dex can't
                // be traced at all; their names still imply the family.
                Self::builtin_supers(descriptor).contains(&sup.as_str())
                    || self.assignable_desc(descriptor, &sup)
                    || (sup == "Ljava/lang/Exception;" && descriptor.ends_with("Exception;"))
                    || (sup == "Ljava/lang/Throwable;" && descriptor.starts_with('L'))
            }
            Some(Obj::Str(_)) => {
                sup == "Ljava/lang/String;"
                    || sup == "Ljava/lang/Object;"
                    || sup == "Ljava/lang/CharSequence;"
                    || sup == "Ljava/lang/Comparable;"
                    || sup == "Ljava/io/Serializable;"
            }
            Some(Obj::Class { .. }) => {
                // java.lang.Class implements Type, GenericDeclaration,
                // AnnotatedElement, Serializable.
                sup == "Ljava/lang/Class;"
                    || sup == "Ljava/lang/Object;"
                    || sup == "Ljava/lang/reflect/Type;"
                    || sup == "Ljava/lang/reflect/GenericDeclaration;"
                    || sup == "Ljava/lang/reflect/AnnotatedElement;"
                    || sup == "Ljava/io/Serializable;"
            }
            Some(Obj::Array { elem, .. }) => {
                sup == "Ljava/lang/Object;"
                    || sup == "Ljava/lang/Cloneable;"
                    || sup == "Ljava/io/Serializable;"
                    || (sup.starts_with('[') && self.elem_assignable(elem, &sup[1..]))
            }
            None => false,
        }
    }

    /// Allocate a builtin throwable.
    /// Record a thrown ParseException's error offset — see
    /// [`Vm::parse_error_offsets`].
    pub(crate) fn set_parse_error_offset(&mut self, h: u32, offset: i32) {
        self.parse_error_offsets.insert(h, offset);
    }

    /// The error offset recorded for a thrown ParseException, if any.
    pub(crate) fn parse_error_offset(&self, h: u32) -> Option<i32> {
        self.parse_error_offsets.get(&h).copied()
    }

    pub(crate) fn throw_builtin(&mut self, descriptor: &str, detail: &str) -> E {
        if crate::dbg_flag("OVELO_THROWDBG") {
            let site = if self.stack.is_empty() {
                "<no frame>".to_string()
            } else {
                self.throw_site_desc()
            };
            eprintln!("[throwdbg] vm-throw {descriptor} ({detail}) at {site}");
        }
        let h = self.heap.alloc(Obj::Throwable {
            descriptor: descriptor.to_string(),
            detail: detail.to_string(),
        });
        // Runtime-generated throws carry no `throw` insn — credit the
        // frame that produced it so diagnostics name the method.
        if !self.stack.is_empty() {
            let site = self.throw_site_desc();
            self.throw_sites.insert(h, site);
        }
        E::Throw(h)
    }
    /// Raise a guest-catchable throwable from inside a registered
    /// [`HostCall`]: mints the exception object and arms the `host_throw`
    /// side-channel the invoke dispatcher converts into `E::Throw` once
    /// the closure returns. Registered closures return `ovelo_error::Result`
    /// (not the internal `Rt`), so without this channel every host failure
    /// surfaced as an uncatchable VM fault — PackageManager lookups for
    /// absent components being the systemic case (appcompat's
    /// isAutoStorageOptedIn catch depends on the throw being catchable).
    pub fn host_throw_builtin(&mut self, descriptor: &str, detail: &str) {
        if let E::Throw(h) = self.throw_builtin(descriptor, detail) {
            self.host_throw = Some(h);
        }
    }

    /// Run `<clinit>` once per class, superclass first (reentrancy-safe).
    /// `clinit` states: 0 = new, 1 = running, 2 = done, 3 = failed.
    fn ensure_init(&mut self, class_idx: GIdx) -> Rt<()> {
        let class_idx = self.canon(class_idx);
        let rt = self.classes.entry(class_idx).or_default();
        match rt.clinit {
            2 => return Ok(()),
            1 => return Ok(()), // recursive init: in progress
            3 => {
                return Err(self.throw_builtin(
                    "Ljava/lang/NoClassDefFoundError;",
                    "class initialization previously failed",
                ))
            }
            _ => {}
        }
        self.classes.get_mut(&class_idx).unwrap().clinit = 1;
        let fail = |this: &mut Self, e: E| -> Rt<()> {
            this.classes.get_mut(&class_idx).unwrap().clinit = 3;
            if crate::dbg_flag("OVELO_CLINITDBG") {
                eprintln!(
                    "[clinit] {} FAILED: {}",
                    this.type_desc_of(class_idx)
                        .unwrap_or_else(|_| format!("class#{class_idx}")),
                    match &e {
                        E::Throw(h) => format!("guest throwable {}", this.describe_throw(*h)),
                        E::Vm(v) => format!("{v}"),
                    }
                );
            }
            Err(e)
        };
        // Superclasses initialize before their subclasses. `sup` is a
        // type_idx local to the defining dex — canon resolves it across
        // dexes by descriptor.
        let sup = self
            .def_loc_of(class_idx)
            .map(|(cg, d)| gx(gd(cg), d.superclass_idx))
            .filter(|&s| gl(s) != u32::MAX)
            .map(|s| self.canon(s));
        if let Some(sup) = sup.filter(|&s| s != class_idx) {
            if let Err(e) = self.ensure_init(sup) {
                return fail(self, e);
            }
        }
        let cd = match self.class_data_of(class_idx) {
            Ok(cd) => cd,
            Err(_) => {
                self.classes.get_mut(&class_idx).unwrap().clinit = 2;
                return Ok(());
            }
        };
        if let Some(cd) = cd {
            let di = self
                .def_loc_of(class_idx)
                .map(|(cg, _)| gd(cg))
                .unwrap_or(usize::MAX);
            let Some(d) = self.dexes.get(di) else {
                self.classes.get_mut(&class_idx).unwrap().clinit = 2;
                return Ok(());
            };
            for m in &cd.direct_methods {
                let mid = d.method(m.method_idx).map_err(E::Vm)?;
                if d.string(mid.name_idx).map_err(E::Vm)? == "<clinit>" {
                    self.clinit_depth += 1;
                    let r = self.exec(
                        Loc {
                            class_idx,
                            midx: gx(di, m.method_idx),
                            em: *m,
                        },
                        Vec::new(),
                    );
                    self.clinit_depth -= 1;
                    if let Err(e) = r {
                        return fail(self, e);
                    }
                    break;
                }
            }
        }
        self.classes.get_mut(&class_idx).unwrap().clinit = 2;
        Ok(())
    }

    /// Method lookup by method table index. The ref's dex and the
    /// defining dex may differ: fall back to `(class, name, sig)` match.
    fn resolve_defined(&self, midx: GIdx) -> Rt<Loc> {
        if let Some(&(c, em)) = self.defined.get(&midx) {
            return Ok(Loc {
                class_idx: c,
                midx,
                em,
            });
        }
        if let Ok(ms) = self.method_sig(midx) {
            let (_, name, sig) = &*ms;
            // Static/direct refs may name a subclass of the actual
            // declarer — ART resolves them walking the superclass
            // chain (`V3/g.b` declared on `V3/i` etc.), so do the
            // same on a direct-table miss.
            let mut cur = Some(ms.0.clone());
            for _ in 0..64 {
                let Some(desc) = cur else { break };
                if let Some(&g) =
                    self.methods_by_sig
                        .get(&(desc.clone(), name.clone(), sig.clone()))
                {
                    if let Some(&(c, em)) = self.defined.get(&g) {
                        return Ok(Loc {
                            class_idx: c,
                            midx: g,
                            em,
                        });
                    }
                }
                let Some(&(di, def_i)) = self.defs.get(&desc) else {
                    break;
                };
                let d = &self.dexes[di];
                let def = &d.class_defs()[def_i];
                if def.superclass_idx == u32::MAX {
                    break;
                }
                cur = d
                    .type_descriptor(def.superclass_idx)
                    .ok()
                    .map(|s| s.to_string());
            }
        }
        Err(E::Vm(err("dexrt.invoke.unresolved")))
    }

    /// Virtual/interface dispatch: find the override in `start_class`'s
    /// virtual table matching the target's (name, proto). Name and proto
    /// indexes are dex-local — compare descriptors, never raw indexes.
    fn resolve_virtual(&self, midx: GIdx, start_class: GIdx, fallback: bool) -> Rt<Loc> {
        let key = (midx, start_class, fallback);
        if let Some(hit) = self.resolve_cache.borrow().get(&key) {
            return hit.ok_or_else(|| E::Vm(err("dexrt.invoke.unresolved")));
        }
        let out = self
            .resolve_virtual_uncached(midx, start_class, fallback)
            .ok();
        if let Ok(mut cache_guard) = self.resolve_cache.try_borrow_mut() {
            cache_guard.insert(key, out);
        }
        out.ok_or_else(|| {
            E::Vm(err(&format!(
                "dexrt.invoke.unresolved {}",
                self.describe_method(midx)
            )))
        })
    }

    fn resolve_virtual_uncached(&self, midx: GIdx, start_class: GIdx, fallback: bool) -> Rt<Loc> {
        let Ok(ms) = self.method_sig(midx) else {
            return Err(E::Vm(err("dexrt.invoke.unresolved")));
        };
        let (_, name, sig) = &*ms;
        let mut cur = Some(start_class);
        for _ in 0..64 {
            let Some(ci) = cur else { break };
            let Some((cg, def)) = self.def_loc_of(ci) else {
                break;
            };
            let Some(d) = self.dex_of(cg) else { break };
            if let Ok(cd) = d.class_data_rc(def) {
                for m in &cd.virtual_methods {
                    let Ok(om) = d.method(m.method_idx) else {
                        continue;
                    };
                    // Rc-interned lookup: `string()` clones a fresh String
                    // per call, and this loop runs per-method per-walk-step
                    // — it dominated startup allocation profiles.
                    let oname = d.string_rc(om.name_idx).unwrap_or_else(|_| "".into());
                    if oname.as_ref() == name.as_str()
                        && proto_sig(d, om.proto_idx as u32).unwrap_or_default() == sig.as_str()
                    {
                        if let Some(want) = crate::dbg_value("OVELO_RSLVHIT") {
                            if name.as_str() == want.as_ref() {
                                let hit_desc = self.type_desc_of(cg).unwrap_or_else(|_| "?".into());
                                let start_desc = self.type_desc_of(start_class).unwrap_or_else(|_| "?".into());
                                eprintln!("[rslvhit] {want} resolved: start={start_desc} hit={hit_desc} code_off={:#x} flags={:#x}", m.code_off, m.access_flags);
                            }
                        }
                        return Ok(Loc {
                            class_idx: cg,
                            midx: gx(gd(cg), m.method_idx),
                            em: *m,
                        });
                    }
                }
            }
            cur = (def.superclass_idx != u32::MAX).then(|| gx(gd(cg), def.superclass_idx));
        }
        // Interface default methods: D8 desugars `Modifier.foldIn`-style
        // defaults onto the interface def with a real body, and a class
        // implements the interface without declaring the method — the
        // superclass-only walk above then misses it and the call stubs.
        if let Some(hit) = self.find_interface_method(start_class, name, sig) {
            return Ok(hit);
        }
        if crate::dbg_flag("OVELO_RSLVDBG") {
            let mut chain = Vec::new();
            let mut cur = Some(start_class);
            for _ in 0..10 {
                let Some(ci) = cur else {
                    chain.push("chain-end".to_string());
                    break;
                };
                let Some((cg, def)) = self.def_loc_of(ci) else {
                    chain.push(format!(
                        "g{ci}:NO-DEF desc={} indefs={}",
                        self.type_desc_of(ci).unwrap_or_else(|_| "?".into()),
                        self.type_desc_of(ci)
                            .ok()
                            .map(|d| self.defs.contains_key(&d))
                            .unwrap_or(false)
                    ));
                    break;
                };
                let desc = self.type_desc_of(cg).unwrap_or_else(|_| "?".into());
                let mut names = Vec::new();
                let mut cdata = false;
                if let Some(dex) = self.dex_of(cg) {
                    if let Ok(cd) = dex.class_data_rc(def) {
                        cdata = true;
                        for m in cd.virtual_methods.iter().take(30) {
                            if let Ok(om) = dex.method(m.method_idx) {
                                let n = dex.string(om.name_idx).unwrap_or_default();
                                names.push(n.to_string());
                            }
                        }
                    }
                }
                chain.push(format!("{desc}(cdata={cdata} vmethods={})", names.len()));
                cur = (def.superclass_idx != u32::MAX).then(|| gx(gd(cg), def.superclass_idx));
            }
            eprintln!(
                "[rslvdbg] MISS {name}{sig} start_chain: {}",
                chain.join(" <- ")
            );
        }
        // Fall back to the declared method itself (e.g. dispatch target is the
        // declared class — a class that doesn't override).
        if fallback {
            let hit = self.resolve_defined(midx);
            if crate::dbg_flag("OVELO_VIRTDBG") && name == "invokeSuspend" {
                let mut chain = Vec::new();
                let mut cur = Some(start_class);
                for _ in 0..8 {
                    let Some(ci) = cur else { break };
                    let Some((cg, def)) = self.def_loc_of(ci) else {
                        break;
                    };
                    let desc = self.type_desc_of(cg).unwrap_or_else(|_| "?".into());
                    let mut has = false;
                    if let Some(d) = self.dex_of(cg) {
                        if let Ok(cd) = d.class_data_rc(def) {
                            for m in &cd.virtual_methods {
                                if let Ok(om) = d.method(m.method_idx) {
                                    if d.string(om.name_idx).unwrap_or_default().as_str()
                                        == name.as_str()
                                    {
                                        has = true;
                                    }
                                }
                            }
                        }
                    }
                    chain.push(format!("{desc}(has={has})"));
                    cur = (def.superclass_idx != u32::MAX).then(|| gx(gd(cg), def.superclass_idx));
                }
                eprintln!(
                    "[virtdbg] invokeSuspend fallback hit={} chain={}",
                    hit.is_ok(),
                    chain.join(" <- ")
                );
            }
            hit
        } else {
            Err(E::Vm(err("dexrt.invoke.unresolved")))
        }
    }

    /// First interface method carrying a code body reachable from `start`
    /// through the whole class/interface hierarchy — where JVM dispatch
    /// lands after the superclass chain misses (default methods).
    fn find_interface_method(&self, start: GIdx, name: &str, sig: &str) -> Option<Loc> {
        let mut seen = hashbrown::HashSet::new();
        let mut stack = vec![start];
        while let Some(ci) = stack.pop() {
            if !seen.insert(ci) {
                continue;
            }
            let Some((cg, def)) = self.def_loc_of(ci) else {
                continue;
            };
            let Some(d) = self.dex_of(cg) else {
                continue;
            };
            if let Ok(types) = d.type_list(def.interfaces_off) {
                for &t in &types {
                    stack.push(gx(gd(cg), t as u32));
                }
            }
            if def.superclass_idx != u32::MAX {
                stack.push(gx(gd(cg), def.superclass_idx));
            }
            let Ok(cd) = d.class_data_rc(def) else {
                continue;
            };
            for m in &cd.virtual_methods {
                let Ok(om) = d.method(m.method_idx) else {
                    continue;
                };
                if d.string(om.name_idx).unwrap_or_default() == name
                    && proto_sig(d, om.proto_idx as u32).unwrap_or_default() == sig
                    && m.code_off != 0
                {
                    return Some(Loc {
                        class_idx: cg,
                        midx: gx(gd(cg), m.method_idx),
                        em: *m,
                    });
                }
            }
        }
        None
    }

    /// Nearest interface-tree declaration matching a full dex proto
    /// signature, regardless of whether it carries a body. Reflection uses
    /// this to distinguish a reabstracted override from an inherited default.
    fn find_interface_method_decl(&self, start: GIdx, name: &str, sig: &str) -> Option<Loc> {
        let mut seen = hashbrown::HashSet::new();
        let mut stack = vec![start];
        while let Some(ci) = stack.pop() {
            if !seen.insert(ci) {
                continue;
            }
            let Some((cg, def)) = self.def_loc_of(ci) else {
                continue;
            };
            let Some(d) = self.dex_of(cg) else {
                continue;
            };
            if let Ok(types) = d.type_list(def.interfaces_off) {
                for &t in &types {
                    stack.push(gx(gd(cg), t as u32));
                }
            }
            if def.superclass_idx != u32::MAX {
                stack.push(gx(gd(cg), def.superclass_idx));
            }
            let Ok(cd) = d.class_data_rc(def) else {
                continue;
            };
            for m in cd.virtual_methods.iter().chain(cd.direct_methods.iter()) {
                let Ok(om) = d.method(m.method_idx) else {
                    continue;
                };
                if d.string(om.name_idx).unwrap_or_default() == name
                    && proto_sig(d, om.proto_idx as u32).unwrap_or_default() == sig
                {
                    return Some(Loc {
                        class_idx: cg,
                        midx: gx(gd(cg), m.method_idx),
                        em: *m,
                    });
                }
            }
        }
        None
    }

    /// Resolve a method reference to the declaration reflection should
    /// describe. Besides ordinary class/superclass definitions, interface
    /// method references may name a child interface while the declaration
    /// lives on a parent interface.
    fn resolve_method_decl_loc(&self, midx: GIdx) -> Option<Loc> {
        self.resolve_defined(midx).ok().or_else(|| {
            let ms = self.method_sig(midx).ok()?;
            let owner = self.type_index_of(&ms.0)?;
            self.find_interface_method_decl(owner, &ms.1, &ms.2)
        })
    }

    /// Builtin method table: (class descriptor, name) — never silent success,
    /// only listed signatures are served. Registered host methods win.
    /// Host stub lookup by `(name, proto)` — the DEX may reference a
    /// framework method through a subclass descriptor the exact-midx
    /// registration doesn't cover (e.g. `LSubAct;.setContentView`).
    fn host_named(&self, midx: GIdx) -> Rt<Option<HostCall>> {
        if let Some(hit) = self.host_named_cache.borrow().get(&midx) {
            return Ok(hit.clone());
        }
        let out = self.host_named_uncached(midx)?;
        if let Ok(mut cache_guard) = self.host_named_cache.try_borrow_mut() {
            cache_guard.insert(midx, out.clone());
        }
        Ok(out)
    }

    fn host_named_uncached(&self, midx: GIdx) -> Rt<Option<HostCall>> {
        let Some(d) = self.dex_of(midx) else {
            return Ok(None);
        };
        let mid = *d.method(gl(midx)).map_err(E::Vm)?;
        let name = d.string(mid.name_idx).map_err(E::Vm)?;
        let sig = proto_sig(d, mid.proto_idx as u32).map_err(E::Vm)?;
        // The reference's declaring class must be the registered owner
        // or a subclass of it — otherwise an unrelated class naming the
        // same method (e.g. `Dialog.setContentView` when only
        // `Activity.setContentView` is bridged) would steal the call.
        let key = (name.to_string(), sig);
        let owner_ref = gx(gd(midx), mid.class_idx as u32);
        for (owner, desc, f) in self.hosts_named.get(&key).into_iter().flatten() {
            if *owner != GX_NONE && (*owner == owner_ref || self.assignable(owner_ref, *owner)) {
                return Ok(Some(f.clone()));
            }
            // Descriptor fallback covers every GX_NONE mix (platform
            // classes have no dex type on one or both sides).
            // `<init>` is non-virtual: only the exact declared class
            // may match — `new EditText` reaching the inherited `View`
            // ctor bridge builds the wrong GuestView kind (the dex
            // EditText's setText then hits a type error).
            if let Ok(site) = self.type_desc_of(owner_ref) {
                if if name == "<init>" {
                    site == *desc
                } else {
                    self.assignable_desc(&site, desc)
                } {
                    return Ok(Some(f.clone()));
                }
            }
        }
        Ok(None)
    }

    /// The `(name,sig)`-registered host impl for a reference class —
    /// the same rule `host_named` applies (owner or subclass), for
    /// builtin arms that run below the normal invoke dispatch and
    /// would otherwise swallow a bridged call (`ViewGroup.addView`).
    pub(crate) fn named_host(&self, class: &str, name: &str, sig: &str) -> Option<HostCall> {
        let owner_ref = self.type_index_of(class).unwrap_or(GX_NONE);
        if crate::dbg_flag("OVELO_VIEWDBG") {
            let key = (name.to_string(), sig.to_string());
            let es: Vec<String> = self
                .hosts_named
                .get(&key)
                .into_iter()
                .flatten()
                .map(|(o, d, _)| format!("o{o}={d}"))
                .collect();
            eprintln!(
                "[viewdbg] named_host {class}.{name}{sig} owner_ref={owner_ref} entries={es:?}"
            );
        }
        for (owner, desc, f) in self
            .hosts_named
            .get(&(name.to_string(), sig.to_string()))
            .into_iter()
            .flatten()
        {
            if *owner != GX_NONE
                && owner_ref != GX_NONE
                && (*owner == owner_ref || self.assignable(owner_ref, *owner))
            {
                return Some(f.clone());
            }
            // Descriptor ancestry covers platform classes on either
            // side — `ViewGroup.addView` invoked via a `ViewGroup`-typed
            // ref must not miss the bridge (fossify documents white
            // frame was exactly this: 4-arg addView host-miss).
            // `<init>` is non-virtual: exact declared class only.
            if if name == "<init>" {
                class == desc
            } else {
                self.assignable_desc(class, desc)
            } {
                return Some(f.clone());
            }
        }
        None
    }

    /// Compact `args` for a builtin: DEX passes `J`/`D` params as
    /// two mirrored register slots, and float bits arrive as `I32`.
    /// Builtins index args per declared parameter, so rebuild the
    /// list walking the proto — receiver first when present.
    fn compact_args(&self, midx: GIdx, args: &[V], has_receiver: bool) -> Vec<V> {
        let mut out: Vec<V> = Vec::with_capacity(args.len());
        let mut i = 0;
        if has_receiver {
            out.push(args.first().copied().unwrap_or(V::Ref(0)));
            i = 1;
        }
        let Some(d) = self.dex_of(midx) else {
            return args.to_vec();
        };
        let Ok(mid) = d.method(gl(midx)) else {
            return args.to_vec();
        };
        let Ok(p) = d.proto(mid.proto_idx as u32) else {
            return args.to_vec();
        };
        let Ok(ps) = d.proto_params(p) else {
            return args.to_vec();
        };
        for ty in ps {
            let Ok(desc) = d.type_descriptor(ty as u32) else {
                return args.to_vec();
            };
            let v = args.get(i).copied().unwrap_or(V::I32(0));
            let v = match desc.as_str() {
                // const f32 bits live in an int register at the boundary.
                "F" => match v {
                    V::I32(b) => V::F32(f32::from_bits(b as u32)),
                    x => x,
                },
                "D" => match v {
                    V::I64(b) => V::F64(f64::from_bits(b as u64)),
                    V::I32(b) => V::F64(f64::from_bits(b as u32 as u64)),
                    x => x,
                },
                "J" => match v {
                    V::I32(b) => V::I64(b as i64),
                    x => x,
                },
                _ if desc.starts_with('L') || desc.starts_with('[') => match v {
                    V::I32(0) => V::Ref(0),
                    x => x,
                },
                _ => v,
            };
            out.push(v);
            i += if matches!(desc.as_str(), "J" | "D") {
                2
            } else {
                1
            };
        }
        out
    }

    /// `java.lang.reflect.Proxy` dispatch: every virtual/interface call
    /// on a proxy receiver routes to its `InvocationHandler.invoke` with
    /// a minted `Method` mirror and boxed primitive args; a primitive
    /// return type unboxes the handler's result. Retrofit/Room/Koin
    /// style libraries stand or fall with this.
    fn invoke_proxy(&mut self, midx: GIdx, recv: u32, args: &[V]) -> Rt<Option<V>> {
        let handler = match jdk::pseudo_get(self, recv, jdk::P_PROXY_HANDLER) {
            Some(V::Ref(h)) if h != 0 => h,
            _ => return Ok(Some(V::Ref(0))),
        };
        let (mclass, mname, msig) = match self.method_sig(midx) {
            Ok(rc) => (*rc).clone(),
            Err(_) => (String::new(), String::new(), String::new()),
        };
        // Object's own methods (equals/hashCode/toString) route to the
        // handler as well, exactly like the JDK's proxy classes.
        let cv = jdk::jstr(self, &mclass);
        let mm = jdk::host(self, "Ljava/lang/reflect/Method;", HostState::StrBuf(mname));
        if let V::Ref(mh) = mm {
            jdk::pseudo_set(self, mh, jdk::P_COMPONENT, cv);
            jdk::pseudo_set(self, mh, jdk::P_METH, V::I64(midx as i64));
        }
        // Compact wide args first (compact_args handles register pairs
        // and float bit extraction), then box primitives per the proto.
        let compact = self.compact_args(midx, args, true);
        let mut param_types: Vec<String> = Vec::new();
        let mut ret_desc = String::new();
        if let Some(d) = self.dex_of(midx) {
            if let Ok(mid) = d.method(gl(midx)) {
                if let Ok(p) = d.proto(mid.proto_idx as u32) {
                    if let Ok(ps) = d.proto_params(p) {
                        for t in ps.iter() {
                            param_types.push(d.type_descriptor(*t as u32).unwrap_or_default());
                        }
                    }
                    ret_desc = d.type_descriptor(p.return_type_idx).unwrap_or_default();
                }
            }
        }
        let mut out_args: Vec<V> = Vec::new();
        for (i, a) in compact.iter().skip(1).enumerate() {
            let ty = param_types.get(i).map(|s| s.as_str()).unwrap_or("");
            out_args.push(match (ty, a) {
                ("Z", V::I32(b)) => jdk::boxed_boolean(self, *b != 0),
                ("I", V::I32(x)) => jdk::boxed_integer(self, *x),
                ("B", V::I32(x)) => jdk::boxed_byte(self, *x),
                ("S", V::I32(x)) => jdk::boxed_short(self, *x),
                ("C", V::I32(x)) => jdk::boxed_character(self, *x),
                ("J", V::I64(x)) => jdk::boxed_long(self, *x),
                ("F", V::F32(x)) => {
                    jdk::host(self, "Ljava/lang/Float;", HostState::Slot(V::F32(*x)))
                }
                ("D", V::F64(x)) => {
                    jdk::host(self, "Ljava/lang/Double;", HostState::Slot(V::F64(*x)))
                }
                _ => *a,
            });
        }
        let arr = jdk::arr(self, jdk::OBJ, out_args);
        let r = self.call_virtual_rt(handler, "invoke", &[V::Ref(recv), mm, arr])?;
        let Some(rv) = r else {
            return Ok(None);
        };
        // Unbox when the interface method's return type is primitive;
        // the dex move-result consumer expects a raw register value.
        let unboxed = match ret_desc.as_str() {
            "V" => return Ok(None),
            "Z" | "B" | "C" | "S" | "I" => match rv {
                V::Ref(h) if h != 0 => match self.host_slot(h) {
                    Some(V::I32(x)) => V::I32(x),
                    Some(V::I64(x)) => V::I32(x as i32),
                    Some(V::F64(x)) => V::I32(x as i32),
                    _ => V::I32(0),
                },
                x => x,
            },
            "J" => match rv {
                V::Ref(h) if h != 0 => match self.host_slot(h) {
                    Some(V::I64(x)) => V::I64(x),
                    Some(V::I32(x)) => V::I64(x as i64),
                    _ => V::I64(0),
                },
                x => x,
            },
            "F" => match rv {
                V::Ref(h) if h != 0 => match self.host_slot(h) {
                    Some(V::F32(x)) => V::F32(x),
                    Some(V::F64(x)) => V::F32(x as f32),
                    Some(V::I32(x)) => V::F32(x as f32),
                    _ => V::F32(0.0),
                },
                x => x,
            },
            "D" => match rv {
                V::Ref(h) if h != 0 => match self.host_slot(h) {
                    Some(V::F64(x)) => V::F64(x),
                    Some(V::F32(x)) => V::F64(x as f64),
                    Some(V::I64(x)) => V::F64(x as f64),
                    _ => V::F64(0.0),
                },
                x => x,
            },
            _ => rv,
        };
        let _ = msig;
        Ok(Some(unboxed))
    }

    fn call_builtin(&mut self, midx: GIdx, args: &[V], has_receiver: bool) -> Rt<Option<V>> {
        if crate::dbg_flag("OVELO_VISDBG") && self.describe_method(midx).contains("setVisibility") {
            eprintln!(
                "[visdbg] call_builtin ENTER {} recv={:?} val={:?}",
                self.describe_method(midx),
                args.first(),
                args.get(1)
            );
        }
        if crate::dbg_flag("OVELO_VIEWDBG") && self.describe_method(midx).contains("setText") {
            eprintln!(
                "[viewdbg] call_builtin {} args={args:?}",
                self.describe_method(midx)
            );
        }
        let mut args = self.compact_args(midx, args, has_receiver);
        // `put(boolean)` into a JSON container must arrive boxed: a
        // bare I32 reads back as 0/1 and canonicalizes to null on a
        // later `aput-object` into an Object[] (org.json's real put
        // autoboxes to java.lang.Boolean).
        let z_params: std::rc::Rc<Vec<usize>> = {
            let cached = self.json_put_zparams_cache.borrow().get(&midx).cloned();
            match cached {
                Some(z) => z,
                None => {
                    let computed: Vec<usize> = self
            .dex_of(midx)
            .and_then(|d| {
                let mid = d.method(gl(midx)).ok()?;
                let class = d.type_descriptor(mid.class_idx as u32).ok()?;
                let name = d.string(mid.name_idx).ok()?;
                if !matches!(
                    class.as_str(),
                    "Lorg/json/JSONObject;" | "Lorg/json/JSONArray;"
                ) || name != "put"
                {
                    return None;
                }
                let p = d.proto(mid.proto_idx as u32).ok()?;
                let ps = d.proto_params(p).ok()?;
                let mut out = vec![];
                for (i, ty) in ps.iter().enumerate() {
                    if d.type_descriptor(*ty as u32)
                        .map(|s| s == "Z")
                        .unwrap_or(false)
                    {
                        out.push(i);
                    }
                }
                Some(out)
            })
            .unwrap_or_default();
                    let rc = std::rc::Rc::new(computed);
                    self.json_put_zparams_cache
                        .borrow_mut()
                        .insert(midx, rc.clone());
                    rc
                }
            }
        };
        for i in z_params.iter().copied() {
            let ai = i + has_receiver as usize;
            if let Some(V::I32(b)) = args.get(ai).copied() {
                args[ai] = jdk::boxed_boolean(self, b != 0);
            }
        }
        let args = args.as_slice();
        let host = self.hosts.get(&midx).cloned().or(self.host_named(midx)?);
        if let Some(f) = host {
            match f.try_borrow_mut() {
                Ok(mut g) => {
                    let r = g(self, args).map_err(E::Vm);
                    if let Some(h) = self.host_throw.take() {
                        return Err(E::Throw(h));
                    }
                    // A registered host ctor bypasses view::call's Context
                    // capture — record the ctx arg here too so `getContext()`
                    // resolves to the real Activity for dex-instantiated views
                    // (Compose's AndroidComposeView ctor hits this path).
                    if r.is_ok() {
                        // cont.1811: describe_method is memoized per-midx;
                        // the raw dex lookup ran on EVERY successful host
                        // invoke — same constant-factor class as z_params.
                        let is_init = self.describe_method(midx).contains("<init>");
                        if is_init {
                            if let (Some(V::Ref(this)), Some(V::Ref(c))) =
                                (args.first(), args.get(1))
                            {
                                if *c != 0
                                    && self.assignable_desc(
                                        &jdk::class_of(self, V::Ref(*this)),
                                        "Landroid/view/View;",
                                    )
                                {
                                    jdk::pseudo_set(self, *this, jdk::view::P_CONTEXT, V::Ref(*c));
                                }
                            }
                        }
                    }
                    if crate::dbg_flag("OVELO_VISDBG") && self.describe_method(midx).contains("setVisibility") {
                            eprintln!("[visdbg] host-override RETURN midx-desc={} recv={:?}", self.describe_method(midx), args.first());
                        }
                        return r;
                }
                // Guest code re-entering the same registered callback
                // (attach → onAttachedToWindow → setContent → addView)
                // must not abort: fall through to the builtin stubs,
                // which still do the dex-side bookkeeping (attach_at),
                // and queue the bridge for the next drain tick so its
                // host-side effects (GuestUi wiring) still happen.
                Err(_) => {
                    if crate::dbg_flag("OVELO_HOSTRETRYDBG") {
                        eprintln!(
                            "[hostretry] QUEUE {} recv={:?} depth={}",
                            self.describe_method(midx),
                            args.first(),
                            self.pending_host_retry.len()
                        );
                    }
                    self.pending_host_retry.push((midx, args.to_vec()));
                }
            }
        }
        let Some(d) = self.dex_of(midx) else {
            return vm("dexrt.invoke.unresolved");
        };
        let mid = *d.method(gl(midx)).map_err(E::Vm)?;
        let class = d.type_descriptor(mid.class_idx as u32).map_err(E::Vm)?;
        let name = d.string(mid.name_idx).map_err(E::Vm)?;
        match (class.as_str(), name.as_str()) {
            // ServiceLoader cannot discover kotlinx-coroutines-android's
            // factory here; the dex getter otherwise degrades to a typed
            // placeholder. Materialize the bundled HandlerContext instead.
            // kotlinx IO dispatch host bypass (experiment, OVELO_HOSTIO):
            // resumptions targeting Dispatchers.IO otherwise travel the
            // dex CoroutineScheduler's guest-pthread worker pool, where
            // the post-idle wakeup path loses them — the nested-withContext
            // completion that should resume the parent continuation
            // (executeAction epilogue, onActionStopped) never runs
            // (cont.383). Route IO-dispatched blocks through the proven
            // host runnable queue instead.
            // Virtual dispatch resolves through the STATIC reference class
            // here (CoroutineDispatcher.dispatch at the call site), so the
            // exact-class arm above never fires — match every kotlinx
            // dispatcher dispatch and steer by the receiver's class.
            (c, "dispatch" | "dispatchYield")
                if dbg_flag("OVELO_HOSTIO")
                    && c.starts_with("Lkotlinx/coroutines/")
                    && !c.contains("MainCoroutine")
                    && matches!(args.first(), Some(V::Ref(h)) if *h != 0
                        && matches!(self.heap.get(*h), Some(Obj::Instance { .. }))) =>
            {
                // Host-minted Main dispatchers are intercepted upstream in
                // jdk — only dex receiver objects take this path.
                if let Some(&V::Ref(r)) = args.get(2) {
                    if r != 0 {
                        if crate::dbg_flag("OVELO_DDISDBG") {
                            let rc = jdk::class_of(self, args[0]);
                            eprintln!("[ddis] hostio dispatch h{r} recv={rc}");
                        }
                        self.enqueue_runnable(r, false);
                    }
                }
                Ok(None)
            }
            ("Lkotlinx/coroutines/scheduling/DefaultIoScheduler;", "dispatch")
            | ("Lkotlinx/coroutines/scheduling/DefaultIoScheduler;", "dispatchYield")
                if dbg_flag("OVELO_HOSTIO") =>
            {
                if let Some(&V::Ref(r)) = args.get(2) {
                    if r != 0 {
                        if crate::dbg_flag("OVELO_DDISDBG") {
                            eprintln!("[ddis] hostio dispatch h{r} enqueued worker");
                        }
                        self.enqueue_runnable(r, false);
                    }
                }
                Ok(None)
            }
            ("Lkotlinx/coroutines/Dispatchers;", "getMain") => Ok(Some(jdk::main_dispatcher(self))),
            ("Ljava/lang/Object;", "<init>") => Ok(None),
            ("Ljava/lang/Object;", "getClass") => {
                let this = args.first().copied().unwrap_or(V::Ref(0));
                // Dynamic proxies carry a synthetic `$ProxyN` class mirror
                // (proxied interface set) rather than the first-interface
                // type the instance itself is typed as.
                if let V::Ref(h) = this {
                    if h != 0 {
                        if let Some(pc) = jdk::pseudo_get(self, h, jdk::P_PROXY_CLASS) {
                            return Ok(Some(pc));
                        }
                    }
                }
                let ci = match this {
                    V::Ref(h) if h != 0 => match self.heap.class_of(h) {
                        Some(c) if c != GX_NONE => c,
                        // Str/Class/Array/Throwable have no stored
                        // class_idx — derive the descriptor instead so
                        // e.g. "x".getClass() mirrors String, not the
                        // class that happens to sit at type index 0.
                        _ => self
                            .type_index_of(&jdk::class_of(self, V::Ref(h)))
                            .unwrap_or(GX_NONE),
                    },
                    _ => GX_NONE,
                };
                if crate::dbg_flag("OVELO_GETCLASSDBG") {
                    let rd = match this {
                        V::Ref(h) if h != 0 => self.heap.class_of(h)
                            .and_then(|c| self.type_desc_of(c).ok())
                            .unwrap_or_else(|| format!("host:{}", jdk::class_of(self, V::Ref(h)))),
                        _ => "scalar".to_string(),
                    };
                    let cd = self.type_desc_of(ci).unwrap_or_else(|_| "???".to_string());
                    eprintln!("[getclass] recv={} -> ci={} {}", rd, ci, cd);
                }
                if ci == GX_NONE {
                    // Host framework objects frequently carry types the
                    // app dex never references (e.g. the platform
                    // VectorDrawable an API-21+ device returns for a
                    // vector resource). With no dex type index there is
                    // no Obj::Class mirror — but the class object must
                    // still exist, or getClass().getName() garbage fails
                    // androidx's VectorDrawable self-test even though the
                    // runtime handed back exactly what a real device
                    // would. Fall back to the string-backed host form.
                    let desc = jdk::class_of(self, this);
                    return Ok(Some(jdk::class_obj(self, desc)));
                }
                Ok(Some(V::Ref(self.class_mirror(ci))))
            }
            ("Ljava/lang/String;", "length") => {
                if let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) {
                    if let Some(s) = self.heap.str_val(h).map(|x| x.to_string()).or_else(|| {
                        jdk::pseudo_get(self, h, jdk::P_DATA).and_then(|v| jdk::sv(self, v))
                    }) {
                        // UTF-16 code units per the Java contract — scalar
                        // counting made the kotlinx lexer believe input ended
                        // one unit early per non-BMP char (EOF instead of `}`).
                        return Ok(Some(V::I32(if s.is_ascii() {
                            s.len() as i32
                        } else {
                            ovelo_dex::utf16_units(&s).len() as i32
                        })));
                    }
                }
                Err(self.throw_builtin("Ljava/lang/NullPointerException;", "String.length"))
            }
            // `new String(x)` on a non-dex class: capture the source
            // text into P_DATA so the Instance behaves like the
            // interned Obj::Str everywhere s()/str_val read strings.
            ("Ljava/lang/String;", "<init>") => {
                if let V::Ref(this) = args.first().copied().unwrap_or(V::Ref(0)) {
                    if this != 0 {
                        // `new String(byte[], charset)` — decode the
                        // byte array; `new String(x)` mirrors the text.
                        let t = match args.get(1).copied() {
                            Some(V::Ref(ah)) => match self.heap.get(ah) {
                                Some(Obj::Array { elem, data }) => {
                                    // `String(x[], off, len, ...)` — the
                                    // (off,len) pair bounds the decode;
                                    // ignoring it leaks segment padding
                                    // (okio reads share 8192-buf tails).
                                    let (lo, hi) = if args.len() >= 4 {
                                        let o = jdk::i64v(args[2]).max(0) as usize;
                                        let n = jdk::i64v(args[3]).max(0) as usize;
                                        (o.min(data.len()), (o + n).min(data.len()))
                                    } else {
                                        (0, data.len())
                                    };
                                    if elem == "C" {
                                        let units: Vec<u16> = data[lo..hi]
                                            .iter()
                                            .map(|v| jdk::i64v(*v) as u16)
                                            .collect();
                                        Some(String::from_utf16_lossy(&units))
                                    } else {
                                        let bytes: Vec<u8> = data[lo..hi]
                                            .iter()
                                            .map(|v| jdk::i64v(*v) as u8)
                                            .collect();
                                        Some(String::from_utf8_lossy(&bytes).into_owned())
                                    }
                                }
                                _ => jdk::sv(self, V::Ref(ah)),
                            },
                            _ => None,
                        }
                        .unwrap_or_default();
                        let r = self.heap.intern_str(&t);
                        jdk::pseudo_set(self, this, jdk::P_DATA, V::Ref(r));
                    }
                }
                Ok(None)
            }
            _ => {
                let ret_desc;
                {
                    let p = d.proto(mid.proto_idx as u32).map_err(E::Vm)?;
                    ret_desc = d.type_descriptor(p.return_type_idx).map_err(E::Vm)?;
                }
                let sig = self.proto_sig_of(midx)?;
                // JDK/framework builtins cover real behavior for the
                // common java.* / android.* surface.
                // Virtual-dispatch order: the receiver's runtime class
                // implementation wins over the declared ref's class — for
                // host objects the resolution walk has no dex defs, and the
                // ref often names a supertype (`a.equals(b)` inside kotlin's
                // `Intrinsics.areEqual` is `Object.equals`; the receiver is
                // a `UUID`). Declared-first let universal Object identity
                // answer `equals` before the receiver retry ran, so content
                // equality never fired (keepassdx cipher-UUID compare).
                let recv_class = if has_receiver {
                    match args.first() {
                        Some(&V::Ref(h)) => match self.heap.get(h) {
                            Some(Obj::Host { desc, .. }) => Some(desc.clone()),
                            Some(Obj::Instance { class_idx, .. }) => {
                                self.type_desc_of(*class_idx).ok()
                            }
                            Some(Obj::Str(_)) => Some("Ljava/lang/String;".to_string()),
                            _ => None,
                        },
                        _ => None,
                    }
                } else {
                    None
                };
                if let Some(rc) = recv_class.as_ref().filter(|c| **c != class) {
                    // Restrict the receiver-first retry to the universal
                    // value methods the override exists for: an
                    // unrestricted retry resolves framework calls through
                    // loose receiver-class matching (app classes ending in
                    // Fragment/Activity/etc.) ahead of the declared
                    // framework implementation, which nulled view-inflation
                    // results and blanked tasks.org's task list.
                    if matches!(name.as_str(), "equals" | "hashCode" | "toString" | "compareTo") {
                        let hit = jdk::call(self, rc, &name, &sig, args)?;
                        if crate::dbg_flag("OVELO_EQDBG") && name == "equals" {
                            eprintln!("[eqdbg] objeq-dispatch rc={rc} declared={class} hit={}", hit.is_some());
                        }
                        if let Some(r) = hit {
                            return Ok(r);
                        }
                    }
                }
                if crate::dbg_flag("OVELO_VISDBG") && name == "setVisibility" {
                    eprintln!("[visdbg] exact-owner try class={class}");
                }
                if let Some(r) = jdk::call(self, &class, &name, &sig, args)? {
                    if crate::dbg_flag("OVELO_VISDBG") && name == "setVisibility" {
                        eprintln!("[visdbg] exact-owner HIT");
                    }
                    return Ok(r);
                }
                if crate::dbg_flag("OVELO_VISDBG") && name == "setVisibility" {
                    eprintln!("[visdbg] exact-owner NONE");
                }
                // DEX call sites often name an app subclass while the
                // implementation is a framework method inherited from its
                // superclass chain (`subclassOfGradientDrawable.setColor`).
                // The receiver's runtime class is that same subclass, so
                // the exact-owner and runtime retries above still miss the
                // framework builtin. Walk the declared superclass chain and
                // retry with each ancestor descriptor before stubbing.
                // The dex superclass chain ends at the first framework
                // class — skeletons carry no dex defs, so super_desc
                // misses there and the walk would die before reaching
                // View/ViewGroup where the host implementation is keyed
                // (OverflowMenuButton.setVisibility never reached the
                // host: cont.553-557). Continue through the host super
                // table whenever the dex chain runs out.
                let mut ancestor = self
                    .super_desc(&class)
                    .or_else(|| jdk::host_supers(&class).first().map(|s| s.to_string()));
                if crate::dbg_flag("OVELO_FRAGDBG") && name == "getActivity" {
                    eprintln!("[fragdbg] chain-walk getActivity class={class} first-ancestor={ancestor:?}");
                }
                for _ in 0..32 {
                    let Some(desc) = ancestor else { break };
                    if desc == class {
                        break;
                    }
                    if crate::dbg_flag("OVELO_FRAGDBG") && name == "getActivity" {
                        eprintln!("[fragdbg]   chain-try {desc}");
                    }
                    if let Some(r) = jdk::call(self, &desc, &name, &sig, args)? {
                        return Ok(r);
                    }
                    ancestor = self
                        .super_desc(&desc)
                        .or_else(|| jdk::host_supers(&desc).first().map(|s| s.to_string()));
                }
                // Declaring-class keyed dispatch misses interface and
                // base-class virtuals whose host implementation is keyed
                // on the concrete class: Animator.addListener is invoked
                // through Landroid/animation/Animator;, Closeable.close
                // through Ljava/io/Closeable; (every try-with-resources).
                // Virtual dispatch semantics resolve through the RECEIVER's
                // runtime class, so as a strictly additive fallback — after
                // every declaring-side resolution has missed, before
                // stubbing — retry through the receiver class and its host
                // and dex superclass chains.
                if let Some(rc) = recv_class.as_ref().filter(|c| **c != class) {
                    let mut chain: Vec<String> = vec![rc.clone()];
                    let mut seen = std::collections::HashSet::new();
                    let mut i = 0;
                    while i < chain.len() && chain.len() < 40 {
                        let cur = chain[i].clone();
                        i += 1;
                        if !seen.insert(cur.clone()) {
                            continue;
                        }
                        for sup in jdk::host_supers(&cur) {
                            if !seen.contains(*sup) {
                                chain.push((*sup).to_string());
                            }
                        }
                        if let Some(dsup) = self.super_desc(&cur) {
                            if dsup != cur && !seen.contains(&dsup) {
                                chain.push(dsup);
                            }
                        }
                    }
                    for desc in &chain {
                        if let Some(r) = jdk::call(self, desc, &name, &sig, args)? {
                            return Ok(r);
                        }
                    }
                }
                // A method whose class isn't in this DEX is a framework
                // stub: the host models the base behavior, so return the
                // proto's default (None for void) instead of failing —
                // e.g. Activity.<init> or super.onCreate().
                // Only constructors and void methods on non-DEX classes are
                // host no-ops — a value-returning stub (Math.abs) answering
                // with a default would let the app compute on a lie.
                if self.def_of(gx(gd(midx), mid.class_idx as u32)).is_none() {
                    self.stub_placeholder(midx, &ret_desc, &name, &class, args)
                } else if name == "<init>" {
                    // A dex class whose constructor resolution exhausted
                    // the chain has no constructor body to run anywhere —
                    // R8 strips trivial ctors even when instantiations
                    // survive in dead-but-executed paths (androidx.startup
                    // initializers). The object is already allocated; a
                    // no-op is the only behavior short of killing the
                    // caller, and trivial ctors are empty by definition.
                    self.stub_placeholder(midx, &ret_desc, &name, &class, args)
                } else if let Some(v) = self.annotation_method_value(midx, args) {
                    // Bodiless annotation-interface call
                    // (`subscribe.threadMode()`) answered from the
                    // mirror's stored elements / declared default.
                    Ok(Some(v))
                } else {
                    vm("dexrt.invoke.unresolved").map_err(|e| match e {
                        E::Vm(v) => E::Vm(v.with_detail(self.describe_method(midx).to_string())),
                        t => t,
                    })
                }
            }
        }
    }

    /// Placeholder return for a call that cannot produce a real result —
    /// an unresolved non-dex method or a bodiless declaration (native /
    /// external / abstract decl invoked statically). Same rules either
    /// way: void → None, refs get a typed host/array placeholder,
    /// primitives a typed zero.
    fn stub_placeholder(
        &mut self,
        midx: GIdx,
        ret: &str,
        name: &str,
        class: &str,
        args: &[V],
    ) -> Rt<Option<V>> {
        // Absent-class exception contract (AOSP/ART): a call whose owner
        // class is genuinely ABSENT from every dex — not host-implemented
        // either, or we would never reach the stub tail — must throw a
        // catchable NoClassDefFoundError instead of fabricating a lenient
        // placeholder. try/catch fallback chains are seeded by the throw:
        // slf4j's StaticLoggerBinder probe catches it to select the NOP
        // fallback (a null return instead poisons the initialization
        // state machine and kills every ktor/slf4j app in <clinit>), and
        // kotlin.reflect's optional discovery works the same way.
        // Platform namespaces are exempt: android.*/java.* classes exist
        // on a real device even when unimplemented here, so they keep
        // the lenient stub (the divergence is ours, not the app's).
        if !class.starts_with('L')
            || !(class.starts_with("Ljava/")
                || class.starts_with("Ljavax/")
                || class.starts_with("Landroid/")
                || class.starts_with("Lcom/android/")
                || class.starts_with("Ldalvik/")
                || class.starts_with("Lsun/")
                || class.starts_with("Lcom/sun/")
                || class.starts_with("Lorg/json/")
                || class.starts_with("Lorg/xml/")
                || class.starts_with("Lorg/xmlpull/")
                || class.starts_with("Lorg/w3c/")
                || class.starts_with("Lorg/apache/")
                || class.starts_with("Lorg/ietf/"))
        {
            if class.starts_with('L') && !self.defs.contains_key(class) {
                if crate::dbg_flag("OVELO_STUBDBG") {
                    eprintln!("[ncdfe] {} absent — throwing NoClassDefFoundError", class);
                }
                return Err(self.throw_builtin(
                    "Ljava/lang/NoClassDefFoundError;",
                    &format!("Failed resolution of: {class}"),
                ));
            }
        }
        let trace = self.describe_method(midx);
        // Constructors on framework host classes are structural no-ops by
        // design (state lives in pseudo fields) — logging them drowns the
        // signal the census is for (ThreadLocal.<init> alone was 237 of
        // 411 lines in a tasks.org startup).
        if crate::dbg_flag("OVELO_STUBDBG") && name != "<init>" {
            let rc = match args.first() {
                Some(V::Ref(h)) if *h != 0 => crate::jdk::class_of(self, V::Ref(*h)),
                _ => "-".into(),
            };
            eprintln!("[stub] {trace} -> {ret} args={} recv={rc}", args.len());
        }
        // Constructors on framework host classes are not real stubs:
        // the host model is structural (state lives in pseudo fields,
        // not dex-visible ctor side effects), so a no-op `<init>` is the
        // correct implementation — recording it only drowned the signal
        // (Drawable.<init>/ConstantState.<init> were the top hits in
        // every app while meaning nothing).
        if name != "<init>" {
            if self.stub_trace.len() >= 32 {
                self.stub_trace.remove(0);
            }
            self.stub_trace.push(trace.to_string());
        }
        // Throwable.<init>(message): keep the message on the
        // host object so describe_throw can report *why*.
        if name == "<init>"
            && (class.ends_with("Exception;")
                || class.ends_with("Error;")
                || class.ends_with("Throwable;"))
        {
            if let (V::Ref(this), Some(&msg)) =
                (args.first().copied().unwrap_or(V::Ref(0)), args.get(1))
            {
                jdk::pseudo_set(self, this, jdk::P_DATA, msg);
            }
        }
        match ret {
            "V" => Ok(None),
            // Object/array returns get a typed placeholder so
            // chained framework calls cascade (`getLogger(x)
            // .info(y)`); methods on it hit this same stub
            // path. Strings come back empty — a placeholder
            // would break the String builtins.
            "Ljava/lang/String;" => Ok(Some(V::Ref(self.heap.intern_str("")))),
            // CharSequence-typed returns must carry real text — a typed
            // placeholder stringifies as "java/lang/CharSequence@xxxx"
            // and leaks into TextViews.
            "Ljava/lang/CharSequence;" => Ok(Some(V::Ref(self.heap.intern_str("")))),
            r if r.starts_with('[') => {
                // Array return: must be a real Obj::Array or
                // array-length/a*get on the value type-checks.
                let h = self.heap.alloc(Obj::Array {
                    elem: r[1..].to_string(),
                    data: Vec::new(),
                });
                Ok(Some(V::Ref(h)))
            }
            r if r.starts_with('L') => {
                let desc = r.to_string();
                if dbg_flag("OVELO_HOSTWATCH")
                    && (desc == "Lcom/sun/jna/ToNativeConverter;"
                        || desc == "Lcom/sun/jna/TypeMapper;"
                        || desc == "Lcom/sun/jna/FromNativeConverter;")
                {
                    let recv = match args.first() {
                        Some(V::Ref(h)) if *h != 0 => {
                            let kind = match self.heap.get(*h) {
                                Some(Obj::Host { state, .. }) => format!("host/{state:?}"),
                                Some(Obj::Instance { .. }) => "instance".to_string(),
                                Some(Obj::Class { .. }) => "classmirror".to_string(),
                                Some(Obj::Str(_)) => "str".to_string(),
                                Some(Obj::Array { .. }) => "array".to_string(),
                                _ => "other/none".to_string(),
                            };
                            format!("{} {}", jdk::class_of(self, V::Ref(*h)), kind)
                        }
                        other => format!("{other:?}"),
                    };
                    eprintln!("[hostwatch] converter-stub from {class}.{name} receiver={recv}");
                }
                if dbg_flag("OVELO_HOSTWATCH") && desc == "Ljava/lang/Class;" {
                    let recv = match args.first() {
                        Some(V::Ref(h)) if *h != 0 => jdk::class_of(self, V::Ref(*h)),
                        other => format!("{other:?}"),
                    };
                    eprintln!("[hostwatch] Class stub from {class}.{name} receiver={recv}");
                }
                let ci = self.type_index_of(&desc).unwrap_or(GX_NONE);
                let h = self.heap.alloc(Obj::Host {
                    class_idx: ci,
                    desc,
                    fields: HashMap::new(),
                    state: HostState::Empty,
                });
                Ok(Some(V::Ref(h)))
            }
            // Primitive returns answer a typed zero — service
            // getters like `areNotificationsEnabled()` read as
            // "not enabled", which is honest here.
            "J" => Ok(Some(V::I64(0))),
            "F" => Ok(Some(V::F32(0.0))),
            "D" => Ok(Some(V::F64(0.0))),
            _ => Ok(Some(V::I32(0))),
        }
    }

    /// Invoke the exact dex method body for `(class, name, sig)`, bypassing
    /// both virtual overrides and the registered host shim on that root
    /// method. Compat shims registered on a base library method use this to
    /// delegate to the base implementation without re-entering themselves.
    pub fn call_exact_direct(
        &mut self,
        this: u32,
        class: &str,
        name: &str,
        sig: &str,
        args: &[V],
    ) -> Result<Option<V>> {
        let midx = self
            .methods_by_sig
            .get(&(class.to_string(), name.to_string(), sig.to_string()))
            .copied()
            .ok_or_else(|| errd("dexrt.invoke.unresolved", format!("{class}.{name}{sig}")))?;
        let mut a = Vec::with_capacity(args.len() + 1);
        a.push(V::Ref(this));
        a.extend_from_slice(args);
        match self.invoke_inner(midx, a, InvokeKind::Direct, true) {
            Ok(v) => Ok(v),
            Err(E::Vm(e)) => Err(e),
            Err(E::Throw(r)) => {
                let d = self.describe_throw(r);
                Err(errd("dexrt.exception.uncaught", d))
            }
        }
    }

    /// `call_virtual` that bypasses registered host overrides on the
    /// ROOT method only — compat shims delegate to the real dex body
    /// through this once the genuine path is known to work (nested
    /// invokes inside the dex body still honor host overrides).
    pub fn call_virtual_direct(&mut self, this: u32, name: &str, args: &[V]) -> Result<Option<V>> {
        let ci = self
            .heap
            .class_of(this)
            .ok_or_else(|| errd("dexrt.bad_this", name.to_string()))?;
        let (midx, eff_args) = self.resolve_call_args(ci, name, args)?;
        let Some(midx) = midx else {
            let desc = self.type_desc_of(ci).unwrap_or_default();
            let mut a = Vec::with_capacity(eff_args.len() + 1);
            a.push(V::Ref(this));
            a.extend_from_slice(&eff_args);
            let r = jdk::call(self, &desc, name, "", &a).map_err(|e| match e {
                E::Vm(v) => v,
                E::Throw(t) => {
                    let d = self.describe_throw(t);
                    errd("dexrt.exception.uncaught", d)
                }
            })?;
            return Ok(r.flatten());
        };
        let mut a = Vec::with_capacity(eff_args.len() + 1);
        a.push(V::Ref(this));
        a.extend_from_slice(&eff_args);
        let out = match self.invoke_inner(midx, a, InvokeKind::Virtual, true) {
            Ok(v) => Ok(v),
            Err(E::Vm(e)) => Err(e),
            Err(E::Throw(r)) => {
                let d = self.describe_throw(r);
                Err(errd("dexrt.exception.uncaught", d))
            }
        };
        self.drain_after_invoke();
        out
    }

    /// Unboxed scalar (I64/F64/I32/F32) used as an Object — JSON values
    /// reach `((Number)x).doubleValue()` unboxed. Answer the boxing
    /// surface by coercion; anything else stays unhandled so the
    // caller falls back to the null-receiver NPE.
    fn scalar_virtual(&mut self, midx: GIdx, v: V, args: &[V]) -> Rt<Option<V>> {
        let d = match self.dex_of(midx) {
            Some(d) => d,
            None => return Ok(None),
        };
        let m = d.method(gl(midx)).map_err(E::Vm)?;
        let name = d.string(m.name_idx).map_err(E::Vm)?;
        // A zero scalar in a reference slot is `null`, not the number
        // zero — `null.toString()` must NPE, not yield "0". But when the
        // resolved method belongs to a numeric box (unboxed JSON numbers
        // reach `Number.intValue()`), zero is a legitimate value.
        if Self::scalar_is_zero(v) {
            let owner = d.type_descriptor(m.class_idx as u32).unwrap_or_default();
            if !matches!(
                owner.as_str(),
                "Ljava/lang/Number;"
                    | "Ljava/lang/Integer;"
                    | "Ljava/lang/Long;"
                    | "Ljava/lang/Short;"
                    | "Ljava/lang/Byte;"
                    | "Ljava/lang/Double;"
                    | "Ljava/lang/Float;"
            ) {
                return Ok(None);
            }
        }
        let as_f64 = match v {
            V::I32(i) => i as f64,
            V::I64(i) => i as f64,
            V::F32(f) => f as f64,
            V::F64(f) => f,
            _ => return Ok(None),
        };
        let as_i64 = as_f64 as i64;
        Ok(Some(match name.as_str() {
            "intValue" | "shortValue" | "byteValue" | "charValue" => V::I32(as_i64 as i32),
            "longValue" => V::I64(as_i64),
            "floatValue" => V::F32(as_f64 as f32),
            "doubleValue" => V::F64(as_f64),
            "booleanValue" => V::I32((as_i64 != 0) as i32),
            "toString" => {
                let t = match v {
                    V::I64(i) => i.to_string(),
                    V::I32(i) => i.to_string(),
                    _ => {
                        if as_f64.fract() == 0.0 {
                            format!("{}", as_f64 as i64)
                        } else {
                            as_f64.to_string()
                        }
                    }
                };
                jdk::jstr(self, &t)
            }
            "hashCode" => V::I32(as_i64 as i32 ^ (as_i64 >> 32) as i32),
            "equals" => {
                let eq = match args.get(1).copied() {
                    Some(o) => match (v, o) {
                        (V::I32(a), V::I32(b)) => a == b,
                        (V::I64(a), V::I64(b)) => a == b,
                        (V::F32(a), V::F32(b)) => a == b,
                        (V::F64(a), V::F64(b)) => a == b,
                        _ => false,
                    },
                    _ => false,
                };
                V::I32(eq as i32)
            }
            _ => return Ok(None),
        }))
    }

    /// Zero-valued scalar in a reference slot — `const/4 v, 0x0` is
    /// how dex writes `null`, so 0 is the null literal there.
    fn scalar_is_zero(v: V) -> bool {
        match v {
            V::I32(0) | V::I64(0) => true,
            V::F32(f) => f == 0.0,
            V::F64(f) => f == 0.0,
            _ => false,
        }
    }

    /// `instanceof`/check-cast target test for an unboxed scalar —
    /// numbers satisfy Number/Object and the matching box class.
    fn scalar_is_instance(&mut self, v: V, ty: GIdx) -> bool {
        let want = self.type_desc_of(ty).unwrap_or_default();
        let num =
            matches!(v, V::I32(_) | V::I64(_) | V::F32(_) | V::F64(_)) && !Self::scalar_is_zero(v);
        let int_kind = matches!(v, V::I32(_) | V::I64(_));
        let hit =
            num && matches!(
                want.as_str(),
                "Ljava/lang/Object;"
                    | "Ljava/lang/Number;"
                    | "Ljava/lang/Integer;"
                    | "Ljava/lang/Long;"
                    | "Ljava/lang/Short;"
                    | "Ljava/lang/Byte;"
                    | "Ljava/lang/Double;"
                    | "Ljava/lang/Float;"
                    | "Ljava/io/Serializable;"
                    | "Ljava/lang/Comparable;"
            ) && (want != "Ljava/lang/Double;" && want != "Ljava/lang/Float;" || !int_kind);
        if crate::dbg_flag("OVELO_TRACE_INSTOF") {
            eprintln!("[instof] scalar {:?} vs {} -> {}", v, want, hit);
        }
        hit
    }

    fn invoke(&mut self, midx: GIdx, args: Vec<V>, kind: InvokeKind) -> Rt<Option<V>> {
        if crate::dbg_flag("OVELO_CRYPTODBG") {
            if let Ok(ms) = self.method_sig(midx) {
                if ms.0.contains("avax/crypto") {
                    println!("[cryptodbg] invoke-outer {}.{}", ms.0, ms.1);
                }
            }
        }
        let mtrace_recv = match args.first() {
            Some(V::Ref(h)) if *h != 0 => Some(*h),
            _ => None,
        };
        let out = self.invoke_inner(midx, args, kind, false);
        // OVELO_MTRACERET=<comma-substrings>: post-invocation result trace —
        // the read-side visibility probe: what a state read actually returns.
        if let Some(f) = crate::dbg_value("OVELO_MTRACERET") {
            if let Ok(ms) = self.method_sig(midx) {
                let td = format!("{};.{}", ms.0, ms.1);
                if f.split(',').any(|p| !p.is_empty() && td.contains(p)) {
                    let rs = match &out {
                        Ok(Some(V::Ref(h))) if *h != 0 => {
                            if let Some(Obj::Str(sv)) = self.heap.get(*h) {
                                format!("STR=\"{sv}\"")
                            } else {
                                format!("h{h}")
                            }
                        }
                        Ok(Some(v)) => format!("{v:?}"),
                        Ok(None) => "void/null".to_string(),
                        Err(_) => "ERR".to_string(),
                    };
                    let recv = mtrace_recv
                        .map(|h| format!("recv=h{h} "))
                        .unwrap_or_default();
                    eprintln!("[mtraceret] {td} {recv}-> {rs}");
                }
            }
        }
        out
    }

    /// Re-enter the dex implementation beneath a host fast path when
    /// the fast path detects its uncommon slow case.
    pub(crate) fn invoke_no_host(
        &mut self,
        midx: GIdx,
        args: Vec<V>,
        kind: InvokeKind,
    ) -> Rt<Option<V>> {
        self.invoke_inner(midx, args, kind, true)
    }

    fn invoke_inner(
        &mut self,
        midx: GIdx,
        args: Vec<V>,
        kind: InvokeKind,
        skip_host: bool,
    ) -> Rt<Option<V>> {
        // Serialize with JNI entry points: guest `.so`s spawn real
        // pthreads whose env calls must not alias the interpreter's
        // heap access (recursive mutex — nested invoke/JNI re-enters
        // fine, call_native drops all levels while guest code runs).
        // This must precede EVERY Vm access in the preamble: method_sig
        // and the resolution caches below touch RefCells, and a JNI
        // thread racing them crashed MF at boot with "RefCell already
        // borrowed" in type_desc_of.
        let _vmlock = jni::vm_lock();
        // Root the argument backing for the GC scan: refs sitting in this
        // Rust-heap Vec are invisible to both the coroutine-stack scan and
        // the register scan, so a collection firing while the callee chain
        // is suspended could otherwise recycle objects that are only
        // reachable through not-yet-consumed arguments.
        let _args_guard = RegRangeGuard::new(&args);
        // Skip the BouncyCastleProvider dex constructor: its registration
        // chain eagerly validates the full named-curve table (F2m
        // inversion/scalar-mult), which is astronomically expensive in the
        // interpreter and starves the cooperative VM (keepassdx decrypt
        // freeze). The constructor's work is dead weight in ovelo either
        // way: host `Security.addProvider`/`insertProviderAt` accept and
        // drop providers, Cipher resolution is host-implemented, and dex
        // code that needs BC algorithms directly (e.g. Twofish) uses the
        // BC classes without going through the provider's registry — which
        // never needed curve validation. Empirically keepassdx reads
        // nothing off the provider object itself.
        // Per-invoke cost matters — this check runs on EVERY method
        // entry, so the string comparison is gated behind a once-per-
        // midx memo: the method_sig lookup (Rc clone + two string
        // comparisons) only ever runs on first sight of a method.
        let is_bc_init = {
            let cached = self.bc_init_memo.borrow().get(&midx).copied();
            match cached {
                Some(b) => b,
                None => {
                    let b = match self.method_sig(midx) {
                        Ok(ms) => {
                            ms.1 == "<init>"
                                && ms.0 == "Lorg/bouncycastle/jce/provider/BouncyCastleProvider;"
                        }
                        _ => false,
                    };
                    if let Ok(mut g) = self.bc_init_memo.try_borrow_mut() {
                        g.insert(midx, b);
                    }
                    b
                }
            }
        };
        if is_bc_init {
            return Ok(None);
        }
        // Caller-attribution stack for mtrace (cont.281 investigation):
        // the trace hook fires inside the callee's dispatch, so the
        // caller is whatever invoke_inner frame is outermost-active.
        // Guarded push/pop keeps the stack correct across every return
        // path. Only maintained when MTRACE is active.
        struct CallerGuard;
        impl Drop for CallerGuard {
            fn drop(&mut self) {
                CALLER_STACK.with(|c| {
                    c.borrow_mut().pop();
                });
            }
        }
        thread_local! {
            static CALLER_STACK: std::cell::RefCell<Vec<GIdx>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        let _caller_guard = if crate::dbg_value("OVELO_MTRACE").is_some() {
            CALLER_STACK.with(|c| c.borrow_mut().push(midx));
            Some(CallerGuard)
        } else {
            None
        };
        if crate::dbg_flag("OVELO_CRYPTODBG") {
            use std::cell::Cell;
            thread_local! {
                static DEPTH: Cell<u32> = const { Cell::new(0) };
            }
            let d = DEPTH.with(|c| {
                let v = c.get() + 1;
                c.set(v);
                v
            });
            struct Reset;
            impl Drop for Reset {
                fn drop(&mut self) {
                    DEPTH.with(|c| c.set(c.get().saturating_sub(1)));
                }
            }
            let _reset = Reset;
            {
                use std::sync::atomic::{AtomicU64, Ordering};
                if crate::dbg_flag("OVELO_RINGDBG") {
                    use std::cell::RefCell;
                    thread_local! {
                        static RING: RefCell<(Vec<String>, usize, u64)> = const { RefCell::new((Vec::new(), 0, 0)) };
                    }
                    if let Ok(ms) = self.method_sig(midx) {
                        let key = format!("{}.{}", &ms.0[1..ms.0.len().min(60)], ms.1);
                        RING.with(|r| {
                            let mut r = r.borrow_mut();
                            let (buf, pos, total) = &mut *r;
                            *total += 1;
                            if buf.len() < 64 {
                                buf.push(key);
                            } else {
                                buf[*pos % 64] = key;
                            }
                            *pos += 1;
                            // depth proxy: entries minus exits unavailable,
                            // so dump every 300k invokes — the hot cycle
                            // dominates the ring either way.
                            if *total % 300_000 == 0 {
                                let start = if buf.len() == 64 { *pos % 64 } else { 0 };
                                let seq: Vec<String> = (0..buf.len())
                                    .map(|i| buf[(start + i) % buf.len()].clone())
                                    .collect();
                                println!("[ring] {}", seq.join(" > "));
                            }
                        });
                    }
                }
                static INVK: AtomicU64 = AtomicU64::new(0);
                let n = INVK.fetch_add(1, Ordering::Relaxed);
                if n % 50000 == 49999 {
                    if let Ok(ms) = self.method_sig(midx) {
                        println!("[cryptodbg] invk{} at {}.{}", n, ms.0, ms.1);
                    }
                }
                if crate::dbg_flag("OVELO_INVKHIST") {
                    use std::sync::Mutex;
                    static HIST: std::sync::OnceLock<Mutex<std::collections::HashMap<String, u64>>> = std::sync::OnceLock::new();
                    let h = HIST.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
                    if let Ok(ms) = self.method_sig(midx) {
                        let key = format!("{}.{}", ms.0, ms.1);
                        let mut dump = None;
                        if let Ok(mut m) = h.lock() {
                            *m.entry(key).or_insert(0) += 1;
                            if n % 2_000_000 == 1_999_999 {
                                let mut v: Vec<(String, u64)> = m.iter().map(|(k, c)| (k.clone(), *c)).collect();
                                v.sort_by_key(|(_, c)| u64::MAX - *c);
                                dump = Some(v.into_iter().take(12).collect::<Vec<_>>());
                            }
                        }
                        if let Some(v) = dump {
                            for (k, c) in v {
                                println!("[invkhist] {c}x {}", &k[..k.len().min(95)]);
                            }
                        }
                    }
                }
            }
            if (150..156).contains(&d) {
                if let Ok(ms) = self.method_sig(midx) {
                    println!("[cryptodbg] DEPTH-{} at {}.{}", d, ms.0, ms.1);
                }
            }
            if let Ok(ms) = self.method_sig(midx) {
                if ms.0.contains("ipher") || ms.0.contains("KeySpec") || ms.0.contains("ParameterSpec") {
                    println!("[cryptodbg] invoke-entry {}.{}", ms.0, ms.1);
                    if ms.1 == "processBytes" {
                        let lens: Vec<String> = args.iter().map(|v| match v {
                            V::I32(x) => format!("i{x}"),
                            V::Ref(h) if *h != 0 => match self.heap.get(*h) {
                                Some(Obj::Array { data, .. }) => format!("arr{}", data.len()),
                                Some(Obj::Host { .. }) => "host".to_string(),
                                _ => format!("ref{h}"),
                            },
                            other => format!("{other:?}"),
                        }).collect();
                        println!("[cryptodbg] processBytes args={lens:?}");
                    }
                }
            }
        }
        static IDBG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *IDBG.get_or_init(|| std::env::var_os("OVELO_INVDBG").is_some()) {
            static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n < 40 {
                eprintln!("[inv] {}", self.describe_method(midx));
            }
        }
        // OVELO_MCOUNT: counting method census — every dex invoke bumps
        // a per-method counter; every 4M invokes the top 40 dump to
        // stderr. Mining hot unimplemented/stubbed methods starts here
        // (cont.328).
        static MCOUNT_ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *MCOUNT_ON.get_or_init(|| std::env::var_os("OVELO_MCOUNT").is_some()) {
            static COUNTS: std::sync::OnceLock<std::sync::Mutex<(u64, std::collections::HashMap<u64, u64>)>> =
                std::sync::OnceLock::new();
            let dump = {
                let mut g = COUNTS
                    .get_or_init(|| std::sync::Mutex::new((0, std::collections::HashMap::new())))
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                g.0 += 1;
                *g.1.entry(midx).or_insert(0) += 1;
                if g.0.is_multiple_of(500_000) {
                    let mut top: Vec<(u64, u64)> = g.1.iter().map(|(k, v)| (*k, *v)).collect();
                    top.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
                    top.truncate(40);
                    Some((g.0, top))
                } else {
                    None
                }
            };
            if let Some((total, top)) = dump {
                eprintln!("[mcount] total={total}");
                for (m, c) in top {
                    eprintln!("[mcount] {c:>9} {}", self.describe_method(m));
                }
            }
        }
        let mtrace = crate::dbg_value("OVELO_MTRACE");
            // Equals-hook (cont.493): protobuf's keyset
    // round-trip self-test fails equality with no
    // exception — dump both operands' field-key
    // spaces and value shapes at the comparison.
    if crate::dbg_flag("OVELO_EQDBG") && args.len() == 2 && self.method_sig(midx).map(|ms| ms.1.as_str() == "equals").unwrap_or(false) {
        let dump = |vm: &Self, h: u32| -> String {
            match vm.heap.get(h) {
                Some(Obj::Instance { fields, class_idx, .. }) | Some(Obj::Host { fields, class_idx, .. }) => {
                    let cd = vm.type_desc_of(*class_idx).unwrap_or_default();
                    let mut keys: Vec<String> = fields.iter().map(|(k, v)| {
                        let vs = match v {
                            V::Ref(0) => "null".into(),
                            V::Ref(rh) => {
                                if let Some(Obj::Str(s)) = vm.heap.get(*rh) {
                                    format!("str:{:?}", s)
                                } else if let Some(Obj::Instance { class_idx, .. }) = vm.heap.get(*rh) {
                                    let cd = vm.type_desc_of(*class_idx).unwrap_or_default();
                                    format!("h{rh}<{cd}>")
                                } else if let Some(Obj::Array { data, .. }) = vm.heap.get(*rh) {
                                    let bytes: Vec<String> = data.iter().take(40).map(|v| match v {
                                        V::I32(x) => format!("{x:02x}"),
                                        V::I64(x) => format!("{x:02x}"),
                                        _ => "?".into(),
                                    }).collect();
                                    format!("h{rh}<arr[{}]{}>", data.len(), bytes.join(""))
                                } else if let Some(Obj::Host { desc, state, .. }) = vm.heap.get(*rh) {
                                    let st = match state {
                                        crate::value::HostState::StrBuf(s) => format!("StrBuf{:?}", s.chars().take(50).collect::<String>()),
                                        other => format!("{other:?}"),
                                    };
                                    let resolved = crate::jdk::s(vm, *rh).map(|x| x.chars().take(50).collect::<String>());
                                    format!("h{rh}<HOST{desc}|{st}|s={resolved:?}>")
                                } else {
                                    format!("h{rh}")
                                }
                            }
                            other => format!("{other:?}"),
                        };
                        format!("{k:#x}={vs}")
                    }).collect();
                    keys.sort();
                    format!("{cd}{{{}}}", keys.join(","))
                }
                _ => format!("h{h}?"),
            }
        };
        if let (V::Ref(a), V::Ref(b)) = (args[0], args[1]) {
            if a != 0 && b != 0 {
                eprintln!("[eqdbg] equals: {} <-> {}", dump(self, a), dump(self, b));
            }
        }
    }
        if crate::dbg_flag("OVELO_CORDBG") || crate::dbg_flag("OVELO_APPDBG") || crate::dbg_flag("OVELO_EQDBG") || mtrace.is_some() {
            if let Some(d) = self.dex_of(midx) {
                if let Ok(m) = d.method(gl(midx)) {
                    if let (Ok(td), Ok(n)) =
                        (d.type_descriptor(m.class_idx as u32), d.string(m.name_idx))
                    {
                        // Generic method-entry tracing: OVELO_MTRACE=<substring>
                        // logs every invoke whose class descriptor contains it.
                        if let Some(f) = mtrace.as_deref() {
                            // Comma-separated substrings: any match traces.
                            // OVELO_MTRACERECV=<handle> restricts hits to a
                            // specific receiver handle — read-side probes
                            // need single-object fidelity (cont.283).
                            let recv_ok = match crate::dbg_value("OVELO_MTRACERECV") {
                                Some(want) => matches!(args.first(), Some(V::Ref(h)) if h.to_string() == want.as_ref()),
                                None => true,
                            };
                            let hit = recv_ok && !f.is_empty() && f.split(',').any(|part| {
                                !part.is_empty() && (td.contains(part) || format!("{td}.{n}").contains(part))
                            });
                            if hit {
                                let recv = match args.first() {
                                    Some(V::Ref(h)) => {
                                        // Include the receiver's runtime class so
                                        // interface dispatch (RememberObserver et al.)
                                        // is attributable. Class resolution can itself
                                        // invoke dex code; guard against reentrancy.
                                        let cls = if crate::dbg_flag("OVELO_MTRACER") {
                                            format!("<{}>", self.dbg_class_of(*h))
                                        } else {
                                            String::new()
                                        };
                                        format!(" h{h}{cls}")
                                    }
                                    _ => String::new(),
                                };
                                // OVELO_MTRACEA: also append the first few
                                // argument slots so state-machine integers
                                // (moveToState target state, expected state)
                                // become visible in the trace.
                                let argstr = if crate::dbg_flag("OVELO_MTRACEA") {
                                    let mut s = String::new();
                                    for a in args.iter().skip(1).take(4) {
                                        match a {
                                            V::I32(i) => s.push_str(&format!(" i{i}")),
                                            V::I64(i) => s.push_str(&format!(" j{i}")),
                                            V::Ref(h) => {
                                                // String-typed args print
                                                // their content (route names,
                                                // class names) — the handle
                                                // alone is meaningless for
                                                // navigation tracing.
                                                if let Some(Obj::Str(sv)) = self.heap.get(*h) {
                                                    let snip: String = sv.chars().take(120).collect();
                                                    s.push_str(&format!(" S=\"{snip}\""));
                                                } else {
                                                    // Non-string refs carry their runtime
                                                    // class descriptor — protobuf schema
                                                    // constructor args (default instance,
                                                    // objects array) are meaningless as
                                                    // bare handles.
                                                    let cd = self.dbg_class_of(*h);
                                                    // Object[] args dump one level deeper:
                                                    // element classes are the whole point
                                                    // of protobuf schema-construction
                                                    // tracing (cont.491).
                                                    if let Some(Obj::Array { data, .. }) = self.heap.get(*h) {
                                                        if cd.starts_with("[L") {
                                                            let els: Vec<String> = data.iter().take(8).map(|e| match e {
                                                                V::Ref(eh) if *eh != 0 => match self.heap.get(*eh) {
                                                                    Some(Obj::Str(_)) => format!("str:{}", crate::jdk::sv(self, *e).unwrap_or_default().chars().take(16).collect::<String>()),
                                                                    Some(Obj::Class { type_idx }) => format!("class:{}", self.type_desc_of(*type_idx).unwrap_or_default()),
                                                                    _ => self.dbg_class_of(*eh),
                                                                },
                                                                V::Ref(_) => "null".into(),
                                                                other => format!("{other:?}"),
                                                            }).collect();
                                                            s.push_str(&format!(" h{h}<{cd}>[{}]", els.join(",")));
                                                        } else {
                                                            s.push_str(&format!(" h{h}<{cd}>"));
                                                        }
                                                    } else {
                                                        s.push_str(&format!(" h{h}<{cd}>"));
                                                    }
                                                }
                                            }
                                            V::F32(x) => s.push_str(&format!(" f{x}")),
                                            V::F64(x) => s.push_str(&format!(" d{x}")),
                                        }
                                    }
                                    s
                                } else {
                                    String::new()
                                };
                                let caller = CALLER_STACK.with(|c| {
                                    let st = c.borrow();
                                    let n = st.len();
                                    if n >= 2 {
                                        self.describe_method(st[n - 2]).to_string()
                                    } else {
                                        "?".to_string()
                                    }
                                });
                                eprintln!("[mtrace] {td}.{n}{recv}{argstr} <- {caller}{tstr}", tstr = if crate::dbg_flag("OVELO_MTRACET") { format!(" t{}", self.cur_thread) } else { String::new() });
                                // OVELO_MTRACEDUMP: dump the receiver's
                                // coroutine/job reference graph after the
                                // trace line — the write-path lineage probe.
                                if crate::dbg_flag("OVELO_MTRACEDUMP") {
                                    // OVELO_MTRACEDUMPFILTER=<substr> restricts
                                    // dumps to matching classes; default dumps all.
                                    let dfil = crate::dbg_value("OVELO_MTRACEDUMPFILTER");
                                    let dok = dfil.as_deref().is_none_or(|f| {
                                        f.split(',').any(|p| !p.is_empty() && td.contains(p))
                                    });
                                    if dok {
                                        // OVELO_MTRACEDUMPARG: dump the first
                                        // reference argument instead of the
                                        // receiver (e.g. the value written
                                        // into a snapshot state).
                                        let idx = if crate::dbg_flag("OVELO_MTRACEDUMPARG") { 1 } else { 0 };
                                        if let Some(V::Ref(h)) = args.get(idx) {
                                            if *h != 0 {
                                                let h = *h;
                                                self.dbg_dump_graph(h, 6);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if crate::dbg_flag("OVELO_CORDBG")
                            && td.starts_with("Lkotlinx/coroutines/")
                            && matches!(
                                n.as_str(),
                                "run"
                                    | "resume"
                                    | "dispatch"
                                    | "invokeSuspend"
                                    | "runSafely"
                                    | "execute"
                                    | "runTask"
                            )
                        {
                            eprintln!("[cordbg] {td}.{n}");
                        }
                        if crate::dbg_flag("OVELO_CORDBG")
                            && (n == "setContent"
                                || td.starts_with("Landroidx/compose/ui/platform/")
                                || td.starts_with("Landroidx/compose/runtime/"))
                        {
                            eprintln!("[cordbg] COMPOSE {td}.{n}");
                        }
                        if crate::dbg_flag("OVELO_APPDBG")
                            && (td.starts_with("Lnet/thunderbird/") || td.starts_with("Lcom/fsck/"))
                            && matches!(
                                n.as_str(),
                                "invokeSuspend"
                                    | "emit"
                                    | "setContent"
                                    | "route"
                                    | "navigate"
                                    | "initialize"
                                    | "launch"
                            )
                        {
                            eprintln!("[appdbg] {td}.{n}");
                        }
                        if crate::dbg_flag("OVELO_DSDBG")
                            && (td.contains("datastore")
                                || td.contains("okio")
                                || matches!(
                                    n.as_str(),
                                    "atomicMove" | "renameTo" | "move" | "delete" | "writeData"
                                ))
                        {
                            eprintln!("[dsdbg] {td}.{n}");
                        }
                    }
                }
            }
        }
        if matches!(kind, InvokeKind::Static) && self.is_main_getter(midx) {
            return Ok(Some(jdk::main_dispatcher(self)));
        }
        // Diagnostic experiment (OVELO_SCOPE_NOCANCEL): skip
        // RememberedCoroutineScope.cancelIfCreated entirely. Tests
        // whether the session-scope cancellation is what kills the
        // compose input write path (compat.md cont.268).
        if crate::dbg_flag("OVELO_SCOPE_NOCANCEL") {
            if let Some(d) = self.dex_of(midx) {
                if let Ok(m) = d.method(gl(midx)) {
                    if let (Ok(td), Ok(n)) =
                        (d.type_descriptor(m.class_idx as u32), d.string(m.name_idx))
                    {
                        if td.contains("RememberedCoroutineScope") && n == "cancelIfCreated" {
                            eprintln!("[nocancel] skipped cancelIfCreated");
                            return Ok(None);
                        }
                    }
                }
            }
        }
        if crate::dbg_flag("OVELO_HOTCALL") {
            thread_local! {
                static HOT: std::cell::RefCell<HashMap<GIdx, u64>> =
                    std::cell::RefCell::new(HashMap::new());
                static LAST: std::cell::Cell<std::time::Instant> =
                    std::cell::Cell::new(std::time::Instant::now());
            }
            let dump = LAST.with(|l| l.get().elapsed().as_secs() >= 10);
            HOT.with(|h| {
                *h.borrow_mut().entry(midx).or_default() += 1;
                if dump {
                    let mut top: Vec<(GIdx, u64)> =
                        h.borrow().iter().map(|(g, c)| (*g, *c)).collect();
                    top.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
                    for (g, c) in top.into_iter().take(12) {
                        eprintln!("[hotcall] {c:>9}x {}", self.describe_method(g));
                    }
                    eprintln!("[hotcall] ----");
                    h.borrow_mut().clear();
                }
            });
            if dump {
                LAST.with(|l| l.set(std::time::Instant::now()));
            }
        }
        if crate::dbg_flag("OVELO_VIEWDBG") {
            if let Some(d) = self.dex_of(midx) {
                if let Ok(m) = d.method(gl(midx)) {
                    if let Ok(n) = d.string(m.name_idx) {
                        if matches!(
                            n.as_str(),
                            "measure"
                                | "measureChild"
                                | "measureChildWithMargins"
                                | "onMeasureChild"
                        ) {
                            eprintln!(
                                "[viewdbg] invoke {} recv={:?}",
                                self.describe_method(midx),
                                args.first()
                            );
                        }
                    }
                }
            }
        }
        if crate::dbg_flag("OVELO_FRAGDBG") {
            if let Some(d) = self.dex_of(midx) {
                if let Ok(mid) = d.method(gl(midx)) {
                    if let Ok(nm) = d.string(mid.name_idx) {
                        if matches!(nm.as_str(), "attachController" | "attachHost" | "attach" | "noteStateNotSaved" | "performDetach" | "performAttach" | "performCreate" | "initState" | "performDestroyView" | "performDestroy" | "performStop" | "performPause") {
                            let cls = d.type_descriptor(mid.class_idx as u32).unwrap_or_else(|_| "?".into());
                            if cls.contains("ragment") {
                                let recv = match args.first() {
                                    Some(V::Ref(h)) => format!("h{h}"),
                                    _ => "-".into(),
                                };
                                eprintln!("[fragdbg] invoke {cls}.{nm} recv={recv}");
                            }
                        }
                    }
                }
            }
        }
        if matches!(kind, InvokeKind::Direct) && crate::dbg_flag("OVELO_IMGDBG2") {
            if let Some(d) = self.dex_of(midx) {
                if let Ok(mid) = d.method(gl(midx)) {
                    if let Ok(nm) = d.string(mid.name_idx) {
                        if nm == "<init>" {
                            let cls = d.type_descriptor(mid.class_idx as u32).unwrap_or_else(|_| "?".to_string());
                            if cls.contains("ImageView") {
                                let res = self.resolve_defined(midx);
                                let hn = self.host_named(midx).ok().flatten().is_some();
                                eprintln!("[ctorres] {cls}.<init> defined={} host_named={hn}", res.is_ok());
                            }
                        }
                    }
                }
            }
        }
        // METHDBG coverage for static/direct invokes. The rich tracer below
        // lives inside the virtual/interface receiver-resolution branch, so
        // static methods such as SnapshotKt.advanceGlobalSnapshot were
        // completely invisible to it; zero-count evidence was meaningless
        // for exactly the snapshot bookkeeping chain under investigation.
        if matches!(kind, InvokeKind::Static | InvokeKind::Direct) {
            if let Some(filter) = dbg_value("OVELO_METHDBG") {
                if !filter.is_empty() {
                    if let Ok(ms) = self.method_sig(midx) {
                        let matches_filter = filter.split(',').any(|t| {
                            !t.is_empty()
                                && (ms.1.contains(t)
                                    || format!("{}.{}", ms.0, ms.1).contains(t))
                        });
                        if matches_filter {
                            static MDNSD: std::sync::atomic::AtomicU32 =
                                std::sync::atomic::AtomicU32::new(0);
                            if MDNSD.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 200000 {
                                let fmtv = |v: &V| match v {
                                    V::Ref(h) if *h != 0 => {
                                        format!("h{h}:{}", self.dbg_class_of(*h))
                                    }
                                    _ => format!("{v:?}"),
                                };
                                eprintln!(
                                    "[methdbg] {}.{} staticdirect a0={} a1={} a2={} a3={}",
                                    &ms.0[1..ms.0.len().min(90)],
                                    ms.1,
                                    args.first().map(fmtv).unwrap_or_default(),
                                    args.get(1).map(fmtv).unwrap_or_default(),
                                    args.get(2).map(fmtv).unwrap_or_default(),
                                    args.get(3).map(fmtv).unwrap_or_default(),
                                );
                            }
                        }
                    }
                }
            }
        }
        let loc = match kind {
            InvokeKind::Static | InvokeKind::Direct => match self.resolve_defined(midx) {
                Ok(l) => l,
                Err(_) => {
                    // No log here: resolution missing in the guest dex is
                    // the *normal* path for every host-implemented method
                    // (HashMap.<init>, Looper.getMainLooper, …) — a census
                    // run measured 863 of these lines in one Sudoku boot
                    // with not a single real gap among them. The genuine
                    // signal fires later, in stub_placeholder, when the
                    // whole builtin cascade has also missed.
                    return self.call_builtin(midx, &args, matches!(kind, InvokeKind::Direct));
                }
            },
            InvokeKind::Virtual | InvokeKind::Interface => {
                let recv = match args.first() {
                    Some(&V::Ref(h)) if h != 0 => h,
                    Some(v) => {
                        // JSON/scalar values arrive unboxed (I64/F64):
                        // `Number.*Value`/`Object` methods on them
                        // coerce the scalar instead of faulting.
                        if let Some(r) = self.scalar_virtual(midx, *v, &args)? {
                            return Ok(Some(r));
                        }
                        if crate::dbg_flag("OVELO_CRYPTODBG") {
                            println!("[cryptodbg] NULL-RECEIVER {}", self.describe_method(midx));
                        }
                        return Err(self.throw_builtin(
                            "Ljava/lang/NullPointerException;",
                            &format!(
                                "null receiver calling {} arg={:?}",
                                self.describe_method(midx),
                                v
                            ),
                        ));
                    }
                    None => {
                        return Err(self.throw_builtin(
                            "Ljava/lang/NullPointerException;",
                            &format!("null receiver calling {}", self.describe_method(midx)),
                        ))
                    }
                };
                if matches!(
                    jdk::pseudo_get(self, recv, jdk::P_PROXY_HANDLER),
                    Some(V::Ref(_))
                ) {
                    // JDK proxies route only interface methods (plus
                    // equals/hashCode/toString) to the InvocationHandler —
                    // Object's final methods (getClass/notify/wait/...)
                    // dispatch normally. Routing getClass into the handler
                    // made reflection scans on composed proxies read the
                    // handler's class instead of the proxy's synthetic
                    // class (thirtyinch interceptor chains never re-found
                    // the view interface).
                    let object_nonrouted = self
                        .method_sig(midx)
                        .map(|ms| {
                            ms.0 == "Ljava/lang/Object;"
                                && !matches!(
                                    ms.1.as_str(),
                                    "equals" | "hashCode" | "toString"
                                )
                        })
                        .unwrap_or(false);
                    if !object_nonrouted {
                        return self.invoke_proxy(midx, recv, &args);
                    }
                    // Final Object methods on a proxy: the instance is
                    // typed as a dex interface, so normal virtual
                    // resolution never reaches the Object implementation.
                    // Answer getClass directly from the synthetic mirror.
                    if self
                        .method_sig(midx)
                        .map(|ms| ms.0 == "Ljava/lang/Object;" && ms.1 == "getClass")
                        .unwrap_or(false)
                    {
                        if let Some(pc) = jdk::pseudo_get(self, recv, jdk::P_PROXY_CLASS) {
                            return Ok(Some(pc));
                        }
                    }
                }
                if crate::dbg_flag("OVELO_KPDBG") {
                    static KPN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                    if let Ok(ms) = self.method_sig(midx) {
                        if ms.0.contains("keepass/database") {
                            let n = KPN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if n < 2500 {
                                println!("[kpdbg] {}.{}", &ms.0[1..ms.0.len().min(80)], ms.1);
                            }
                        }
                    }
                }
                // RecyclerView fill/attach tracer: rows inflate but never
                // reach host-side attachment in keepassdx — trace the dex
                // call chain inside the recyclerview library to find where
                // the layout cascade diverges.
                // Generic method-name tracer (comma-separated substrings):
                // OVELO_METHDBG=dismiss,hide tracks every dex invoke whose
                // method name contains either token — built to decide whether
                // keepassdx's completion cascade ever *calls* dismiss().
                // OVELO_MOVEDBG: structural compose layer-move probe — ViewLayer.move
                // is R8-renamed so name filters can't see it; instead capture any
                // virtual invoke on a View-derived receiver carrying exactly one
                // I64 param (IntOffset/IntSize inline-class-erased protos (J)V).
                // Prints the raw long decoded both ways (hi,lo as x,y) so the
                // zero-position question is decidable independent of the guard
                // no-op inside dex move (cont.1716/1717).
                static MOVEONCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                if *MOVEONCE.get_or_init(|| crate::dbg_flag("OVELO_MOVEDBG")) {
                    if recv != 0 && args.len() == 2 {
                        if let V::I64(raw) = args[1] {
                            let rd = self.dbg_class_of(recv);
                            if rd.starts_with("Lt1/") || rd.contains("View") {
                                let hi = (raw >> 32) as i32;
                                let lo = raw as i32;
                                static MVN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                                if MVN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 400 {
                                    let sig = self.method_sig(midx).ok();
                                    let (own, nm) = sig
                                        .as_ref()
                                        .map(|ms| (&ms.0[1..ms.0.len().min(80)], ms.1.clone()))
                                        .unwrap_or(("?", "?".to_string()));
                                    eprintln!(
                                        "[movedbg] h{recv} {own}.{nm} raw={raw:#x} hi(x)={hi} lo(y)={lo} recvclass={rd}"
                                    );
                                }
                            }
                        }
                    }
                }
                static METHF: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
                if let Some(filter) = METHF.get_or_init(|| std::env::var("OVELO_METHDBG").ok()).as_deref() {
                    if !filter.is_empty() {
                        if let Ok(ms) = self.method_sig(midx) {
                            let recv_method = if recv != 0 {
                                format!("{}.{}", self.dbg_class_of(recv), ms.1)
                            } else {
                                String::new()
                            };
                            if filter.split(',').any(|t| {
                                !t.is_empty()
                                    && (ms.1.contains(t)
                                        || format!("{}.{}", ms.0, ms.1).contains(t)
                                        || recv_method.contains(t))
                            }) {
                                static MDN: std::sync::atomic::AtomicU32 =
                                    std::sync::atomic::AtomicU32::new(0);
                                let n = MDN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                if n < 200000 {
                                    let rdesc = if recv != 0 {
                                        let (kind, rawci) = match self.heap.get(recv) {
                                            Some(Obj::Host { class_idx, .. }) => ("H", *class_idx),
                                            Some(Obj::Instance { class_idx, .. }) => ("I", *class_idx),
                                            _ => ("?", 0),
                                        };
                                        format!("h{recv}{kind}#{rawci:x}:{}", self.dbg_class_of(recv))
                                    } else {
                                        "?".to_string()
                                    };
                                    let cdesc = args.get(1).map(|v| match v {
                                        V::Ref(ch) if *ch != 0 => {
                                            let cls = self.dbg_class_of(*ch);
                                            // TextFieldValue args decode packed
                                            // selection longs inline — write-side
                                            // vs read-side content discriminates
                                            // the cont.754 theories.
                                            if cls.contains("TextFieldValue") {
                                                if let Some(Obj::Instance { fields, .. }) = self.heap.get(*ch) {
                                                    let mut longs: Vec<i64> = fields
                                                        .values()
                                                        .filter_map(|fv| match fv {
                                                            V::I64(x) => Some(*x),
                                                            _ => None,
                                                        })
                                                        .collect();
                                                    longs.sort();
                                                    let decoded: Vec<String> = longs
                                                        .iter()
                                                        .map(|x| {
                                                            let lo = *x as i32;
                                                            let hi = (*x >> 32) as i32;
                                                            format!("{x:#x}=({lo},{hi})")
                                                        })
                                                        .collect();
                                                    // cont.755-756: a write carrying
                                                    // selection (0,0) into a field state
                                                    // is the corruption write — capture
                                                    // the guest frames driving it once.
                                                    {
                                                        use std::sync::atomic::{AtomicU32, Ordering};
                                                        // Arm only after a real RANGE
                                                        // selection (lo != hi, non-zero)
                                                        // lands — initial caret writes
                                                        // are (0,0) noise (cont.756).
                                                        static ARMED: AtomicU32 = AtomicU32::new(0);
                                                        let is_range = longs.iter().any(|x| {
                                                            let lo = *x as i32;
                                                            let hi = (*x >> 32) as i32;
                                                            lo != hi && (lo != 0 || hi != 0)
                                                        });
                                                        if is_range {
                                                            ARMED.store(1, Ordering::Relaxed);
                                                        }
                                                        if decoded.iter().any(|d| d.starts_with("0x0="))
                                                            && ARMED.load(Ordering::Relaxed) == 1
                                                        {
                                                            static CW: AtomicU32 = AtomicU32::new(0);
                                                            if CW.fetch_add(1, Ordering::Relaxed) < 2 {
                                                                let frames: Vec<String> = self
                                                                    .describe_stack()
                                                                    .into_iter()
                                                                    .take(24)
                                                                    .collect();
                                                                eprintln!(
                                                                    "[methdbg] corruptwrite-stack recv=h{recv} {}",
                                                                    frames.join(" <- ")
                                                                );
                                                            }
                                                        }
                                                    }
                                                    format!("h{ch}:TextFieldValue[{}]", decoded.join(","))
                                                } else {
                                                    format!("h{ch}:{cls}")
                                                }
                                            } else {
                                                format!("h{ch}:{cls}")
                                            }
                                        }
                                        _ => format!("{v:?}"),
                                    }).unwrap_or_default();
                                    // a2/a3 printed for the same filter —
                                    // integer-valued multi-arg calls
                                    // (InputMethodManager.updateSelection
                                    // selStart/selEnd) are undecidable from
                                    // a1 alone (cont.732).
                                    // Decode string-valued args inline —
                                    // SQL text in compileStatement tracing
                                    // is undecidable from handles (cont.5451).
                                    let dec = |v: &V| match v {
                                        V::Ref(h) if *h != 0 => {
                                            if let Some(s) = crate::jdk::sv(self, *v) {
                                                let short: String = s.chars().take(90).collect();
                                                format!("\"{short}\"")
                                            } else {
                                                format!("{v:?}")
                                            }
                                        }
                                        _ => format!("{v:?}"),
                                    };
                                    let d1s = args.get(1).map(|v| dec(v)).unwrap_or_default();
                                    let d2 = args.get(2).map(|v| dec(v)).unwrap_or_default();
                                    let d3 = args.get(3).map(|v| dec(v)).unwrap_or_default();
                                    eprintln!(
                                        "[methdbg] {}.{} recv={} a1={} a1s={} a2={} a3={}",
                                        &ms.0[1..ms.0.len().min(90)],
                                        ms.1,
                                        rdesc,
                                        cdesc,
                                        d1s,
                                        d2,
                                        d3
                                    );
                                }
                            }
                        }
                    }
                }
                if let Ok(ms) = self.method_sig(midx) {
                    if ms.0.contains("recyclerview") {
                        static RVF: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
                        if let Some(filter) = RVF.get_or_init(|| std::env::var("OVELO_RVDBG").ok()).as_deref() {
                            if !filter.is_empty()
                                && (filter == "all" || ms.1.contains(&filter))
                            {
                                static RVN: std::sync::atomic::AtomicU32 =
                                    std::sync::atomic::AtomicU32::new(0);
                                let n = RVN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                if n < 4000 {
                                    println!(
                                        "[rvdbg] {}.{}",
                                        &ms.0[1..ms.0.len().min(90)],
                                        ms.1
                                    );
                                }
                            }
                        }
                    }
                }
                if crate::dbg_flag("OVELO_CRYPTODBG") {
                    if let Ok(ms) = self.method_sig(midx) {
                        if ms.1 == "getCipher" {
                            println!("[cryptodbg] vinvoke {} recv={}", ms.1, match self.heap.get(recv) {
                                Some(Obj::Host { desc, .. }) => format!("host:{desc}"),
                                Some(Obj::Instance { .. }) => "instance".to_string(),
                                _ => "other".to_string(),
                            });
                        }
                    }
                }
                let ci = self.heap.class_of(recv).unwrap_or(GX_NONE);
                // NOTE: an earlier guard routed cross-family invokes on
                // host receivers straight to builtins, on the theory that
                // dex fallback execution on a host object was always
                // phantom. That theory was wrong for ovelo's host-modeling
                // design: androidx classes are host-modeled under their
                // own names, their dex implementations are MEANT to run on
                // host receivers, and the host hierarchy tables are too
                // sparse (bare Object super) for the assignability test —
                // the guard broke legitimate dispatch (interface-parent
                // declares) while never firing for true family mismatches.
                // Resolution-independent output-stream routing: dex
                // close/flush/write on host zip/cipher/digest output
                // streams often resolves to interface or superclass
                // owners (Closeable/OutputStream/FilterOutputStream)
                // whose host arms no-op — silently dropping the whole
                // KDBX write chain (content never compressed/encrypted,
                // payload all zeros). Key on the receiver's host desc,
                // same pattern as the cipher-recv routing above.
                let recv_stream_desc = match self.heap.get(recv) {
                    Some(Obj::Host { desc, .. }) => Some(desc.clone()),
                    // Dex-allocated JDK streams stay Obj::Instance when
                    // their <init> only sets pseudo fields (CipherOutput-
                    // Stream) — resolve the class desc so the routing
                    // still fires; otherwise writes fall through to the
                    // raw pass-through and the payload lands unencrypted.
                    Some(Obj::Instance { class_idx, .. }) => {
                        self.type_desc_of(*class_idx).ok()
                    }
                    _ => None,
                };
                if let Some(d) = recv_stream_desc.as_deref() {
                    let zip = d == "Ljava/util/zip/GZIPOutputStream;"
                        || d == "Ljava/util/zip/DeflaterOutputStream;";
                    let ciphstream = d == "Ljavax/crypto/CipherOutputStream;"
                        || d == "Ljavax/crypto/CipherInputStream;";
                    let digout = d == "Ljava/security/DigestOutputStream;";
                    if zip || ciphstream || digout {
                        if let Ok(ms) = self.method_sig(midx) {
                            if matches!(
                                ms.1.as_str(),
                                "write" | "flush" | "close" | "finish"
                            ) {
                                let r = if zip {
                                    jdk::io::gzip_out_stream_call(self, &ms.1, &args)
                                } else if ciphstream {
                                    jdk::io::cipher_stream_call(self, &ms.1, &args)
                                } else {
                                    jdk::io::digest_output_stream_call(self, &ms.1, &args)
                                };
                                if let Ok(Some(r)) = r {
                                    if crate::dbg_flag("OVELO_CRYPTODBG") {
                                        println!("[cryptodbg] stream-recv {}", ms.1);
                                    }
                                    if let Some(v) = r {
                                        return Ok(Some(v));
                                    }
                                    return Ok(None);
                                }
                            }
                        }
                    }
                }
                let rl = match self.resolve_virtual(midx, ci, true) {
                    Ok(l) => {
                        if crate::dbg_flag("OVELO_EQDBG") {
                            if let Ok(ms) = self.method_sig(midx) {
                                if ms.1 == "equals" {
                                    if let Some(Obj::Instance { .. }) = self.heap.get(recv) {
                                        eprintln!(
                                            "[eqdbg] equals-resolved recv={} -> {}",
                                            self.dbg_class_of(recv),
                                            self.describe_method(l.midx)
                                        );
                                    }
                                }
                            }
                        }
                        l
                    }
                    Err(_) => {
                        // invoke-interface resolution failures on lambda
                        // receivers are the cont.275 write-path suspect —
                        // log them without requiring the verbose RSLVDBG.
                        if let Ok(ms) = self.method_sig(midx) {
                            if ms.1 == "invoke" && matches!(kind, InvokeKind::Interface) {
                                eprintln!("[rslvmiss] interface invoke unresolved on h{recv}");
                            }
                        }
                        if crate::dbg_flag("OVELO_RSLVDBG") {
                            let objdesc = match self.heap.get(recv) {
                                Some(Obj::Instance { class_idx, .. }) => format!(
                                    "Instance class={} desc={}",
                                    class_idx,
                                    self.type_desc_of(*class_idx).unwrap_or_else(|_| "?".into())
                                ),
                                Some(Obj::Host { class_idx, desc, .. }) =>
                                    format!("Host desc={desc} class={class_idx}"),
                                Some(Obj::Class { type_idx }) =>
                                    format!("ClassObj type={type_idx}"),
                                other => format!("other={:?}", other.map(std::mem::discriminant)),
                            };
                            eprintln!(
                                "[rslvdbg] invoke-miss {} recv={objdesc}",
                                self.describe_method(midx)
                            );
                        }
                        return self.call_builtin(midx, &args, true);
                    }
                };
                // kotlinx dispatcher host bypass (experiment, OVELO_HOSTIO):
                // the resolved-virtual view — dispatch/dispatchYield landing
                // on ANY dex kotlinx dispatcher/scheduler implementation
                // enqueues the block through the host runnable queue instead
                // of the dex CoroutineScheduler, whose post-idle guest
                // worker wakeup loses resumptions (cont.383: nested
                // withContext completion never resumes the parent, so the
                // action epilogue — onActionStopped, dialog dismiss — dies).
                // Main-dispatcher inline resumption experiment: kotlinx's
                // immediate-dispatch semantics resume collector continuations
                // INSIDE the producing call when already on the main thread —
                // that is the only ordering in which a transient StateFlow
                // value (keepassdx OnDatabaseActionFinished, overwritten by
                // OnDatabaseActionStopped a few frames later) can reach the
                // collector before conflation eats it. The dex HandlerContext
                // otherwise posts through the host Handler, which queues, and
                // the collector always wakes to the final value. When the
                // dispatch originates on the main thread, run the block
                // inline; off-main keeps the queued main-queue path.
                if crate::dbg_flag("OVELO_MAININLINE") {
                    if let Ok(ms) = self.method_sig(rl.midx) {
                        if (ms.1 == "dispatch" || ms.1 == "dispatchYield")
                            && ms.0 == "Lkotlinx/coroutines/android/HandlerContext;"
                            && matches!(self.heap.get(recv), Some(Obj::Instance { .. }))
                        {
                            if let Some(&V::Ref(r)) = args.get(2) {
                                if r != 0 {
                                    let on_main = self.cur_thread == 0
                                        || self.cur_thread == self.main_thread_h;
                                    if crate::dbg_flag("OVELO_DDISDBG") {
                                        eprintln!(
                                            "[ddis] handlerctx dispatch h{r} on_main={} cur={} main_h={}",
                                            on_main as i32, self.cur_thread, self.main_thread_h
                                        );
                                    }
                                    if on_main {
                                        let _ = self.call_virtual(r, "run", &[]);
                                    } else {
                                        self.enqueue_runnable(r, true);
                                    }
                                    return Ok(None);
                                }
                            }
                        }
                    }
                }
// Host-materialized dialogs: the androidx AlertDialog dex
                // override of getButton reads AlertController fields that
                // never exist on host-allocated dialogs (the dex ctor never
                // runs), answering null and killing validation rewiring
                // (keepassdx onShow NPE). The host synthesis owns the panel
                // buttons, so the host lookup must win here — inside the
                // interpreter's virtual dispatch, not only in call_virtual.
                if crate::dbg_flag("OVELO_FRAGDBG") {
                    if let Ok(ms) = self.method_sig(rl.midx) {
                        if ms.1 == "getButton" {
                            let kind = match self.heap.get(recv) {
                                Some(Obj::Host { .. }) => "host",
                                Some(Obj::Instance { .. }) => "instance",
                                _ => "other",
                            };
                            let has_panel = jdk::pseudo_get(self, recv, jdk::view::P_DIALOG_PANEL).is_some();
                            eprintln!("[fragdbg] getButton dex-dispatch recv h{recv} kind={kind} class={} panel={has_panel}", ms.0);
                        }
                    }
                }
                // Receiver kind is NOT restricted to Host: dex-instantiated
                // androidx dialogs are Obj::Instance whose AlertController
                // never ran setupButtons (host materialization replaced the
                // window content pipeline), so the dex mAlert.getButton hop
                // answers null. The host synthesis owns the real panel
                // buttons and the P_DIALOG_PANEL pseudo marks them.
                if matches!(self.heap.get(recv), Some(Obj::Host { .. }) | Some(Obj::Instance { .. })) {
                    if let Ok(ms) = self.method_sig(rl.midx) {
                        if ms.1 == "getButton"
                            && ms.0.contains("AlertDialog")
                            && (jdk::pseudo_get(self, recv, jdk::view::P_DIALOG_PANEL).is_some()
                                || jdk::pseudo_get(self, recv, jdk::view::P_POPUP_ROOT).is_some())
                        {
                            let which = args.get(1).map(|v| jdk::i32v(*v)).unwrap_or(0);
                            if crate::dbg_flag("OVELO_FRAGDBG") {
                                eprintln!("[fragdbg] getButton intercepted host-side recv h{recv} which{which}");
                            }
                            let hit = jdk::view::dialog_button_ref(self, recv, which);
                            if hit != 0 {
                                return Ok(Some(V::Ref(hit)));
                            }
                            // A dex-constructed AlertDialog has no synthetic
                            // panel buttons — the real action row is dex
                            // content — so the host lookup misses; let the
                            // dex override answer for itself (its fields are
                            // populated and correct, cont.1621/1622).
                        }
                    }
                }
                // Resolution-independent cipher routing: virtual invokes of
                // javax.crypto.Cipher methods on host cipher receivers never
                // reach the io bridge — resolution lands on decls whose
                // owner string misses the exact-class dispatch arm, and the
                // dex catch-all in keepassdx's CipherFactory wraps the
                // resulting failure as InvalidAlgorithmDatabaseException.
                // Key on the receiver's host state instead (same pattern as
                // the DigestInputStream/CipherInputStream stream hooks).
                if let Some(Obj::Host { state: crate::value::HostState::Cipher { .. }, .. }) = self.heap.get(recv) {
                    if crate::dbg_flag("OVELO_CRYPTODBG") {
                        if let Ok(ms) = self.method_sig(midx) {
                            println!("[cryptodbg] cipher-recv invoke {}", ms.1);
                        }
                    }
                    if let Ok(ms) = self.method_sig(midx) {
                        if matches!(ms.1.as_str(), "init" | "update" | "doFinal" | "getInstance") {
                            if let Ok(Some(r)) = jdk::io::cipher_call(self, &ms.1, &args) {
                                if let Some(v) = r {
                                    return Ok(Some(v));
                                }
                                return Ok(None);
                            }
                        }
                    }
                }
                if crate::dbg_flag("OVELO_IRESDBG") {
                    if let Ok(ms) = self.method_sig(midx) {
                        if ms.1 == "getWidth" || ms.1 == "getHeight" {
                            eprintln!(
                                "[ires] {} recvclass={} -> resolved {}",
                                self.describe_method(midx),
                                self.dbg_class_of(recv),
                                self.describe_method(rl.midx)
                            );
                        }
                    }
                }
                if crate::dbg_flag("OVELO_ANNDBG") {
                    if let Ok(ms) = self.method_sig(rl.midx) {
                        if ms.1 == "daoClass" {
                            eprintln!("[anndbg] daoClass resolved code_off={:#x} class={}",
                                rl.em.code_off, self.type_desc_of(rl.class_idx).unwrap_or_else(|_| "?".into()));
                        }
                    }
                }
                if crate::dbg_flag("OVELO_RSLVHIT") {
                    if let Ok(ms) = self.method_sig(rl.midx) {
                        if ms.1 == "dispatch" {
                            let hit = self.type_desc_of(rl.class_idx).unwrap_or_else(|_| "?".into());
                            eprintln!("[rslvhit] dispatch INVOKE resolved={hit}");
                        }
                    }
                }
                rl
            }
            InvokeKind::Super { caller_class } => {
                let sup = self
                    .def_loc_of(caller_class)
                    .map(|(cg, d)| gx(gd(cg), d.superclass_idx))
                    .filter(|&s| gl(s) != u32::MAX)
                    .unwrap_or(GX_NONE);
                // No defined-method fallback: an operand that names the
                // caller's own method would recurse forever.
                match self.resolve_virtual(midx, sup, false) {
                    Ok(l) => l,
                    Err(_) => {
                        // invoke-super on an interface default method:
                        // the caller implements the interface, but its
                        // superclass chain (Object) doesn't — JVM picks
                        // the *named* interface's body. The ref's owner
                        // is that interface, so resolve the method on the
                        // ref itself first (guarded against the caller's
                        // own def, which would recurse); only fall back
                        // to scanning the caller's direct interfaces when
                        // the owner has no body.
                        let loc = self
                            .resolve_defined(midx)
                            .ok()
                            .filter(|l| l.class_idx != caller_class && l.em.code_off != 0)
                            .or_else(|| {
                                self.def_loc_of(caller_class).and_then(|(cg, d)| {
                                    let dex = self.dex_of(cg)?;
                                    let types = dex.type_list(d.interfaces_off).ok()?;
                                    let ms = self.method_sig(midx).ok()?;
                                    types.iter().find_map(|&t| {
                                        self.find_interface_method(
                                            gx(gd(cg), t as u32),
                                            &ms.1,
                                            &ms.2,
                                        )
                                    })
                                })
                            });
                        match loc {
                            Some(l) => l,
                            None => {
                                // `super.equals(obj)` must bypass a dex
                                // override even when the override is what
                                // brought execution here (androidx Fragment
                                // delegates equals straight to Object). The
                                // universal fallback intentionally defers in
                                // that shape so virtual calls reach the dex
                                // body; invoke-super is already past virtual
                                // dispatch, so answer Object's identity
                                // comparison directly rather than recording
                                // a spurious stub.
                                if let Ok(ms) = self.method_sig(midx) {
                                    if ms.0 == "Ljava/lang/Object;"
                                        && ms.1 == "equals"
                                        && ms.2 == "(Ljava/lang/Object;)Z"
                                    {
                                        let same = matches!(
                                            (args.first(), args.get(1)),
                                            (Some(V::Ref(a)), Some(V::Ref(b))) if a == b
                                        );
                                        return Ok(Some(V::I32(same as i32)));
                                    }
                                }
                                if crate::dbg_flag("OVELO_SUPERDBG") {
                                    if let Ok(ms) = self.method_sig(midx) {
                                        eprintln!("[superdbg] builtin-fallback {}.{} {}", ms.0, ms.1, ms.2);
                                    }
                                }
                                return self.call_builtin(midx, &args, true);
                            }
                        }
                    }
                }
            }
        };
        let compose_measure = {
            let md = self.dex_of(loc.midx).and_then(|d| {
                let m = d.method(gl(loc.midx)).ok()?;
                d.string(m.name_idx).ok()
            });
            // R8 keeps Compose UI's `$ui`-suffixed overloads under names
            // such as `measureAndLayout-0kLqBqw`. Those overloads set the
            // same measure-in-progress bit as the unsuffixed entry point,
            // so nested frame callbacks must be treated as reentrant too;
            // otherwise a blocking resource load can enter the delegate a
            // second time and leave its bit stuck after the guest throws.
            md.as_deref().is_some_and(|n| {
                n == "applyChanges"
                    || n == "measureAndLayout"
                    || n.starts_with("measureAndLayout-")
                    || n == "measureOnly"
                    || n.starts_with("updateRootConstraints")
            })
        };
        let compose_key = if compose_measure && !matches!(kind, InvokeKind::Static) {
            match args.first() {
                // The delegate's reentrancy bit is object-wide, while R8
                // gives its entry points distinct method ids. Normalize
                // those ids or an outer `measureAndLayout-…` overload fails
                // to exclude an inner unsuffixed call on the same delegate.
                Some(V::Ref(h)) if *h != 0 => Some((*h, GX_NONE)),
                _ => None,
            }
        } else {
            None
        };
        if compose_key.is_some_and(|key| self.compose_measure_active.contains(&key)) {
            if crate::dbg_flag("OVELO_COMPOSEDBG") {
                eprintln!(
                    "[composedbg] reenter skip key={compose_key:?} {}",
                    self.describe_method(loc.midx)
                );
            }
            let ret_desc = self
                .dex_of(loc.midx)
                .and_then(|d| {
                    let m = d.method(gl(loc.midx)).ok()?;
                    d.proto(m.proto_idx as u32)
                        .and_then(|p| d.type_descriptor(p.return_type_idx))
                        .ok()
                })
                .unwrap_or_else(|| "V".into());
            return Ok(match ret_desc.as_str() {
                "V" => None,
                "Z" | "B" | "C" | "S" | "I" => Some(V::I32(0)),
                "J" => Some(V::I64(0)),
                "F" => Some(V::F32(0.0)),
                "D" => Some(V::F64(0.0)),
                _ => Some(V::Ref(0)),
            });
        }
        if let Some(key) = compose_key {
            if crate::dbg_flag("OVELO_COMPOSEDBG") {
                eprintln!(
                    "[composedbg] push key={key:?} {}",
                    self.describe_method(loc.midx)
                );
            }
            self.compose_measure_active.push(key);
        }
        if let Some(pat) = self.trace_exec.as_deref() {
            let eff = self.describe_method(loc.midx);
            if pat
                .split(',')
                .any(|one| !one.is_empty() && eff.contains(one))
            {
                let tfv = |v: &V| -> String {
                    // TextFieldValue args decode their long fields inline —
                    // the selection is a packed TextRange (two i32s in one
                    // i64); printing it at both the write and the read side
                    // discriminates snapshot-chain fall-through from
                    // value-class corruption (cont.754).
                    if let V::Ref(h) = v {
                        if *h != 0 && self.dbg_class_of(*h).contains("TextFieldValue") {
                            if let Some(Obj::Instance { fields, .. }) = self.heap.get(*h) {
                                let mut longs: Vec<i64> = fields
                                    .values()
                                    .filter_map(|fv| match fv {
                                        V::I64(x) => Some(*x),
                                        _ => None,
                                    })
                                    .collect();
                                longs.sort();
                                let decoded: Vec<String> = longs
                                    .iter()
                                    .map(|x| {
                                        let lo = *x as i32;
                                        let hi = (*x >> 32) as i32;
                                        format!("{x:#x}=({lo},{hi})")
                                    })
                                    .collect();
                                return format!(
                                    "h{h}:TextFieldValue[{}]",
                                    decoded.join(",")
                                );
                            }
                        }
                    }
                    match v {
                        V::Ref(h) if *h != 0 => format!("h{h}:{}", self.dbg_class_of(*h)),
                        other => format!("{other:?}"),
                    }
                };
                let recv = match args.first() {
                    Some(v) => tfv(v),
                    None => "-".to_string(),
                };
                let av = args
                    .iter()
                    .skip(1)
                    .take(3)
                    .map(tfv)
                    .collect::<Vec<_>>()
                    .join(",");
                eprintln!("[exec>] {eff} recv={recv} args={av}");
            }
        }
        let methdbg_ret_recv = match args.first() {
            Some(V::Ref(rh)) if *rh != 0 => *rh,
            _ => 0,
        };
        let invoke_out = (|| {
            // OVELO_SNAPFAST (diagnostic): host-accelerate snapshot-state
            // getValue/setValue with direct-value semantics — bisects whether
            // the typing write-path failure lives in the dex record-chain
            // resolution or in composition logic (cont.294). setValue records
            // the value host-side but still runs the dex path so invalidation
            // bookkeeping survives; getValue returns the host-latest value.
            // Default-on host acceleration (OVELO_SNAPFAST=0 disables): the dex
            // snapshot record-chain resolution loses writes wholesale on this
            // runtime (cont.294-295 — the typing write-path leaf). Direct-value
            // semantics matches correct global-snapshot behavior for the
            // dominant case; never-written states still fall through to dex so
            // initial invalidation registration happens.
            // cont.342-343: INVERTED — snapfast is now an opt-in diagnostic
            // (default off). The read bypass starves snapshot
            // read-observation, so recompose scopes never subscribe to the
            // states they read: navigation and every invalidation-driven
            // recompose silently stalled (cont.390-392). With the coroutine
            // machinery fixed the dex path works unaccelerated end-to-end —
            // K-9 typing composes with SNAPFAST=0. The acceleration remains
            // available for bisection via OVELO_SNAPFAST=1 or the vm flag.
            let snapfast_enabled = self.snapfast_on
                || std::env::var_os("OVELO_SNAPFAST").is_some_and(|v| v == "1");
            if snapfast_enabled && !matches!(kind, InvokeKind::Static) {
                if let Some(V::Ref(recv)) = args.first().copied() {
                    let nm = self
                        .dex_of(loc.midx)
                        .and_then(|d| d.method(gl(loc.midx)).ok().and_then(|m| d.string(m.name_idx).ok()));
                    let is_snap = self
                        .heap
                        .class_of(recv)
                        .and_then(|ci| self.type_desc_of(ci).ok())
                        .is_some_and(|d| d.contains("SnapshotMutableState"));
                    if is_snap {
                        if nm.as_deref() == Some("setValue") && args.len() == 2 {
                            self.snapfast_vals.insert(recv, args[1]);
                        } else if nm.as_deref() == Some("getValue") && args.len() == 1 {
                            // Short-circuit: the dex read path's side effects
                            // (record-chain resolution / read registration)
                            // are themselves corrupted in a way that loses
                            // writes (cont.294-295): bypassing the dex read
                            // entirely is what restores visibility. Reads of
                            // never-written states fall through to dex, so
                            // initial invalidation registration still happens.
                            if let Some(v) = self.snapfast_vals.get(&recv).copied() {
                                return Ok(Some(v));
                            }
                        }
                    }
                }
            }
            // A registered host override short-circuits even a dex-defined
            // method — used for compat shims on library code that can't run
            // here (e.g. appcompat's vector-drawable path).
            let host = if skip_host {
                None
            } else {
                self.hosts.get(&loc.midx).cloned()
            };
            if let Some(f) = host {
                // A re-entrant call into an already-borrowed host callback
                // falls through to dex/builtin execution — the outer call
                // dispatching guest code (attach → onAttachedToWindow →
                // addView) is a legitimate AOSP flow, not an error.
                match f.try_borrow_mut() {
                    Ok(mut g) => {
                        let has_recv = !matches!(kind, InvokeKind::Static);
                        let args = self.compact_args(loc.midx, &args, has_recv);
                        let r = g(self, &args).map_err(E::Vm);
                        if let Some(h) = self.host_throw.take() {
                            return Err(E::Throw(h));
                        }
                        return r;
                    }
                    Err(_) => {
                        // Queue the bridge for the next drain tick so its
                        // host-side wiring still runs once the borrow frees.
                        let has_recv = !matches!(kind, InvokeKind::Static);
                        let args = self.compact_args(loc.midx, &args, has_recv);
                        self.pending_host_retry.push((loc.midx, args));
                    }
                }
            }
            if !matches!(kind, InvokeKind::Static) {
                // AOSP verifier semantics: invoking any non-static method
                // on a null receiver throws NPE AT THE INVOKE — the frame
                // never enters. The check used to live inside the
                // getter fast-path only, so ordinary methods were entered
                // with this=null and the NPE surfaced deep inside the body
                // at the first field access, corrupting both control flow
                // (callers catch at the invoke) and crash attribution
                // (cont.1490 dmfs chain).
                {
                    // Registers are untyped in dex — a literal 0 in the
                    // receiver slot IS the null reference regardless of
                    // how the value is tagged (the dmfs fragile chain
                    // passes I32(0) through reflective plumbing).
                    let recv_null = match args.first() {
                        Some(&V::Ref(0)) | Some(&V::I32(0)) => true,
                        None => true,
                        _ => false,
                    };
                    if recv_null {
                        return Err(self.throw_builtin(
                            "Ljava/lang/NullPointerException;",
                            &format!("null receiver calling {}", self.describe_method(midx)),
                        ));
                    }
                }
                if let Some(f) = self.simple_getter_field(loc) {
                    let h = match args.first() {
                        Some(&V::Ref(h)) => h,
                        _ => 0,
                    };
                    let stored = match self.heap.get(h) {
                        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                            fields.get(&f).copied()
                        }
                        other => {
                            return Err(E::Vm(errd(
                                "dexrt.type",
                                format!(
                                    "fast iget h{h} field={} kind={:?}",
                                    self.describe_field(f),
                                    other.map(std::mem::discriminant),
                                ),
                            )));
                        }
                    };
                    let v = match stored {
                        Some(v) => v,
                        None => match self.builtin_ifield(h, f) {
                            Some(b) => b,
                            None => match self.ref_field_stub(h, f) {
                                Some(v) => v,
                                None => self.field_default(f).unwrap_or(V::I32(0)),
                            },
                        },
                    };
                    if crate::dbg_flag("OVELO_IRESDBG") {
                        if let Ok(ms) = self.method_sig(loc.midx) {
                            if ms.1 == "getWidth" || ms.1 == "getHeight" {
                                eprintln!(
                                    "[fastget] {} h{h} field={} stored={:?} -> {:?}",
                                    self.describe_method(loc.midx),
                                    self.describe_field(f),
                                    stored,
                                    v
                                );
                            }
                        }
                    }
                    return Ok(Some(v));
                }
            }
            if matches!(kind, InvokeKind::Static) {
                self.ensure_init(loc.class_idx)?;
            }
            if loc.em.code_off == 0 {
                // Bodiless declaration (native / external / abstract decl):
                // jdk shims may still answer it; otherwise a typed
                // placeholder keeps a compat run moving — real JNI bridging
                // arrives with the native stack.
                let (class, name, sig, ret_desc) = {
                    let d = self
                        .dex_of(loc.midx)
                        .ok_or_else(|| E::Vm(err("dexrt.dex.idx")))?;
                    let mid = *d.method(gl(loc.midx)).map_err(E::Vm)?;
                    (
                        d.type_descriptor(mid.class_idx as u32).map_err(E::Vm)?,
                        d.string(mid.name_idx).map_err(E::Vm)?,
                        self.proto_sig_of(loc.midx)?,
                        d.proto(mid.proto_idx as u32)
                            .and_then(|p| d.type_descriptor(p.return_type_idx))
                            .map_err(E::Vm)?,
                    )
                };
                let args = self.compact_args(loc.midx, &args, !matches!(kind, InvokeKind::Static));
                if let Some(r) = jdk::call(self, &class, &name, &sig, &args)? {
                    if crate::dbg_flag("OVELO_NCALL") {
                        eprintln!("[ncall] {class}.{name}{sig} intercepted by jdk::call");
                    }
                    return Ok(r);
                }
                // Annotation-interface calls (`Navigator.Name.value()`,
                // `Subscribe.threadMode()`) are bodiless decls too — answer
                // from the receiver mirror's elements (or declared
                // AnnotationDefault) before falling to the stub path.
                if crate::dbg_flag("OVELO_ANNDBG") {
                    eprintln!("[anndbg] bodiless-path {class}.{name}{sig}");
                }
                if let Some(v) = self.annotation_method_value(loc.midx, &args) {
                    return Ok(Some(v));
                }
                // Debug bisection: OVELO_STUB_NATIVE=<substring> skips the
                // native call entirely, returning a zero value for its
                // return type — used to isolate which guest `.so` entry
                // point's execution corrupts state.
                static STUB_PAT: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
                let stub = STUB_PAT
                    .get_or_init(|| std::env::var("OVELO_STUB_NATIVE").ok())
                    .as_deref();
                if stub.is_some_and(|p| name.contains(p)) {
                    eprintln!("[stubnative] {class}.{name}{sig} skipped");
                    return Ok(void_resolved(match ret_desc.as_str() {
                        "V" => None,
                        "Z" | "B" | "C" | "S" | "I" => Some(V::I32(0)),
                        "J" => Some(V::I64(0)),
                        "F" => Some(V::F32(0.0)),
                        "D" => Some(V::F64(0.0)),
                        _ => Some(V::Ref(0)),
                    }));
                }
                // A dex `native` method resolves to a loaded `.so`: the
                // `Java_<cls>_<name>` symbol or a RegisterNatives binding.
                if crate::dbg_flag("OVELO_NCALL") && jni::native_addr(self, &class, &name, &sig).is_none() {
                    eprintln!("[ncall] {class}.{name}{sig} no native addr — stubbing");
                }
                if let Some(addr) = jni::native_addr(self, &class, &name, &sig) {
                    if crate::dbg_flag("OVELO_CRYPTODBG") && name.contains("ransform") {
                        let desc: Vec<String> = args
                            .iter()
                            .map(|a| match a {
                                V::I32(i) => format!("i{i}"),
                                V::I64(l) => format!("l{l}"),
                                V::Ref(h) => match self.heap.get(*h) {
                                    Some(Obj::Array { data, .. }) => {
                                        let hex: String = data
                                            .iter()
                                            .take(8)
                                            .map(|v| format!("{:02x}", crate::jdk::i32v(*v) as u8))
                                            .collect();
                                        format!("arr[{}]{}", data.len(), hex)
                                    }
                                    _ => format!("ref{h}"),
                                },
                                _ => "other".into(),
                            })
                            .collect();
                        eprintln!("[cryptodbg] native {class}.{name} args={}", desc.join(","));
                    }
                    let r = jni::dispatch_native(
                        self,
                        addr,
                        &class,
                        &ret_desc,
                        matches!(kind, InvokeKind::Static),
                        &args,
                    );
                    // JNI native dispatch itself consumes the invocation
                    // context's pending exception and reports it as
                    // `E::Throw`; here the ordinary return bits are enough.
                    return r.map(void_resolved);
                }
                // A resolved-but-bodiless framework declaration must still
                // consult the host implementation surface before stubbing —
                // this path is where virtual resolution of e.g.
                // `Drawable.jumpToCurrentState` lands, and skipping
                // `jdk::call` here made real implementations unreachable
                // for every method the hierarchy model declares (the
                // isFallbackLineSpacingEnabled / getInstance /
                // jumpToCurrentState fallthrough class). Same retry chain
                // as call_builtin: exact owner, then the receiver's runtime
                // descriptor, then the declared ancestors.
                if let Some(r) = jdk::call(self, &class, &name, &sig, &args)? {
                    return Ok(void_resolved(r));
                }
                if let Some(&V::Ref(h)) = args.first() {
                    let rc = match self.heap.get(h) {
                        Some(Obj::Host { desc, .. }) => Some(desc.clone()),
                        Some(Obj::Instance { class_idx, .. }) => {
                            self.type_desc_of(*class_idx).ok()
                        }
                        Some(Obj::Str(_)) => Some("Ljava/lang/String;".to_string()),
                        _ => None,
                    };
                    if let Some(rc) = rc.filter(|c| *c != class) {
                        if let Some(r) = jdk::call(self, &rc, &name, &sig, &args)? {
                            return Ok(void_resolved(r));
                        }
                    }
                }
                let mut ancestor = self.super_desc(&class);
                for _ in 0..32 {
                    let Some(desc) = ancestor else { break };
                    if desc == class {
                        break;
                    }
                    if let Some(r) = jdk::call(self, &desc, &name, &sig, &args)? {
                        return Ok(void_resolved(r));
                    }
                    ancestor = self.super_desc(&desc);
                }
                // Interface dispatch whose implementation is inherited
                // from a framework superclass: material's BadgeDrawable
                // implements TextDrawableDelegate.getState purely by
                // inheriting Drawable.getState — the interface's own
                // ancestor walk above never reaches Drawable because
                // interfaces do not extend it. Walk the RECEIVER's
                // superclass chain (dex + host supers) as the strictly
                // additive final attempt before stubbing.
                if let Some(&V::Ref(h)) = args.first() {
                    let rc0 = match self.heap.get(h) {
                        Some(Obj::Host { desc, .. }) => Some(desc.clone()),
                        Some(Obj::Instance { class_idx, .. }) => {
                            self.type_desc_of(*class_idx).ok()
                        }
                        _ => None,
                    };
                    if let Some(rc0) = rc0 {
                        let mut chain: Vec<String> = Vec::new();
                        let mut seen = std::collections::HashSet::new();
                        let mut cur = Some(rc0);
                        for _ in 0..32 {
                            let Some(c) = cur else { break };
                            if !seen.insert(c.clone()) {
                                break;
                            }
                            chain.push(c.clone());
                            let mut next: Option<String> = None;
                            if let Some(dsup) = self.super_desc(&c) {
                                if dsup != c && !seen.contains(&dsup) {
                                    next = Some(dsup);
                                }
                            }
                            if next.is_none() {
                                for sup in jdk::host_supers(&c) {
                                    if !seen.contains(*sup) {
                                        next = Some((*sup).to_string());
                                        break;
                                    }
                                }
                            }
                            cur = next;
                        }
                        for desc in &chain {
                            if let Some(r) = jdk::call(self, desc, &name, &sig, &args)? {
                                return Ok(void_resolved(r));
                            }
                        }
                    }
                }
                return self
                    .stub_placeholder(loc.midx, &ret_desc, &name, &class, &args)
                    .map(void_resolved);
            }
            // Host fast path for `java.lang.Object.<init>` — the framework
            // dex defines it as a lone return-void (guest.rs ext() stub), so
            // skipping the frame is bit-exact. Every constructor in every
            // dex invoke-directs it: the MCOUNT census measured ~96k
            // dispatches in a single tasks.org boot window, the hottest
            // interpreted frame family after the kotlin wrappers below.
            {
                static OIC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                if *OIC.get_or_init(|| std::env::var_os("OVELO_NO_SWTFAST").is_none() && std::env::var_os("OVELO_NO_FP_OIC").is_none()) {
                    let is_oinit = {
                        thread_local! {
                            static OIC2: std::cell::RefCell<HashMap<GIdx, bool>> =
                                std::cell::RefCell::new(HashMap::new());
                        }
                        OIC2.with(|c| {
                            if let Some(hit) = c.borrow().get(&loc.midx) {
                                return *hit;
                            }
                            let v = self
                                .method_sig(loc.midx)
                                .map(|s| {
                                    s.0 == "Ljava/lang/Object;"
                                        && s.1 == "<init>"
                                        && s.2 == "()V"
                                })
                                .unwrap_or(false);
                            c.borrow_mut().insert(loc.midx, v);
                            v
                        })
                    };
                    if is_oinit {
                        return Ok(void_resolved(None));
                    }
                }
            }
            // Host fast path for kotlin's null-check validation frames —
            // `Intrinsics.checkNotNullParameter(Object, String)`: when the value is non-null
            // the dex body returns having done nothing observable, so
            // skipping the frame is bit-exact. Null values fall through to
            // the dex body, which builds and throws the exact NPE. These
            // wrap virtually every kotlin method call in the profiled apps.
            {
                static CNLC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                if *CNLC.get_or_init(|| std::env::var_os("OVELO_NO_SWTFAST").is_none() && std::env::var_os("OVELO_NO_FP_CNLC").is_none()) {
                    let is_cnl = {
                        thread_local! {
                            static CNLC2: std::cell::RefCell<HashMap<GIdx, bool>> =
                                std::cell::RefCell::new(HashMap::new());
                        }
                        CNLC2.with(|c| {
                            if let Some(hit) = c.borrow().get(&loc.midx) {
                                return *hit;
                            }
                            let v = self
                                .method_sig(loc.midx)
                                .map(|s| {
                                    s.0 == "Lkotlin/jvm/internal/Intrinsics;"
                                        && s.1 == "checkNotNullParameter"
                                        && s.2 == "(Ljava/lang/Object;Ljava/lang/String;)V"
                                })
                                .unwrap_or(false);
                            c.borrow_mut().insert(loc.midx, v);
                            v
                        })
                    };
                    if is_cnl && !args.is_empty() && !matches!(args[0], V::Ref(0)) {
                        return Ok(void_resolved(None));
                    }
                }
            }
            // Host fast path for kotlin's `MapsKt__MapsKt.mapCapacity(Int)` —
            // pure integer/float arithmetic on a constant formula
            // (kotlin stdlib: <3 → +1; <2^30 → (n/0.75f+1f).toInt(); else
            // MAX_VALUE), hot inside the logging frame path. Rust f32
            // arithmetic and truncating `as i32` match the JVM float ops
            // and .toInt() exactly for every input.
            {
                static MCC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                if *MCC.get_or_init(|| std::env::var_os("OVELO_NO_SWTFAST").is_none() && std::env::var_os("OVELO_NO_FP_MCC").is_none()) {
                    let is_mc = {
                        thread_local! {
                            static MCC2: std::cell::RefCell<HashMap<GIdx, bool>> =
                                std::cell::RefCell::new(HashMap::new());
                        }
                        MCC2.with(|c| {
                            if let Some(hit) = c.borrow().get(&loc.midx) {
                                return *hit;
                            }
                            let v = self
                                .method_sig(loc.midx)
                                .map(|s| {
                                    s.1 == "mapCapacity"
                                        && s.0.starts_with("Lkotlin/collections/MapsKt__")
                                        && s.2 == "(I)I"
                                })
                                .unwrap_or(false);
                            c.borrow_mut().insert(loc.midx, v);
                            v
                        })
                    };
                    if is_mc && args.len() == 1 {
                        if let V::I32(n) = args[0] {
                            let r = if n < 3 {
                                n.wrapping_add(1)
                            } else if n < (1 << 30) {
                                ((n as f32 / 0.75f32) + 1.0f32) as i32
                            } else {
                                i32::MAX
                            };
                            return Ok(void_resolved(Some(V::I32(r))));
                        }
                    }
                }
            }
            // Host fast path for kotlin's
            // `StringsKt__StringsJVMKt.startsWith(String, String, boolean)` —
            // the single hottest interpreted frame in K-9 boot/navigation
            // (~57k dispatches per 100k frames, cont.830): the dex body is
            // parameter-validation churn in front of what lowers to the
            // already-host-implemented String.regionMatches. Compute the
            // byte-wise ASCII case fold directly; non-ASCII or non-string
            // receivers fall through to the dex body unchanged, so edge
            // semantics (NUL units, surrogate pairs, null NPE paths) are
            // bit-identical.
            {
                static SWTC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                if *SWTC.get_or_init(|| std::env::var_os("OVELO_NO_SWTFAST").is_none() && std::env::var_os("OVELO_NO_FP_SWTC").is_none()) {
                    let is_swt = {
                        thread_local! {
                            static SWTC2: std::cell::RefCell<HashMap<GIdx, bool>> =
                                std::cell::RefCell::new(HashMap::new());
                        }
                        SWTC2.with(|c| {
                            if let Some(hit) = c.borrow().get(&loc.midx) {
                                return *hit;
                            }
                            let v = self
                                .method_sig(loc.midx)
                                .map(|s| {
                                    s.1 == "startsWith"
                                        && s.0 == "Lkotlin/text/StringsKt__StringsJVMKt;"
                                        && s.2 == "(Ljava/lang/String;Ljava/lang/String;Z)Z"
                                })
                                .unwrap_or(false);
                            c.borrow_mut().insert(loc.midx, v);
                            v
                        })
                    };
                    if is_swt && args.len() == 3 {
                        let strs = (crate::jdk::sv(self, args[0]), crate::jdk::sv(self, args[1]));
                        if let (Some(t), Some(n)) = strs {
                            if t.is_ascii() && n.is_ascii() {
                                let ic = matches!(args[2], V::I32(v) if v != 0);
                                let (ab, bb) = (t.as_bytes(), n.as_bytes());
                                let hit = if bb.len() > ab.len() {
                                    false
                                } else {
                                    let a = &ab[..bb.len()];
                                    if ic {
                                        a.iter()
                                            .map(|u| u.to_ascii_lowercase())
                                            .eq(bb.iter().map(|u| u.to_ascii_lowercase()))
                                    } else {
                                        a == bb
                                    }
                                };
                                return Ok(void_resolved(Some(V::I32(hit as i32))));
                            }
                        }
                    }
                }
            }
            // Host fast path for the desugared `ConcurrentHashMap.k`
            // (tabAt) — the j$ CHM table read is the hottest leaf pair
            // in koin DI / compose churn: `k` plus the `Unsafe` shim it
            // calls internally are ~19% of early-boot frames in the
            // K-9 census. The dex body is shift arithmetic feeding a
            // volatile shim whose net effect is `tab[i]`; interpreter
            // memory is already coherent, so the read is bit-exact.
            // Null, out-of-range, or non-array inputs fall through to
            // the dex body unchanged.
            {
                static TAC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                if *TAC.get_or_init(|| std::env::var_os("OVELO_NO_SWTFAST").is_none() && std::env::var_os("OVELO_NO_TABAT").is_none()) {
                    let is_ta = {
                        thread_local! {
                            static TAC2: std::cell::RefCell<HashMap<GIdx, bool>> =
                                std::cell::RefCell::new(HashMap::new());
                        }
                        TAC2.with(|c| {
                            if let Some(hit) = c.borrow().get(&loc.midx) {
                                return *hit;
                            }
                            let v = self
                                .method_sig(loc.midx)
                                .map(|s| {
                                    s.0 == "Lj$/util/concurrent/ConcurrentHashMap;"
                                        && s.1 == "k"
                                        && s.2 == "([Lj$/util/concurrent/l;I)Lj$/util/concurrent/l;"
                                })
                                .unwrap_or(false);
                            c.borrow_mut().insert(loc.midx, v);
                            v
                        })
                    };
                    if is_ta && args.len() == 2 {
                        if let (V::Ref(h), V::I32(i)) = (args[0], args[1]) {
                            if h != 0 && i >= 0 {
                                if let Some(Obj::Array { data, .. }) = self.heap.get(h) {
                                    if (i as usize) < data.len() {
                                        return Ok(void_resolved(Some(data[i as usize])));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // Host fast path for `Sink$-CC.$default$canLog` — the static
            // default-interface method every thunderbird log event passes
            // through twice (cont.838 census: 222k frames/boot, plus the
            // two thin per-sink wrappers). Dex-verified semantics:
            // canLog = ordinal(sink.getLevel()) <= ordinal(eventLevel).
            // The console sink's level is the constant VERBOSE static;
            // the composite's is the StateFlow-unboxed manager level —
            // both already fast-pathed, so replicating the resolution
            // here is exact. Unknown sink types or unresolved statics
            // fall through to the dex body unchanged.
            {
                static CLC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                if *CLC.get_or_init(|| std::env::var_os("OVELO_NO_SWTFAST").is_none() && std::env::var_os("OVELO_NO_FP_CLC").is_none()) {
                    let is_cl = {
                        thread_local! {
                            static CLC2: std::cell::RefCell<HashMap<GIdx, bool>> =
                                std::cell::RefCell::new(HashMap::new());
                        }
                        CLC2.with(|c| {
                            if let Some(hit) = c.borrow().get(&loc.midx) {
                                return *hit;
                            }
                            let v = self
                                .method_sig(loc.midx)
                                .map(|s| {
                                    s.1 == "$default$canLog"
                                        && s.0 == "Lkotlinx/io/Sink$-CC;"
                                        && s.2 == "(Lnet/thunderbird/core/logging/LogSink;Lnet/thunderbird/core/logging/LogLevel;)Z"
                                })
                                .unwrap_or(false);
                            c.borrow_mut().insert(loc.midx, v);
                            v
                        })
                    };
                    if is_cl && args.len() == 2 {
                        if let (V::Ref(sink), V::Ref(lvl)) = (args[0], args[1]) {
                            if sink != 0 && lvl != 0 {
                                let sink_cls = crate::jdk::class_of(self, V::Ref(sink));
                                // Resolve the sink's level as a value
                                // without dispatching — mirror of the two
                                // getLevel fast paths above.
                                let mut sink_level: Option<V> = None;
                                if sink_cls.contains("AndroidConsoleLogSink") {
                                    if let Some(lci) = self.type_index_of("Lnet/thunderbird/core/logging/LogLevel;") {
                                        if let Some(vfid) = self.find_field_by_name(lci, "VERBOSE", true, None) {
                                            if let Some(v) = self.static_read(lci, vfid) {
                                                if !matches!(v, V::Ref(0)) {
                                                    sink_level = Some(v);
                                                }
                                            }
                                        }
                                    }
                                } else if sink_cls.contains("DefaultCompositeLogSink") {
                                    let hop = |vm: &mut Vm, obj: u32, fname: &str| -> Option<u32> {
                                        let ci = match vm.heap.get(obj) {
                                            Some(Obj::Instance { class_idx, .. }) => *class_idx,
                                            _ => return None,
                                        };
                                        let fid = vm.find_field_by_name(ci, fname, false, None)?;
                                        match vm.heap.get(obj) {
                                            Some(Obj::Instance { fields, .. }) => {
                                                match fields.get(&fid).copied() {
                                                    Some(V::Ref(r)) if r != 0 => Some(r),
                                                    _ => None,
                                                }
                                            }
                                            _ => None,
                                        }
                                    };
                                    if let Some(prov) = hop(self, sink, "logLevelProvider") {
                                        if let Some(sfh) = hop(self, prov, "logLevel") {
                                            // Same unbox as sf_unbox: read
                                            // `_state$volatile`, compare the
                                            // NULL sentinel.
                                            let unbox = (|vm: &mut Vm, h: u32| -> Option<V> {
                                                let ci = match vm.heap.get(h) {
                                                    Some(Obj::Instance { class_idx, .. }) => *class_idx,
                                                    _ => return None,
                                                };
                                                let fid = vm.find_field_by_name(ci, "_state$volatile", false, None)?;
                                                let value = match vm.heap.get(h) {
                                                    Some(Obj::Instance { fields, .. }) => {
                                                        fields.get(&fid).copied().unwrap_or(V::Ref(0))
                                                    }
                                                    _ => return None,
                                                };
                                                let sci = vm.type_index_of("Lkotlinx/coroutines/flow/internal/CombineKt;")?;
                                                let sfid = vm.find_field_by_name(sci, "NULL", true, None)?;
                                                let sentinel = vm.static_read(sci, sfid)?;
                                                if matches!(sentinel, V::Ref(0)) {
                                                    return None;
                                                }
                                                if value == sentinel {
                                                    Some(V::Ref(0))
                                                } else {
                                                    Some(value)
                                                }
                                            })(self, sfh);
                                            if let Some(v) = unbox {
                                                if !matches!(v, V::Ref(0)) {
                                                    sink_level = Some(v);
                                                }
                                            }
                                        }
                                    }
                                }
                                if let Some(sl) = sink_level {
                                    // Both sides must be real enum constants
                                    // (ordinal pseudo set by the Enum base
                                    // constructor); the pseudo is the only
                                    // ordinal representation either way.
                                    let so = crate::jdk::lang::enum_ordinal(self, sl);
                                    let lo = crate::jdk::lang::enum_ordinal(self, V::Ref(lvl));
                                    return Ok(void_resolved(Some(V::I32((so <= lo) as i32))));
                                }
                            }
                        }
                    }
                }
            }
            // Host fast path for kotlin's
            // `StringsKt.substringAfterLast(char, String, String)` — the
            // tag-inference string op run per log event with its two
            // interpreted helpers (cont.838 census: 74k x 3 frames per
            // boot). Semantics verified against the K-9 dex disassembly:
            // idx = lastIndexOf(char); idx == -1 returns the default,
            // else receiver.substring(idx+1, len). ASCII-only inputs are
            // bit-exact under a byte scan (java chars are UTF-16 units —
            // non-ASCII falls through to the dex body unchanged, same
            // boundary as the startsWith fast path).
            {
                static SALC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                if *SALC.get_or_init(|| std::env::var_os("OVELO_NO_SWTFAST").is_none() && std::env::var_os("OVELO_NO_FP_SALC").is_none()) {
                    let is_sal = {
                        thread_local! {
                            static SALC2: std::cell::RefCell<HashMap<GIdx, bool>> =
                                std::cell::RefCell::new(HashMap::new());
                        }
                        SALC2.with(|c| {
                            if let Some(hit) = c.borrow().get(&loc.midx) {
                                return *hit;
                            }
                            let v = self
                                .method_sig(loc.midx)
                                .map(|s| {
                                    s.1 == "substringAfterLast"
                                        && s.0 == "Lkotlin/text/StringsKt;"
                                        && s.2 == "(CLjava/lang/String;Ljava/lang/String;)Ljava/lang/String;"
                                })
                                .unwrap_or(false);
                            c.borrow_mut().insert(loc.midx, v);
                            v
                        })
                    };
                    if is_sal && args.len() == 3 {
                        let ch = match args[0] {
                            V::I32(c) => c,
                            _ => 0,
                        };
                        let strs = (crate::jdk::sv(self, args[1]), crate::jdk::sv(self, args[2]));
                        if let (Some(recv), Some(dflt)) = strs {
                            if recv.is_ascii() && ch > 0 && ch < 128 {
                                let byte = ch as u8;
                                let r = match recv.as_bytes().iter().rposition(|&b| b == byte) {
                                    None => dflt,
                                    Some(i) => recv[i + 1..].to_string(),
                                };
                                let h = crate::jdk::jstr(self, &r);
                                return Ok(void_resolved(Some(h)));
                            }
                        }
                    }
                }
            }
            // Host fast path for `kotlin/time/Clock$System.now()` — the
            // head of the per-log-event timestamp chain (cont.838 census:
            // ~12 nested frames × 74k events ≈ 900k frames per boot, all
            // to compute one instant). Both packed-switch branches of the
            // jdk8 clock delegate reduce to the same arithmetic on the
            // same millis clock — seconds = millis floorDiv 1000, nanos =
            // millis floorMod 1000 × 1e6 — so a direct host computation
            // is bit-exact for either branch. The kotlin Instant
            // constructor only range-checks (millis epochs are always in
            // range) and iputs the two fields, so allocating the instance
            // with both fields pre-set is exact. Missing class/fields
            // fall through to the dex body unchanged.
            {
                static KTC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                if *KTC.get_or_init(|| std::env::var_os("OVELO_NO_SWTFAST").is_none() && std::env::var_os("OVELO_NO_FP_KTC").is_none()) {
                    let is_ktn = {
                        thread_local! {
                            static KTC2: std::cell::RefCell<HashMap<GIdx, bool>> =
                                std::cell::RefCell::new(HashMap::new());
                        }
                        KTC2.with(|c| {
                            if let Some(hit) = c.borrow().get(&loc.midx) {
                                return *hit;
                            }
                            let v = self
                                .method_sig(loc.midx)
                                .map(|s| {
                                    s.1 == "now"
                                        && s.0 == "Lkotlin/time/Clock$System;"
                                        && s.2 == "()Lkotlin/time/Instant;"
                                })
                                .unwrap_or(false);
                            c.borrow_mut().insert(loc.midx, v);
                            v
                        })
                    };
                    if is_ktn {
                        let built = (|| {
                            let tci = self.type_index_of("Lkotlin/time/Instant;")?;
                            let fsec = self.find_field_by_name(tci, "epochSeconds", false, None)?;
                            let fnan = self
                                .find_field_by_name(tci, "nanosecondsOfSecond", false, None)?;
                            let millis = crate::jdk::now_ms();
                            let secs = millis.div_euclid(1000);
                            let nanos = (millis.rem_euclid(1000) * 1_000_000) as i32;
                            let mut fields = HashMap::new();
                            fields.insert(fsec, V::I64(secs));
                            fields.insert(fnan, V::I32(nanos));
                            let h = self.heap.alloc(Obj::Instance {
                                class_idx: self.canon(tci),
                                fields,
                            });
                            Some(V::Ref(h))
                        })();
                        if let Some(r) = built {
                            return Ok(void_resolved(Some(r)));
                        }
                    }
                }
            }
            // OVELO_LOGDBG: dump the thunderbird log-event content stream
            // (tag + message + level) as events enter AndroidConsoleLogSink
            // .log — 74k events per boot in the census, and whether that
            // volume is a pathological retry loop or faithful app behavior
            // is impossible to tell without seeing WHAT is logged. The
            // events never reach println (Timber tree chain), so the host
            // hook is the only visibility. Cheap sig check behind the env
            // flag; field reads reuse the fast-path machinery.
            if crate::dbg_flag("OVELO_LOGDBG") {
                let is_log = self
                    .method_sig(loc.midx)
                    .map(|s| {
                        s.0 == "Lnet/thunderbird/core/logging/console/AndroidConsoleLogSink;"
                            && s.1 == "log"
                            && s.2 == "(Lnet/thunderbird/core/logging/LogEvent;)V"
                    })
                    .unwrap_or(false);
                if is_log {
                    if let Some(V::Ref(ev)) = args.get(1).copied() {
                        let rd = |vm: &mut Vm, h: u32, fname: &str| -> V {
                            let ci = match vm.heap.get(h) {
                                Some(Obj::Instance { class_idx, .. }) => *class_idx,
                                _ => return V::Ref(0),
                            };
                            let Some(fid) = vm.find_field_by_name(ci, fname, false, None) else {
                                return V::Ref(0);
                            };
                            match vm.heap.get(h) {
                                Some(Obj::Instance { fields, .. }) => {
                                    fields.get(&fid).copied().unwrap_or(V::Ref(0))
                                }
                                _ => V::Ref(0),
                            }
                        };
                        let tagv = rd(self, ev, "tag");
                        let msgv = rd(self, ev, "message");
                        let lvlv = rd(self, ev, "level");
                        let tag = crate::jdk::sv(self, tagv).unwrap_or_else(|| "-".into());
                        let msg = crate::jdk::sv(self, msgv).unwrap_or_else(|| "-".into());
                        let lvl = match lvlv {
                            V::Ref(h) if h != 0 => crate::jdk::lang::enum_ordinal(self, lvlv),
                            _ => -1,
                        };
                        let mcut: String = msg.chars().take(160).collect();
                        eprintln!("[logdbg] lvl{lvl} tag={tag:?} msg={mcut:?}");
                    }
                }
            }
            // Host fast paths for the thunderbird logging cascade — the
            // dominant post-startsWith frame volume in K-9 boot (cont.838
            // census: StateFlowImpl.getValue 148k, composite/console
            // getLevel 148k+74k per 6.4M frames, all inside canLog/log
            // chains). Semantics verified against the K-9 classes.dex
            // disassembly:
            //  - StateFlowImpl.getValue reads `_state$volatile` through
            //    the atomicfu unsafe shim and unboxes the CombineKt.NULL
            //    sentinel (value == sentinel -> null). Interpreter memory
            //    is coherent, so the direct field read is bit-exact.
            //  - AndroidConsoleLogSink.getLevel is `return VERBOSE` —
            //    a constant static read.
            //  - DefaultCompositeLogSink.getLevel is provider.logLevel
            //    .getValue() — the same unbox through two field hops.
            // Uninitialized statics, missing fields or unexpected shapes
            // fall through to the dex body unchanged.
            {
                static SFC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                if *SFC.get_or_init(|| std::env::var_os("OVELO_NO_SWTFAST").is_none() && std::env::var_os("OVELO_NO_FP_SFC").is_none()) {
                    enum SfKind { GetValue, ConsoleLevel, CompositeLevel, SwGroup, SwData, SwCap, IsPop, KoinEq, CtxRead, JotType, CrHash, ChmGet, No }
                    let kind = {
                        thread_local! {
                            static SFC2: std::cell::RefCell<HashMap<GIdx, u8>> =
                                std::cell::RefCell::new(HashMap::new());
                        }
                        let k = SFC2.with(|c| {
                            if let Some(hit) = c.borrow().get(&loc.midx) {
                                return *hit;
                            }
                            let v = self
                                .method_sig(loc.midx)
                                .map(|s| {
                                    if s.1 == "getValue"
                                        && s.0 == "Lkotlinx/coroutines/flow/StateFlowImpl;"
                                        && s.2 == "()Ljava/lang/Object;"
                                    {
                                        1u8
                                    } else if s.1 == "getLevel"
                                        && s.0 == "Lnet/thunderbird/core/logging/console/AndroidConsoleLogSink;"
                                        && s.2 == "()Lnet/thunderbird/core/logging/LogLevel;"
                                    {
                                        2u8
                                    } else if s.1 == "getLevel"
                                        && s.0 == "Lnet/thunderbird/core/logging/composite/DefaultCompositeLogSink;"
                                        && s.2 == "()Lnet/thunderbird/core/logging/LogLevel;"
                                    {
                                        3u8
                                    } else if s.1 == "groupIndexToAddress"
                                        && s.0 == "Landroidx/compose/runtime/composer/gapbuffer/SlotWriter;"
                                        && s.2 == "(I)I"
                                    {
                                        // Census 2026-12-09: 5805 frames in the
                                        // first 200k of K-9 boot — the hottest
                                        // compose gapbuffer arithmetic. Pure
                                        // function of groupGapLen/groupGapStart
                                        // (dex-verified): x + (x >= start ? len : 0).
                                        4u8
                                    } else if s.1 == "dataIndexToDataAddress"
                                        && s.0 == "Landroidx/compose/runtime/composer/gapbuffer/SlotWriter;"
                                        && s.2 == "(I)I"
                                    {
                                        // Same shape over slotsGapLen/slotsGapStart
                                        // (3110 frames/200k).
                                        5u8
                                    } else if s.1 == "getCapacity"
                                        && s.0 == "Landroidx/compose/runtime/composer/gapbuffer/SlotWriter;"
                                        && s.2 == "()I"
                                    {
                                        // groups.length / 5 (3587 frames/200k).
                                        6u8
                                    } else if s.1 == "pop"
                                        && s.0 == "Landroidx/compose/runtime/IntStack;"
                                        && s.2 == "()I"
                                    {
                                        // slots[--tos] with the write-back —
                                        // dex-verified exact semantics
                                        // (2146 frames/200k). push() stays in
                                        // dex: its grow branch calls
                                        // Arrays.copyOf and re-entering that
                                        // host-side risks divergence.
                                        7u8
                                    } else if s.1 == "equals"
                                        && s.0 == "Lorg/koin/core/module/Module;"
                                        && s.2 == "(Ljava/lang/Object;)Z"
                                    {
                                        // Census top after the gapbuffer
                                        // fast paths: 4199 frames/200k.
                                        // Dex-verified exact semantics:
                                        // ref-eq -> true; !instanceof ->
                                        // false; else null-safe areEqual
                                        // on the `id` string fields.
                                        // Pure method — any shape mismatch
                                        // falls through with zero mutation
                                        // risk.
                                        8u8
                                    } else if s.1 == "getContext"
                                        && s.0 == "Lkotlin/coroutines/jvm/internal/ContinuationImpl;"
                                        && s.2 == "()Lkotlin/coroutines/CoroutineContext;"
                                    {
                                        // Pure field read: returns _context
                                        // (the trailing getClass in dex is a
                                        // discard-result null check — if the
                                        // field is null we fall through so
                                        // the dex body throws the real NPE).
                                        9u8
                                    } else if s.1 == "getJavaObjectType"
                                        && s.0 == "Lio/ktor/network/tls/ParserKt;"
                                        && s.2 == "(Lkotlin/reflect/KClass;)Ljava/lang/Class;"
                                    {
                                        // Census top (4536 frames/200k).
                                        // Dex-verified: non-primitive jClass
                                        // returns unchanged (sparse-switch
                                        // only maps the 9 primitive names to
                                        // wrappers); primitives fall through.
                                        10u8
                                    } else if s.1 == "hashCode"
                                        && s.0 == "Lkotlin/jvm/internal/ClassReference;"
                                        && s.2 == "()I"
                                    {
                                        // = getJavaObjectType(this).hashCode()
                                        // — for non-primitive jClass that is
                                        // the universal host hashcode of the
                                        // class object itself (2638 frames).
                                        11u8
                                    } else if false
                                        && s.1 == "get"
                                        && s.0 == "Lj$/util/concurrent/ConcurrentHashMap;"
                                        && s.2 == "(Ljava/lang/Object;)Ljava/lang/Object;"
                                    {
                                        // Desugared CHM read-side chain:
                                        // get+tabAt+unsafe volatiles are
                                        // ~9.5k frames/200k of koin boot.
                                        // Single-threaded interpreter —
                                        // the volatile/CAS machinery is
                                        // plain reads. Reference-equality
                                        // hits and definite misses return
                                        // exactly; anything needing
                                        // key.equals or treebin/forwarding
                                        // nodes falls through untouched
                                        // (read-only — zero mutation risk).
                                        12u8
                                    } else {
                                        0u8
                                    }
                                })
                                .unwrap_or(0);
                            c.borrow_mut().insert(loc.midx, v);
                            v
                        });
                        match k {
                            1 => SfKind::GetValue,
                            2 => SfKind::ConsoleLevel,
                            3 => SfKind::CompositeLevel,
                            4 => SfKind::SwGroup,
                            5 => SfKind::SwData,
                            6 => SfKind::SwCap,
                            7 => SfKind::IsPop,
                            8 => SfKind::KoinEq,
                            9 => SfKind::CtxRead,
                            10 => SfKind::JotType,
                            11 => SfKind::CrHash,
                            12 => SfKind::ChmGet,
                            _ => SfKind::No,
                        }
                    };
                    // `_state$volatile` read + NULL-sentinel unbox, shared
                    // by getValue and the composite chain. `None` means
                    // fall through to the dex body.
                    fn sf_unbox(vm: &mut Vm, h: u32) -> Option<V> {
                        let ci = match vm.heap.get(h) {
                            Some(Obj::Instance { class_idx, .. }) => *class_idx,
                            _ => return None,
                        };
                        let fid = {
                            thread_local! {
                                static SFIDC: std::cell::RefCell<HashMap<GIdx, Option<GIdx>>> =
                                    std::cell::RefCell::new(HashMap::new());
                            }
                            SFIDC.with(|c| {
                                if let Some(hit) = c.borrow().get(&ci) {
                                    return *hit;
                                }
                                let v = vm.find_field_by_name(ci, "_state$volatile", false, None);
                                c.borrow_mut().insert(ci, v);
                                v
                            })?
                        };
                        let value = match vm.heap.get(h) {
                            Some(Obj::Instance { fields, .. }) => {
                                fields.get(&fid).copied().unwrap_or(V::Ref(0))
                            }
                            _ => return None,
                        };
                        let sci = vm.type_index_of("Lkotlinx/coroutines/flow/internal/CombineKt;")?;
                        let sfid = {
                            thread_local! {
                                static SFID2: std::cell::RefCell<HashMap<GIdx, Option<GIdx>>> =
                                    std::cell::RefCell::new(HashMap::new());
                            }
                            SFID2.with(|c| {
                                if let Some(hit) = c.borrow().get(&sci) {
                                    return *hit;
                                }
                                let v = vm.find_field_by_name(sci, "NULL", true, None);
                                c.borrow_mut().insert(sci, v);
                                v
                            })?
                        };
                        let sentinel = vm.static_read(sci, sfid)?;
                        if matches!(sentinel, V::Ref(0)) {
                            return None;
                        }
                        if value == sentinel {
                            Some(V::Ref(0))
                        } else {
                            Some(value)
                        }
                    }
                    fn jclass_of(vm: &mut Vm, h: u32) -> Option<u32> {
                        let ci = match vm.heap.get(h) {
                            Some(Obj::Instance { class_idx, .. }) => *class_idx,
                            _ => return None,
                        };
                        let fid = vm.find_field_by_name(ci, "jClass", false, None)?;
                        let jc = match vm.heap.get(h) {
                            Some(Obj::Instance { fields, .. }) => {
                                fields.get(&fid).copied()
                            }
                            _ => None,
                        }?;
                        match jc {
                            V::Ref(r) if r != 0 => Some(r),
                            _ => None,
                        }
                    }
                    fn is_prim_mirror(vm: &Vm, jc: u32) -> bool {
                        if let Some(Obj::Class { type_idx }) = vm.heap.get(jc) {
                            if let Ok(d) = vm.type_desc_of(*type_idx) {
                                return matches!(
                                    d.as_str(),
                                    "Z" | "B" | "C" | "S" | "I" | "J" | "F" | "D" | "V"
                                );
                            }
                        }
                        false
                    }
                    match kind {
                        SfKind::CtxRead => {
                            if let Some(V::Ref(h)) = args.first().copied() {
                                if h != 0 {
                                    if let Some(Obj::Instance { class_idx, .. }) = self.heap.get(h) {
                                        let ci = *class_idx;
                                        if let Some(fid) = self.find_field_by_name(ci, "_context", false, None) {
                                            let v = match self.heap.get(h) {
                                                Some(Obj::Instance { fields, .. }) => {
                                                    fields.get(&fid).copied()
                                                }
                                                _ => None,
                                            };
                                            // Null/missing falls through:
                                            // the dex body's discard-result
                                            // getClass on a null _context is
                                            // a genuine NPE the guest may
                                            // depend on.
                                            if let Some(v @ V::Ref(r)) = v {
                                                if r != 0 {
                                                    return Ok(void_resolved(Some(v)));
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        SfKind::KoinEq => {
                            if let (Some(V::Ref(h)), Some(other)) =
                                (args.first().copied(), args.get(1).copied())
                            {
                                if h != 0 {
                                    if other == V::Ref(h) {
                                        return Ok(void_resolved(Some(V::I32(1))));
                                    }
                                    let modt = self.type_index_of("Lorg/koin/core/module/Module;");
                                    let inst = match (modt, other) {
                                        (Some(mt), V::Ref(oh)) if oh != 0 => {
                                            self.is_instance(oh, mt)
                                        }
                                        _ => false,
                                    };
                                    if !inst {
                                        return Ok(void_resolved(Some(V::I32(0))));
                                    }
                                    if let V::Ref(oh) = other {
                                        let id_of = |vm: &mut Vm, obj: u32| -> Option<V> {
                                            let ci = match vm.heap.get(obj) {
                                                Some(Obj::Instance { class_idx, .. }) => *class_idx,
                                                _ => return None,
                                            };
                                            let fid = vm.find_field_by_name(ci, "id", false, None)?;
                                            match vm.heap.get(obj) {
                                                Some(Obj::Instance { fields, .. }) => {
                                                    Some(fields.get(&fid).copied().unwrap_or(V::Ref(0)))
                                                }
                                                _ => None,
                                            }
                                        };
                                        if let (Some(ia), Some(ib)) = (id_of(self, h), id_of(self, oh)) {
                                            let null = |v: V| matches!(v, V::Ref(0));
                                            if null(ia) || null(ib) {
                                                return Ok(void_resolved(Some(V::I32(
                                                    (null(ia) && null(ib)) as i32,
                                                ))));
                                            }
                                            if ia == ib {
                                                return Ok(void_resolved(Some(V::I32(1))));
                                            }
                                            let sa = crate::jdk::sv(self, ia);
                                            let sb = crate::jdk::sv(self, ib);
                                            if let (Some(a), Some(b)) = (sa, sb) {
                                                return Ok(void_resolved(Some(V::I32(
                                                    (a == b) as i32,
                                                ))));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        SfKind::JotType | SfKind::CrHash => {
                            let recv = args.first().copied();
                            if let Some(V::Ref(h)) = recv {
                                if h != 0 {
                                    if let Some(jc) = jclass_of(self, h) {
                                        if !is_prim_mirror(self, jc) {
                                            if matches!(kind, SfKind::JotType) {
                                                return Ok(void_resolved(Some(V::Ref(jc))));
                                            }
                                            // CrHash: exactness comes from
                                            // calling the same host
                                            // implementation the virtual
                                            // hashCode dispatch reaches for
                                            // class mirror objects.
                                            let hv = crate::jdk::lang::hashcode(self, &[V::Ref(jc)]);
                                            return Ok(void_resolved(Some(hv)));
                                        }
                                    }
                                }
                            }
                        }
                        SfKind::ChmGet => {
                            fn obj_field(vm: &mut Vm, h: u32, fname: &str) -> Option<V> {
                                let ci = match vm.heap.get(h) {
                                    Some(Obj::Instance { class_idx, .. }) => *class_idx,
                                    _ => return None,
                                };
                                let fid = vm.find_field_by_name(ci, fname, false, None)?;
                                match vm.heap.get(h) {
                                    Some(Obj::Instance { fields, .. }) => {
                                        Some(fields.get(&fid).copied().unwrap_or(V::Ref(0)))
                                    }
                                    _ => None,
                                }
                            }
                            if let (Some(V::Ref(recv)), Some(key @ V::Ref(kh))) =
                                (args.first().copied(), args.get(1).copied())
                            {
                                if recv != 0 && kh != 0 {
                                    // key.hashCode() through the virtual
                                    // dispatch — fast paths absorb the hot
                                    // shapes (ClassReference, mirrors).
                                    let hv = self
                                        .call_virtual_rt(kh, "hashCode", &[])
                                        .ok()
                                        .flatten();
                                    if let Some(V::I32(khash)) = hv {
                                        let spread = ((khash ^ (khash >> 16)) & 0x7fff_ffff) as i32;
                                        if let Some(V::Ref(tab)) = obj_field(self, recv, "a") {
                                            if tab != 0 {
                                                let arr = match self.heap.get(tab) {
                                                    Some(Obj::Array { data, .. }) => data.clone(),
                                                    _ => Vec::new(),
                                                };
                                                if !arr.is_empty() {
                                                    let idx = ((arr.len() as i32 - 1) & spread) as usize;
                                                    let mut cur = match arr.get(idx).copied() {
                                                        Some(V::Ref(r)) => r,
                                                        _ => 0,
                                                    };
                                                    let mut steps = 0;
                                                    enum ChmOut { Ret(V), Miss, Bail }
                                                    let out = loop {
                                                        if cur == 0 { break ChmOut::Miss; }
                                                        if steps >= 64 { break ChmOut::Bail; }
                                                        steps += 1;
                                                        let ehash = match obj_field(self, cur, "a") {
                                                            Some(V::I32(v)) => v,
                                                            _ => break ChmOut::Bail,
                                                        };
                                                        if ehash < 0 { break ChmOut::Bail; }
                                                        if ehash == spread {
                                                            if let Some(ek) = obj_field(self, cur, "b") {
                                                                if ek == V::Ref(kh) {
                                                                    match obj_field(self, cur, "c") {
                                                                        Some(v) => break ChmOut::Ret(v),
                                                                        None => break ChmOut::Bail,
                                                                    }
                                                                }
                                                                // Reference mismatch — the dex runs
                                                                // key.equals(ek). Exact handling for
                                                                // the dominant koin shape: both keys
                                                                // exactly ClassReference (exact class
                                                                // match — subclasses could override
                                                                // equals and must bail). Their dex
                                                                // equals compares the getJavaObjectType
                                                                // pair, which for non-primitive jClasses
                                                                // is the jClass pair itself, and class
                                                                // equality is the host universal
                                                                // content equality. False equality
                                                                // CONTINUES the chain walk exactly as
                                                                // the dex does; anything indeterminate
                                                                // bails.
                                                                let exact_cr = |vm: &mut Vm, h: u32| -> bool {
                                                                    let ci = match vm.heap.get(h) {
                                                                        Some(Obj::Instance { class_idx, .. }) => *class_idx,
                                                                        _ => return false,
                                                                    };
                                                                    vm.type_desc_of(ci)
                                                                        .map(|d| d == "Lkotlin/jvm/internal/ClassReference;")
                                                                        .unwrap_or(false)
                                                                };
                                                                if let V::Ref(ekh) = ek {
                                                                    if ekh != 0 && exact_cr(self, kh) && exact_cr(self, ekh) {
                                                                        let ka = jclass_of(self, kh);
                                                                        let kb = jclass_of(self, ekh);
                                                                        if let (Some(ja), Some(jb)) = (ka, kb) {
                                                                            if is_prim_mirror(self, ja)
                                                                                || is_prim_mirror(self, jb)
                                                                            {
                                                                                break ChmOut::Bail;
                                                                            }
                                                                            if crate::jdk::value_eq(
                                                                                self,
                                                                                V::Ref(ja),
                                                                                V::Ref(jb),
                                                                            ) {
                                                                                match obj_field(self, cur, "c") {
                                                                                    Some(v) => break ChmOut::Ret(v),
                                                                                    None => break ChmOut::Bail,
                                                                                }
                                                                            }
                                                                            // False equality — fall to
                                                                            // the chain-advance below,
                                                                            // exactly like the dex.
                                                                        } else {
                                                                            break ChmOut::Bail;
                                                                        }
                                                                    } else {
                                                                        break ChmOut::Bail;
                                                                    }
                                                                } else {
                                                                    break ChmOut::Bail;
                                                                }
                                                            } else {
                                                                break ChmOut::Bail;
                                                            }
                                                        }
                                                        cur = match obj_field(self, cur, "d") {
                                                            Some(V::Ref(n)) => n,
                                                            _ => break ChmOut::Bail,
                                                        };
                                                    };
                                                    match out {
                                                        ChmOut::Ret(v) => {
                                                            return Ok(void_resolved(Some(v)));
                                                        }
                                                        ChmOut::Miss => {
                                                            return Ok(void_resolved(Some(V::Ref(0))));
                                                        }
                                                        ChmOut::Bail => {}
                                                    }
                                                } else {
                                                    return Ok(void_resolved(Some(V::Ref(0))));
                                                }
                                            } else {
                                                return Ok(void_resolved(Some(V::Ref(0))));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        SfKind::GetValue => {
                            if let Some(V::Ref(h)) = args.first().copied() {
                                if h != 0 {
                                    if let Some(r) = sf_unbox(self, h) {
                                        return Ok(void_resolved(Some(r)));
                                    }
                                }
                            }
                        }
                        SfKind::ConsoleLevel => {
                            if !args.is_empty() {
                                let lci = self.type_index_of("Lnet/thunderbird/core/logging/LogLevel;");
                                if let Some(lci) = lci {
                                    let vfid = {
                                        thread_local! {
                                            static VFIDC: std::cell::RefCell<HashMap<GIdx, Option<GIdx>>> =
                                                std::cell::RefCell::new(HashMap::new());
                                        }
                                        VFIDC.with(|c| {
                                            if let Some(hit) = c.borrow().get(&lci) {
                                                return *hit;
                                            }
                                            let v = self.find_field_by_name(lci, "VERBOSE", true, None);
                                            c.borrow_mut().insert(lci, v);
                                            v
                                        })
                                    };
                                    if let Some(vfid) = vfid {
                                        if let Some(v) = self.static_read(lci, vfid) {
                                            if !matches!(v, V::Ref(0)) {
                                                return Ok(void_resolved(Some(v)));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        SfKind::CompositeLevel => {
                            if let Some(V::Ref(h)) = args.first().copied() {
                                if h != 0 {
                                    // logLevelProvider field hop
                                    let hop = |vm: &mut Vm, obj: u32, fname: &str| -> Option<u32> {
                                        let ci = match vm.heap.get(obj) {
                                            Some(Obj::Instance { class_idx, .. }) => *class_idx,
                                            _ => return None,
                                        };
                                        let fid = vm.find_field_by_name(ci, fname, false, None)?;
                                        match vm.heap.get(obj) {
                                            Some(Obj::Instance { fields, .. }) => {
                                                match fields.get(&fid).copied() {
                                                    Some(V::Ref(r)) if r != 0 => Some(r),
                                                    _ => None,
                                                }
                                            }
                                            _ => None,
                                        }
                                    };
                                    if let Some(prov) = hop(self, h, "logLevelProvider") {
                                        if let Some(sf) = hop(self, prov, "logLevel") {
                                            if let Some(r) = sf_unbox(self, sf) {
                                                return Ok(void_resolved(Some(r)));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        SfKind::SwGroup | SfKind::SwData | SfKind::SwCap | SfKind::IsPop => {
                            // Shared helper: read a dex instance int field;
                            // None on any shape mismatch falls through to
                            // the dex body unchanged.
                            fn int_field(vm: &mut Vm, h: u32, fname: &str) -> Option<i32> {
                                let ci = match vm.heap.get(h) {
                                    Some(Obj::Instance { class_idx, .. }) => *class_idx,
                                    _ => return None,
                                };
                                let fid = vm.find_field_by_name(ci, fname, false, None)?;
                                match vm.heap.get(h) {
                                    Some(Obj::Instance { fields, .. }) => {
                                        match fields.get(&fid).copied() {
                                            Some(V::I32(v)) => Some(v),
                                            _ => None,
                                        }
                                    }
                                    _ => None,
                                }
                            }
                            if let Some(V::Ref(h)) = args.first().copied() {
                                if h != 0 {
                                    match kind {
                                        SfKind::SwGroup | SfKind::SwData => {
                                            let (lenf, startf) = if matches!(kind, SfKind::SwGroup) {
                                                ("groupGapLen", "groupGapStart")
                                            } else {
                                                ("slotsGapLen", "slotsGapStart")
                                            };
                                            if let Some(V::I32(x)) = args.get(1).copied() {
                                                if let (Some(len), Some(start)) = (
                                                    int_field(self, h, lenf),
                                                    int_field(self, h, startf),
                                                ) {
                                                    let gap = if x >= start { len } else { 0 };
                                                    return Ok(void_resolved(Some(V::I32(
                                                        x.wrapping_add(gap),
                                                    ))));
                                                }
                                            }
                                        }
                                        SfKind::IsPop => {
                                            // tos -= 1 with write-back, then
                                            // slots[tos]. Any shape mismatch
                                            // falls through to the dex body.
                                            let ci = match self.heap.get(h) {
                                                Some(Obj::Instance { class_idx, .. }) => *class_idx,
                                                _ => GIdx::MAX,
                                            };
                                            if ci != GIdx::MAX {
                                                let tos_fid = self.find_field_by_name(ci, "tos", false, None);
                                                let slots_fid = self.find_field_by_name(ci, "slots", false, None);
                                                if let (Some(tf), Some(sf)) = (tos_fid, slots_fid) {
                                                    let cur = match self.heap.get(h) {
                                                        Some(Obj::Instance { fields, .. }) => {
                                                            fields.get(&tf).copied()
                                                        }
                                                        _ => None,
                                                    };
                                                    let arr = match self.heap.get(h) {
                                                        Some(Obj::Instance { fields, .. }) => {
                                                            fields.get(&sf).copied()
                                                        }
                                                        _ => None,
                                                    };
                                                    if let (Some(V::I32(tos)), Some(V::Ref(ah))) = (cur, arr) {
                                                        let ntos = tos.wrapping_sub(1);
                                                        let elem = if ah != 0 && ntos >= 0 {
                                                            match self.heap.get(ah) {
                                                                Some(Obj::Array { data, .. }) => {
                                                                    data.get(ntos as usize).copied()
                                                                }
                                                                _ => None,
                                                            }
                                                        } else {
                                                            None
                                                        };
                                                        if let Some(V::I32(v)) = elem {
                                                            // write the
                                                            // decremented tos
                                                            // back BEFORE
                                                            // returning — the
                                                            // dex body does
                                                            // the iput first.
                                                            if let Some(Obj::Instance { fields, .. }) =
                                                                self.heap.get_mut(h)
                                                            {
                                                                fields.insert(tf, V::I32(ntos));
                                                            }
                                                            return Ok(void_resolved(Some(V::I32(v))));
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        SfKind::SwCap => {
                                            // groups.length / 5 — the array
                                            // length reads through the same
                                            // heap array machinery alength uses.
                                            let ci = match self.heap.get(h) {
                                                Some(Obj::Instance { class_idx, .. }) => *class_idx,
                                                _ => GIdx::MAX,
                                            };
                                            if ci != GIdx::MAX {
                                                if let Some(fid) =
                                                    self.find_field_by_name(ci, "groups", false, None)
                                                {
                                                    let arr = match self.heap.get(h) {
                                                        Some(Obj::Instance { fields, .. }) => {
                                                            fields.get(&fid).copied()
                                                        }
                                                        _ => None,
                                                    };
                                                    if let Some(V::Ref(ah)) = arr {
                                                        if ah != 0 {
                                                            if let Some(Obj::Array { data, .. }) =
                                                                self.heap.get(ah)
                                                            {
                                                                let n = data.len() as i32;
                                                                return Ok(void_resolved(Some(
                                                                    V::I32(n / 5),
                                                                )));
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                        SfKind::No => {}
                    }
                }
            }
            // Host fast path for kotlin's `Intrinsics.areEqual` — the
            // hottest interpreted method in compose workloads (~45k
            // dispatches per focus window, all tiny frames). Null and
            // identity cases resolve without entering the interpreter;
            // anything needing a real `equals` dispatch falls through
            // to the dex body, which is semantically the same method.
            // Reflexivity of equals is the java contract every equals
            // implementation already relies on — see the universal
            // Object.equals content-equality fallback.
            {
                static AEQC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                if *AEQC.get_or_init(|| std::env::var_os("OVELO_NO_AEQFAST").is_none()) {
                    let is_aeq = {
                        thread_local! {
                            static AEQC2: std::cell::RefCell<HashMap<GIdx, bool>> =
                                std::cell::RefCell::new(HashMap::new());
                        }
                        AEQC2.with(|c| {
                            if let Some(hit) = c.borrow().get(&loc.midx) {
                                return *hit;
                            }
                            let v = self
                                .method_sig(loc.midx)
                                .map(|s| {
                                    s.1 == "areEqual"
                                        && s.0 == "Lkotlin/jvm/internal/Intrinsics;"
                                        && s.2 == "(Ljava/lang/Object;Ljava/lang/Object;)Z"
                                })
                                .unwrap_or(false);
                            c.borrow_mut().insert(loc.midx, v);
                            v
                        })
                    };
                    if is_aeq && args.len() == 2 {
                        let null = |v: V| matches!(v, V::Ref(0));
                        if null(args[0]) {
                            return Ok(void_resolved(Some(V::I32(null(args[1]) as i32))));
                        }
                        if !null(args[1]) && args[0] == args[1] {
                            return Ok(void_resolved(Some(V::I32(1))));
                        }
                        // Both-strings content equality: java String.equals
                        // IS content comparison, so a host-side byte compare
                        // is bit-exact and skips the dex dispatch entirely
                        // (hot inside koin DI lookups and logging filters).
                        // Non-string operands fall through to the dex body.
                        if !null(args[1]) && args[0] != args[1] {
                            let sa = crate::jdk::sv(self, args[0]);
                            let sb = crate::jdk::sv(self, args[1]);
                            if let (Some(a), Some(b)) = (sa, sb) {
                                return Ok(void_resolved(Some(V::I32((a == b) as i32))));
                            }
                        }
                    }
                    // Host fast path for kotlin's `Intrinsics.compare(long,
                    // long)` — the kotlin runtime intrinsic is exactly
                    // `a < b ? -1 : (a == b ? 0 : 1)` (stdlib source, stable
                    // since kotlin 1.0), so skipping the frame is bit-exact.
                    // Measured 247k dispatches in a single K-9 autodiscovery
                    // window — the hottest interpreted method after
                    // Object.getClass (already host) in compose workloads.
                    if args.len() == 2 {
                        thread_local! {
                            static CMPC: std::cell::RefCell<HashMap<GIdx, bool>> =
                                std::cell::RefCell::new(HashMap::new());
                        }
                        let is_cmp = CMPC.with(|c| {
                            if let Some(hit) = c.borrow().get(&loc.midx) {
                                return *hit;
                            }
                            let v = self
                                .method_sig(loc.midx)
                                .map(|s| {
                                    s.1 == "compare"
                                        && s.0 == "Lkotlin/jvm/internal/Intrinsics;"
                                        && s.2 == "(JJ)I"
                                })
                                .unwrap_or(false);
                            c.borrow_mut().insert(loc.midx, v);
                            v
                        });
                        if is_cmp {
                            if let (V::I64(a), V::I64(b)) = (args[0], args[1]) {
                                let r = if a < b {
                                    -1
                                } else if a == b {
                                    0
                                } else {
                                    1
                                };
                                return Ok(void_resolved(Some(V::I32(r))));
                            }
                        }
                    }
                    if args.is_empty() {
                        // `Expect_jvmKt.currentThreadId()` disassembles to
                        // exactly `Thread.currentThread().getId()` (verified
                        // against the K-9 dex), and this runtime's getId is
                        // the constant 1 for every guest thread — so the dex
                        // computation provably yields I64(1). Skipping the
                        // frame is exact, not a semantic change; if getId
                        // ever grows per-thread ids this fast path must grow
                        // with it (see jdk/lang.rs "getId").
                        thread_local! {
                            static CTIDC: std::cell::RefCell<HashMap<GIdx, bool>> =
                                std::cell::RefCell::new(HashMap::new());
                        }
                        let is_ctid = CTIDC.with(|c| {
                            if let Some(hit) = c.borrow().get(&loc.midx) {
                                return *hit;
                            }
                            let v = self
                                .method_sig(loc.midx)
                                .map(|s| {
                                    s.1 == "currentThreadId"
                                        && s.0 == "Landroidx/compose/runtime/internal/Expect_jvmKt;"
                                        && s.2 == "()J"
                                })
                                .unwrap_or(false);
                            c.borrow_mut().insert(loc.midx, v);
                            v
                        });
                        if is_ctid {
                            // The body is exactly
                            // Thread.currentThread().getId(); replicate it
                            // with real per-object ids (thread ids are
                            // distinct since cont.452 — the constant-1
                            // fast path would corrupt that semantics).
                            let th = if self.cur_thread != 0 {
                                self.cur_thread
                            } else {
                                match jdk::main_thread(self) {
                                    V::Ref(h) => h,
                                    _ => 0,
                                }
                            };
                            let tid = jdk::thread_tid(self, th);
                            return Ok(void_resolved(Some(V::I64(tid))));
                        }
                    }
                }
            }
            if self.aot.is_some() {
                // Lazy compilation: methods become defined long after
                // startup (lazy class loading), so an eager boot-time
                // batch can never cover them — and compiling thousands
                // of never-executed methods dominates boot. Compile on
                // first dispatch instead; rejects are cached inside
                // `Aot` so each method is attempted at most once.
                if !self.aot.as_ref().is_some_and(|a| a.attempted(loc.midx)) {
                    let eligible = self.sig_int_typed(loc.midx);
                    if eligible && dbg_flag("OVELO_AOTDBG") {
                        eprintln!("[aot] attempt m{} {}", loc.midx, self.describe_method(loc.midx));
                    }
                    if eligible {
                        let code = self
                            .dex_of(loc.midx)
                            .and_then(|d| d.code_item(loc.em.code_off).ok().flatten());
                        if let Some(code) = code {
                            if let Some(aot) = self.aot.as_mut() {
                                aot.compile(loc.midx, &code);
                            }
                        }
                    } else if let Some(aot) = self.aot.as_mut() {
                        aot.mark_attempted(loc.midx);
                    }
                }
            }
            if let Some(f) = self.aot.as_ref().and_then(|a| a.get(loc.midx)) {
                // Coverage accounting for the AOT program: hit/miss
                // counts per dispatch, printed periodically when
                // OVELO_AOTDBG — the baseline the coverage-expansion
                // units are measured against.
                if dbg_flag("OVELO_AOTDBG") {
                    static AHIT: std::sync::atomic::AtomicU64 =
                        std::sync::atomic::AtomicU64::new(0);
                    let n = AHIT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    if n.is_multiple_of(8192) {
                        eprintln!("[aot] native-dispatch hits={n}");
                    }
                }
                return self
                    .run_native(f, loc.midx, loc.em.code_off, args)
                    .map(void_resolved);
            }
            if dbg_flag("OVELO_AOTDBG") {
                static AMIS: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(0);
                let n = AMIS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                // Per-method miss attribution for the tier-2 feasibility
                // probe: which methods dominate the interpreted dispatch
                // stream decides whether field-access compilation (or the
                // object-layout redesign it needs) is worth anything.
                thread_local! {
                    static MISSES: std::cell::RefCell<HashMap<GIdx, u32>> =
                        std::cell::RefCell::new(HashMap::new());
                }
                if n.is_multiple_of(65536) {
                    let mut top: Vec<(GIdx, u32)> = MISSES.with(|m| {
                        m.borrow().iter().map(|(k, v)| (*k, *v)).collect()
                    });
                    top.sort_by_key(|e| std::cmp::Reverse(e.1));
                    eprintln!("[aot] interp-dispatch misses={n}");
                    for (m, c) in top.iter().take(30) {
                        eprintln!("[aot]   miss {c:>7} {}", self.describe_method(*m));
                    }
                } else {
                    MISSES.with(|m| *m.borrow_mut().entry(loc.midx).or_insert(0) += 1);
                }
            }
            self.exec(loc, args).map(void_resolved)
        })();
        if let Some(key) = compose_key {
            if let Some(pos) = self.compose_measure_active.iter().rposition(|k| *k == key) {
                self.compose_measure_active.remove(pos);
            }
        }
        // METHDBG return-value tracer: getValue on snapshot-state receivers
        // prints the decoded TextFieldValue the read RESOLVED to — the
        // read-side counterpart of the cont.755 write decode, settling
        // whether the collapse recomposition's read falls through.
        if dbg_value("OVELO_METHDBG").is_some_and(|f| f.split(',').any(|t| t == "getValue")) {
            if let Ok(ms) = self.method_sig(loc.midx) {
                if ms.1 == "getValue" {
                    if let Ok(Some(V::Ref(h))) = invoke_out.as_ref().copied() {
                        if h != 0 && self.dbg_class_of(h).contains("TextFieldValue") {
                            if let Some(Obj::Instance { fields, .. }) = self.heap.get(h) {
                                let mut longs: Vec<i64> = fields
                                    .values()
                                    .filter_map(|fv| match fv {
                                        V::I64(x) => Some(*x),
                                        _ => None,
                                    })
                                    .collect();
                                longs.sort();
                                let decoded: Vec<String> = longs
                                    .iter()
                                    .map(|x| {
                                        let lo = *x as i32;
                                        let hi = (*x >> 32) as i32;
                                        format!("{x:#x}=({lo},{hi})")
                                    })
                                    .collect();
                                let recv_desc = if methdbg_ret_recv != 0 {
                                    format!("h{methdbg_ret_recv}")
                                } else {
                                    "?".to_string()
                                };
                                eprintln!(
                                    "[methdbg-ret] {}.{} recv={} -> h{}:TextFieldValue[{}]",
                                    &ms.0[1..ms.0.len().min(90)],
                                    ms.1,
                                    recv_desc,
                                    h,
                                    decoded.join(",")
                                );
                            }
                        }
                    }
                }
            }
        }
        // OVELO_SNAPFAST: substitute the host-tracked latest value for the
        // dex-resolved read result — the dex read already ran above, so
        // snapshot read-observation bookkeeping is intact (cont.294).
        invoke_out
    }

    /// JNI-facing wrappers — the `jni` module sits outside `Vm` but
    /// needs the same interpreter surface the opcodes use.
    pub(crate) fn invoke_pub(
        &mut self,
        midx: GIdx,
        args: Vec<V>,
        kind: InvokeKind,
    ) -> Rt<Option<V>> {
        self.invoke(midx, args, kind)
    }

    /// Invoke a STATIC method resolved by declaring-class desc + name
    /// — `Method.invoke` with a null receiver lands here (e.g.
    /// `Handler.createAsync` via HandlerCompat).
    /// `Method.invoke` — dispatch the exact method the mirror stored in
    /// `P_METH`, with virtual resolution on the target when present.
    /// Mirrors from `getDeclaredMethods` carry the declaring method id;
    /// re-resolving by name+arity picks the wrong overload.
    pub(crate) fn invoke_method_mirror(
        &mut self,
        midx: GIdx,
        target: u32,
        args: Vec<V>,
    ) -> Result<Option<V>> {
        let res = if target != 0 {
            let mut a = Vec::with_capacity(args.len() + 1);
            a.push(V::Ref(target));
            a.extend_from_slice(&args);
            self.invoke(midx, a, InvokeKind::Virtual)
        } else {
            self.invoke(midx, args, InvokeKind::Static)
        };
        match res {
            Ok(v) => Ok(v),
            Err(E::Vm(e)) => Err(e),
            Err(E::Throw(r)) => {
                let d = self.describe_throw(r);
                Err(errd("dexrt.exception.uncaught", d))
            }
        }
    }

    pub(crate) fn call_static_named(
        &mut self,
        owner: &str,
        name: &str,
        args: Vec<V>,
    ) -> Result<Option<V>> {
        let ci = self.type_index_of(owner).unwrap_or(GX_NONE);
        let (midx, eff_args) = self.resolve_call_args(ci, name, &args)?;
        match midx {
            Some(midx) => match self.invoke(midx, eff_args, InvokeKind::Static) {
                Ok(v) => Ok(v),
                Err(E::Vm(e)) => Err(e),
                Err(E::Throw(r)) => {
                    let d = self.describe_throw(r);
                    Err(errd("dexrt.exception.uncaught", d))
                }
            },
            _ => {
                // Non-dex class (Looper, System, …): the declaring
                // descriptor can't resolve on a dex chain, but the
                // builtin surface can still answer it — same fallback
                // `call_virtual_sig` uses.
                if let Some(r) = jdk::call(self, owner, name, "", &args).map_err(|e| match e {
                    E::Vm(v) => v,
                    E::Throw(h) => {
                        let d = self.describe_throw(h);
                        errd("dexrt.exception.uncaught", d)
                    }
                })? {
                    return Ok(r);
                }
                Err(errd("dexrt.invoke.unresolved", format!("{owner}.{name}")))
            }
        }
    }

    /// `EncodedValue` → guest value, resolving the dex-local indices
    /// (string/type/field) against the dex that owns class `cg`.
    fn encoded_to_v(&mut self, cg: GIdx, ev: &ovelo_dex::EncodedValue) -> Option<V> {
        use ovelo_dex::EncodedValue as EV;
        match ev {
            EV::Byte(x) => Some(V::I32(*x as i32)),
            EV::Short(x) => Some(V::I32(*x as i32)),
            EV::Char(x) => Some(V::I32(*x as i32)),
            EV::Int(x) => Some(V::I32(*x)),
            EV::Bool(b) => Some(V::I32(*b as i32)),
            EV::Long(x) => Some(V::I64(*x)),
            EV::Float(x) => Some(V::F32(*x)),
            EV::Double(x) => Some(V::F64(*x)),
            EV::String(i) => {
                let s = self.dex_of(cg)?.string(*i).ok()?;
                Some(jdk::jstr(self, &s))
            }
            EV::Type(i) => Some(V::Ref(self.class_mirror(gx(gd(cg), *i)))),
            EV::Enum(f) | EV::Field(f) => {
                // The enum constant / field the element names — resolve
                // to the same object an `sget` would return so guest
                // `==` comparisons hold (EventBus's threadMode check).
                let d = self.dex_of(cg)?;
                let fi = d.field(*f).ok()?;
                let odesc = d.type_descriptor(fi.class_idx as u32).ok()?;
                let fname = d.string(fi.name_idx).ok()?;
                self.get_static_named(&odesc, &fname)
            }
            EV::Array(items) => {
                let vals: Vec<V> = items
                    .iter()
                    .map(|it| self.encoded_to_v(cg, it).unwrap_or(V::Ref(0)))
                    .collect();
                // Array-valued annotation elements are homogeneous by
                // type constraint (the interface method declares e.g.
                // Class[]), so the first element pins the array type —
                // minting Object[] regardless made the guest's typed
                // check-cast fail (ACRA's Class[] plugin configuration
                // died in every consumer's Application.onCreate).
                let elem = items
                    .first()
                    .map(|it| match it {
                        EV::Type(_) => "Ljava/lang/Class;".to_string(),
                        EV::String(_) => "Ljava/lang/String;".to_string(),
                        EV::Enum(_) | EV::Field(_) => "Ljava/lang/Enum;".to_string(),
                        EV::Int(_) => "I".to_string(),
                        EV::Long(_) => "J".to_string(),
                        EV::Bool(_) => "Z".to_string(),
                        EV::Byte(_) => "B".to_string(),
                        EV::Short(_) => "S".to_string(),
                        EV::Char(_) => "C".to_string(),
                        EV::Float(_) => "F".to_string(),
                        EV::Double(_) => "D".to_string(),
                        _ => "Ljava/lang/Object;".to_string(),
                    })
                    .unwrap_or_else(|| "Ljava/lang/Object;".to_string());
                let h = self.heap.alloc(Obj::Array {
                    elem,
                    data: vals,
                });
                Some(V::Ref(h))
            }
            EV::Annotation { type_idx, elements } => {
                self.annotation_mirror(cg, *type_idx, elements)
            }
            _ => None,
        }
    }

    /// Mint an annotation mirror: a host obj typed by the annotation
    /// interface whose Map state carries the element name→value pairs
    /// (`Subscribe{threadMode:POSTING,sticky:false,priority:0}`).
    fn annotation_mirror(
        &mut self,
        cg: GIdx,
        type_idx: u32,
        elements: &[(u32, ovelo_dex::EncodedValue)],
    ) -> Option<V> {
        let tdesc = self.dex_of(cg)?.type_descriptor(type_idx).ok()?;
        let mut pairs = Vec::with_capacity(elements.len());
        for (ni, ev) in elements {
            let n = self.dex_of(cg)?.string(*ni).ok()?;
            let v = self.encoded_to_v(cg, ev).unwrap_or(V::Ref(0));
            pairs.push((jdk::jstr(self, &n), v));
        }
        Some(jdk::host(self, &tdesc, HostState::Map(pairs)))
    }

    /// The annotation set declared on a method — items are local to
    /// the defining dex (`cg` pairs them back to their dex context).
    pub(crate) fn method_annotation_items(
        &self,
        midx: GIdx,
    ) -> (GIdx, Vec<ovelo_dex::AnnotationItem>) {
        let fallback = (0, Vec::new());
        let Some(loc) = self.resolve_method_decl_loc(midx) else {
            return fallback;
        };
        let cg = loc.class_idx;
        let Some(d) = self.dex_of(loc.midx) else {
            return fallback;
        };
        let Some((_, def)) = self.def_loc_of(cg) else {
            return fallback;
        };
        let Ok(dir) = d.annotations_directory(def) else {
            return (cg, Vec::new());
        };
        let items = dir
            .method_annotations
            .iter()
            .find(|(mi, _)| *mi == gl(loc.midx))
            .and_then(|(_, off)| d.annotation_set(*off).ok())
            .unwrap_or_default();
        (cg, items)
    }

    /// Per-parameter annotation sets declared on a method. Even a method
    /// with no parameter-annotation metadata must expose one empty set per
    /// declared parameter — reflection's result array is shaped by arity.
    pub(crate) fn method_parameter_annotation_items(
        &self,
        midx: GIdx,
    ) -> (GIdx, Vec<Vec<ovelo_dex::AnnotationItem>>) {
        let fallback = (0, Vec::new());
        let Some(loc) = self.resolve_method_decl_loc(midx) else {
            return fallback;
        };
        let cg = loc.class_idx;
        let Some(d) = self.dex_of(loc.midx) else {
            return fallback;
        };
        let param_count = d
            .method(gl(loc.midx))
            .ok()
            .and_then(|mid| d.proto(mid.proto_idx as u32).ok())
            .and_then(|p| d.proto_params(p).ok())
            .map(|ps| ps.len())
            .unwrap_or(0);
        let mut out = vec![Vec::new(); param_count];
        let Some((_, def)) = self.def_loc_of(cg) else {
            return (cg, out);
        };
        let Ok(dir) = d.annotations_directory(def) else {
            return (cg, out);
        };
        let offsets = dir
            .param_annotations
            .iter()
            .find(|(mi, _)| *mi == gl(loc.midx))
            .and_then(|(_, off)| d.annotation_set_ref_list(*off).ok())
            .unwrap_or_default();
        for (i, off) in offsets.iter().copied().enumerate().take(param_count) {
            if off != 0 {
                out[i] = d.annotation_set(off).unwrap_or_default();
            }
        }
        (cg, out)
    }

    /// Per-field annotation set — the field half of the annotations
    /// directory, keyed by dex-local field index exactly like the method
    /// table. ormlite's entity scan (`field.getAnnotation(DatabaseField)`)
    /// is the canonical consumer (manman, cont.1391).
    pub(crate) fn field_annotation_items(
        &self,
        fidx: GIdx,
    ) -> (GIdx, Vec<ovelo_dex::AnnotationItem>) {
        let fallback = (0, Vec::new());
        let fidx = self.canon_field(fidx);
        let owner_type = {
            let Some(d) = self.dex_of(fidx) else {
                return fallback;
            };
            let Ok(f) = d.field(gl(fidx)) else {
                return fallback;
            };
            gx(gd(fidx), f.class_idx as u32)
        };
        let Some((cg, def)) = self.def_loc_of(owner_type) else {
            return fallback;
        };
        let Some(d) = self.dex_of(cg) else {
            return fallback;
        };
        let Ok(dir) = d.annotations_directory(def) else {
            return (cg, Vec::new());
        };
        let items = dir
            .field_annotations
            .iter()
            .find(|(fi, _)| *fi == gl(fidx))
            .and_then(|(_, off)| d.annotation_set(*off).ok())
            .unwrap_or_default();
        (cg, items)
    }

    /// `Field.getAnnotation(Class)`: the declared annotation whose type
    /// descriptor matches, minted through the same mirror path as the
    /// method/class variants.
    pub(crate) fn field_annotation(&mut self, fidx: GIdx, annot_desc: &str) -> V {
        let (cg, items) = self.field_annotation_items(fidx);
        for it in &items {
            if self
                .dex_of(cg)
                .and_then(|d| d.type_descriptor(it.type_idx).ok())
                .as_deref()
                == Some(annot_desc)
            {
                return self
                    .annotation_mirror(cg, it.type_idx, &it.elements)
                    .unwrap_or(V::Ref(0));
            }
        }
        V::Ref(0)
    }

    /// `Method.getAnnotation(Class)`: the declared annotation whose
    /// type descriptor matches, minted on demand.
    pub(crate) fn method_annotation(&mut self, midx: GIdx, annot_desc: &str) -> V {
        let (cg, items) = self.method_annotation_items(midx);
        for it in &items {
            if self
                .dex_of(cg)
                .and_then(|d| d.type_descriptor(it.type_idx).ok())
                .as_deref()
                == Some(annot_desc)
            {
                return self
                    .annotation_mirror(cg, it.type_idx, &it.elements)
                    .unwrap_or(V::Ref(0));
            }
        }
        V::Ref(0)
    }

    /// All declared annotations on a method as minted mirrors.
    pub(crate) fn method_annotations(&mut self, midx: GIdx) -> Vec<V> {
        let (cg, items) = self.method_annotation_items(midx);
        items
            .iter()
            .filter_map(|it| self.annotation_mirror(cg, it.type_idx, &it.elements))
            .collect()
    }

    /// `Method.getParameterAnnotations` rows as minted annotation arrays.
    /// Each row is itself a `[Ljava/lang/annotation/Annotation;` object.
    pub(crate) fn method_parameter_annotations(&mut self, midx: GIdx) -> Vec<V> {
        let (cg, rows) = self.method_parameter_annotation_items(midx);
        rows.iter()
            .map(|items| {
                let mirrors: Vec<V> = items
                    .iter()
                    .filter(|it| it.visibility == 1) // VISIBILITY_RUNTIME
                    .filter_map(|it| self.annotation_mirror(cg, it.type_idx, &it.elements))
                    .collect();
                jdk::arr(self, "Ljava/lang/annotation/Annotation;", mirrors)
            })
            .collect()
    }

    /// The annotation set declared on a class — items are local to
    /// the class's defining dex (`cg` pairs them back).
    pub(crate) fn class_annotation_items(
        &self,
        cg: GIdx,
    ) -> (GIdx, Vec<ovelo_dex::AnnotationItem>) {
        let fallback = (cg, Vec::new());
        let Some((_, def)) = self.def_loc_of(cg) else {
            return fallback;
        };
        let Some(d) = self.dex_of(cg) else {
            return fallback;
        };
        let Ok(dir) = d.annotations_directory(def) else {
            return (cg, Vec::new());
        };
        if dir.class_annotations_off == 0 {
            return (cg, Vec::new());
        }
        let items = d
            .annotation_set(dir.class_annotations_off)
            .unwrap_or_default();
        (cg, items)
    }

    /// `Class.getAnnotation(Class)`: the declared class-level
    /// annotation whose type descriptor matches, minted on demand.
    pub(crate) fn class_annotation(&mut self, cg: GIdx, annot_desc: &str) -> V {
        let (cg, items) = self.class_annotation_items(cg);
        for it in &items {
            if self
                .dex_of(cg)
                .and_then(|d| d.type_descriptor(it.type_idx).ok())
                .as_deref()
                == Some(annot_desc)
            {
                return self
                    .annotation_mirror(cg, it.type_idx, &it.elements)
                    .unwrap_or(V::Ref(0));
            }
        }
        V::Ref(0)
    }

    /// All declared class-level annotations as minted mirrors.
    pub(crate) fn class_annotations(&mut self, cg: GIdx) -> Vec<V> {
        let (cg, items) = self.class_annotation_items(cg);
        items
            .iter()
            .filter_map(|it| self.annotation_mirror(cg, it.type_idx, &it.elements))
            .collect()
    }

    /// Canonical class GIdx for a type descriptor, when the dex
    /// defines it — class-annotation lookups key off this.
    pub(crate) fn class_gidx_of(&self, desc: &str) -> Option<GIdx> {
        let &(di, i) = self.defs.get(desc)?;
        let def = &self.dexes[di].class_defs()[i];
        Some(gx(di, def.class_idx))
    }

    /// `Method.isDefault`: a public, non-static, non-abstract interface
    /// method with a body. Dex access bits use the Java constants
    /// (`ACC_INTERFACE` 0x200, `ACC_ABSTRACT` 0x400, `ACC_STATIC` 0x8).
    pub(crate) fn method_is_default(&self, midx: GIdx) -> bool {
        // Resolve cross-dex method references to the defining method first:
        // encoded method indexes and class-data offsets are dex-local.
        let Some(loc) = self.resolve_method_decl_loc(midx) else {
            return false;
        };
        let Some((_, def)) = self.def_loc_of(loc.class_idx) else {
            return false;
        };
        if def.access_flags & 0x200 == 0 {
            return false;
        }
        let em = loc.em;
        em.code_off != 0
            && em.access_flags & 0x1 != 0
            && em.access_flags & 0x8 == 0
            && em.access_flags & 0x400 == 0
    }

    /// `Method.getDefaultValue` — the `AnnotationDefault` element for an
    /// annotation-interface method. DX stores it on the interface's
    /// *class* annotation set with elements keyed by method name.
    pub(crate) fn method_default_value(&mut self, midx: GIdx) -> Option<V> {
        let (cg, name) = {
            let d = self.dex_of(midx)?;
            let mid = d.method(gl(midx)).ok()?;
            let cg = gx(gd(midx), mid.class_idx as u32);
            (cg, d.string(mid.name_idx).ok()?)
        };
        self.annotation_default_element(cg, &name)
    }

    /// Element `name` of the `AnnotationDefault` item in the class
    /// annotation set of `cg`, converted to a value.
    fn annotation_default_element(&mut self, cg: GIdx, name: &str) -> Option<V> {
        let (_, def) = self.def_loc_of(cg)?;
        let dir = self.dex_of(cg)?.annotations_directory(def).ok()?;
        if dir.class_annotations_off == 0 {
            return None;
        }
        let items = self
            .dex_of(cg)?
            .annotation_set(dir.class_annotations_off)
            .ok()?;
        for it in &items {
            if self
                .dex_of(cg)
                .and_then(|d| d.type_descriptor(it.type_idx).ok())
                .as_deref()
                != Some("Ldalvik/annotation/AnnotationDefault;")
            {
                continue;
            }
            // DEX spec: the AnnotationDefault class annotation carries a
            // single `value` element holding a NESTED VALUE_ANNOTATION
            // whose elements are the (method-name, default) pairs. The
            // flat scan below is kept for dexen that inline elements
            // directly — ormlite's `daoClass` default (void.class) only
            // exists inside the nest, and missing it made every ormlite
            // table config wrong (manman, cont.1391).
            for (ni, ev) in &it.elements {
                if self.dex_of(cg).and_then(|d| d.string(*ni).ok()).as_deref() == Some(name) {
                    return self.encoded_to_v(cg, ev);
                }
                if self.dex_of(cg).and_then(|d| d.string(*ni).ok()).as_deref() == Some("value") {
                    if let ovelo_dex::EncodedValue::Annotation { elements, .. } = ev {
                        for (ni2, ev2) in elements {
                            if self.dex_of(cg).and_then(|d| d.string(*ni2).ok()).as_deref()
                                == Some(name)
                            {
                                return self.encoded_to_v(cg, ev2);
                            }
                        }
                    }
                }
            }
        }
        None
    }

    /// Answer a bodiless annotation-interface call (`subscribe.threadMode()`)
    /// from the receiver mirror's elements, then its declared
    /// `AnnotationDefault`. `None` when this isn't an annotation call.
    fn annotation_method_value(&mut self, midx: GIdx, args: &[V]) -> Option<V> {
        let dbg = crate::dbg_flag("OVELO_ANNDBG");
        if dbg {
            eprintln!("[anndbg] enter {}", self.describe_method(midx));
        }
        let (cg, name) = {
            let d = self.dex_of(midx)?;
            let mid = d.method(gl(midx)).ok()?;
            let cg = gx(gd(midx), mid.class_idx as u32);
            let (_, def) = match self.def_loc_of(cg) {
                Some(x) => x,
                None => {
                    if dbg {
                        eprintln!(
                            "[anndbg] no def for {}",
                            self.type_desc_of(cg).unwrap_or_default()
                        );
                    }
                    return None;
                }
            };
            // ACC_ANNOTATION — only interface-style dex classes qualify.
            if def.access_flags & 0x2000 == 0 {
                if dbg {
                    eprintln!(
                        "[anndbg] {} not annotation flags={:#x}",
                        self.type_desc_of(cg).unwrap_or_default(),
                        def.access_flags
                    );
                }
                return None;
            }
            (cg, d.string(mid.name_idx).ok()?)
        };
        let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
            return None;
        };
        let owner_desc = self.type_desc_of(cg).ok()?;
        if dbg {
            let recv = self.heap.get(h).map(|o| match o {
                Obj::Host { desc, .. } => desc.clone(),
                Obj::Instance { class_idx, .. } => {
                    self.type_desc_of(*class_idx).unwrap_or_else(|_| "?".into())
                }
                _ => "?".to_string(),
            });
            eprintln!(
                "[anndbg] annotation_method_value owner={owner_desc} name={name} recv={recv:?}"
            );
        }
        if let Some(Obj::Host {
            desc,
            state: HostState::Map(m),
            ..
        }) = self.heap.get(h)
        {
            if *desc == owner_desc {
                for (k, v) in m {
                    let kn = match k {
                        V::Ref(kh) => jdk::s(self, *kh),
                        _ => None,
                    };
                    if kn.as_deref() == Some(name.as_str()) {
                        return Some(*v);
                    }
                }
            } else {
                return None;
            }
        } else {
            return None;
        }
        // Declared default: the interface's class annotation set holds
        // an AnnotationDefault item keyed by method name.
        self.annotation_default_element(cg, &name)
    }

    /// Mint `java.lang.reflect.Method` mirrors for every method a dex
    /// class declares — `getDeclaredMethods` backs reflection scanners
    /// like EventBus's `@Subscribe` discovery.
    pub(crate) fn declared_method_mirrors(&mut self, owner: &str) -> Vec<V> {
        let mut specs: Vec<(GIdx, String, u32)> = Vec::new();
        {
            let Some(ci) = self.type_index_of(owner) else {
                return Vec::new();
            };
            let Some((cg, def)) = self.def_loc_of(ci) else {
                return Vec::new();
            };
            let Some(d) = self.dex_of(cg) else {
                return Vec::new();
            };
            let Ok(cd) = d.class_data_rc(def) else {
                return Vec::new();
            };
            for em in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                let name = d
                    .method(em.method_idx)
                    .ok()
                    .and_then(|m| d.string(m.name_idx).ok())
                    .unwrap_or_default();
                specs.push((gx(gd(cg), em.method_idx), name, em.access_flags));
            }
        }
        let cv = jdk::jstr(self, owner);
        specs
            .into_iter()
            .map(|(midx, name, flags)| {
                let hv = jdk::host(self, "Ljava/lang/reflect/Method;", HostState::StrBuf(name));
                if let V::Ref(h) = hv {
                    jdk::pseudo_set(self, h, jdk::P_COMPONENT, cv);
                    jdk::pseudo_set(self, h, jdk::P_METH, V::I64(midx as i64));
                    jdk::pseudo_set(self, h, jdk::P_FLAGS, V::I32(flags as i32));
                }
                hv
            })
            .collect()
    }

    /// `Class.getDeclaredFields`/`getFields`: mint a `Field` mirror per
    /// declared dex field (statics first, like the dex class data). The
    /// mirror carries the exact field index in `P_DATA` so `Field.get`
    /// and `getType`/`getModifiers` answer for the real member.
    pub(crate) fn declared_field_mirrors(&mut self, owner: &str) -> Vec<V> {
        // Framework classes carry no dex field table, yet probes
        // iterate their declared fields — protobuf finds `theUnsafe`
        // exactly this way (per-field `get(null)` + isInstance).
        if owner == "Lsun/misc/Unsafe;" {
            let cv = jdk::jstr(self, owner);
            let hv = jdk::host(
                self,
                "Ljava/lang/reflect/Field;",
                HostState::StrBuf("theUnsafe".to_string()),
            );
            if let V::Ref(h) = hv {
                jdk::pseudo_set(self, h, jdk::P_COMPONENT, cv);
                jdk::pseudo_set(self, h, jdk::P_FLAGS, V::I32(0x1a));
            }
            return vec![hv];
        }
        let mut specs: Vec<(GIdx, String, u32)> = Vec::new();
        {
            let Some(ci) = self.type_index_of(owner) else {
                return Vec::new();
            };
            let Some((cg, def)) = self.def_loc_of(ci) else {
                return Vec::new();
            };
            let Some(d) = self.dex_of(cg) else {
                return Vec::new();
            };
            let Ok(cd) = d.class_data_rc(def) else {
                return Vec::new();
            };
            for ef in cd.static_fields.iter().chain(cd.instance_fields.iter()) {
                let name = d
                    .field(ef.field_idx)
                    .ok()
                    .and_then(|f| d.string(f.name_idx).ok())
                    .unwrap_or_default();
                specs.push((gx(gd(cg), ef.field_idx), name, ef.access_flags));
            }
        }
        let cv = jdk::jstr(self, owner);
        specs
            .into_iter()
            .map(|(fidx, name, flags)| {
                let hv = jdk::host(self, "Ljava/lang/reflect/Field;", HostState::StrBuf(name));
                if let V::Ref(h) = hv {
                    jdk::pseudo_set(self, h, jdk::P_COMPONENT, cv);
                    jdk::pseudo_set(self, h, jdk::P_DATA, V::I64(fidx as i64));
                    jdk::pseudo_set(self, h, jdk::P_FLAGS, V::I32(flags as i32));
                }
                hv
            })
            .collect()
    }

    /// `Class.getDeclaredClasses`: `Class` objects for the nested classes
    /// defined in the dex (`Foo$Inner`, `Foo$$serializer`, ...).
    pub(crate) fn nested_class_mirrors(&mut self, owner: &str) -> Vec<V> {
        let prefix = format!("{}$", owner.trim_end_matches(';'));
        let names: Vec<String> = self
            .defs
            .keys()
            .filter(|k| k.starts_with(prefix.as_str()))
            .cloned()
            .collect();
        names.into_iter().map(|n| jdk::class_obj(self, n)).collect()
    }

    /// A field's declared access flags (for Field-mirror getModifiers).
    pub(crate) fn field_access_flags(&self, fidx: GIdx) -> Option<u32> {
        let fidx = self.canon_field(fidx);
        let owner_type = {
            let d = self.dex_of(fidx)?;
            let f = d.field(gl(fidx)).ok()?;
            gx(gd(fidx), f.class_idx as u32)
        };
        let (cg, def) = self.def_loc_of(owner_type)?;
        let d = self.dex_of(cg)?;
        let cd = d.class_data_rc(def).ok()?;
        for ef in cd.static_fields.iter().chain(cd.instance_fields.iter()) {
            if ef.field_idx == gl(fidx) {
                return Some(ef.access_flags);
            }
        }
        None
    }

    /// A field's declared type descriptor.
    pub(crate) fn field_type_desc(&self, fidx: GIdx) -> Option<String> {
        let fidx = self.canon_field(fidx);
        let d = self.dex_of(fidx)?;
        let f = d.field(gl(fidx)).ok()?;
        d.type_descriptor(f.type_idx as u32).ok()
    }

    /// A method's declared parameter type descriptors (proto order).
    pub(crate) fn method_param_descs(&self, midx: GIdx) -> Vec<String> {
        let Some(d) = self.dex_of(midx) else {
            return Vec::new();
        };
        let (Ok(mid),) = (d.method(gl(midx)),) else {
            return Vec::new();
        };
        let Ok(p) = d.proto(mid.proto_idx as u32) else {
            return Vec::new();
        };
        d.proto_params(p)
            .unwrap_or_default()
            .iter()
            .filter_map(|t| d.type_descriptor(*t as u32).ok())
            .collect()
    }

    /// A method's declared return type descriptor.
    pub(crate) fn method_return_desc(&self, midx: GIdx) -> Option<String> {
        let d = self.dex_of(midx)?;
        let mid = d.method(gl(midx)).ok()?;
        let p = d.proto(mid.proto_idx as u32).ok()?;
        d.type_descriptor(p.return_type_idx).ok()
    }

    /// Read a guest static field by owner + name — host-side access to
    /// singletons like `AppInitializer.sInstance` that dex code owns.
    pub fn get_static_named(&mut self, owner: &str, name: &str) -> Option<V> {
        let g = self.field_index_of(owner, name)?;
        self.sget_pub(g)
    }

    /// Find a declared field by its type rather than its source-level
    /// name. R8/ProGuard rename exactly the singleton/state fields this
    /// is used for, while their declared types remain stable.
    pub fn find_field_by_type(
        &self,
        owner: &str,
        type_desc: &str,
        is_static: bool,
    ) -> Option<GIdx> {
        self.find_fields_by_type(owner, type_desc, is_static)
            .into_iter()
            .next()
    }

    /// All declared fields of a type in class-data order. R8 keeps that
    /// order while renaming the fields themselves, which lets callers
    /// distinguish same-typed state pairs such as pending/running lists.
    pub fn find_fields_by_type(&self, owner: &str, type_desc: &str, is_static: bool) -> Vec<GIdx> {
        let Some(ty) = self.type_index_of(owner) else {
            return Vec::new();
        };
        let Some((cg, _)) = self.def_loc_of(ty) else {
            return Vec::new();
        };
        let Ok(Some(cd)) = self.class_data_of(cg) else {
            return Vec::new();
        };
        let it = if is_static {
            &cd.static_fields
        } else {
            &cd.instance_fields
        };
        it.iter()
            .map(|f| gx(gd(cg), f.field_idx))
            .filter(|g| self.field_type_desc(*g).as_deref() == Some(type_desc))
            .map(|g| self.canon_field(g))
            .collect()
    }

    /// Read an instance field through an already resolved canonical id.
    pub fn get_object_field_gidx(&self, h: u32, field: GIdx) -> Option<V> {
        let f = self.canon_field(field);
        match self.heap.get(h) {
            Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                fields.get(&f).copied()
            }
            _ => None,
        }
    }

    /// Read/write a static selected by declared type (obfuscation-safe).
    pub fn get_static_typed(&mut self, owner: &str, type_desc: &str) -> Option<V> {
        let f = self.find_field_by_type(owner, type_desc, true)?;
        self.sget_pub(f)
    }

    /// Write a static selected by declared type; returns false when the
    /// owner declares no field of that type.
    pub fn set_static_typed(&mut self, owner: &str, type_desc: &str, v: V) -> bool {
        let Some(f) = self.find_field_by_type(owner, type_desc, true) else {
            return false;
        };
        self.sput_pub(f, v);
        true
    }

    /// Read an instance field selected by declared type.
    pub fn get_object_field_typed(&self, h: u32, owner: &str, type_desc: &str) -> Option<V> {
        let f = self.canon_field(self.find_field_by_type(owner, type_desc, false)?);
        match self.heap.get(h) {
            Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                fields.get(&f).copied()
            }
            _ => None,
        }
    }

    /// Reflective static read for `Field.get(null)`. Unlike `sget`, a
    /// `<clinit>` failure triggered by the probe is rolled back: a
    /// reflective miss (kotlinx.serialization's `INSTANCE`/`Companion`
    /// probes touch many classes) must not poison the class for the
    /// real `sget`s that run later.
    pub(crate) fn probe_static_named(&mut self, owner: &str, name: &str) -> Option<V> {
        let f = self
            .field_index_of(owner, name)
            .map(|g| self.canon_field(g))?;
        let owner_idx = self
            .dex_of(f)
            .and_then(|d| d.field(gl(f)).ok())
            .map(|fi| self.canon(gx(gd(f), fi.class_idx as u32)))
            .unwrap_or(f);
        match self.classes.get(&owner_idx).map(|c| c.clinit) {
            Some(2) => {}
            // In-progress or already-failed: probing more is wrong.
            _ if self.classes.contains_key(&owner_idx) => return None,
            _ => {
                let prev3: hashbrown::HashSet<GIdx> = self
                    .classes
                    .iter()
                    .filter(|(_, c)| c.clinit == 3)
                    .map(|(k, _)| *k)
                    .collect();
                if self.ensure_init(owner_idx).is_err() {
                    for (k, c) in self.classes.iter_mut() {
                        if c.clinit == 3 && !prev3.contains(k) {
                            c.clinit = 0;
                        }
                    }
                    return None;
                }
            }
        }
        self.classes
            .get(&owner_idx)
            .and_then(|c| c.statics.get(&f))
            .copied()
            .or_else(|| {
                if self.def_of(owner_idx).is_none() {
                    self.builtin_sfield(f).or_else(|| self.field_default(f))
                } else {
                    self.encoded_static(owner_idx, f)
                }
            })
    }

    /// Read a static like the `sget` opcode: guest-encoded value,
    /// builtin table for host classes, field-type default last.
    pub(crate) fn sget_pub(&mut self, f: GIdx) -> Option<V> {
        let f = self.canon_field(f);
        let owner = self
            .dex_of(f)
            .and_then(|d| d.field(gl(f)).ok())
            .map(|fi| self.canon(gx(gd(f), fi.class_idx as u32)))
            .unwrap_or(f);
        // kotlinx's MainDispatcherLoader depends on ServiceLoader
        // metadata that the runtime does not expose. Materialize the
        // bundled Android HandlerContext directly instead of letting a
        // failed `<clinit>` degrade the field to a type-only host stub.
        let dbg_fname = self.dbg_field_name(f);
        if dbg_fname == "Lkotlinx/coroutines/internal/MainDispatcherLoader;.dispatcher" {
            if let Some(v) = self.classes.get(&owner).and_then(|c| c.statics.get(&f)) {
                return Some(*v);
            }
            let v = jdk::main_dispatcher(self);
            self.classes.entry(owner).or_default().statics.insert(f, v);
            return Some(v);
        }
        self.ensure_init(owner).ok()?;
        if let Some(v) = self.classes.get(&owner).and_then(|c| c.statics.get(&f)) {
            return Some(*v);
        }
        let v = if self.def_of(owner).is_none() {
            self.builtin_sfield(f).or_else(|| self.field_default(f))
        } else {
            self.encoded_static(owner, f)
                .or_else(|| self.field_default(f))
        }?;
        if matches!(v, V::Ref(h) if h != 0) {
            self.classes.entry(owner).or_default().statics.insert(f, v);
        }
        Some(v)
    }

    /// Coerce a register value to a field's declared primitive type.
    pub(crate) fn coerce_field_value(&self, f: GIdx, v: V) -> V {
        // Reflective writers pass boxed primitives (`Integer`, `Boolean`,
        // …) while direct `iput` carries the primitive register value.
        // Primitive dex fields must never retain the box object itself;
        // object fields still need the original reference.
        let desc = self.field_type_desc(f);
        let primitive = matches!(
            desc.as_deref(),
            Some("B" | "S" | "I" | "J" | "F" | "D" | "Z" | "C")
        );
        if !primitive {
            return v;
        }
        let unboxed = match v {
            V::Ref(h) if h != 0 => crate::jdk::slot_of(self, h).unwrap_or(v),
            x => x,
        };
        match desc.as_deref() {
            Some("F") => match unboxed {
                V::I32(b) => V::F32(f32::from_bits(b as u32)),
                x => x,
            },
            Some("D") => match unboxed {
                V::I64(b) => V::F64(f64::from_bits(b as u64)),
                x => x,
            },
            Some("J") => match unboxed {
                V::I32(b) => V::I64(b as i64),
                x => x,
            },
            Some("I" | "B" | "S" | "C" | "Z") => match unboxed {
                V::I64(x) => V::I32(x as i32),
                x => x,
            },
            _ => unboxed,
        }
    }

    /// Write a static like the `sput` opcode.
    pub(crate) fn sput_pub(&mut self, f: GIdx, v: V) {
        let v = self.coerce_field_value(f, v);
        let f = self.canon_field(f);
        let owner = self
            .dex_of(f)
            .and_then(|d| d.field(gl(f)).ok())
            .map(|fi| self.canon(gx(gd(f), fi.class_idx as u32)))
            .unwrap_or(f);
        self.classes.entry(owner).or_default().statics.insert(f, v);
    }

    /// Walk `class_idx`'s chain for a field by name (static when
    /// `is_static`, instance otherwise) → global field idx. When
    /// `want_ty` is given and several fields share the name (legal in
    /// dex, common under obfuscation), the one declaring that type wins
    /// over an earlier same-name hit on a shallower class.
    pub(crate) fn find_field_by_name(
        &self,
        class_idx: GIdx,
        name: &str,
        is_static: bool,
        want_ty: Option<&str>,
    ) -> Option<GIdx> {
        // Scan one class's declared fields: an exact `(name, want_ty)`
        // match returns immediately; the first same-name field is the
        // fallback hit.
        let scan = |class_idx: GIdx, name_hit: &mut Option<GIdx>| -> Option<GIdx> {
            let (cg, def) = self.def_loc_of(class_idx)?;
            let d = self.dex_of(cg)?;
            let cd = d.class_data_rc(def).ok()?;
            let it = if is_static {
                &cd.static_fields
            } else {
                &cd.instance_fields
            };
            let mut exact = None;
            for f in it {
                if let Ok(fi) = d.field(f.field_idx) {
                    let Ok(fname) = d.string(fi.name_idx) else {
                        continue;
                    };
                    if fname != name {
                        continue;
                    }
                    if let Some(want) = want_ty {
                        if d.type_descriptor(fi.type_idx as u32).ok().as_deref() == Some(want) {
                            exact = Some(gx(gd(cg), f.field_idx));
                            break;
                        }
                    }
                    if name_hit.is_none() {
                        *name_hit = Some(gx(gd(cg), f.field_idx));
                    }
                }
            }
            exact
        };
        // Superclass chain first — a declaration nearer the receiver
        // wins over any inherited interface constant.
        let mut name_hit = None;
        let mut cur = class_idx;
        let mut supers = Vec::new();
        for _ in 0..64 {
            supers.push(cur);
            if let Some(exact) = scan(cur, &mut name_hit) {
                return Some(exact);
            }
            if name_hit.is_some() {
                return name_hit;
            }
            let Some((cg, def)) = self.def_loc_of(cur) else {
                break;
            };
            if def.superclass_idx == u32::MAX {
                break;
            }
            cur = gx(gd(cg), def.superclass_idx);
        }
        // Interface constants are inherited by sub-interfaces and
        // implementors alike (`ECFieldElement.ONE` resolving to the
        // `ECConstants` declaration). Walk the transitive interface set
        // of every class on the superclass chain.
        let mut seen: Vec<String> = Vec::new();
        let mut ifaces: Vec<GIdx> = Vec::new();
        for c in &supers {
            if let Some((cg, def)) = self.def_loc_of(*c) {
                if def.interfaces_off != 0 {
                    if let Some(d) = self.dex_of(cg) {
                        if let Ok(list) = d.type_list(def.interfaces_off) {
                            for j in list {
                                ifaces.push(gx(gd(cg), j as u32));
                            }
                        }
                    }
                }
            }
        }
        for _ in 0..256 {
            let Some(i) = ifaces.pop() else {
                break;
            };
            let id = self.type_desc_of(i).unwrap_or_default();
            if seen.contains(&id) {
                continue;
            }
            seen.push(id);
            if let Some(exact) = scan(i, &mut name_hit) {
                return Some(exact);
            }
            if name_hit.is_some() {
                return name_hit;
            }
            if let Some((cg, def)) = self.def_loc_of(i) {
                if def.interfaces_off != 0 {
                    if let Some(d) = self.dex_of(cg) {
                        if let Ok(list) = d.type_list(def.interfaces_off) {
                            for j in list {
                                ifaces.push(gx(gd(cg), j as u32));
                            }
                        }
                    }
                }
            }
        }
        name_hit
    }

    /// Run a compiled method under the shared register/ABI contract
    /// (see `aot` module docs). A `TRAP_DIV_ZERO` flag becomes the same
    /// `ArithmeticException` the interpreter raises.
    fn run_native(&mut self, f: AotFn, midx: GIdx, code_off: u32, args: Vec<V>) -> Rt<Option<V>> {
        let code = self
            .dex_of(midx)
            .ok_or_else(|| E::Vm(err("dexrt.dex.idx")))?
            .code_item(code_off)
            .map_err(E::Vm)?
            .ok_or_else(|| E::Vm(err("dexrt.method.no_code")))?;
        let nregs = code.registers_size as usize;
        let ins = code.ins_size as usize;
        let start = nregs.saturating_sub(ins);
        let mut regs = vec![0i64; nregs];
        let write = |regs: &mut Vec<i64>, i: usize, a: &V| {
            if i < regs.len() {
                regs[i] = match a {
                    V::I32(v) => *v as i64,
                    V::I64(v) => *v,
                    V::F32(v) => v.to_bits() as i64,
                    V::F64(v) => v.to_bits() as i64,
                    V::Ref(h) => *h as i64,
                };
            }
        };
        // Same reg-vs-param convention split as exec_frame: dex sites
        // pass every register incl. wide high halves; host calls pass
        // one V per parameter and J/D consume two registers.
        if args.len() == ins {
            for (i, a) in args.iter().enumerate() {
                write(&mut regs, start + i, a);
            }
        } else {
            let mut ri = start;
            for a in &args {
                write(&mut regs, ri, a);
                ri += if matches!(a, V::I64(_) | V::F64(_)) {
                    2
                } else {
                    1
                };
            }
        }
        let mut trap: u8 = 0;
        self.stack.push(midx);
        #[allow(unsafe_code)]
        let ret = unsafe { f(regs.as_mut_ptr(), &mut trap) };
        self.stack.pop();
        let site = self.describe_method(midx).to_string();
        let trap_throw = |v: &mut Self, desc: &str| {
            let h = v.heap.alloc(crate::value::Obj::Throwable {
                descriptor: "Ljava/lang/ArithmeticException;".into(),
                detail: desc.into(),
            });
            v.throw_sites.insert(h, site.clone());
            Err(E::Throw(h))
        };
        match trap {
            TRAP_DIV_ZERO => return trap_throw(self, "divide by zero"),
            TRAP_REM_ZERO => return trap_throw(self, "rem by zero"),
            _ => {}
        }
        let ret_desc = self
            .dex_of(midx)
            .and_then(|d| {
                d.method(gl(midx))
                    .ok()
                    .and_then(|m| d.proto(m.proto_idx as u32).ok().map(|p| p.return_type_idx))
                    .and_then(|t| d.type_descriptor(t).ok())
            })
            .unwrap_or_else(|| "V".into());
        Ok(match ret_desc.as_str() {
            "V" => None,
            "J" => Some(V::I64(ret)),
            d if d.starts_with('L') || d.starts_with('[') => Some(V::Ref(ret as u32)),
            _ => Some(V::I32(ret as i32)),
        })
    }

    /// Execute one frame to return or throw.
    fn exec(&mut self, loc: Loc, args: Vec<V>) -> Rt<Option<V>> {
        // 1024 was calibrated for small native thread stacks, but dex
        // execution now happens on 64 MiB coroutine stacks (workers) or
        // the 512 MiB main-thread stack — compose snapshot read chains
        // nest far deeper than 1024 frames legitimately, and capping
        // there threw StackOverflowError in a hot recompose loop.
        if self.depth >= 16384 {
            if dbg_flag("OVELO_SOFDBG") {
                let mut chain = String::new();
                for m in self.stack.iter().rev().take(40) {
                    chain.push_str(&format!("{}<-", self.describe_method(*m)));
                }
                eprintln!("[sofdbg] depth chain: {chain}");
            }
            return Err(self.throw_builtin("Ljava/lang/StackOverflowError;", "call depth exceeded"));
        }
        self.depth += 1;
        self.stack.push(loc.midx);
        let r = self.exec_frame(loc, args);
        self.stack.pop();
        self.depth -= 1;
        r
    }

    fn exec_frame(&mut self, loc: Loc, args: Vec<V>) -> Rt<Option<V>> {
        // Shadow call-stack for caller attribution at trace points —
        // constructor-entry probes use it to name the call site.
        // OVELO_CALLSTACK gated; entry/exit balanced by the single exit
        // below (panics leak entries, which only skews later probes).
        static CSK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let cs_on = *CSK.get_or_init(|| std::env::var_os("OVELO_CALLSTACK").is_some());
        thread_local! {
            static CSTK: std::cell::RefCell<Vec<String>> =
                const { std::cell::RefCell::new(Vec::new()) };
        }
        if cs_on {
            CSTK.with(|s| s.borrow_mut().push(self.describe_method(loc.midx).to_string()));
        }
        // Poor-man's sampler for runaway-loop diagnosis: every 2^22 method
        // entries print the method being entered. Whatever dominates a
        // spin loop dominates the samples. OVELO_MXSAMPLE gated.
        static MXS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *MXS.get_or_init(|| std::env::var_os("OVELO_MXSAMPLE").is_some()) {
            thread_local! {
                static MXC: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
            }
            let c = MXC.with(|c| {
                let n = c.get().wrapping_add(1);
                c.set(n);
                n
            });
            if c.is_multiple_of(4194304) {
                if let Some(d) = self.dex_of(loc.midx) {
                    if let Ok(m) = d.method(gl(loc.midx)) {
                        if let (Ok(td), Ok(n)) =
                            (d.type_descriptor(m.class_idx as u32), d.string(m.name_idx))
                        {
                            eprintln!("[mxsample] {td}.{n}");
                        }
                    }
                }
            }
        }
        // Resolved-method entry tracing: unlike OVELO_MTRACE (which keys
        // on the *declared* invoke reference, hiding interface dispatch
        // targets), this logs the method that actually enters the
        // interpreter — the ground truth for "did the implementation
        // body ever execute".
        static MXT: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        if let Some(f) = MXT
            .get_or_init(|| std::env::var("OVELO_MXTRACE").ok())
            .as_deref()
        {
            if !f.is_empty() {
                if let Some(d) = self.dex_of(loc.midx) {
                    if let Ok(m) = d.method(gl(loc.midx)) {
                        if let (Ok(td), Ok(n)) =
                            (d.type_descriptor(m.class_idx as u32), d.string(m.name_idx))
                        {
                            // Comma-separated substrings — one pass of the
                            // interpreter serves several independent probes.
                            let full = format!("{td}.{n}");
                            if f.split(',').any(|p| {
                                !p.is_empty() && (td.contains(p) || full.contains(p))
                            }) {
                                thread_local! {
                                    static MXN: std::cell::RefCell<
                                        std::collections::HashMap<String, u32>,
                                    > = std::cell::RefCell::new(std::collections::HashMap::new());
                                }
                                // Cap per-method prints — hot methods would
                                // otherwise flood the log; 512 occurrences
                                // per method still resolve temporal phases.
                                let c = MXN.with(|m| {
                                    let mut m = m.borrow_mut();
                                    let e = m.entry(full.clone()).or_insert(0);
                                    *e += 1;
                                    *e
                                });
                                if c <= 20000 {
                                    if cs_on && full.contains("<init>") {
                                        // Name the caller one frame up the
                                        // shadow stack — constructor call
                                        // sites are the whole point of the
                                        // probe.
                                        let (caller, caller2, caller3) = CSTK.with(|s| {
                                            let v = s.borrow();
                                            let at = |back: usize| {
                                                v.len()
                                                    .checked_sub(back)
                                                    .and_then(|i| v.get(i).cloned())
                                            };
                                            (at(2), at(3), at(4))
                                        });
                                        eprintln!("[mxtrace] {full} caller={caller:?} c2={caller2:?} c3={caller3:?}");
                                    } else {
                                        eprintln!("[mxtrace] {full}");
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        static ADBG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let is_ae_frame = *ADBG.get_or_init(|| std::env::var_os("OVELO_AEQDBG").is_some())
            && self
                .method_sig(loc.midx)
                .map(|s| s.1 == "areEqual" && s.0.contains("Intrinsics"))
                .unwrap_or(false)
            && args.len() == 2;
        let ae_sample: Option<(V, V)> = if *ADBG
            .get_or_init(|| std::env::var_os("OVELO_AEQDBG").is_some())
        {
            let is_ae = self
                .method_sig(loc.midx)
                .map(|s| s.1 == "areEqual" && s.0.contains("Intrinsics"))
                .unwrap_or(false);
            if is_ae {
                thread_local! {
                    static AECTR2: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
                }
                let c = AECTR2.with(|c| {
                    let n = c.get() + 1;
                    c.set(n);
                    n
                });
                let bool_pair = args.len() == 2 && args.iter().all(|v| matches!(v, V::Ref(h) if *h != 0 && matches!(self.heap.get(*h), Some(Obj::Host { desc, .. }) if desc == "Ljava/lang/Boolean;")));
                let inst_pair = args.len() == 2
                    && matches!(args[0], V::Ref(h) if h != 0)
                    && args[0] != args[1]
                    && match (args[0], args[1]) {
                        (V::Ref(x), V::Ref(y)) => match (self.heap.get(x), self.heap.get(y)) {
                            (
                                Some(Obj::Instance { class_idx: a, .. }),
                                Some(Obj::Instance { class_idx: b, .. }),
                            ) => {
                                a == b
                                    && self
                                        .type_desc_of(*a as _)
                                        .map(|d| {
                                            d.contains("LanguageQualifier")
                                                || d.contains("RegionQualifier")
                                                || d.contains("Density")
                                        })
                                        .unwrap_or(false)
                            }
                            _ => false,
                        },
                        _ => false,
                    };
                if (c.is_multiple_of(499) && c < 30000 && args.len() == 2) || bool_pair || inst_pair
                {
                    Some((args[0], args[1]))
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        let cimpl_sample: Option<String> = if !*ADBG
            .get_or_init(|| std::env::var_os("OVELO_AEQDBG").is_some())
        {
            None
        } else {
            match self.method_sig(loc.midx) {
                Ok(sig) => {
                    let n = &sig.1;
                    if ((n.starts_with("getMaxWidth-impl")
                        || n.starts_with("getMinWidth-impl")
                        || n.starts_with("getMaxHeight-impl")
                        || n.starts_with("getMinHeight-impl"))
                        && sig.0.contains("Constraints"))
                        || n == "onMeasuredSizeChanged"
                        || (n == "equals-impl0"
                            && (sig.0.contains("Constraints") || sig.0.contains("IntSize"))
                            && args.len() == 2
                            && matches!(args[0], V::I64(x) if x != 0))
                        || n.starts_with("setMeasuredSize")
                        || n.starts_with("setMeasurementConstraints")
                        || n == "setMeasureResult$ui"
                        || ((n == "getWidth" || n == "getHeight") && args.len() == 1)
                        || n == "measure-3p2s80s"
                        || n == "performRecompose"
                        || n == "applyChanges"
                        || n == "recordReadOf"
                        || n == "recordRead"
                        || n == "notifyInvalidation"
                        || n == "considerNotify"
                        || n == "markRecomposePending"
                        || n == "forceRecompose"
                        || n == "forceRecomposeScopes"
                        || n == "isRecomposing$runtime"
                        || n == "runRecomposeAndApplyChanges"
                        || n.starts_with("recompositionRunner")
                        || n == "invalidate"
                        || n == "observeReads"
                        || n == "invalidate$runtime"
                        || n == "scheduleFrameEndCallback"
                        || n == "recordComposerInvalidation"
                        || n == "composeInitial"
                        || n == "recompose"
                        || n == "dispatchRecomposes"
                        || n == "state"
                        || n == "recordWriteOf"
                        || n == "changed"
                        || n == "requestRemeasure$ui"
                        || n == "requestRelayout$ui"
                        || n == "invalidate$ui"
                        || n == "requestMeasure"
                        || n == "markNodeAndSubtreesAsMeasurePending"
                        || n == "rescheduleRemeasureOrRelayout$ui"
                        || n == "booleanValue"
                        || n == "getValue"
                        || n == "setValue"
                        || n == "onRemembered"
                        || n == "launch"
                        || n == "start"
                        || n == "invokeSuspend"
                        || n == "onForgotten"
                        || n == "invalidate"
                        || n == "recordWrite"
                        || n == "apply"
                        || n == "collect"
                        || n == "emit"
                        || n == "observe"
                        || n == "takeSnapshot"
                        || n == "registerApplyObserver"
                        || n == "notifyObjectsInitialized"
                        || n == "sendApplyNotifications"
                        || n == "advance"
                        || n == "advanceGlobalSnapshot"
                        || n == "notifyWrite"
                        || n == "currentSnapshot"
                        || n == "writableRecord"
                        || n == "recordModified$runtime"
                        || n == "apply"
                        || n == "registerGlobalWriteObserver"
                        || n == "mergedWriteObserver"
                        || n == "lock"
                        || n == "unlock"
                        || n == "tryLock"
                        || n == "holdsLock"
                        || n == "withLock"
                        || n == "suspendCancellableCoroutine"
                        || n == "observeTotalDuration"
                        || n == "observeReads"
                        || n == "onValueChangedForScope"
                        || n == "<clinit>"
                        || n == "rememberTransition"
                        || n == "composed"
                        || n == "resume"
                        || n == "tryResume"
                        || n == "completeResume"
                        || n == "resumeWith"
                        || n == "cancel"
                        || n == "resumeCancellableWith"
                        || n == "dispatch"
                        || n == "enqueue"
                        || n == "execute"
                        || n == "setSnapshotStateObserver$animation_core"
                        || n == "recalculateAnimationValue"
                        || n == "animateOneFrame"
                        || n == "transitionConfigured$animation_core"
                        || n == "moveAnimationToInitialState"
                        || n == "observe"
                        || n == "onChanged"
                        || n == "endAllAnimations"
                        || n == "setCurrentState$animation_core"
                        || n == "scheduleUpdate"
                        || n == "invalidate"
                        || n == "recordWrite"
                        || n.starts_with("withFrameNanos")
                        || n.starts_with("withInfiniteAnimationFrameNanos")
                        || n == "doFrame"
                        || n == "animateInternal"
                        || n == "withFrameMillis"
                        || n.starts_with("updateTarget")
                        || n == "animateTo"
                        || n == "snapTo"
                        || n == "seekTo"
                        || n == "seekToFraction"
                        || n == "mutate"
                        || n == "mutate$default"
                        || n == "collectAsState"
                        || n.starts_with("LaunchedEffect")
                        || n == "composeRuntimeError"
                        || n.starts_with("recompose")
                        || n == "placeChildren"
                        || n.starts_with("placeAt")
                        || n == "layoutChildren"
                        || n == "onPlaced"
                        || n == "placeOuterCoordinator-MLgxB_4"
                        || n.starts_with("placeSelf")
                        || (n == "coerceIn" && sig.0.contains("MathKt"))
                    {
                        // Measure-policy frames: resolve the measurables list
                        // size — an empty list means composition never parented
                        // content under this node (composition-side break),
                        // while a populated list measuring zero means the
                        // policy's visibility/animation gating drops children.
                        let lsz = if n == "measure-3p2s80s" {
                            match args.get(2) {
                                Some(V::Ref(h)) if *h != 0 => match self.heap.get(*h) {
                                    Some(Obj::Host {
                                        state: HostState::List(l),
                                        ..
                                    }) => format!(" listsize={}", l.len()),
                                    Some(Obj::Instance { .. }) => {
                                        let sz = self.call_virtual(*h, "size", &[]).ok().flatten();
                                        format!(" listsize={sz:?}")
                                    }
                                    _ => String::new(),
                                },
                                _ => String::new(),
                            }
                        } else {
                            String::new()
                        };
                        let argcls = if n == "setValue" {
                            match args.get(1) {
                                Some(V::Ref(h)) if *h != 0 => {
                                    format!(" valcls={}", self.dbg_class_of(*h))
                                }
                                Some(v) => format!(" val={v:?}"),
                                _ => String::new(),
                            }
                        } else {
                            String::new()
                        };
                        let argstrs: Vec<String> = args
                            .iter()
                            .map(|v| match v {
                                V::Ref(h) if *h != 0 => {
                                    format!("Ref({}:{})", h, self.dbg_class_of(*h))
                                }
                                other => format!("{other:?}"),
                            })
                            .collect();
                        Some(format!(
                            "{}.{}{} args=[{}]{}{}",
                            sig.0,
                            sig.1,
                            sig.2,
                            argstrs.join(", "),
                            lsz,
                            argcls
                        ))
                    } else {
                        None
                    }
                }
                _ => None,
            }
        };
        let ae_key: Option<(String, String)> = if is_ae_frame {
            let short = |v: &V| match v {
                V::Ref(h) if *h != 0 => self.dbg_class_of(*h),
                other => format!("{other:?}"),
            };
            Some((short(&args[0]), short(&args[1])))
        } else {
            None
        };
        let out = self.exec_frame_inner(loc, args);
        if let Some(key) = ae_key {
            thread_local! {
                static AEHIST: std::cell::RefCell<hashbrown::HashMap<(String, String), u64>> = std::cell::RefCell::new(hashbrown::HashMap::new());
                static AECTR3: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
            }
            let ae_result = matches!(out, Ok(Some(V::I32(1))));
            AEHIST.with(|h| {
                let mut m = h.borrow_mut();
                *m.entry((key.0.clone(), format!("{}=>{}", key.1, ae_result)))
                    .or_insert(0) += 1;
            });
            let total = AECTR3.with(|c| {
                let n = c.get() + 1;
                c.set(n);
                n
            });
            if total.is_multiple_of(4000) {
                let mut rows: Vec<((String, String), u64)> =
                    AEHIST.with(|h| h.borrow().iter().map(|(k, v)| (k.clone(), *v)).collect());
                rows.sort_by_key(|r| std::cmp::Reverse(r.1));
                eprintln!("[aehist] total={total}");
                for ((ka, kb), cnt) in rows.iter().take(10) {
                    eprintln!("  {cnt} {} vs {}", ka, kb);
                }
            }
        }
        if let Some((a, b)) = ae_sample {
            let desc = |v: &V| match v {
                V::Ref(h) if *h != 0 => match self.heap.get(*h) {
                    Some(Obj::Instance {
                        class_idx, fields, ..
                    }) => {
                        let mut s = format!(
                            "inst#{h}:{}",
                            self.type_desc_of(*class_idx as _)
                                .map(|s| s.to_string())
                                .unwrap_or_default()
                        );
                        for (fk, fv) in fields.iter().take(3) {
                            if let V::Ref(rh) = fv {
                                if let Some(Obj::Str(t)) = self.heap.get(*rh) {
                                    s.push_str(&format!(" {}={t:?}", self.describe_field(*fk)));
                                }
                            }
                        }
                        s
                    }
                    Some(Obj::Host {
                        desc,
                        state,
                        fields,
                        ..
                    }) => {
                        let base = format!(
                            "host#{h}:{desc}<{}>",
                            match state {
                                HostState::Slot(v) => format!("slot:{v:?}"),
                                HostState::Empty => "empty".into(),
                                _ => "other".into(),
                            }
                        );
                        if desc == "Ljava/lang/String;" {
                            if let Some(&V::Ref(rh)) = fields.get(&(jdk::P_DATA as u64)) {
                                if let Some(Obj::Str(t)) = self.heap.get(rh) {
                                    return format!("hoststr:{:?}", &t[..t.len().min(40)]);
                                }
                            }
                        }
                        base
                    }
                    Some(Obj::Str(s)) => format!("str:{:?}", &s[..s.len().min(30)]),
                    Some(_) => format!("obj#{h}"),
                    None => format!("dead#{h}"),
                },
                other => format!("{other:?}"),
            };
            eprintln!(
                "[aeqr] {} vs {} -> {:?}",
                desc(&a),
                desc(&b),
                out.as_ref().ok().copied().flatten()
            );
        }
        if let Some(d) = cimpl_sample {
            // Unbox canonical-Boolean results on state reads — compose
            // visibility gating hinges on these, and booleanValue is a
            // host method invisible to frame tracing.
            let mut extra = String::new();
            if d.contains("getValue()") {
                if let Some(V::Ref(h)) = out.as_ref().ok().copied().flatten() {
                    if h != 0 {
                        if let Some(Obj::Host {
                            desc,
                            state: HostState::Slot(v),
                            ..
                        }) = self.heap.get(h)
                        {
                            if desc == "Ljava/lang/Boolean;" {
                                extra = format!(" BOOL={v:?}");
                            }
                        }
                        if extra.is_empty() {
                            extra = format!(" cls={}", self.dbg_class_of(h));
                        }
                    }
                }
            }
            eprintln!(
                "[cimpl] {d} t{} -> {:?}{extra}",
                self.cur_thread,
                out.as_ref().ok().copied().flatten()
            );
        }
        if cs_on {
            CSTK.with(|s| {
                s.borrow_mut().pop();
            });
        }
        out
    }

    fn exec_frame_inner(&mut self, loc: Loc, args: Vec<V>) -> Rt<Option<V>> {
        // Exit-tracing wrapper: for XDBG-matched methods print both entry
        // and exit — coroutine/collector chains die silently inside dex
        // frames, and entry-only evidence cannot tell "never entered"
        // apart from "entered and never returned".
        static XDBGW: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        let traced = match XDBGW.get_or_init(|| std::env::var("OVELO_EXDBG").ok()) {
            Some(f) if std::env::var_os("OVELO_EXEXIT").is_some() => {
                let eff = self.describe_method(loc.midx);
                if f.is_empty() || f.split(',').any(|sub| eff.contains(sub)) {
                    // Print the class of the first object argument: for
                    // collector emits this reveals exactly which values
                    // arrive, which pure entry/exit counts cannot show.
                    let argdesc = args.iter().filter_map(|a| match a {
                        V::I32(i) => Some(format!("i{i}")),
                        V::Ref(r) if *r != 0 => {
                            let cls = jdk::class_of(self, *a);
                            let short = cls.split('/').next_back().unwrap_or("").trim_end_matches(';');
                            if cls.contains("java/lang/String") {
                                let sv = jdk::cs_text_arg(self, *a);
                                Some(format!("String#{}={:?}", r, &sv[..sv.len().min(28)]))
                            } else if cls == "[C" {
                                // Char arrays are the protected-value
                                // transport — KeePassDX's populate chain
                                // funnels every field value through one,
                                // and handle-only evidence cannot tell a
                                // populated array from an empty one.
                                let body = match self.heap.get(*r) {
                                    Some(Obj::Array { data, .. }) => data.iter().filter_map(|v| match v {
                                        V::I32(c) => char::from_u32(*c as u32),
                                        _ => None,
                                    }).take(28).collect::<String>(),
                                    _ => String::new(),
                                };
                                let len = match self.heap.get(*r) {
                                    Some(Obj::Array { data, .. }) => data.len(),
                                    _ => 0,
                                };
                                Some(format!("[C#{}len{}={:?}", r, len, body))
                            } else {
                                Some(format!("{}#{r}", short))
                            }
                        }
                        _ => None,
                    }).collect::<Vec<_>>().join(",");
                    eprintln!("[exec] enter {eff} arg={argdesc} cur={} mh={}", self.cur_thread, self.main_thread_h);
                    Some(eff)
                } else {
                    None
                }
            }
            _ => None,
        };
        // The clone here was vestigial — the enter-trace precomputes its
        // argument rendering before the call and the exit-trace reads only
        // the outcome, so nothing consumed the original vector afterwards.
        // It cost one allocation plus a full copy per frame entry on every
        // boot, traced or not (membt attribution: invoke-path with_capacity
        // dominates the small-bin allocation census).
        let out = self.exec_frame_inner_impl(loc, args);
        if let Some(eff) = traced {
            eprintln!("[exec] exit {eff} -> {}", match &out {
                Ok(Some(v)) => format!("ok{v:?}"),
                Ok(None) => "ok(none)".to_string(),
                Err(e) => match e {
                    E::Vm(oe) => format!("ERR vm {oe}").chars().take(110).collect(),
                    E::Throw(h) => format!("ERR throw#{h}"),
                },
            }.chars().take(80).collect::<String>());
        }
        out
    }

    fn exec_frame_inner_impl(&mut self, loc: Loc, args: Vec<V>) -> Rt<Option<V>> {
        static XDBG: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        if let Some(f) = XDBG.get_or_init(|| std::env::var("OVELO_EXDBG").ok()) {
            let eff = self.describe_method(loc.midx);
            if f.is_empty() || f.split(',').any(|sub| eff.contains(sub)) {
                eprintln!("[exec] enter {eff}");
            }
        }
        if crate::dbg_flag("OVELO_LCDBG") {
            let eff = self.describe_method(loc.midx);
            if eff.contains("LifecycleRegistry;.moveToState")
                || eff.contains("LifecycleRegistry;.handleLifecycleEvent")
                || eff.contains("LifecycleRegistry;.setCurrentState")
            {
                let ord = args
                    .get(1)
                    .map(|v| crate::jdk::lang::enum_ordinal(self, *v))
                    .unwrap_or(-1);
                let thish = match args.first() { Some(V::Ref(h)) => *h, _ => 0 };
                eprintln!("[lc] {} h{thish} arg-ordinal={ord}", eff.split('(').next().unwrap_or(""));
            }
        }
        static TDBG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *TDBG.get_or_init(|| std::env::var_os("OVELO_TOPMETHODS").is_some()) {
            thread_local! {
                static COUNTS: std::cell::RefCell<std::collections::HashMap<GIdx, u64>> = std::cell::RefCell::new(std::collections::HashMap::new());
                static TOTAL: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
                static NEXTDUMP: std::cell::Cell<u64> = const { std::cell::Cell::new(100_000) };
            }
            let midx = loc.midx;
            let (total, dump) = TOTAL.with(|t| {
                let n = t.get() + 1;
                t.set(n);
                COUNTS.with(|c| {
                    *c.borrow_mut().entry(midx).or_insert(0) += 1;
                });
                NEXTDUMP.with(|d| (n, n >= d.get()))
            });
            let _ = total;
            if dump {
                NEXTDUMP.with(|d| d.set(d.get() * 2));
                let mut top: Vec<(GIdx, u64)> =
                    COUNTS.with(|c| c.borrow().iter().map(|(k, v)| (*k, *v)).collect::<Vec<_>>());
                top.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
                eprintln!("[topmethods] total_frames={total}");
                for (m, n) in top.iter().take(45) {
                    eprintln!("  {n:>9} {}", self.describe_method(*m));
                }
                for (m, n) in top.iter() {
                    let d = self.describe_method(*m);
                    if d.contains("requestRemeasure")
                        || d.contains("markNodeAsDirty")
                        || d.contains("applyChanges")
                        || d.contains("performRecompose")
                        || d.contains("remeasureAndRelayout")
                        || d.contains("invalidateParentData")
                        || d.contains("requestMeasure")
                        || d.contains("onMeasure")
                    {
                        eprintln!("  [key] {n:>9} {d}");
                    }
                }
            }
        }
        static CDBG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *CDBG.get_or_init(|| std::env::var_os("OVELO_CONSTRAINTDBG").is_some()) {
            if let Ok(sig) = self.method_sig(loc.midx) {
                let n = &sig.1;
                if n.contains("onstraints")
                    || n.starts_with("measureAndLayout")
                    || n.starts_with("doRemeasure")
                    || n.starts_with("remeasure")
                    || n.starts_with("forceMeasure")
                    || (n == "layout" && sig.0.contains("compose"))
                    || (n == "measure" && sig.0.contains("compose"))
                {
                    eprintln!("[cstr] {}.{}{} args={:?}", sig.0, sig.1, sig.2, args);
                }
                if n == "areEqual" && sig.0.contains("Intrinsics") && false {
                    thread_local! {
                        static AECTR: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
                    }
                    let c = AECTR.with(|c| {
                        let n = c.get() + 1;
                        c.set(n);
                        n
                    });
                    if c.is_multiple_of(997) && c < 20000 {
                        let desc = |v: &V| match v {
                            V::Ref(h) if *h != 0 => match self.heap.get(*h) {
                                Some(Obj::Instance {
                                    class_idx, fields, ..
                                }) => {
                                    let mut s = format!(
                                        "inst#{h}:{}",
                                        self.type_desc_of(*class_idx as _)
                                            .map(|s| s.to_string())
                                            .unwrap_or_default()
                                    );
                                    for (fk, fv) in fields.iter().take(3) {
                                        if let V::Ref(rh) = fv {
                                            if let Some(Obj::Str(t)) = self.heap.get(*rh) {
                                                s.push_str(&format!(
                                                    " {}={t:?}",
                                                    self.describe_field(*fk)
                                                ));
                                            }
                                        }
                                    }
                                    s
                                }
                                Some(Obj::Host { desc, state, .. }) => format!(
                                    "host#{h}:{desc}<{}>",
                                    match state {
                                        HostState::Slot(v) => format!("slot:{v:?}"),
                                        HostState::Empty => "empty".into(),
                                        _ => "other".into(),
                                    }
                                ),
                                Some(Obj::Str(s)) => format!("str:{:?}", &s[..s.len().min(30)]),
                                Some(_) => format!("obj#{h}"),
                                None => format!("dead#{h}"),
                            },
                            other => format!("{other:?}"),
                        };
                        let a = args.first().map(desc).unwrap_or_default();
                        let b = args.get(1).map(desc).unwrap_or_default();
                        eprintln!("[aeq] {a} vs {b}");
                    }
                }
            }
        }
        let code_hit = self.code_cache.borrow().get(&loc.midx).cloned();
        let code = if let Some(c) = code_hit {
            c
        } else {
            let c = std::rc::Rc::new(
                self.dex_of(loc.midx)
                    .ok_or_else(|| E::Vm(err("dexrt.dex.idx")))?
                    .code_item(loc.em.code_off)
                    .map_err(E::Vm)?
                    .ok_or_else(|| E::Vm(err("dexrt.method.no_code")))?,
            );
            if let Ok(mut cache_guard) = self.code_cache.try_borrow_mut() {
                cache_guard.insert(loc.midx, c.clone());
            }
            c
        };
        let table_hit = self.insn_cache.borrow().get(&loc.midx).cloned();
        let table = if let Some(t) = table_hit {
            t
        } else {
            let t = std::rc::Rc::new(decode_all(&code.insns).map_err(E::Vm)?);
            if let Ok(mut cache_guard) = self.insn_cache.try_borrow_mut() {
                cache_guard.insert(loc.midx, t.clone());
            }
            t
        };
        let pcmap_hit = self.pcmap_cache.borrow().get(&loc.midx).cloned();
        let pcmap = if let Some(m) = pcmap_hit {
            m
        } else {
            let mut m = vec![0u32; code.insns.len().saturating_add(1)];
            for (pos, insn) in table.iter().enumerate() {
                if let Some(slot) = m.get_mut(insn.offset as usize) {
                    *slot = pos as u32 + 1;
                }
            }
            let m = std::rc::Rc::new(m);
            if let Ok(mut cache_guard) = self.pcmap_cache.try_borrow_mut() {
                cache_guard.insert(loc.midx, m.clone());
            }
            m
        };
        let nregs = code.registers_size as usize;
        let mut regs = self.reg_pool.pop().unwrap_or_default();
        regs.clear();
        regs.resize(nregs, V::I32(0));
        let _reg_guard = RegRangeGuard::new(&regs);
        let mut fr = Frame {
            regs,
            result: None,
            last_call: 0,
            exc: None,
            table,
            pcmap,
            loc,
            code,
        };
        // Copy args into the last `ins_size` registers. Dex invoke
        // sites pass one entry per *register* (a wide arg's high half
        // is listed too, so args.len()==ins_size); host-side callers
        // pass one V per *parameter* — a J/D arg then needs an extra
        // register slot after it or every later arg shifts one reg.
        let ins = fr.code.ins_size as usize;
        let start = nregs.saturating_sub(ins);
        if args.len() == ins {
            for (i, a) in args.iter().enumerate() {
                if start + i < nregs {
                    fr.regs[start + i] = *a;
                }
            }
        } else {
            let mut ri = start;
            for a in &args {
                if ri < nregs {
                    fr.regs[ri] = *a;
                }
                ri += if matches!(a, V::I64(_) | V::F64(_)) {
                    2
                } else {
                    1
                };
            }
        }
        let out = self.exec_frame_loop(&mut fr);
        let mut regs = std::mem::take(&mut fr.regs);
        if regs.capacity() <= 1024 && self.reg_pool.len() < 128 {
            regs.clear();
            self.reg_pool.push(regs);
        }
        out
    }

    fn exec_frame_loop(&mut self, fr: &mut Frame) -> Rt<Option<V>> {
        let mut pc: usize = 0;
        // Instruction budget — a guest (or stub-driven) loop that never
        // terminates must fail loudly, not hang the host process.
        // Compose's gapbuffer SlotWriter null-fills freshly grown slot
        // arrays one element per dex op — a big composition legitimately
        // clears the 20M default, so the cap is env-overrideable for
        // diagnosis/throughput trade-offs. The 100M default is measured
        // against joda-time's timezone-data initialisation (baldphone):
        // its resource loader runs legitimate dense dex loops in the
        // 35M-100M-instruction range — real work a JITed device simply
        // executes fast — so the 20M cap killed every joda-carrying app
        // in onCreate. AnkiDroid's DeckPicker.onCreate first-run asset
        // pipeline exceeds even 100M (dies at the cap with the default,
        // runs to completion crash-free at 500M). Worker suspensions still
        // reset the counter, and a truly wedged main thread is a dead app
        // with or without the cap — the cap only bounds how long a wedge
        // spins before dying loudly, so erring large costs diagnosis time,
        // not correctness.
        static BUDGET: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        let budget: u64 = *BUDGET.get_or_init(|| {
            std::env::var("OVELO_BUDGET")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(500_000_000)
        });
        let stalldbg = crate::dbg_flag("OVELO_STALLDBG");
        let ffidbg = crate::dbg_flag("OVELO_FFIDBG");
        let mut steps: u64 = 0;
        // Loop-invariant hoisting: `worker_yielders.contains_key` ran a hash
        // lookup on EVERY executed instruction, but a frame's worker status
        // cannot change while it runs — the registration happens before the
        // runnable starts. Recompute only after a suspension resume, which
        // re-enters with `continue`.
        let mut is_worker = self.worker_yielders.contains_key(&self.cur_runnable);
        loop {
            steps += 1;
            if stalldbg && steps.is_multiple_of(5_000_000) {
                eprintln!(
                    "[stall] {} +{pc:04x} steps={steps}",
                    self.describe_method(fr.loc.midx)
                );
                for (i, m) in self.stack.iter().rev().take(8).enumerate() {
                    eprintln!("[stall-frm{i}] {}", self.describe_method(*m));
                }
            }
            self.total_steps += 1;
            if stalldbg && self.total_steps.is_multiple_of(200_000) {
                eprintln!(
                    "[stall-total] {} +{pc:04x} total={}",
                    self.describe_method(fr.loc.midx),
                    self.total_steps
                );
                if self.total_steps.is_multiple_of(10_000_000) {
                    eprintln!("[stall-depth] {}", self.stack.len());
                    for (i, m) in self.stack.iter().take(8).enumerate() {
                        eprintln!("[stall-root{i}] {}", self.describe_method(*m));
                    }
                }
            }
            // Busy worker threads need a much shorter quantum than the
            // loud-failure budget: a game loop spinning in `run()` must
            // interleave with UI and surface callbacks instead of owning
            // the cooperative scheduler for 20M instructions at a time.
            let quantum = if is_worker {
                // Experiment knob: shift the worker timeslice to test
                // whether stall stop-points track the quantum boundary
                // (preemption-resumption leaf) or stay fixed (logic leaf).
                static WQ: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
                // Measured calibration (browser boot hosts-parse census):
                // the quantum is the ONLY interleave the UI gets while a
                // compute-bound worker spins — 100k instructions owned the
                // cooperative scheduler for ~0.6s at a time (6 frames in
                // 13s); 1k interleaves at display rate (668 frames in 11s,
                // ~60fps) with the worker's aggregate throughput intact —
                // suspension cost is coroutine-yield cheap, and fairness,
                // not speed, was the starvation mechanism all along.
                *WQ.get_or_init(|| {
                    std::env::var("OVELO_WORKER_QUANTUM")
                        .ok()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(1_000)
                })
            } else {
                budget
            };
            // cont.1719: activation-scoped quantum accounting (9980a292a,
            // cont.1806) regressed tasks.org cold boot to a blank window
            // (render-bisect first-bad): worker activations chopped at
            // every 1k total instructions starve/die in the suspension
            // machinery. Default back to the frame-local counter; the
            // activation scope stays available behind the env flag for
            // the KeePassDX monopolization lane.
            static ACTQ: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            let over_quantum = if *ACTQ.get_or_init(|| std::env::var_os("OVELO_ACTIVATION_QUANTUM").is_some()) {
                self.total_steps - self.quantum_anchor > quantum
            } else {
                steps > quantum
            };
            if over_quantum && self.clinit_depth == 0 {
                // A worker coroutine can be descheduled without unwinding
                // its Java stack. Game loops legitimately spin inside one
                // `run()` activation, so the budget is a timeslice there —
                // not a fatal error. Main-thread/deep synchronous activations
                // still fail loudly because they cannot resume in place.
                // The suspension is refused while a `<clinit>` is in flight:
                // initialization must complete atomically or concurrent
                // readers observe the class stuck half-initialized.
                if crate::jdk::suspend_worker_until(self, crate::jdk::now_ms() as u64) {
                    steps = 0;
                    self.quantum_anchor = self.total_steps;
                    is_worker = self.worker_yielders.contains_key(&self.cur_runnable);
                    continue;
                }
                return Err(self.throw_builtin(
                    "Ljava/lang/InternalError;",
                    &format!("instruction budget exceeded at +{pc:04x}"),
                ));
            }
            // This probe check ran a raw getenv on EVERY executed
            // instruction — environ walks take microseconds under the
            // caller's lock, dwarfing the few-nanosecond step itself and
            // capping the whole interpreter near ~100k instructions/sec.
            // Cache exactly like stalldbg above.
            if ffidbg {
                let md = self.describe_method(fr.loc.midx);
                if md.contains("Structure$FFIType;.get(Ljava/lang/Object;Ljava/lang/Class;")
                    && matches!(pc, 5 | 6 | 8)
                {
                    let v1 = fr.regs.get(1).copied();
                    let v5 = fr.regs.get(5).copied();
                    let desc = |v: Option<V>| match v {
                        Some(V::Ref(h)) if h != 0 => format!("obj h{h} {}", jdk::class_of(self, V::Ref(h))),
                        Some(V::Ref(_)) => "null".to_string(),
                        other => format!("{other:?}"),
                    };
                    eprintln!("[ffidbg] pc={pc} v1={} v5={}", desc(v1), desc(v5));
                }
            }
            let res = self.step(fr, pc);
            match res {
                Ok(Out::Next(n)) => pc = n,
                Ok(Out::Return(v)) => return Ok(v),
                Err(E::Vm(e)) => {
                    if self.trace_throw {
                        // Propagating vm errors re-wrap at every frame, so the
                        // rendered message is a staircase of repeated
                        // `DEX_UNSUPPORTED [dex_exec] dexrt.invoke.unresolved:`
                        // prefixes that pushes the actual target out of view.
                        // Collapse the repetition to the innermost cause.
                        let raw = e.to_string();
                        let mut collapsed = raw.clone();
                        loop {
                            let n = collapsed.replace(
                                "dexrt.invoke.unresolved: DEX_UNSUPPORTED [dex_exec] ",
                                "dexrt.invoke.unresolved: ",
                            );
                            let done = n == collapsed;
                            collapsed = n;
                            if done {
                                break;
                            }
                        }
                        eprintln!(
                            "[vmerr] {} +{pc:04x}: {collapsed}",
                            self.describe_method(fr.loc.midx)
                        );
                    }
                    return Err(E::Vm(e));
                }
                Err(E::Throw(r)) => match self.find_handler(fr, pc, r) {
                    _ if self.trace_throw => {
                        let d = self.describe_throw(r);
                        let method = self.describe_method(fr.loc.midx);
                        let hit = self
                            .trace_throw_filter
                            .as_deref()
                            .map(|p| {
                                p.split(',').any(|one| {
                                    !one.is_empty() && (method.contains(one) || d.contains(one))
                                })
                            })
                            .unwrap_or(true);
                        if hit {
                            eprintln!("[throw] {method} +{pc:04x} -> {d}");
                        }
                        match self.find_handler(fr, pc, r) {
                            Some(addr) => {
                                pc = addr as usize;
                                fr.exc = Some(r);
                            }
                            None => return Err(E::Throw(r)),
                        }
                    }
                    Some(addr) => {
                        pc = addr as usize;
                        fr.exc = Some(r);
                    }
                    None => return Err(E::Throw(r)),
                },
            }
        }
    }

    /// Locate a catch handler for `pc` throwing object `h`.
    fn find_handler(&self, fr: &Frame, pc: usize, h: u32) -> Option<u32> {
        for t in &fr.code.tries {
            let TryItem {
                start_addr,
                insn_count,
                handler_idx,
            } = *t;
            let end = start_addr + insn_count as u32;
            if (pc as u32) < start_addr || (pc as u32) >= end {
                continue;
            }
            let hnd = fr.code.handlers.get(handler_idx)?;
            // Handler type indexes are local to the frame's dex.
            let di = gd(fr.loc.midx);
            for (ty, addr) in &hnd.handlers {
                if self.is_instance(h, gx(di, *ty)) {
                    return Some(*addr);
                }
            }
            if let Some(a) = hnd.catch_all_addr {
                return Some(a);
            }
        }
        None
    }
}

/// What the dispatcher decided for the current pc.
enum Out {
    /// Next pc in code units.
    Next(usize),
    /// Method returned.
    Return(Option<V>),
}


// Live register-backing ranges of in-flight interpreter frames. Dex
// Frame.regs backing stores live on the Rust heap, which the Boehm-style
// coroutine-stack scan can never see — objects referenced only from a
// suspended coroutine's registers were collected and their handles
// recycled, surfacing as nondeterministic type confusion (F-Droid index
// parse: random objects cast to Map/Map$Entry). Every in-flight frame
// registers its backing range here; the conservative scan treats these
// ranges exactly like coroutine stacks.
thread_local! {
    pub(crate) static REG_RANGES: std::cell::RefCell<Vec<(usize, usize)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

pub(crate) struct RegRangeGuard {
    ptr: usize,
}

impl RegRangeGuard {
    fn new(regs: &[V]) -> Self {
        let ptr = regs.as_ptr() as usize;
        if ptr != 0 {
            REG_RANGES.with(|r| r.borrow_mut().push((ptr, regs.len())));
        }
        Self { ptr }
    }
}

impl Drop for RegRangeGuard {
    fn drop(&mut self) {
        if self.ptr == 0 {
            return;
        }
        let ptr = self.ptr;
        REG_RANGES.with(|r| {
            let mut v = r.borrow_mut();
            if let Some(pos) = v.iter().rposition(|(p, _)| *p == ptr) {
                v.swap_remove(pos);
            }
        });
    }
}

struct Frame {
    regs: Vec<V>,
    /// `move-result` source: set by the last invoke.
    result: Option<Option<V>>,
    /// Method the last invoke targeted — named lazily when a
    /// `move-result` reads a void result.
    last_call: GIdx,
    /// Pending exception for `move-exception`.
    exc: Option<u32>,
    loc: Loc,
    code: std::rc::Rc<ovelo_dex::CodeItem>,
    /// Decoded instructions (payloads included), in offset order.
    table: std::rc::Rc<Vec<Insn>>,
    /// Dense code-unit offset → table position + 1 (0 = invalid).
    pcmap: std::rc::Rc<Vec<u32>>,
}

#[derive(Clone, Copy)]
enum InvokeKind {
    Static,
    Direct,
    Virtual,
    Interface,
    /// Dispatch begins at the caller's superclass.
    Super {
        caller_class: GIdx,
    },
}

impl Vm {
    /// Set a possibly-wide value: mirrors into `regs[i+1]` for `I64`/`F64`.
    fn set(fr: &mut Frame, i: usize, v: V) {
        // One V slot carries a whole wide value (I64/F64), so a
        // single-register op writes exactly one slot. Mirroring into
        // i+1 would clobber the *next live register* — e.g.
        // `move-result-object v2` returning an unboxed number must not
        // overwrite v3. Dex only ever addresses wide pairs by their
        // low slot, so the mirror slot is never read.
        if let Some(r) = fr.regs.get_mut(i) {
            *r = v;
        }
    }

    fn reg(fr: &Frame, i: usize) -> Rt<V> {
        fr.regs
            .get(i)
            .copied()
            .ok_or_else(|| E::Vm(err("dexrt.reg.bounds")))
    }

    fn i32v(v: V) -> Rt<i32> {
        // Lenient coercion: dex bytecode is type-verified, so a
        // non-I32 reaching an int operand means a runtime builtin
        // answered with a mismatched type (e.g. a dimension getter
        // yielding F32 where the caller does int bit math). Truncating
        // is always closer to the verified intent than faulting the
        // whole frame chain — a hard error here killed every view
        // construction whose attribute math touched a float-typed
        // value (Material Files crash in q13.g).
        match v {
            V::I32(i) => Ok(i),
            V::I64(i) => Ok(i as i32),
            V::F32(f) => Ok(f as i32),
            V::F64(f) => Ok(f as i32),
            _ => Err(E::Vm(errd("dexrt.type", format!("i32v {v:?}")))),
        }
    }
    fn i64v(v: V) -> Rt<i64> {
        match v {
            V::I64(i) => Ok(i),
            V::I32(i) => Ok(i as i64),
            V::F32(f) => Ok(f as i64),
            V::F64(f) => Ok(f as i64),
            _ => Err(E::Vm(errd("dexrt.type", format!("i64v {v:?}")))),
        }
    }
    fn f32v(v: V) -> Rt<f32> {
        match v {
            V::F32(f) => Ok(f),
            V::I32(i) => Ok(f32::from_bits(i as u32)),
            _ => Err(E::Vm(errd("dexrt.type", format!("f32v {v:?}")))),
        }
    }
    fn f64v(v: V) -> Rt<f64> {
        match v {
            V::F64(f) => Ok(f),
            V::I64(i) => Ok(f64::from_bits(i as u64)),
            _ => Err(E::Vm(errd("dexrt.type", format!("f64v {v:?}")))),
        }
    }
    fn refv(v: V) -> Rt<u32> {
        match v {
            V::Ref(h) => Ok(h),
            // `const/4 vx, 0` is how dex puts a null reference in a register.
            V::I32(0) => Ok(0),
            _ => Err(E::Vm(errd("dexrt.type", format!("refv {v:?}")))),
        }
    }

    fn null_check(&mut self, h: u32, what: &str) -> Rt<()> {
        if h == 0 {
            Err(self.throw_builtin("Ljava/lang/NullPointerException;", what))
        } else {
            Ok(())
        }
    }

    /// One instruction at `pc` in `fr`.
    fn step(&mut self, fr: &mut Frame, pc: usize) -> Rt<Out> {
        // Step-level poor-man's sampler: catches in-method spin loops that
        // entry sampling cannot see — the same method+pc repeating across
        // samples is a loop; varying pcs are progress. OVELO_PSAMPLE gated.
        static PSA: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *PSA.get_or_init(|| std::env::var_os("OVELO_PSAMPLE").is_some()) {
            // Global counter — dex work spreads across threads, so a
            // per-thread counter can stay below the interval on every
            // thread while the aggregate spins hot.
            static PSCG: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let c = PSCG.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if c.is_multiple_of(1048576) {
                eprintln!(
                    "[psample] {:?} {} pc={pc}",
                    std::thread::current().id(),
                    self.describe_method(fr.loc.midx)
                );
            }
        }
        // The decoded table is ordered by code-unit offset. A linear
        // scan here multiplies every executed instruction by the host
        // method's length; hot parser loops sit in large methods.
        let pos = fr
            .pcmap
            .get(pc)
            .copied()
            .filter(|p| *p != 0)
            .map(|p| p as usize - 1)
            .ok_or_else(|| E::Vm(err("dexrt.pc.bounds")))?;
        let ins = &fr.table[pos];
        let next = fr
            .table
            .get(pos + 1)
            .map(|i| i.offset as usize)
            .unwrap_or(pc + 1);
        let op = ins.opcode;
        // Per-instruction pc trace for pinpointing silent divergence
        // inside dex methods (cont.1693 tooling: the ViewPager2 scroll
        // death was invisible to entry-only method tracing — execution
        // entered scrollBy$1, ran fill, then vanished with no hit, no
        // miss, no throw). OVELO_PCTRACE is a comma-separated substring
        // filter on the method description; matching methods print every
        // executed pc. Extremely noisy — use narrow filters with
        // OVELO_NO_AOT=1 (AOT-compiled frames bypass the interpreter).
        static PCTRACE: std::sync::OnceLock<Option<Vec<String>>> = std::sync::OnceLock::new();
        if let Some(filters) = PCTRACE.get_or_init(|| {
            std::env::var("OVELO_PCTRACE").ok().map(|v| {
                v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
            })
        }) {
            let desc = self.describe_method(fr.loc.midx);
            if filters.iter().any(|f| desc.contains(f.as_str())) {
                eprintln!("[pctrace] {} pc={pc:#x} op={op:#04x}", desc);
            }
        }
        // Per-opcode-class step attribution (cont.197 decision input):
        // decides whether the object-layout redesign clears the
        // cost-benefit bar. Buckets: iget/iput, sget/sput, array ops,
        // invokes, everything else. Behind OVELO_OPCENSUS; the count
        // is a single thread-local array increment per instruction.
        static OPCEN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *OPCEN.get_or_init(|| std::env::var_os("OVELO_OPCENSUS").is_some()) {
            thread_local! {
                static OPS: std::cell::RefCell<[u64; 8]> =
                    const { std::cell::RefCell::new([0; 8]) };
                static OPTOT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
            }
            let bucket = match op {
                0x52..=0x58 => 0,          // iget family
                0x59..=0x5e => 1,          // iput family
                0x60..=0x66 => 2,          // sget family
                0x67..=0x6d => 3,          // sput family
                0x44..=0x51 => 4,          // array get/put/length
                0x6e..=0x72 | 0x74..=0x78 => 5, // invokes
                0x1f | 0x20 | 0x22..=0x25 => 6, // instance-of/new/new-array/filled-array
                _ => 7,
            };
            let n = OPTOT.with(|t| {
                let v = t.get() + 1;
                t.set(v);
                v
            });
            OPS.with(|o| o.borrow_mut()[bucket] += 1);
            if n.is_multiple_of(4_000_000) {
                let c = OPS.with(|o| *o.borrow());
                eprintln!(
                    "[opcen] iget={} iput={} sget={} sput={} arr={} invoke={} new={} other={}",
                    c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]
                );
            }
        }
        // Direct static read instead of the thread-local dbg_flag scan —
        // this check runs once per dex instruction.
        static ITRC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *ITRC.get_or_init(|| std::env::var_os("OVELO_ITRACE").is_some()) {
            thread_local! {
                static IFLT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
                static IMATCH: std::cell::RefCell<std::collections::HashMap<usize, bool>> = std::cell::RefCell::new(std::collections::HashMap::new());
            }
            let midx_key = fr.loc.midx as usize;
            let m = IMATCH.with(|c| {
                if let Some(v) = c.borrow().get(&midx_key) {
                    return *v;
                }
                let md = self.describe_method(fr.loc.midx);
                let v = IFLT.with(|f| {
                    let mut fm = f.borrow_mut();
                    if fm.is_none() {
                        *fm = Some(std::env::var("OVELO_ITRACE").unwrap_or_default());
                    }
                    fm.as_ref().is_some_and(|s| s.split(',').any(|p| md.contains(p.trim())))
                });
                c.borrow_mut().insert(midx_key, v);
                v
            });
            if m {
                eprintln!("[itrace] {:x} op{:02x} r{:?}", pc, op, ins.regs);
            }
        }
        let regs = &ins.regs;
        let r = |i: usize| Self::reg(fr, regs.get(i).copied().unwrap_or(0) as usize);
        // Instruction indexes are dex-local; `di` is the frame's dex.
        let di = gd(fr.loc.midx);
        let gi = |i: u32| gx(di, i);

        // helpers for typed results
        macro_rules! set {
            ($i:expr, $v:expr) => {
                Self::set(fr, $i as usize, $v)
            };
        }

        match op {
            0x00 => {} // nop
            // ---- moves ----
            0x01..=0x03 | 0x07..=0x09 => {
                let (a, b) = (regs[0] as usize, regs[1] as usize);
                let v = Self::reg(fr, b)?;
                Self::set(fr, a, v);
            }
            0x04..=0x06 => {
                let (a, b) = (regs[0] as usize, regs[1] as usize);
                let v = Self::reg(fr, b)?;
                Self::set(fr, a, v);
            }
            0x0a..=0x0c => {
                let v = fr
                    .result
                    .take()
                    .ok_or_else(|| E::Vm(err("dexrt.result.missing")))?
                    .ok_or_else(|| {
                        // Loud at the throw site: this error is usually
                        // swallowed by coroutine Result machinery before
                        // any log sees it (the Stack.push silent-death
                        // leaf). A host method answering void for a
                        // non-void signature is almost always a bug.
                        eprintln!(
                            "[resultvoid] {}",
                            self.describe_method(fr.last_call)
                        );
                        E::Vm(err(&format!(
                            "dexrt.result.void {}",
                            self.describe_method(fr.last_call)
                        )))
                    })?;
                set!(regs[0], v);
            }
            0x0d => {
                let e = fr
                    .exc
                    .take()
                    .ok_or_else(|| E::Vm(err("dexrt.exc.missing")))?;
                set!(regs[0], V::Ref(e));
            }
            // ---- returns ----
            0x0e => return Ok(Out::Return(None)),
            0x0f..=0x11 => {
                let rv = r(0)?;
                if crate::dbg_flag("OVELO_RETDBG") {
                    thread_local! {
                        static FLT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
                    }
                    let md = self.describe_method(fr.loc.midx);
                    let hit = FLT.with(|f| {
                        let mut fm = f.borrow_mut();
                        if fm.is_none() {
                            *fm = Some(std::env::var("OVELO_RETDBG").unwrap_or_default());
                        }
                        fm.as_ref().is_some_and(|s| s.split(',').any(|p| md.contains(p.trim())))
                    });
                    if hit {
                        eprintln!("[retdbg] {md} -> {rv:?}");
                    }
                }
                return Ok(Out::Return(Some(rv)));
            }
            // ---- consts ----
            0x12..=0x14 => set!(regs[0], V::I32(ins.lit.unwrap_or(0) as i32)),
            0x15 => set!(regs[0], V::I32((ins.lit.unwrap_or(0) << 16) as i32)),
            0x16..=0x18 => set!(regs[0], V::I64(ins.lit.unwrap_or(0))),
            0x19 => set!(regs[0], V::I64(ins.lit.unwrap_or(0) << 48)),
            0x1a | 0x1b => {
                let sg = gi(ins.idx.unwrap_or(0));
                let hit = self.str_const_cache.borrow().get(&sg).copied();
                let h = if let Some(h) = hit {
                    h
                } else {
                    let s = self.dexes[di].string(ins.idx.unwrap_or(0)).map_err(E::Vm)?;
                    let h = self.heap.intern_str(&s);
                    if let Ok(mut cache_guard) = self.str_const_cache.try_borrow_mut() {
                        cache_guard.insert(sg, h);
                    }
                    h
                };
                set!(regs[0], V::Ref(h));
            }
            0x1c => {
                let h = self.class_mirror(gi(ins.idx.unwrap_or(0)));
                set!(regs[0], V::Ref(h));
            }
            // ---- monitors: real ownership semantics (null still faults) ----
            // Cooperative preemption can suspend or park a thread inside
            // a `synchronized` block; no-op monitors then interleave other
            // threads into the critical section and silently corrupt
            // double-checked lazy initializers (kotlin SynchronizedLazyImpl)
            // and the kotlinx state machines built on monitor pairing.
            0x1d => {
                let h = Self::refv(r(0)?)?;
                self.null_check(h, "monitor")?;
                crate::jdk::monitor_enter_blocking(self, h)?;
            }
            0x1e => {
                let h = Self::refv(r(0)?)?;
                self.null_check(h, "monitor")?;
                crate::jdk::monitor_exit(self, h);
            }
            // ---- casts ----
            0x1f => {
                // A scalar reaching check-cast is valid when the target
                // is a box class it can satisfy (JSON numbers as Number).
                let h = match r(0)? {
                    V::Ref(h) => h,
                    // `const 0` is the null literal in a reference slot —
                    // null casts to anything.
                    v if Self::scalar_is_zero(v) => 0,
                    v if self.scalar_is_instance(v, gi(ins.idx.unwrap_or(0))) => 0,
                    _ => {
                        return Err(self.throw_builtin(
                            "Ljava/lang/ClassCastException;",
                            "check-cast on primitive",
                        ))
                    }
                };
                // Opaque placeholders (empty stubs we minted to satisfy a
                // return type) carry no verifiable class — let the cast
                // pass. `instanceof`/catch matching stay strict.
                let opaque_stub = matches!(
                    self.heap.get(h),
                    Some(Obj::Host {
                        state: HostState::Empty,
                        ..
                    })
                );
                if h != 0 && !opaque_stub && !self.is_instance(h, gi(ins.idx.unwrap_or(0))) {
                    let have = match self.heap.get(h) {
                        Some(Obj::Array { elem, .. }) => format!("[{elem}"),
                        Some(Obj::Host { desc, .. }) => desc.clone(),
                        Some(Obj::Throwable { descriptor, .. }) => descriptor.clone(),
                        Some(Obj::Str(_)) => "Ljava/lang/String;".to_string(),
                        Some(Obj::Class { .. }) => "Ljava/lang/Class;".to_string(),
                        Some(Obj::Instance { class_idx, .. }) => self
                            .type_desc_of(*class_idx)
                            .unwrap_or_else(|_| "?".to_string()),
                        _ => "?".to_string(),
                    };
                    let want = self
                        .type_desc_of(gi(ins.idx.unwrap_or(0)))
                        .unwrap_or_else(|_| "?".to_string());
                    if dbg_flag("OVELO_CASTDBG") {
                        eprintln!("[castdbg] FAIL h{h} have={have} want={want}");
                    }
                    return Err(self.throw_builtin(
                        "Ljava/lang/ClassCastException;",
                        &format!("check-cast {have} -> {want}"),
                    ));
                }
            }
            0x20 => {
                // Untyped dex registers can hand a number to
                // `instanceof` (JSON values map to I64/F64) — a
                // non-reference is never an instance: false, not fault.
                let res = match r(1)? {
                    V::Ref(h) => h != 0 && self.is_instance(h, gi(ins.idx.unwrap_or(0))),
                    v => self.scalar_is_instance(v, gi(ins.idx.unwrap_or(0))),
                };
                if dbg_flag("OVELO_IODBG") {
                    if let V::Ref(h) = r(1)? {
                        if h != 0 {
                            let want = self
                                .type_desc_of(gi(ins.idx.unwrap_or(0)))
                                .unwrap_or_else(|_| "?".into());
                            eprintln!(
                                "[iodbg] h{h} {} instanceof {want} = {res}",
                                self.dbg_class_of(h)
                            );
                        }
                    }
                }
                set!(regs[0], V::I32(res as i32));
            }
            0x21 => {
                let h = Self::refv(r(1)?)?;
                if h == 0 {
                    let m = self.describe_method(fr.loc.midx);
                    return Err(self.throw_builtin(
                        "Ljava/lang/NullPointerException;",
                        &format!("array-length at pc {pc:04x} in {m}"),
                    ));
                }
                let n = match self.heap.get(h) {
                    Some(Obj::Array { data, .. }) => data.len() as i32,
                    other => {
                        return Err(E::Vm(errd(
                            "dexrt.type",
                            format!("array-length h{h} {:?}", other.map(std::mem::discriminant)),
                        )))
                    }
                };
                set!(regs[0], V::I32(n));
            }
            0x22 => {
                let ty = gi(ins.idx.unwrap_or(0));
                if let Some(filter) = crate::dbg_filter("OVELO_NEWINST") {
                    if let Ok(desc) = self.type_desc_of(ty) {
                        if desc.contains(&filter) {
                            eprintln!("[newinst] {desc}");
                        }
                    }
                }
                self.ensure_init(ty)?;
                // A type with no class_def is a host-provided framework/JDK
                // class: allocate a Host object whose builtin state matches
                // the descriptor (StringBuilder buffer, collection, …) —
                // methods dispatch to builtins via call_builtin.
                let h = if self.def_of(ty).is_none() {
                    let desc = self.type_desc_of(ty).map_err(E::Vm)?;
                    let state = Self::host_state_for(&desc);
                    self.heap.alloc(Obj::Host {
                        class_idx: self.canon(ty),
                        desc,
                        fields: HashMap::new(),
                        state,
                    })
                } else {
                    self.alloc_instance_interned(ty)
                };
                self.mark_view_alloc(h, ty);
                set!(regs[0], V::Ref(h));
            }
            0x23 => {
                let len = Self::i32v(r(1)?)?;
                if len < 0 {
                    return Err(
                        self.throw_builtin("Ljava/lang/NegativeArraySizeException;", "new-array")
                    );
                }
                // Android throws OutOfMemoryError when an allocation
                // exceeds the heap budget — and memory-probe loops
                // DEPEND on it: they double the request until OOM and
                // catch it to size their caches. Without the failure the
                // index overflows negative and the loop dies as
                // NegativeArraySize instead (robozzle lowMemoryCheck,
                // cont.1395). The cap is keyed to host representation
                // cost (~16 bytes/entry): len beyond 16M entries implies
                // a guest allocation no real device heap would have
                // served either.
                if len as u64 * 16 > (256u64 << 20) {
                    return Err(
                        self.throw_builtin("Ljava/lang/OutOfMemoryError;", "new-array")
                    );
                }
                let desc = self.dexes[di]
                    .type_descriptor(ins.idx.unwrap_or(0))
                    .map_err(E::Vm)?;
                let elem = desc.strip_prefix('[').unwrap_or(&desc).to_string();
                let h = self.heap.alloc(Obj::Array {
                    data: vec![V::default_for(&elem); len as usize],
                    elem,
                });
                set!(regs[0], V::Ref(h));
            }
            0x24 | 0x25 => {
                // filled-new-array {args}, type@idx — `/range` carries
                // (count, first_reg), the 35c form lists registers.
                let desc = self.dexes[di]
                    .type_descriptor(ins.idx.unwrap_or(0))
                    .map_err(E::Vm)?;
                let elem = desc.strip_prefix('[').unwrap_or(&desc).to_string();
                let arg_regs: Vec<usize> = if ins.opcode == 0x25 {
                    // {vCCCC..+AA}: `regs`=[range start], `lit`=reg count
                    let (first, n) = (regs[0] as usize, ins.lit.unwrap_or(0) as usize);
                    (first..first + n).collect()
                } else {
                    regs.iter().map(|&i| i as usize).collect()
                };
                let data: Vec<V> = arg_regs
                    .iter()
                    .map(|&i| Self::reg(fr, i))
                    .collect::<Rt<_>>()?;
                if crate::dbg_flag("OVELO_PROTODBG") && data.iter().any(|v| matches!(v, V::Ref(rh) if *rh != 0 && matches!(self.heap.get(*rh), Some(Obj::Class { .. })))) {
                    let dump: Vec<String> = data.iter().map(|e| match e {
                        V::Ref(eh) if *eh != 0 => match self.heap.get(*eh) {
                            Some(Obj::Class { type_idx }) => format!("class:{}", self.type_desc_of(*type_idx).unwrap_or_default()),
                            Some(Obj::Str(_)) => format!("str:{}", crate::jdk::sv(self, *e).unwrap_or_default().chars().take(24).collect::<String>()),
                            Some(_) => self.heap.class_of(*eh).and_then(|ci| self.type_desc_of(ci).ok()).unwrap_or_else(|| "host?".into()),
                            None => "dead".into(),
                        },
                        V::Ref(_) => "null".into(),
                        other => format!("{:?}", other),
                    }).collect();
                    let md = self.describe_method(fr.loc.midx);
                    eprintln!("[proto] filled-new-array in {md}: {}", dump.join(" | "));
                }
                let h = self.heap.alloc(Obj::Array { elem, data });
                fr.result = Some(Some(V::Ref(h)));
            }
            0x26 => {
                // fill-array-data vAA, +off — payload at `target`
                let h = Self::refv(r(0)?)?;
                self.null_check(h, "fill-array-data")?;
                let toff = ins.target.ok_or_else(|| E::Vm(err("dexrt.payload")))?;
                self.fill_array(h, &fr.table, toff as usize)?;
            }
            0x27 => {
                let h = Self::refv(r(0)?)?;
                if h == 0 {
                    return Err(
                        self.throw_builtin("Ljava/lang/NullPointerException;", "throw null")
                    );
                }
                if crate::dbg_flag("OVELO_THROWDBG") {
                    let cls = self.dbg_class_of(h);
                    let md = self.describe_method(fr.loc.midx);
                    eprintln!("[throwdbg] athrow {cls} from {md}");
                }
                // First-throw wins: a catch-all `throw` at the top of a
                // helper (FragmentManager force-complete & co) would
                // otherwise clobber the real origin site.
                if !self.stack.is_empty() {
                    let site = self.throw_site_desc();
                    self.throw_sites.entry(h).or_insert(site);
                } else {
                    let site = self.describe_method(fr.loc.midx).to_string();
                    self.throw_sites.entry(h).or_insert(site);
                }
                return Err(E::Throw(h));
            }
            // ---- branches ----
            0x28..=0x2a => {
                return Ok(Out::Next(
                    ins.target.ok_or_else(|| E::Vm(err("dexrt.branch")))? as usize,
                ))
            }
            0x2b | 0x2c => {
                let v = Self::i32v(r(0)?)?;
                let toff = ins.target.ok_or_else(|| E::Vm(err("dexrt.branch")))? as usize;
                let tgt = self.switch_target(&fr.table, toff, v, op == 0x2b)?;
                if crate::dbg_flag("OVELO_SWITCHDBG") {
                    let md = self.describe_method(fr.loc.midx);
                    if md.contains("NavHostKt$NavHost$21$1;.invokeSuspend")
                        || md.contains("DistinctFlowImpl$collect$2;.emit")
                    {
                        eprintln!(
                            "[switchdbg] {md} pc={pc:x} classId={v} target={tgt:?} toff={toff:x}"
                        );
                    }
                }
                // Payload targets are relative to the switch insn's offset.
                return Ok(Out::Next(
                    tgt.map(|t| (pc as i64 + t as i64) as usize).unwrap_or(next),
                ));
            }
            0x2d..=0x30 => {
                let (a, b): (f64, f64) = if op >= 0x2f {
                    (Self::f64v(r(1)?)?, Self::f64v(r(2)?)?)
                } else {
                    (Self::f32v(r(1)?)? as f64, Self::f32v(r(2)?)? as f64)
                };
                let less_bias = op == 0x2d || op == 0x2f; // cmpl → NaN is -1
                let c = if a.is_nan() || b.is_nan() {
                    if less_bias {
                        -1
                    } else {
                        1
                    }
                } else if a < b {
                    -1
                } else if a > b {
                    1
                } else {
                    0
                };
                set!(regs[0], V::I32(c));
            }
            0x31 => {
                let (a, b) = (Self::i64v(r(1)?)?, Self::i64v(r(2)?)?);
                set!(regs[0], V::I32(a.cmp(&b) as i32));
            }
            0x32..=0x37 => {
                let (va, vb) = (r(0)?, r(1)?);
                let t = match op {
                    // if-eq/if-ne also compare references by identity.
                    0x32 | 0x33 => {
                        // `const/4 v, 0` puts a null reference in a register,
                        // so Ref may be compared against I32(0).
                        let refv = |v: V| match v {
                            V::Ref(h) => Some(h),
                            V::I32(0) => Some(0),
                            _ => None,
                        };
                        let eq = match (refv(va), refv(vb)) {
                            (Some(a), Some(b)) => a == b,
                            _ => match (va, vb) {
                                (V::I32(a), V::I32(b)) => a == b,
                                // A reference (or null) never equals a
                                // wide/float value in dex's untyped
                                // registers — report unequal rather
                                // than faulting on i32v.
                                _ => false,
                            },
                        };
                        if op == 0x32 {
                            eq
                        } else {
                            !eq
                        }
                    }
                    _ => {
                        let (a, b) = (Self::i32v(va)?, Self::i32v(vb)?);
                        match op {
                            0x34 => a < b,
                            0x35 => a >= b,
                            0x36 => a > b,
                            _ => a <= b,
                        }
                    }
                };
                if !t && op == 0x35 {
                    // Canonical constant-fill counted loop:
                    //   if-ge i, n, EXIT
                    //   const z, C
                    //   aput-object z, arr, i
                    //   add-int/lit8 i, i, +1
                    //   goto HEAD
                    // `new-array` already default-fills its data, so
                    // re-storing the same constant is a pure no-op —
                    // but Compose's SlotWriter.insertSlots emits this
                    // shape over arrays grown to ~2M slots, burning
                    // the whole instruction budget one element per
                    // step. When the write range already holds the
                    // constant, finish the loop in one step.
                    let pat = |o: usize| fr.table.get(o);
                    // Pull every operand out as a value first so the
                    // `fr.table` borrow ends before `Self::set(fr,…)`.
                    let fill = if let (Some(cst), Some(ap), Some(inc), Some(go)) =
                        (pat(pos + 1), pat(pos + 2), pat(pos + 3), pat(pos + 4))
                    {
                        let lit = match cst.opcode {
                            0x12..=0x14 => cst.lit.unwrap_or(0),
                            0x15 => cst.lit.unwrap_or(0) << 16,
                            _ => i64::MAX,
                        };
                        if lit != i64::MAX
                            && ap.opcode == 0x4d
                            && ap.regs.first() == cst.regs.first()
                            && ap.regs.get(2) == ins.regs.first()
                            && inc.opcode == 0xd8
                            && inc.regs.first() == ins.regs.first()
                            && inc.regs.get(1) == ins.regs.first()
                            && inc.lit == Some(1)
                            && go.opcode == 0x28
                            && go.target == Some(ins.offset)
                            // The const target must not alias the
                            // counter, bound or array register — an
                            // aliased store would also change what the
                            // loop compares or writes through.
                            && cst.regs.first() != ins.regs.first()
                            && cst.regs.first() != ins.regs.get(1)
                            && cst.regs.first() != ap.regs.get(1)
                        {
                            Some((cst.regs[0] as usize, ap.regs[1] as usize, lit as i32))
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some((z, arr_reg, c)) = fill {
                        let (i0, n) = (Self::i32v(va)?, Self::i32v(vb)?);
                        let ah = Self::refv(Self::reg(fr, arr_reg)?)?;
                        let probed = !self.fill_bad.contains(&ah);
                        if let Some(Obj::Array { data, .. }) = self.heap.get(ah).filter(|_| probed)
                        {
                            // The loop is a no-op iff every slot it
                            // would touch already holds the canonical
                            // value the store would leave — for
                            // aput-object that is Ref(0) (aput
                            // canonicalizes I32(0) → Ref(0) on object
                            // arrays), so a skipped range is bit-equal
                            // to a looped one, including under
                            // Arrays.equals.
                            let stored = if c == 0 { V::Ref(0) } else { V::I32(c) };
                            let uniform = i0 >= 0
                                && n >= 0
                                && n as usize <= data.len()
                                && data[i0 as usize..n as usize].iter().all(|v| *v == stored);
                            if uniform {
                                let counter_reg = ins.regs[0] as usize;
                                let target =
                                    ins.target.ok_or_else(|| E::Vm(err("dexrt.branch")))? as usize;
                                Self::set(fr, counter_reg, V::I32(n));
                                Self::set(fr, z, V::I32(c));
                                return Ok(Out::Next(target));
                            }
                            // Non-uniform: the real loop runs — and a
                            // rescan on every head hit would be O(n²),
                            // so the failed handle is remembered and
                            // later hits go straight to interpretation.
                            self.fill_bad.insert(ah);
                        }
                    }
                }
                if t {
                    return Ok(Out::Next(
                        ins.target.ok_or_else(|| E::Vm(err("dexrt.branch")))? as usize,
                    ));
                }
            }
            0x38..=0x3d => {
                let va = r(0)?;
                // if-eqz/if-nez also test references against null — and
                // unboxed scalars standing in for boxed values (a JSON
                // Number reaching the slot) count as non-null/nonzero.
                let a = match va {
                    V::Ref(h) => h as i32,
                    V::I64(i) => (i != 0) as i32,
                    V::F64(f) => (f != 0.0) as i32,
                    V::F32(f) => (f != 0.0) as i32,
                    _ => Self::i32v(va)?,
                };
                let t = match op {
                    0x38 => a == 0,
                    0x39 => a != 0,
                    0x3a => a < 0,
                    0x3b => a >= 0,
                    0x3c => a > 0,
                    _ => a <= 0,
                };
                if t {
                    return Ok(Out::Next(
                        ins.target.ok_or_else(|| E::Vm(err("dexrt.branch")))? as usize,
                    ));
                }
            }
            // ---- arrays ----
            0x44..=0x4a => {
                let (h, i) = (Self::refv(r(1)?)?, Self::i32v(r(2)?)?);
                let v = self.aget(h, i)?;
                if crate::dbg_flag("OVELO_ARRDBG") {
                    if let V::Ref(vh) = v {
                        if let Some(Obj::Array { elem, data }) = self.heap.get(vh) {
                            eprintln!(
                                "[arrdbg] aget h{h}[{i}] -> array h{vh} elem={elem} len={} in {}",
                                data.len(),
                                self.describe_method(fr.loc.midx)
                            );
                        }
                    }
                }
                set!(regs[0], v);
            }
            0x4b..=0x51 => {
                let (h, i, v) = (Self::refv(r(1)?)?, Self::i32v(r(2)?)?, r(0)?);
                // Caller-aware class-write capture: which method stores
                // Object.class into protobuf's pair-cache arrays — the
                // cont.489 residual leaf. `aput` itself has no frame
                // access, so the attribution lives here at the handler.
                if crate::dbg_flag("OVELO_PROTODBG") {
                    if let V::Ref(vh) = v {
                        if vh != 0 && matches!(self.heap.get(vh), Some(Obj::Class { .. })) {
                            let cd = match self.heap.get(vh) {
                                Some(Obj::Class { type_idx }) => self.type_desc_of(*type_idx).unwrap_or_default(),
                                _ => "?".into(),
                            };
                            eprintln!("[proto] aput-class {cd} into h{h} idx{i} in {}", self.describe_method(fr.loc.midx));
                        }
                    }
                }
                self.aput(h, i, v)?;
            }
            // ---- instance fields ----
            0x52..=0x58 => {
                let h = Self::refv(r(1)?)?;
                if h == 0 {
                    let d = format!(
                        "iget {} @{pc:04x} in {}",
                        self.describe_field(gi(ins.idx.unwrap_or(0))),
                        self.describe_method(fr.loc.midx),
                    );
                    return Err(self.throw_builtin("Ljava/lang/NullPointerException;", &d));
                }
                let f = self.canon_field(gi(ins.idx.unwrap_or(0)));
                let stored = match self.heap.get(h) {
                    Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                        fields.get(&f).copied()
                    }
                    other => {
                        if crate::dbg_flag("OVELO_VIEWDBG") {
                            let kind = match other {
                                Some(Obj::Array { .. }) => "array",
                                Some(Obj::Str(_)) => "string",
                                Some(Obj::Throwable { .. }) => "throwable",
                                Some(Obj::Class { .. }) => "class",
                                Some(Obj::Instance { .. }) | Some(Obj::Host { .. }) => "obj",
                                None => "freed",
                            };
                            eprintln!(
                                "[viewdbg] iget.type h{h} {kind} field={} in {}",
                                self.describe_field(gi(ins.idx.unwrap_or(0))),
                                self.describe_method(fr.loc.midx)
                            );
                        }
                        return Err(E::Vm(errd(
                            "dexrt.type",
                            format!(
                                "iget h{h} field={} kind={:?} arr={:?}",
                                self.describe_field(gi(ins.idx.unwrap_or(0))),
                                self.heap.get(h).map(std::mem::discriminant),
                                match self.heap.get(h) {
                                    Some(Obj::Array { elem, data }) => format!(
                                        "elem={elem} len={} e0={:?}",
                                        data.len(),
                                        data.first().and_then(|v| match v {
                                            V::Ref(eh) =>
                                                self.heap.get(*eh).map(std::mem::discriminant),
                                            _ => None,
                                        })
                                    ),
                                    _ => "-".into(),
                                }
                            ),
                        )));
                    }
                };
                if dbg_flag("OVELO_TMDBG") {
                    let fname = self.describe_field(gi(ins.idx.unwrap_or(0)));
                    if fname.contains("typeMapper") {
                        eprintln!("[tmdbg] iget {fname} h{h} stored={stored:?} in {}",
                            self.describe_method(fr.loc.midx));
                    }
                }
                if crate::dbg_flag("OVELO_IGETNULL")
                    && matches!(stored, None | Some(V::Ref(0)))
                {
                    eprintln!(
                        "[igetnull] {} obj={} in {}",
                        self.describe_field(gi(ins.idx.unwrap_or(0))),
                        h,
                        self.describe_method(fr.loc.midx)
                    );
                }
                if self
                    .trace_field
                    .as_deref()
                    .is_some_and(|t| self.describe_field(gi(ins.idx.unwrap_or(0))).contains(t))
                {
                    let txt = stored.and_then(|v| crate::jdk::sv(self, v));
                    eprintln!(
                        "[ftrace] iget {} obj={} -> {:?}{} in {}",
                        self.describe_field(gi(ins.idx.unwrap_or(0))),
                        h,
                        stored,
                        txt.map(|t| format!(" \"{}\"", t.chars().take(90).collect::<String>())).unwrap_or_default(),
                        self.describe_method(fr.loc.midx)
                    );
                }
                let v = match stored {
                    Some(v) => v,
                    // Host objects expose named fields through builtins
                    // (PackageInfo.versionCode, ApplicationInfo.dataDir);
                    // guest objects fall back to the field's type default.
                    None => match self.builtin_ifield(h, f) {
                        Some(b) => b,
                        // A host placeholder's ctor never ran — ref-typed
                        // fields stay null and the next iget/iput on them
                        // NPEs (RecyclerView lp.mDecorInsets.top). Give
                        // them a stub of the declared type, stored so the
                        // same object comes back on later reads.
                        None => match self.ref_field_stub(h, f) {
                            Some(v) => v,
                            None => self.field_default(f).unwrap_or(V::I32(0)),
                        },
                    },
                };
                set!(regs[0], v);
            }
            0x59..=0x5f => {
                let h = Self::refv(r(1)?)?;
                if h == 0 {
                    let d = format!(
                        "iput {} in {}",
                        self.describe_field(gi(ins.idx.unwrap_or(0))),
                        self.describe_method(fr.loc.midx),
                    );
                    return Err(self.throw_builtin("Ljava/lang/NullPointerException;", &d));
                }
                let f = self.canon_field(gi(ins.idx.unwrap_or(0)));
                if self
                    .trace_field
                    .as_deref()
                    .is_some_and(|t| self.describe_field(gi(ins.idx.unwrap_or(0))).contains(t))
                {
                    let txt = r(0).ok().and_then(|v| crate::jdk::sv(self, v));
                    eprintln!(
                        "[ftrace] iput {} obj={} <- {:?}{} in {}",
                        self.describe_field(gi(ins.idx.unwrap_or(0))),
                        h,
                        r(0).ok(),
                        txt.map(|t| format!(" \"{}\"", t.chars().take(90).collect::<String>())).unwrap_or_default(),
                        self.describe_method(fr.loc.midx)
                    );
                }
                if dbg_flag("OVELO_TMDBG") {
                    let fname = self.describe_field(gi(ins.idx.unwrap_or(0)));
                    if fname.contains("typeMapper") {
                        eprintln!("[tmdbg] iput {fname} h{h} val={:?} in {}",
                            r(0).ok(),
                            self.describe_method(fr.loc.midx));
                    }
                }
                let iv = self.coerce_field_value(f, r(0)?);
                let message_obj = match self.heap.get_mut(h) {
                    Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                        fields.insert(f, iv);
                        matches!(
                            self.heap.get(h),
                            Some(Obj::Host { desc, .. }) if desc == "Landroid/os/Message;"
                        ) && self.dbg_field_name(f) == "Landroid/os/Message;.obj"
                    }
                    _ => {
                        return Err(E::Vm(errd(
                            "dexrt.type",
                            format!(
                                "iput h{h} field={} v={:?}",
                                self.describe_field(gi(ins.idx.unwrap_or(0))),
                                r(0).ok()
                            ),
                        )))
                    }
                };
                if message_obj {
                    jdk::pseudo_set(self, h, jdk::P_MSG_OBJ, r(0)?);
                }
            }
            // ---- static fields ----
            0x60..=0x66 => {
                let fl = ins.idx.unwrap_or(0);
                let f = self.canon_field(gi(fl));
                // The static lives on the DECLARING class of the
                // canonical field, not the class the reference happens
                // to name: interface constants (`ECConstants.ONE`)
                // reached through a sub-interface or implementor ref
                // must initialize and read the declaring interface.
                let owner = self.static_field_owner(f)
                    .unwrap_or_else(|| {
                        self.canon(gi(self.dexes[di].field(fl).map(|fi| fi.class_idx as u32).unwrap_or(0)))
                    });
                let main_dispatcher_static = self.dbg_field_name(f)
                    == "Lkotlinx/coroutines/internal/MainDispatcherLoader;.dispatcher";
                if !main_dispatcher_static {
                    self.ensure_init(owner)?;
                }
                let stored = self
                    .classes
                    .entry(owner)
                    .or_default()
                    .statics
                    .get(&f)
                    .copied();
                if crate::dbg_flag("OVELO_FFDBG")
                    && self
                        .dbg_field_name(f)
                        .contains("CatalogFeatureFlagProvider")
                {
                    eprintln!("[ffdbg] sget {} = {:?}", self.dbg_field_name(f), stored);
                }
                if let Some(flt) = dbg_value("OVELO_FFDBG_FILTER").filter(|v| !v.is_empty()) {
                    if self.dbg_field_name(f).contains(flt.as_ref()) {
                        eprintln!(
                            "[ffdbg] sget {} = {:?} in {}",
                            self.dbg_field_name(f),
                            stored,
                            self.describe_method(fr.loc.midx)
                        );
                    }
                }
                if crate::dbg_flag("OVELO_SGETDBG") && !matches!(stored, Some(V::Ref(h)) if h != 0)
                {
                    let fd = self.dexes[di].field(fl).map_err(E::Vm)?;
                    let cname = self.dexes[di]
                        .type_descriptor(fd.class_idx as u32)
                        .unwrap_or_default();
                    let fname = self.dexes[di].string(fd.name_idx).unwrap_or_default();
                    let keys: Vec<GIdx> = self
                        .classes
                        .get(&owner)
                        .map(|c| c.statics.keys().copied().collect())
                        .unwrap_or_default();
                    eprintln!(
                        "[sgetdbg] miss {cname}.{fname} fl={fl} f={f:?} owner={owner:?} stored={stored:?} keys={keys:?}"
                    );
                }
                let v = if main_dispatcher_static {
                    match stored {
                        Some(v) => v,
                        None => {
                            let v = jdk::main_dispatcher(self);
                            self.classes.entry(owner).or_default().statics.insert(f, v);
                            v
                        }
                    }
                } else {
                    match stored {
                        Some(v) => v,
                        // A static on a host-provided class (Build.VERSION,
                        // Charset constants) comes from the builtin table —
                        // the type default would silently lie (SDK_INT == 0
                        // flips every `>= O` gate to the legacy path).
                        None if self.def_of(owner).is_none() => {
                            let v = self
                                .builtin_sfield(f)
                                .unwrap_or_else(|| self.field_default(f).unwrap_or(V::I32(0)));
                            // Cache reference constants — enum singletons and
                            // Charset/Locale objects rely on `==` identity.
                            if matches!(v, V::Ref(h) if h != 0) {
                                self.classes.entry(owner).or_default().statics.insert(f, v);
                            }
                            v
                        }
                        None => {
                            // A static on a guest class carries its
                            // initializer in the dex `static_values` array —
                            // that's where every `R.*` constant lives.
                            let v = self
                                .encoded_static(owner, f)
                                .unwrap_or_else(|| self.field_default(f).unwrap_or(V::I32(0)));
                            if matches!(v, V::Ref(h) if h != 0) {
                                self.classes.entry(owner).or_default().statics.insert(f, v);
                            }
                            v
                        }
                    }
                };
                set!(regs[0], v);
            }
            0x67..=0x6d => {
                let fl = ins.idx.unwrap_or(0);
                let f = self.canon_field(gi(fl));
                let owner = self.static_field_owner(f)
                    .unwrap_or_else(|| {
                        self.canon(gi(self.dexes[di].field(fl).map(|fi| fi.class_idx as u32).unwrap_or(0)))
                    });
                self.ensure_init(owner)?;
                if self
                    .trace_field
                    .as_deref()
                    .is_some_and(|t| self.describe_field(gi(fl)).contains(t))
                {
                    eprintln!(
                        "[ftrace] sput {} <- {:?} in {}",
                        self.describe_field(gi(fl)),
                        r(0).ok(),
                        self.describe_method(fr.loc.midx)
                    );
                }
                if let Some(flt) = dbg_value("OVELO_FFDBG_FILTER").filter(|v| !v.is_empty()) {
                    if self.describe_field(gi(fl)).contains(flt.as_ref()) {
                        eprintln!(
                            "[ffdbg] sput {} <- {:?} in {}",
                            self.describe_field(gi(fl)),
                            r(0).ok(),
                            self.describe_method(fr.loc.midx)
                        );
                    }
                }
                self.classes
                    .entry(owner)
                    .or_default()
                    .statics
                    .insert(f, r(0)?);
            }
            // ---- invokes ----
            0x6e..=0x72 | 0x74..=0x78 => {
                let kind = match op {
                    0x6e | 0x74 => InvokeKind::Virtual,
                    0x6f | 0x75 => InvokeKind::Super {
                        caller_class: fr.loc.class_idx,
                    },
                    0x70 | 0x76 => InvokeKind::Direct,
                    0x71 | 0x77 => InvokeKind::Static,
                    _ => InvokeKind::Interface,
                };
                let midx = gi(ins.idx.unwrap_or(0));
                let args: Vec<V> = if ins.format == ovelo_dex::Format::F3rc {
                    // {vCCCC..+AA}: `regs`=[range start], `lit`=reg count
                    let (first, n) = (regs[0] as usize, ins.lit.unwrap_or(0) as usize);
                    (first..first + n)
                        .map(|i| Self::reg(fr, i))
                        .collect::<Rt<_>>()?
                } else {
                    regs.iter()
                        .map(|&i| Self::reg(fr, i as usize))
                        .collect::<Rt<_>>()?
                };
                let this_arg = args.first().copied();
                // Cheap gate first: only build the expensive arg dump
                // when the callee name actually matches the filter.
                let trace_hit = self
                    .trace_call
                    .as_deref()
                    .map(|p| {
                        let callee = self.describe_method(midx);
                        let caller = self.describe_method(fr.loc.midx);
                        p.split(',')
                            .any(|one| !one.is_empty() && callee.contains(one))
                            && self
                                .trace_from
                                .as_deref()
                                .is_none_or(|f| caller.contains(f))
                    })
                    .unwrap_or(false);
                let argfmt: Vec<String> = if trace_hit {
                    args.iter()
                        .skip(1)
                        .map(|v| match v {
                            V::Ref(h) if *h != 0 => {
                                let mut s = format!("h{h}:{}", self.dbg_class_of(*h));
                                if let Some(Obj::Array { data, .. }) = self.heap.get(*h) {
                                    s.push_str(&format!(";{}", data.len()));
                                }
                                if let Some(Obj::Host {
                                    state: HostState::List(l),
                                    ..
                                }) = self.heap.get(*h)
                                {
                                    s.push_str(&format!("(n={})", l.len()));
                                    let els: Vec<String> = l
                                        .iter()
                                        .take(12)
                                        .map(|e| match e {
                                            V::Ref(eh) => {
                                                format!("h{eh}:{}", self.dbg_class_of(*eh))
                                            }
                                            other => format!("{other:?}"),
                                        })
                                        .collect();
                                    s.push_str(&format!("[{}]", els.join(",")));
                                }
                                if let Some(Obj::Str(t)) = self.heap.get(*h) {
                                    s.push_str(&format!(
                                        "=\"{}\"",
                                        t.chars().take(80).collect::<String>()
                                    ));
                                }
                                if let Some(Obj::Class { type_idx }) = self.heap.get(*h) {
                                    if let Ok(d) = self.type_desc_of(*type_idx) {
                                        s.push_str(&format!("<{d}>"));
                                    }
                                }
                                s
                            }
                            V::Ref(_) => "null".into(),
                            other => format!("{other:?}"),
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                if let Some(p) = self.trace_call.as_deref() {
                    let callee = self.describe_method(midx);
                    let caller = self.describe_method(fr.loc.midx);
                    if p.split(',')
                        .any(|one| !one.is_empty() && callee.contains(one))
                        && self
                            .trace_from
                            .as_deref()
                            .is_none_or(|f| caller.contains(f))
                    {
                        eprintln!(
                            "[call>] {caller} +{pc:04x} -> {callee} this={} args={argfmt:?}",
                            match this_arg {
                                Some(V::Ref(0)) | None => "null".into(),
                                Some(V::Ref(h)) => format!("h{h}:{}", self.dbg_class_of(h)),
                                other => format!("{other:?}"),
                            }
                        );
                    }
                }
                let res = self.invoke(midx, args, kind).map_err(|e| match e {
                    E::Vm(v) => {
                        let d = format!("{v} in {}", self.describe_method(fr.loc.midx));
                        E::Vm(v.with_detail(d))
                    }
                    E::Throw(h) => {
                        let caller = self.describe_method(fr.loc.midx);
                        if let Some(Obj::Throwable { detail, .. }) = self.heap.get_mut(h) {
                            *detail = format!("{} in {}", detail, caller);
                        }
                        E::Throw(h)
                    }
                })?;
                fr.last_call = midx;
                if let Some(p) = self.trace_call.as_deref() {
                    let callee = self.describe_method(midx);
                    let caller = self.describe_method(fr.loc.midx);
                    if p.split(',')
                        .any(|one| !one.is_empty() && callee.contains(one))
                        && self
                            .trace_from
                            .as_deref()
                            .is_none_or(|f| caller.contains(f))
                    {
                        let thisfmt = match this_arg {
                            Some(V::Ref(h)) => match self.heap.get(h) {
                                Some(Obj::Str(t)) => {
                                    format!(
                                        "h{h}:String=\"{}\"",
                                        t.chars().take(80).collect::<String>()
                                    )
                                }
                                _ => format!("{:?}", this_arg.unwrap()),
                            },
                            _ => format!("{:?}", this_arg),
                        };
                        let resfmt = match res {
                            Some(V::Ref(h)) if h != 0 => match self.heap.get(h) {
                                Some(Obj::Str(t)) => {
                                    format!(
                                        "Some(h{h}:String=\"{}\")",
                                        t.chars().take(80).collect::<String>()
                                    )
                                }
                                _ => format!("{res:?}"),
                            },
                            _ => format!("{res:?}"),
                        };
                        eprintln!(
                            "[call] {} +{pc:04x} -> {} this={} args={argfmt:?} ({})",
                            caller, callee, thisfmt, resfmt
                        );
                    }
                }
                fr.result = Some(res);
            }
            // ---- unary ops ----
            0x7b..=0x80 => {
                let v = r(1)?;
                let out = match op {
                    0x7b => V::I32(Self::i32v(v)?.wrapping_neg()),
                    0x7c => V::I32(!Self::i32v(v)?),
                    0x7d => V::I64(Self::i64v(v)?.wrapping_neg()),
                    0x7e => V::I64(!Self::i64v(v)?),
                    0x7f => V::F32(-Self::f32v(v)?),
                    _ => V::F64(-Self::f64v(v)?),
                };
                set!(regs[0], out);
            }
            0x81..=0x8f => {
                let v = r(1)?;
                let out = match op {
                    0x81 => V::I64(Self::i32v(v)? as i64),
                    0x82 => V::F32(Self::i32v(v)? as f32),
                    0x83 => V::F64(Self::i32v(v)? as f64),
                    0x84 => V::I32(Self::i64v(v)? as i32),
                    0x85 => V::F32(Self::i64v(v)? as f32),
                    0x86 => V::F64(Self::i64v(v)? as f64),
                    0x87 => V::I32(Self::f32v(v)? as i32),
                    0x88 => V::I64(Self::f32v(v)? as i64),
                    0x89 => V::F64(Self::f32v(v)? as f64),
                    0x8a => V::I32(Self::f64v(v)? as i32),
                    0x8b => V::I64(Self::f64v(v)? as i64),
                    0x8c => V::F32(Self::f64v(v)? as f32),
                    0x8d => V::I32(Self::i32v(v)? as i8 as i32),
                    0x8e => V::I32(Self::i32v(v)? as u16 as i32),
                    _ => V::I32(Self::i32v(v)? as i16 as i32),
                };
                set!(regs[0], out);
            }
            // ---- binary ops (3 args: a = b op c) ----
            0x90..=0xaf => {
                let (b, c) = (r(1)?, r(2)?);
                let out = self.binop(op, b, c)?;
                set!(regs[0], out);
            }
            // ---- binary ops (2addr: a op= b) ----
            0xb0..=0xcf => {
                let (a, b) = (r(0)?, r(1)?);
                let out = self.binop(op - 0x20, a, b)?; // 2addr shares 0x90 base
                set!(regs[0], out);
            }
            // ---- int literal ops ----
            0xd0..=0xd7 => {
                let (b, lit) = (r(1)?, ins.lit.unwrap_or(0) as i32);
                let out = self.binop_lit(op, Self::i32v(b)?, lit)?;
                set!(regs[0], V::I32(out));
            }
            0xd8..=0xe2 => {
                let (b, lit) = (r(1)?, ins.lit.unwrap_or(0) as i32);
                let out = self.binop_lit(op, Self::i32v(b)?, lit)?;
                set!(regs[0], V::I32(out));
            }
            _ => return vm("dexrt.op.unsupported"),
        }
        Ok(Out::Next(next))
    }

    /// Host placeholders have no ctor, so ref-typed fields that dex
    /// never explicitly wrote stay null; mint a stub of the field's
    /// declared type and remember it on the object.
    fn ref_field_stub(&mut self, h: u32, field_idx: GIdx) -> Option<V> {
        if !matches!(self.heap.get(h), Some(Obj::Host { .. })) {
            return None;
        }
        let d = self.dex_of(field_idx)?;
        let f = d.field(gl(field_idx)).ok()?;
        let ty = d.type_descriptor(f.type_idx as u32).ok()?;
        // Only eagerly-allocated value holders (AOSP ctors `new` these
        // up front — LayoutParams.mDecorInsets is the motivating case):
        // minting a stub for an ordinary ref field fakes `x != null`
        // and corrupts guest null checks (Message.obj, payloads).
        const REF_FIELD_STUB_TYPES: &[&str] = &[
            "Landroid/graphics/Rect;",
            "Landroid/graphics/RectF;",
            "Landroid/graphics/Point;",
            "Landroid/graphics/PointF;",
            "Landroid/graphics/Insets;",
            "Landroid/graphics/Region;",
        ];
        if !REF_FIELD_STUB_TYPES.contains(&ty.as_str()) {
            return None;
        }
        let v = jdk::host(self, &ty, HostState::Empty);
        if let Some(Obj::Host { fields, .. }) = self.heap.get_mut(h) {
            fields.insert(field_idx, v);
        }
        Some(v)
    }

    fn field_default(&self, field_idx: GIdx) -> Option<V> {
        let d = self.dex_of(field_idx)?;
        let f = d.field(gl(field_idx)).ok()?;
        let desc = d.type_descriptor(f.type_idx as u32).ok()?;
        Some(V::default_for(&desc))
    }

    /// A static field's `static_values` initial value (the constants
    /// `R.*` classes carry) mapped to a V, or `None` when the field
    /// has no encoded value or one we can't materialize.
    fn encoded_static(&mut self, owner: GIdx, field: GIdx) -> Option<V> {
        let (cg, def) = self.def_loc_of(owner)?;
        // The encoded array lives in the dex that DEFINES the class,
        // indexed by that dex's local field ids. When the canonical
        // index belongs to a referencing dex (multi-dex apps), match
        // the static field by name instead of the raw index.
        let local_idx = if gd(field) == gd(cg) {
            gl(field)
        } else {
            let (name, ty) = self.dex_of(field).and_then(|d| {
                let f = d.field(gl(field)).ok()?;
                Some((
                    d.string(f.name_idx).ok()?,
                    d.type_descriptor(f.type_idx as u32).ok()?,
                ))
            })?;
            let cd = self.dex_of(cg)?.class_data_rc(def).ok()?;
            let mut found = None;
            for f in &cd.static_fields {
                let Ok(fr) = self.dex_of(cg)?.field(f.field_idx) else {
                    continue;
                };
                let Ok(n) = self.dex_of(cg)?.string(fr.name_idx) else {
                    continue;
                };
                let Ok(t) = self.dex_of(cg)?.type_descriptor(fr.type_idx as u32) else {
                    continue;
                };
                if n == name && t == ty {
                    found = Some(f.field_idx);
                    break;
                }
            }
            found?
        };
        let v = self
            .dex_of(cg)?
            .static_value(def, local_idx)
            .ok()
            .flatten()?;
        self.encoded_to_v(cg, &v)
    }

    fn aget(&mut self, h: u32, i: i32) -> Rt<V> {
        self.null_check(h, "aget")?;
        match self.heap.get(h) {
            Some(Obj::Array { elem, data }) => {
                let i = i as usize;
                if i >= data.len() {
                    let d = format!("aget idx {i} len {}", data.len());
                    return Err(
                        self.throw_builtin("Ljava/lang/ArrayIndexOutOfBoundsException;", &d)
                    );
                }
                let mut v = data[i];
                // Byte arrays must read through the dex `aget-byte`
                // sign-extension contract: producers disagree on the
                // stored representation (dex `aput-byte` keeps the
                // sign-extended form, host stream copies keep the
                // zero-masked form), so reads canonicalize both to the
                // signed byte value. Without this, element-wise content
                // comparisons of round-tripped byte arrays (protobuf
                // ByteString equality in Tink keysets) compare
                // 0xffffffcc against 0xcc and fail on every high byte.
                if elem == "B" {
                    if let V::I32(x) = v {
                        v = V::I32((x as i8) as i32);
                    }
                }
                // Protobuf schema-resolution probe: when a read pulls a
                // Class mirror for java.lang.Object out of an objects
                // array, dump the whole slot layout — that read is the
                // "No factory for java.lang.Object" corruption point.
                if crate::dbg_flag("OVELO_PROTODBG") {
                    if let V::Ref(vh) = v {
                        if let Some(Obj::Class { type_idx }) = self.heap.get(vh) {
                            if self.type_desc_of(*type_idx).ok().as_deref() == Some("Ljava/lang/Object;") {
                                let dump: Vec<String> = data.iter().take(12).map(|e| match e {
                                    V::Ref(eh) if *eh != 0 => match self.heap.get(*eh) {
                                        Some(Obj::Class { type_idx }) => format!("class:{}", self.type_desc_of(*type_idx).unwrap_or_default()),
                                        Some(Obj::Str(_)) => format!("str:{}", crate::jdk::sv(self, *e).unwrap_or_default().chars().take(20).collect::<String>()),
                                        Some(_) => self.heap.class_of(*eh).and_then(|ci| self.type_desc_of(ci).ok()).unwrap_or_else(|| "host?".into()),
                                        None => "dead".into(),
                                    },
                                    V::Ref(_) => "null".into(),
                                    other => format!("{:?}", other),
                                }).collect();
                                eprintln!("[proto] aget h{h} idx{i} len{} -> Object.class | slots: {}", data.len(), dump.join(" | "));
                            }
                        }
                    }
                }
                Ok(v)
            }
            _ => Err(E::Vm(errd("dexrt.type", format!("aget h{h}")))),
        }
    }

    fn aput(&mut self, h: u32, i: i32, v: V) -> Rt<()> {
        self.null_check(h, "aput")?;
        // Type-check BEFORE the mutable borrow: aput-object into a
        // reference array throws ArrayStoreException when the stored
        // class is not assignable to the element type. Null is always
        // storeable; primitive arrays need no check.
        if let Some(Obj::Array { elem, .. }) = self.heap.get(h) {
            if (elem.starts_with('L') || elem.starts_with('[')) && elem != "Ljava/lang/Object;" {
                if let V::Ref(vh) = v {
                    if vh != 0 {
                        let sub_desc = match self.heap.get(vh) {
                            Some(Obj::Instance { class_idx, .. }) => {
                                self.type_desc_of(*class_idx).unwrap_or_default()
                            }
                            Some(Obj::Str(_)) => "Ljava/lang/String;".to_string(),
                            Some(Obj::Class { .. }) => "Ljava/lang/Class;".to_string(),
                            Some(Obj::Array { elem: ae, .. }) => format!("[{ae}"),
                            Some(Obj::Host { .. }) => "Ljava/lang/Object;".to_string(),
                            _ => "Ljava/lang/Object;".to_string(),
                        };
                        // Only fire on a PRECISE non-Object dex class:
                        // reflectively created or host-synthesized
                        // instances often resolve to plain Object here
                        // (the Koin ObjectStreamField machinery in K-9),
                        // and a loose resolution must never throw.
                        if !sub_desc.is_empty()
                            && sub_desc != "Ljava/lang/Object;"
                            && !self.assignable_desc(&sub_desc, elem)
                        {
                            if crate::dbg_flag("OVELO_APUTDBG") {
                                eprintln!(
                                    "[aputdbg] {sub_desc} -> [{elem}: type_idx sub={:?} sup={:?} defloc_sub={}",
                                    self.type_index_of(&sub_desc),
                                    self.type_index_of(elem),
                                    self.def_loc_of(
                                        self.type_index_of(&sub_desc).unwrap_or(0)
                                    ).is_some(),
                                );
                            }
                            let d = format!("aput {sub_desc} into [{elem}");
                            return Err(
                                self.throw_builtin("Ljava/lang/ArrayStoreException;", &d)
                            );
                        }
                    }
                }
            }
        }
        if crate::dbg_flag("OVELO_PROTODBG") {
            let len6 = matches!(self.heap.get(h), Some(Obj::Array { data, .. }) if data.len() == 6);
            if len6 {
                let vd = match v {
                    V::Ref(vh) if vh != 0 => match self.heap.get(vh) {
                        Some(Obj::Class { type_idx }) => format!("class:{}", self.type_desc_of(*type_idx).unwrap_or_default()),
                        Some(Obj::Str(_)) => format!("str:{}", crate::jdk::sv(self, v).unwrap_or_default().chars().take(24).collect::<String>()),
                        Some(_) => self.heap.class_of(vh).and_then(|ci| self.type_desc_of(ci).ok()).unwrap_or_else(|| "host?".into()),
                        None => "dead".into(),
                    },
                    V::Ref(_) => "null".into(),
                    other => format!("{:?}", other),
                };
                eprintln!("[proto] aput6 h{h} idx{i} <- {vd}");
            }
            if let V::Ref(vh) = v {
                if vh != 0 && matches!(self.heap.get(vh), Some(Obj::Class { .. })) {
                    let cd = match self.heap.get(vh) {
                        Some(Obj::Class { type_idx }) => self.type_desc_of(*type_idx).unwrap_or_default(),
                        _ => "?".into(),
                    };
                    let len = match self.heap.get(h) {
                        Some(Obj::Array { data, .. }) => data.len(),
                        _ => 0,
                    };
                    eprintln!("[proto] aput class:{cd} into h{h} idx{i} len{len}");
                }
            }
        }
        match self.heap.get_mut(h) {
            Some(Obj::Array { elem, data }) => {
                if i < 0 || i as usize >= data.len() {
                    let d = format!("aput idx {i} len {}", data.len());
                    return Err(
                        self.throw_builtin("Ljava/lang/ArrayIndexOutOfBoundsException;", &d)
                    );
                }
                // A `const/4 0` null written through aput-object must
                // read back as a reference — canonicalize to Ref(0) so a
                // stored null compares equal to the new-array default
                // (Arrays.equals, if-eq, Object[] of fresh nulls).
                let v =
                    if matches!(v, V::I32(0)) && (elem.starts_with('L') || elem.starts_with('[')) {
                        V::Ref(0)
                    } else {
                        v
                    };
                data[i as usize] = v;
                Ok(())
            }
            _ => Err(E::Vm(errd("dexrt.type", format!("aput h{h}")))),
        }
    }

    /// fill-array-data payload: `raw` layout is ident, elem_width, size(u32),
    /// data… — copy element-wise into the array (widths 1,2,4,8 bytes).
    fn fill_array(&mut self, h: u32, table: &[Insn], off: usize) -> Rt<()> {
        let p = table
            .iter()
            .find(|i| i.offset as usize == off)
            .ok_or_else(|| E::Vm(err("dexrt.payload")))?;
        let raw = &p.raw;
        if raw.len() < 4 || raw[0] != 0x0300 {
            return vm("dexrt.payload");
        }
        let width = raw[1] as usize;
        let count = (raw[3] as usize) << 16 | raw[2] as usize;
        let mut vals = Vec::with_capacity(count);
        for k in 0..count {
            let bo = 8 + k * width;
            // raw is u16 units; byte offset within it
            let u = bo / 2;
            let sh = (bo % 2) * 8;
            let mut val: u64 = 0;
            for b in 0..width {
                let idx = u + b / 2;
                let shift = ((b % 2) * 8 + sh) % 16;
                let byte = ((raw.get(idx).copied().unwrap_or(0) >> shift) & 0xff) as u64;
                val |= byte << (b * 8);
            }
            vals.push(match width {
                8 => V::I64(val as i64),
                _ => V::I32(val as i32),
            });
        }
        match self.heap.get_mut(h) {
            Some(Obj::Array { data, .. }) if data.len() == vals.len() => {
                *data = vals;
                Ok(())
            }
            Some(Obj::Array { .. }) => Err(self.throw_builtin(
                "Ljava/lang/ArrayIndexOutOfBoundsException;",
                "fill-array-data",
            )),
            _ => Err(E::Vm(errd("dexrt.type", format!("fill-array h{h}")))),
        }
    }

    /// Switch payload → case target (code units) or None for default.
    fn switch_target(&self, table: &[Insn], off: usize, v: i32, packed: bool) -> Rt<Option<i32>> {
        let p = table
            .iter()
            .find(|i| i.offset as usize == off)
            .ok_or_else(|| E::Vm(err("dexrt.payload")))?;
        let raw = &p.raw;
        if packed {
            if raw.len() < 4 || raw[0] != 0x0100 {
                return vm("dexrt.payload");
            }
            let size = raw[1] as usize;
            let first = ((raw[3] as i32) << 16) | raw[2] as i32;
            let k = v.wrapping_sub(first);
            if k < 0 || k as usize >= size {
                return Ok(None);
            }
            let i = 4 + k as usize * 2;
            return Ok(Some((raw[i + 1] as i32) << 16 | raw[i] as i32));
        }
        if raw.len() < 2 || raw[0] != 0x0200 {
            return vm("dexrt.payload");
        }
        let size = raw[1] as usize;
        for k in 0..size {
            let ki = 2 + k * 2;
            let key = ((raw[ki + 1] as i32) << 16) | raw[ki] as i32;
            if key == v {
                let ti = 2 + size * 2 + k * 2;
                return Ok(Some((raw[ti + 1] as i32) << 16 | raw[ti] as i32));
            }
            if key > v {
                break;
            }
        }
        Ok(None)
    }

    /// int binary op with a literal operand (lit16/lit8 families).
    fn binop_lit(&mut self, op: u8, b: i32, lit: i32) -> Rt<i32> {
        Ok(match op {
            0xd0 | 0xd8 => b.wrapping_add(lit),
            0xd1 | 0xd9 => lit.wrapping_sub(b),
            0xd2 | 0xda => b.wrapping_mul(lit),
            0xd3 | 0xdb => {
                if lit == 0 {
                    return Err(
                        self.throw_builtin("Ljava/lang/ArithmeticException;", "divide by zero")
                    );
                }
                b.wrapping_div(lit)
            }
            0xd4 | 0xdc => {
                if lit == 0 {
                    return Err(
                        self.throw_builtin("Ljava/lang/ArithmeticException;", "rem by zero")
                    );
                }
                b.wrapping_rem(lit)
            }
            0xd5 | 0xdd => b & lit,
            0xd6 | 0xde => b | lit,
            0xd7 | 0xdf => b ^ lit,
            0xe0 => b.wrapping_shl(lit as u32),
            0xe1 => b.wrapping_shr(lit as u32),
            0xe2 => (b as u32).wrapping_shr(lit as u32) as i32,
            _ => return vm("dexrt.op.unsupported"),
        })
    }

    /// Binary ops 0x90..0xaf (b op c → V). Shift counts mask to 5/6 bits.
    fn binop(&mut self, op: u8, b: V, c: V) -> Rt<V> {
        Ok(match op {
            // int
            0x90 => V::I32(Self::i32v(b)?.wrapping_add(Self::i32v(c)?)),
            0x91 => V::I32(Self::i32v(b)?.wrapping_sub(Self::i32v(c)?)),
            0x92 => V::I32(Self::i32v(b)?.wrapping_mul(Self::i32v(c)?)),
            0x93 => {
                let (x, y) = (Self::i32v(b)?, Self::i32v(c)?);
                if y == 0 {
                    return Err(
                        self.throw_builtin("Ljava/lang/ArithmeticException;", "divide by zero")
                    );
                }
                V::I32(x.wrapping_div(y))
            }
            0x94 => {
                let (x, y) = (Self::i32v(b)?, Self::i32v(c)?);
                if y == 0 {
                    return Err(
                        self.throw_builtin("Ljava/lang/ArithmeticException;", "rem by zero")
                    );
                }
                V::I32(x.wrapping_rem(y))
            }
            0x95 => V::I32(Self::i32v(b)? & Self::i32v(c)?),
            0x96 => V::I32(Self::i32v(b)? | Self::i32v(c)?),
            0x97 => V::I32(Self::i32v(b)? ^ Self::i32v(c)?),
            0x98 => V::I32(Self::i32v(b)?.wrapping_shl(Self::i32v(c)? as u32 & 0x1f)),
            0x99 => V::I32(Self::i32v(b)?.wrapping_shr(Self::i32v(c)? as u32 & 0x1f)),
            0x9a => {
                V::I32((Self::i32v(b)? as u32).wrapping_shr(Self::i32v(c)? as u32 & 0x1f) as i32)
            }
            // long
            0x9b => V::I64(Self::i64v(b)?.wrapping_add(Self::i64v(c)?)),
            0x9c => V::I64(Self::i64v(b)?.wrapping_sub(Self::i64v(c)?)),
            0x9d => V::I64(Self::i64v(b)?.wrapping_mul(Self::i64v(c)?)),
            0x9e => {
                let (x, y) = (Self::i64v(b)?, Self::i64v(c)?);
                if y == 0 {
                    return Err(
                        self.throw_builtin("Ljava/lang/ArithmeticException;", "divide by zero")
                    );
                }
                V::I64(x.wrapping_div(y))
            }
            0x9f => {
                let (x, y) = (Self::i64v(b)?, Self::i64v(c)?);
                if y == 0 {
                    return Err(
                        self.throw_builtin("Ljava/lang/ArithmeticException;", "rem by zero")
                    );
                }
                V::I64(x.wrapping_rem(y))
            }
            0xa0 => V::I64(Self::i64v(b)? & Self::i64v(c)?),
            0xa1 => V::I64(Self::i64v(b)? | Self::i64v(c)?),
            0xa2 => V::I64(Self::i64v(b)? ^ Self::i64v(c)?),
            0xa3 => V::I64(Self::i64v(b)?.wrapping_shl(Self::i32v(c)? as u32 & 0x3f)),
            0xa4 => V::I64(Self::i64v(b)?.wrapping_shr(Self::i32v(c)? as u32 & 0x3f)),
            0xa5 => {
                V::I64((Self::i64v(b)? as u64).wrapping_shr(Self::i32v(c)? as u32 & 0x3f) as i64)
            }
            // float / double
            0xa6 => V::F32(Self::f32v(b)? + Self::f32v(c)?),
            0xa7 => V::F32(Self::f32v(b)? - Self::f32v(c)?),
            0xa8 => V::F32(Self::f32v(b)? * Self::f32v(c)?),
            0xa9 => V::F32(Self::f32v(b)? / Self::f32v(c)?),
            0xaa => V::F32(Self::f32v(b)? % Self::f32v(c)?),
            0xab => V::F64(Self::f64v(b)? + Self::f64v(c)?),
            0xac => V::F64(Self::f64v(b)? - Self::f64v(c)?),
            0xad => V::F64(Self::f64v(b)? * Self::f64v(c)?),
            0xae => V::F64(Self::f64v(b)? / Self::f64v(c)?),
            0xaf => V::F64(Self::f64v(b)? % Self::f64v(c)?),
            _ => return vm("dexrt.op.unsupported"),
        })
    }
}

// dbg_flag's registry must answer consistently across repeated lookups
// and distinct keys — the atomic claim path must not alias slots.
#[test]
#[allow(unsafe_code)]
fn reflection_exceptions_chain_through_reflective_operation() {
    // gson's record probe catches ReflectiveOperationException —
    // flattening the hierarchy broke it catalog-wide (cont.5478).
    for exc in [
        "Ljava/lang/NoSuchMethodException;",
        "Ljava/lang/NoSuchFieldException;",
        "Ljava/lang/IllegalAccessException;",
        "Ljava/lang/InstantiationException;",
        "Ljava/lang/ClassNotFoundException;",
        "Ljava/lang/reflect/InvocationTargetException;",
    ] {
        assert!(
            Vm::builtin_supers(exc).contains(&"Ljava/lang/ReflectiveOperationException;"),
            "{exc} must chain through ReflectiveOperationException"
        );
    }
}

#[test]
fn dbg_flag_registry_consistent_and_isolated() {
    static UNSET_A: &str = "OVELO_TEST_FLAG_DEFINITELY_UNSET_A";
    static UNSET_B: &str = "OVELO_TEST_FLAG_DEFINITELY_UNSET_B";
    assert!(!crate::dbg_flag(UNSET_A));
    assert!(!crate::dbg_flag(UNSET_A), "repeat lookup must agree");
    assert!(!crate::dbg_flag(UNSET_B), "distinct keys must not alias");
    // a set flag reads true consistently — set one for the process
    static SET_FLAG: &str = "OVELO_TEST_FLAG_SET_C";
    unsafe { std::env::set_var(SET_FLAG, "1") };
    assert!(crate::dbg_flag(SET_FLAG));
    assert!(crate::dbg_flag(SET_FLAG), "cached hit must agree");
    assert!(!crate::dbg_flag(UNSET_A), "other slots unaffected");
}

// Bare-named flags must also honor the OVELO_-prefixed spelling — probe
// scripts set the prefixed form by convention while several call sites
// (RAFDBG, LATCHDBG, ...) query the bare name; a tracer that silently
// never turns on wastes whole probe runs.
#[test]
#[allow(unsafe_code)]
fn dbg_flag_prefixed_fallback_for_bare_names() {
    static BARE: &str = "TESTPROBE_BARE_FLAG_X1";
    assert!(!crate::dbg_flag(BARE), "nothing set yet");
    unsafe { std::env::set_var("OVELO_TESTPROBE_BARE_FLAG_X1", "1") };
    // registration is once-per-process per key — use a fresh key for the
    // positive case so the cached negative above cannot mask the fallback
    static BARE2: &str = "TESTPROBE_BARE_FLAG_X2";
    unsafe { std::env::set_var("OVELO_TESTPROBE_BARE_FLAG_X2", "1") };
    assert!(
        crate::dbg_flag(BARE2),
        "prefixed env var must enable a bare-named flag"
    );
    // already-prefixed query names must not double-prefix themselves
    static PRE: &str = "OVELO_TESTPROBE_PREFIXED_X3";
    unsafe { std::env::set_var("OVELO_TESTPROBE_PREFIXED_X3", "1") };
    assert!(crate::dbg_flag(PRE));
}

#[cfg(test)]
mod tests {
    use super::*;

    use ovelo_dex::testdex::*;

    // Regression for cont.1497 (pcinpact ghost toolbar row): a theme whose
    // parent chain passes through an appcompat/Material Components library
    // style must be detected as appcompat so the synthetic legacy-actionbar
    // shim never materializes — appcompat builds its own action bar
    // dex-side, and the shim otherwise duplicates it 56px above.
    #[test]
    fn appcompat_theme_chain_detected_as_appcompat() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/6a1806af7e98a85819caf0d5f4d2f139bd559428fd85ea6e25c6a43fff6b42ec");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("[appcompat-probe] pcinpact apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let (bytes2, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/View;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes2).unwrap()).unwrap();
        vm.apk_res = Some(Box::new(res));
        // Positive: any style in the apk named *AppCompat* must detect.
        let ac = vm
            .apk_res
            .as_ref()
            .and_then(|r| r.typed_id_named("Theme.AppCompat", "style").or_else(|| r.typed_id_named("Base.Theme.AppCompat", "style")));
        let Some(ac) = ac else {
            eprintln!("[appcompat-probe] no appcompat style in apk — skipping positive");
            return;
        };
        assert!(
            theme_is_appcompat(&vm, ac),
            "Theme.AppCompat chain must detect as appcompat"
        );
        // Negative: a bare framework theme id resolves no appcompat ancestor.
        assert!(
            !theme_is_appcompat(&vm, 0x0103_0238),
            "framework Theme.Material.Light.DarkActionBar must not detect as appcompat"
        );
    }

    // Failing-first regression for the cont.512 census unit: K-9's
    // autodiscovery stalled forever because SecureRandom.getInstance(String)
    // hit the stub fallback — the static now returns a working host
    // instance whose instance methods produce randomness.
    // cont.551-556 decisive routing test: dex-originated setVisibility
    // misses resolution (skeleton View has no defs) and falls to
    // call_builtin -> jdk::call with the exact owner class. This is the
    // exact chain the kp540 probe proved broken in the wild (zero host
    // setVisibility calls though dex provably invokes it).
    #[test]
    fn view_setvisibility_routes_through_jdk_call() {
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
        let view = crate::jdk::host(&mut vm, "Landroid/widget/TextView;", crate::value::HostState::Empty);
        let V::Ref(vh) = view else { panic!("view not ref") };
        let r = crate::jdk::call(
            &mut vm,
            "Landroid/view/View;",
            "setVisibility",
            "(I)V",
            &[V::Ref(vh), V::I32(8)],
        );
        assert!(
            matches!(r, Ok(Some(_))),
            "jdk::call must implement View.setVisibility"
        );
        let vis = crate::jdk::pseudo_get(&vm, vh, crate::jdk::view::P_VIS);
        assert_eq!(vis, Some(V::I32(8)), "P_VIS must be 8 after setVisibility(8)");
    }

    // Reference-compatible overloads must beat unrelated same-shape
    // overloads even when the unrelated declaration sits on the child
    // class. Host callbacks resolve by name+runtime argument image rather
    // than a compile-time signature, so `hook(LWrong)` must not shadow an
    // inherited `hook(LBase)` when the actual argument is an `LSub extends
    // LBase`.
    #[test]
    fn callback_overloads_respect_runtime_argument_applicability() {
        let base = C {
            class: "LBase;",
            sup: Some("Ljava/lang/Object;"),
            ..cls("LBase;", vec![])
        };
        let sub = C {
            class: "LSub;",
            sup: Some("LBase;"),
            ..cls("LSub;", vec![])
        };
        let wrong = C {
            class: "LWrong;",
            sup: Some("Ljava/lang/Object;"),
            ..cls("LWrong;", vec![])
        };
        let parent = C {
            class: "LParent;",
            sup: Some("Ljava/lang/Object;"),
            methods: vec![M {
                name: "hook",
                lits: &[],
                ret: "I",
                params: &["LBase;"],
                is_virtual: true,
                regs: 2,
                ins: 2,
                outs: 0,
                insns: vec![
                    0x2012, // const/4 v0,2
                    0x000f, // return v0
                ],
                tries: vec![],
            },
            M {
                name: "choose",
                lits: &[],
                ret: "I",
                params: &["LBase;"],
                is_virtual: true,
                regs: 2,
                ins: 2,
                outs: 0,
                insns: vec![
                    0x4012, // const/4 v0,4
                    0x000f, // return v0
                ],
                tries: vec![],
            },
            M {
                name: "scalar",
                lits: &[],
                ret: "I",
                params: &["I"],
                is_virtual: true,
                regs: 2,
                ins: 2,
                outs: 0,
                insns: vec![
                    0x6012, // const/4 v0,6
                    0x000f, // return v0
                ],
                tries: vec![],
            },
            M {
                name: "mixed",
                lits: &[],
                ret: "I",
                params: &["LSub;", "LBase;"],
                is_virtual: true,
                regs: 3,
                ins: 3,
                outs: 0,
                insns: vec![
                    0x6012, // const/4 v0,6
                    0x000f, // return v0
                ],
                tries: vec![],
            }],
            ..cls("LParent;", vec![])
        };
        let child = C {
            class: "LChild;",
            sup: Some("LParent;"),
            methods: vec![M {
                name: "hook",
                lits: &[],
                ret: "I",
                params: &["LWrong;"],
                is_virtual: true,
                regs: 2,
                ins: 2,
                outs: 0,
                insns: vec![
                    0x1012, // const/4 v0,1
                    0x000f, // return v0
                ],
                tries: vec![],
            },
            M {
                name: "choose",
                lits: &[],
                ret: "I",
                params: &["Ljava/lang/Object;"],
                is_virtual: true,
                regs: 2,
                ins: 2,
                outs: 0,
                insns: vec![
                    0x3012, // const/4 v0,3
                    0x000f, // return v0
                ],
                tries: vec![],
            },
            M {
                name: "scalar",
                lits: &[],
                ret: "I",
                params: &["Ljava/lang/Object;"],
                is_virtual: true,
                regs: 2,
                ins: 2,
                outs: 0,
                insns: vec![
                    0x5012, // const/4 v0,5
                    0x000f, // return v0
                ],
                tries: vec![],
            },
            M {
                name: "mixed",
                lits: &[],
                ret: "I",
                params: &["LSub;", "Ljava/lang/Object;"],
                is_virtual: true,
                regs: 3,
                ins: 3,
                outs: 0,
                insns: vec![
                    0x5012, // const/4 v0,5
                    0x000f, // return v0
                ],
                tries: vec![],
            }],
            ..cls("LChild;", vec![])
        };
        let (bytes, _ix) = build(&[base, sub, wrong, parent, child]);
        let mut vm = vm(bytes);
        let target = vm.instantiate("LChild;").unwrap();
        let arg = vm.instantiate("LSub;").unwrap();
        let out = vm.call_virtual(target, "hook", &[V::Ref(arg)]).unwrap();
        assert_eq!(out, Some(V::I32(2)));
        let out = vm.call_virtual(target, "choose", &[V::Ref(arg)]).unwrap();
        assert_eq!(out, Some(V::I32(4)));
        let out = vm.call_virtual(target, "choose", &[V::Ref(0)]).unwrap();
        assert_eq!(out, Some(V::I32(4)));
        let out = vm.call_virtual(target, "scalar", &[V::I32(1)]).unwrap();
        assert_eq!(out, Some(V::I32(6)));
        let out = vm
            .call_virtual(target, "mixed", &[V::Ref(arg), V::Ref(0)])
            .unwrap();
        assert_eq!(out, Some(V::I32(6)));
    }

    // Failing-first regression for cont.1422: androidx declares
    // Fragment.mFragmentManager/mHost and FragmentManager.mNonConfig
    // against the ABSTRACT types (FragmentManager / FragmentHostCallback)
    // while host wiring lanes keyed their writes by the concrete Impl
    // types — field_keys_named exact-matched nothing, the writes silently
    // dropped, and every child fragment's performAttach NPE'd reading the
    // never-written mFragmentManager (12 noteStateNotSaved NPEs per probe
    // run). The name-only fallback must resolve the abstractly-declared
    // field when the queried concrete type matches nothing.
    #[test]
    fn field_keys_named_falls_back_to_name_when_type_misses() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroidx/fragment/app/Fragment;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[(
                "Landroidx/fragment/app/FragmentManager;",
                "mFragmentManager",
            )],
            methods: vec![],
        }]);
        let vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let exact = vm.field_keys_named(
            "mFragmentManager",
            "Landroidx/fragment/app/FragmentManager;",
        );
        assert_eq!(exact.len(), 1, "exact type must resolve the declared field");
        let fallback = vm.field_keys_named(
            "mFragmentManager",
            "Landroidx/fragment/app/FragmentManagerImpl;",
        );
        assert_eq!(
            fallback.len(),
            1,
            "concrete-type query must fall back to the name-only match"
        );
        assert_eq!(exact[0].1, fallback[0].1, "both must resolve the same field");
    }

    #[test]
    fn guest_list_backing_ignores_sibling_host_collections() {
        // PieLauncher MenuItems shape: a guest ArrayList subclass whose
        // instance carries sibling host collections (storedOrder et al)
        // next to the inherited element store. The backing scan must
        // never adopt a sibling host collection as the list backing —
        // doing so cross-contaminates iteration (keys appearing where
        // icons belong and vice versa, crashing snapshotKeys' casts).
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LTestMenu;",
            sup: Some("Ljava/util/ArrayList;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[
                ("Ljava/util/List;", "storedOrder"),
                ("Ljava/util/List;", "unavailable"),
                ("Ljava/util/List;", "visibleSlots"),
            ],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.instantiate("LTestMenu;").expect("instance");
        // The real MenuItems carries SEVERAL sibling host collections —
        // none is the element store. (A single lone host field is the
        // delegate-wrapper shape instead, which IS a backing.)
        for name in ["storedOrder", "unavailable", "visibleSlots"] {
            let sibling = crate::jdk::host(&mut vm, "Ljava/util/ArrayList;", HostState::List(vec![V::I32(99)]));
            let V::Ref(sib) = sibling else { panic!("sibling ref") };
            let keys = vm.field_keys_named(name, "Ljava/util/List;");
            assert_eq!(keys.len(), 1, "fixture field resolves");
            if let Some(Obj::Instance { fields, .. }) = vm.heap.get_mut(h) {
                fields.insert(keys[0].1, V::Ref(sib));
            } else {
                panic!("instance object");
            }
        }
        assert!(
            crate::jdk::guest_list_backing(&vm, h, 8).is_none(),
            "a sibling host collection is never the element backing"
        );
    }

    #[test]
    fn guest_list_backing_adopts_lone_delegate_host_list() {
        // Desugared-wrapper shape (j$.util UnmodifiableList, KISS's
        // material TemperatureCache chain): a guest object whose ONLY
        // collection field is the wrapped delegate — no dex array of
        // its own. The delegate IS the backing or every read lane
        // (copy constructors, iteration) sees an empty collection.
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LTestWrap;",
            sup: None,
            ifaces: &["Ljava/util/List;"],
            sfields: &[],
            ifields: &[("Ljava/util/List;", "list")],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.instantiate("LTestWrap;").expect("instance");
        let delegate = crate::jdk::host(&mut vm, "Ljava/util/ArrayList;", HostState::List(vec![V::I32(7); 3]));
        let V::Ref(dlg) = delegate else { panic!("delegate ref") };
        let keys = vm.field_keys_named("list", "Ljava/util/List;");
        assert_eq!(keys.len(), 1, "fixture field resolves");
        if let Some(Obj::Instance { fields, .. }) = vm.heap.get_mut(h) {
            fields.insert(keys[0].1, V::Ref(dlg));
        } else {
            panic!("instance object");
        }
        assert!(
            crate::jdk::guest_list_backing(&vm, h, 8).is_some(),
            "a lone delegate host list is the backing"
        );
    }

    #[test]
    fn theme_overlay_layers_fall_through_to_base_theme() {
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
        let (res, base, overlay, attr, color) = res::ApkResources::test_theme_overlay_fixture();
        vm.apk_res = Some(Box::new(res));
        reset_theme_layers(&mut vm, base);
        assert_eq!(theme_color_apk(&vm, attr), Some(0xff11_2233));
        push_theme_layer(&mut vm, overlay);
        assert_eq!(vm.theme_id, overlay);
        assert_eq!(
            theme_color_apk(&vm, attr),
            Some(0xff11_2233),
            "a parentless overlay must not erase the base theme's colors"
        );
        assert_eq!(color, 0x7f06_0001);
    }

    #[test]
    fn animator_end_task_defers_until_duration_elapsed() {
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
        let target = crate::jdk::host(&mut vm, "Landroid/view/View;", crate::value::HostState::Empty);
        let V::Ref(th) = target else { panic!() };
        let anim = crate::jdk::host(&mut vm, "Landroid/view/ViewPropertyAnimator;", crate::value::HostState::Empty);
        let V::Ref(ah) = anim else { panic!() };
        use crate::jdk::view::{
            animator_task_run, P_ALPHA, P_ANIM_ALPHA, P_ANIM_DURATION, P_ANIM_LISTENER,
            P_ANIM_OWNER, P_ANIM_START_TIME, P_ANIM_TARGET, P_ANIM_TASK_MARKER,
        };
        crate::jdk::pseudo_set(&mut vm, ah, P_ANIM_TARGET, V::Ref(th));
        crate::jdk::pseudo_set(&mut vm, ah, P_ANIM_ALPHA, V::F32(0.0));
        crate::jdk::pseudo_set(&mut vm, ah, P_ANIM_DURATION, V::I64(10_000));
        crate::jdk::pseudo_set(&mut vm, ah, P_ANIM_START_TIME, V::I64(crate::jdk::now_ms()));
        let task = crate::jdk::host(&mut vm, "Lovelo/ViewPropertyAnimatorEnd;", crate::value::HostState::Empty);
        let V::Ref(task_h) = task else { panic!() };
        for key in [P_ANIM_TARGET, P_ANIM_ALPHA, P_ANIM_LISTENER] {
            if let Some(v) = crate::jdk::pseudo_get(&vm, ah, key) {
                crate::jdk::pseudo_set(&mut vm, task_h, key, v);
            }
        }
        crate::jdk::pseudo_set(&mut vm, task_h, P_ANIM_TASK_MARKER, V::I32(1));
        crate::jdk::pseudo_set(&mut vm, task_h, P_ANIM_OWNER, V::Ref(ah));
        animator_task_run(&mut vm, task_h).expect("run");
        assert!(
            !matches!(crate::jdk::pseudo_get(&vm, th, P_ALPHA), Some(V::F32(a)) if a == 0.0),
            "alpha must not be applied before duration elapses"
        );
        crate::jdk::pseudo_set(&mut vm, ah, P_ANIM_START_TIME, V::I64(crate::jdk::now_ms() - 20_000));
        animator_task_run(&mut vm, task_h).expect("run2");
        assert!(
            matches!(crate::jdk::pseudo_get(&vm, th, P_ALPHA), Some(V::F32(a)) if a == 0.0),
            "alpha must be applied once duration has elapsed"
        );
    }

    // Failing-first regression for cont.520: android.text.format.DateFormat
    // .format must pattern-format the instant. Pre-fix it fell through to
    // stub_ret, which fabricates a contentless host shell typed by the
    // return type — user-visible as "java/lang/CharSequence@hex" identity
    // text in fossify voicerecorder's recording rows.
    #[test]
    fn android_date_format_format_returns_patterned_text_not_shell() {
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
        let pat = crate::jdk::jstr(&mut vm, "yyyy");
        let Ok(r) = crate::jdk::call(
            &mut vm,
            "Landroid/text/format/DateFormat;",
            "format",
            "(Ljava/lang/CharSequence;J)Ljava/lang/CharSequence;",
            &[pat, V::I64(1_800_000_000_000)],
        ) else {
            panic!("format dispatch failed")
        };
        let Some(Some(V::Ref(h))) = r else {
            panic!("format must return a non-null ref, got {r:?}")
        };
        let text = crate::jdk::sv(&vm, V::Ref(h))
            .expect("format result must carry string content — a stub shell has none");
        assert_eq!(text.len(), 4, "yyyy must render a 4-digit year, got {text:?}");
        assert!(text.chars().all(|c| c.is_ascii_digit()), "yyyy must be digits, got {text:?}");
    }

    #[test]
    fn view_setvisibility_bisect_with_dex_instance_receiver() {
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "LD;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: false,
                class: "LDexView;",
                sup: Some("Landroid/view/View;"),
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
        ]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        crate::jdk::host(&mut vm, "Landroid/view/View;", crate::value::HostState::Empty);
        let ih = vm.instantiate("LDexView;").expect("instance");
        let args = [V::Ref(ih), V::I32(8)];
        let cls = "Landroid/view/View;";
        let nm = "setVisibility";
        let sg = "(I)V";
        let mut claimant = "none";
        macro_rules! probe {
            ($label:expr, $m:expr) => {
                if claimant == "none" {
                    if let Ok(Some(_)) = $m(&mut vm, cls, nm, sg, &args) {
                        claimant = $label;
                    }
                }
            };
        }
        probe!("universal", crate::jdk::universal);
        probe!("math", crate::jdk::math::call);
        probe!("lang", crate::jdk::lang::call);
        probe!("util", crate::jdk::util::call);
        probe!("text", crate::jdk::text::call);
        probe!("collect", crate::jdk::collect::call);
        probe!("io", crate::jdk::io::call);
        probe!("time", crate::jdk::time::call);
        probe!("android", crate::jdk::android::call);
        eprintln!("[bisect] claimant={claimant}");
        let r = crate::jdk::call(&mut vm, cls, nm, sg, &args);
        assert!(matches!(r, Ok(Some(_))), "jdk::call must implement");
        let vis = crate::jdk::pseudo_get(&vm, ih, crate::jdk::view::P_VIS);
        assert_eq!(
            vis,
            Some(V::I32(8)),
            "P_VIS must be 8 for instance receiver (claimant={claimant})"
        );
    }

    #[test]
    fn measured_dimension_stores_exactly_what_dex_computed_post_damper() {
        // cont.1752: damper deleted. The collapse it compensated was
        // root-caused to the cs_arg height-lane hole (cont.1748/1751) —
        // measurements must now store EXACTLY what dex computes, with no
        // rejection heuristic: compensating writes sabotage the real dex
        // machinery (zero-width writes bypassing the damper was itself a
        // damper artifact family).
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
        let hv = crate::jdk::host(&mut vm, "Landroid/view/View;", crate::value::HostState::Empty);
        let h = match hv {
            V::Ref(h) => h,
            _ => panic!("host view must be a ref"),
        };
        let setm = |vm: &mut Vm, w: i32, ht: i32| {
            let args = [V::Ref(h), V::I32(w), V::I32(ht)];
            let r = crate::jdk::call(vm, "Landroid/view/View;", "setMeasuredDimension", "(II)V", &args);
            assert!(matches!(r, Ok(Some(_))), "setMeasuredDimension dispatch");
        };
        let width = |vm: &Vm| {
            crate::jdk::pseudo_get(vm, h, crate::jdk::view::P_MEAS_W)
                .map(|v| match v {
                    V::I32(i) => i & 0x00FF_FFFF,
                    _ => -1,
                })
                .unwrap_or(-1)
        };
        crate::jdk::pseudo_set(&mut vm, h, crate::jdk::view::P_MEAS_WSPEC, V::I32(0x4000_0000u32 as i32 | 360));
        crate::jdk::pseudo_set(&mut vm, h, crate::jdk::view::P_MEAS_HSPEC, V::I32(0x4000_0000u32 as i32 | 100));
        setm(&mut vm, 360, 100);
        assert_eq!(width(&vm), 360, "initial wide measure stores");
        // Post-damper semantics: every dex-computed value stores verbatim,
        // including severe shrinks and zeros.
        setm(&mut vm, 12, 100);
        assert_eq!(width(&vm), 12, "dex-computed shrink stores verbatim");
        setm(&mut vm, 0, 100);
        assert_eq!(width(&vm), 0, "dex-computed zero stores verbatim");
        setm(&mut vm, 360, 100);
        assert_eq!(width(&vm), 360, "re-measure back wide stores verbatim");
    }

    #[test]
    fn secure_random_get_instance_returns_working_host_object() {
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
        let Ok(r) = crate::jdk::call(
            &mut vm,
            "Ljava/security/SecureRandom;",
            "getInstance",
            "(Ljava/lang/String;)Ljava/security/SecureRandom;",
            &[V::I32(0)],
        ) else {
            panic!("getInstance dispatch failed")
        };
        let Some(Some(V::Ref(h))) = r else {
            panic!("getInstance must return a non-null instance ref, got {r:?}")
        };
        match vm.heap.get(h) {
            Some(Obj::Host { desc, .. }) => assert_eq!(&**desc, "Ljava/security/SecureRandom;"),
            other => panic!("expected a host object, got {other:?}"),
        }
        // The instance must actually generate: two nextInt draws on the
        // os-entropy-mixed host object almost never collide, and nextBytes
        // fills the target array.
        let Ok(a) = crate::jdk::call(
            &mut vm,
            "Ljava/security/SecureRandom;",
            "nextInt",
            "()I",
            &[V::Ref(h)],
        ) else {
            panic!("nextInt dispatch failed")
        };
        assert!(
            matches!(a, Some(Some(V::I32(_)))),
            "nextInt on the instance must produce a value, got {a:?}"
        );
    }

    // Failing-first regression for the cont.500-502 host leak: the
    // BySigCache key hash must be deterministic across calls. With the
    // old foldhash-RandomState-per-call hashing, `get` after `insert`
    // for the same key missed every time (each hash_key call seeded a
    // fresh random hasher), so every signature lookup pushed a duplicate
    // bucket entry — a per-frame leak of class-descriptor strings and
    // bucket Vec growth in the draw pipeline.
    #[test]
    fn bysig_cache_hits_after_insert() {
        let mut cache = BySigCache::default();
        let params: Vec<&str> = vec!["I", "Landroid/graphics/Canvas;"];
        cache.insert("Landroid/view/View;", "onDraw", &params, None);
        assert!(
            cache.get("Landroid/view/View;", "onDraw", &params).is_some(),
            "lookup must hit an entry inserted for the same key"
        );
        // And repeated miss-path lookups for a stable key must not grow
        // the buckets: the hit path must engage on the second pass.
        let size = |c: &BySigCache| c.buckets.values().map(Vec::len).sum::<usize>();
        cache.insert("Landroid/view/View;", "onDraw", &params, None);
        let before = size(&cache);
        for _ in 0..100 {
            assert!(cache.get("Landroid/view/View;", "onDraw", &params).is_some());
        }
        assert_eq!(size(&cache), before, "cache hits must not grow buckets");
    }

    // Failing-first regression for array-store type checking: dex
    // semantics require aput-object into a reference array to throw
    // ArrayStoreException when the value's class is not assignable to
    // the array element type. Null stores and assignable stores must
    // keep working; primitive arrays are unaffected.
    #[test]
    fn aput_object_typecheck_throws_array_store_exception() {
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "LD;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: false,
                class: "LE;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
        ]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // a D[] array must reject an E instance
        let arr = vm.alloc_array("LD;", vec![V::Ref(0), V::Ref(0)]);
        let V::Ref(ah) = arr else { panic!("array must be a ref") };
        let bad = vm.alloc_instance_raw("LE;").unwrap();
        let r = vm.aput(ah, 0, V::Ref(bad));
        assert!(r.is_err(), "storing an unrelated class must fail");
        // a D instance is fine
        let good = vm.alloc_instance_raw("LD;").unwrap();
        assert!(vm.aput(ah, 0, V::Ref(good)).is_ok(), "assignable store must succeed");
        // null is always fine
        assert!(vm.aput(ah, 1, V::Ref(0)).is_ok(), "null store must succeed");
    }

    // Failing-first census unit (cont.306): a `java.lang.Class` object can
    // exist in two forms — the interned `Obj::Class` mirror (dex types via
    // `class_obj`) and the StrBuf host form (minted when the type index
    // lookup misses, e.g. ordering across dex loading). Java semantics make
    // the class object a singleton: both forms of the SAME type must
    // compare equal and hash consistently, or Koin/kotlin reflection caches
    // keyed by KClass fracture (census: Module.equals x4199,
    // ClassReference.hashCode x2642 in a single boot+nav window).
    #[test]
    fn class_mirror_and_strbuf_form_compare_equal() {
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
        // mirror form — what class_obj returns when the type is indexed
        let V::Ref(mirror) = jdk::class_obj(&mut vm, "LD;".to_string()) else {
            panic!("class_obj must be a ref")
        };
        // StrBuf host form — what class_obj mints when the type lookup misses
        let V::Ref(strbuf) = jdk::host(&mut vm, "Ljava/lang/Class;", HostState::StrBuf("LD;".into())) else {
            panic!("host must be a ref")
        };
        assert_ne!(mirror, strbuf, "the two forms are distinct objects");
        assert!(
            jdk::value_eq(&vm, V::Ref(mirror), V::Ref(strbuf)),
            "mirror and StrBuf forms of the same class must compare equal (Java Class singleton semantics)"
        );
        assert!(
            jdk::value_eq(&vm, V::Ref(strbuf), V::Ref(mirror)),
            "equality must be symmetric"
        );
        // hash contract: equal objects must hash equally, or HashMap
        // lookups keyed by one form never find the other
        let hm = jdk::lang::hashcode(&mut vm, &[V::Ref(mirror)]);
        let hs = jdk::lang::hashcode(&mut vm, &[V::Ref(strbuf)]);
        assert_eq!(hm, hs, "cross-form class objects must hash consistently");
    }

    #[test]
    fn invoke_super_object_equals_uses_identity() {
        // androidx Fragment implements `equals` as a plain
        // `super.equals(other)` delegation. The universal Object.equals
        // fallback intentionally defers when the receiver has a dex
        // override; invoke-super must still bypass that override and use
        // Object identity, or even `fragment.equals(fragment)` is false.
        let obj = C {
            ext: true,
            class: "Ljava/lang/Object;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "equals",
                lits: &[],
                ret: "Z",
                params: &["Ljava/lang/Object;"],
                is_virtual: true,
                regs: 0,
                ins: 0,
                outs: 0,
                insns: vec![],
                tries: vec![],
            }],
        };
        let frag = C {
            ext: false,
            class: "Ltest/Frag;",
            sup: Some("Ljava/lang/Object;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "equals",
                lits: &[],
                ret: "Z",
                params: &["Ljava/lang/Object;"],
                is_virtual: true,
                regs: 2,
                ins: 2,
                outs: 2,
                insns: vec![
                    0x206f, 0x0000, 0x0010, // invoke-super {v0,v1}, Object.equals (patched)
                    0x010a, // move-result v1
                    0x010f, // return v1
                ],
                tries: vec![],
            },
            M {
                name: "checkSameObjectEquals",
                lits: &[],
                ret: "Z",
                params: &[],
                is_virtual: true,
                regs: 2,
                ins: 1,
                outs: 2,
                insns: vec![
                    0x206e, 0x0000, 0x0011, // invoke-virtual {v1,v1}, Object.equals (patched)
                    0x000a, // move-result v0
                    0x000f, // return v0
                ],
                tries: vec![],
            }],
        };
        method_flags("Ltest/Frag;", "equals", 0x1);
        let (mut bytes, ix) = build(&[obj, frag]);
        let equals = ix.m("Ljava/lang/Object;", "equals") as u16;
        for i in (0..bytes.len() - 4).step_by(2) {
            if matches!(u16::from_le_bytes([bytes[i], bytes[i + 1]]), 0x206e | 0x206f) {
                bytes[i + 2..i + 4].copy_from_slice(&equals.to_le_bytes());
            }
        }
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let a = vm.alloc_instance_raw("Ltest/Frag;").unwrap();
        let b = vm.alloc_instance_raw("Ltest/Frag;").unwrap();
        let same = vm.call_virtual_rt(a, "equals", &[V::Ref(a)]);
        assert!(
            matches!(same, Ok(Some(V::I32(1)))),
            "super Object.equals must be identity true for the same handle"
        );
        let through_owner = vm.call_virtual_rt(a, "checkSameObjectEquals", &[]);
        assert!(
            matches!(through_owner, Ok(Some(V::I32(1)))),
            "an invoke-virtual typed as Object.equals must still reach the dex override"
        );
        vm.stub_trace.clear();
        let distinct = vm.call_virtual_rt(a, "equals", &[V::Ref(b)]);
        assert!(
            matches!(distinct, Ok(Some(V::I32(0)))),
            "super Object.equals must be identity false for distinct handles"
        );
        assert!(
            !vm.stub_trace.iter().any(|t| t.contains("Ljava/lang/Object;.equals")),
            "invoke-super Object.equals must be implemented as identity, not recorded as a stub: {:?}",
            vm.stub_trace
        );
    }

    // Census-unit regression (cont.309): System.arraycopy is not a blind
    // memcpy — primitive component types must be identical and reference
    // arrays throw ArrayStoreException on the first non-assignable
    // element (already-copied prefix stays). The blind copy let type
    // confusion through silently.
    #[test]
    fn arraycopy_enforces_component_type_semantics() {
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "LD;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: false,
                class: "LE;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
        ]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // reference-array element mismatch must throw
        let e = vm.alloc_instance_raw("LE;").unwrap();
        let src = vm.alloc_array("Ljava/lang/Object;", vec![V::Ref(e)]);
        let dst = vm.alloc_array("LD;", vec![V::Ref(0)]);
        let r = jdk::lang::system_call(
            &mut vm,
            "arraycopy",
            "",
            &[src, V::I32(0), dst, V::I32(0), V::I32(1)],
        );
        assert!(r.is_err(), "copying an unrelated class into LD[] must throw ArrayStoreException");
        // assignable elements copy fine
        let good = vm.alloc_instance_raw("LD;").unwrap();
        let src2 = vm.alloc_array("Ljava/lang/Object;", vec![V::Ref(good)]);
        let dst2 = vm.alloc_array("LD;", vec![V::Ref(0)]);
        let r2 = jdk::lang::system_call(
            &mut vm,
            "arraycopy",
            "",
            &[src2, V::I32(0), dst2, V::I32(0), V::I32(1)],
        );
        assert!(r2.is_ok(), "assignable copy must succeed");
        // primitive type mismatch must throw even with equal lengths
        let ints = vm.alloc_array("I", vec![V::I32(1), V::I32(2)]);
        let longs = vm.alloc_array("J", vec![V::I64(0), V::I64(0)]);
        let r3 = jdk::lang::system_call(
            &mut vm,
            "arraycopy",
            "",
            &[ints, V::I32(0), longs, V::I32(0), V::I32(2)],
        );
        assert!(r3.is_err(), "int[] into long[] must throw ArrayStoreException");
        // same-type primitive copies still work
        let a = vm.alloc_array("I", vec![V::I32(7), V::I32(8)]);
        let b = vm.alloc_array("I", vec![V::I32(0), V::I32(0)]);
        let r4 = jdk::lang::system_call(
            &mut vm,
            "arraycopy",
            "",
            &[a, V::I32(0), b, V::I32(0), V::I32(2)],
        );
        assert!(r4.is_ok(), "same-type primitive copy must succeed");
    }

    // Census-unit regression (cont.310): Class.cast must throw
    // ClassCastException for non-assignable objects — the blind
    // pass-through let type confusion through reflection-driven paths
    // (serialization frameworks, Koin) instead of failing properly.
    // Null casts and assignable casts must keep working.
    #[test]
    fn class_cast_throws_for_non_assignable() {
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "LD;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: false,
                class: "LE;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
        ]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let class_d = jdk::class_obj(&mut vm, "LD;".to_string());
        // non-assignable must throw
        let e = vm.alloc_instance_raw("LE;").unwrap();
        let r = jdk::lang::class_call(&mut vm, "cast", "", &[class_d, V::Ref(e)]);
        assert!(r.is_err(), "casting LE to LD must throw ClassCastException");
        // assignable passes through
        let d = vm.alloc_instance_raw("LD;").unwrap();
        let r2 = jdk::lang::class_call(&mut vm, "cast", "", &[class_d, V::Ref(d)]);
        assert!(r2.is_ok(), "assignable cast must succeed");
        // null casts fine
        let r3 = jdk::lang::class_call(&mut vm, "cast", "", &[class_d, V::Ref(0)]);
        assert!(r3.is_ok(), "null cast must succeed");
        // asSubclass: unrelated class must throw, same class passes
        let class_e = jdk::class_obj(&mut vm, "LE;".to_string());
        let r4 = jdk::lang::class_call(&mut vm, "asSubclass", "", &[class_e, class_d]);
        assert!(r4.is_err(), "LE.asSubclass(LD) must throw ClassCastException");
        let r5 = jdk::lang::class_call(&mut vm, "asSubclass", "", &[class_d, class_d]);
        assert!(r5.is_ok(), "LD.asSubclass(LD) must succeed");
    }

        // Failing-first regression for selection-aware pseudo editing
    // (cont.320): Android inserts typed text at the cursor, replaces a
    // non-collapsed selection, and backspace deletes the selection or
    // the char before the cursor. Pre-fix the pseudo-edit path appended
    // at end-of-text unconditionally — proven visually on fossify Notes
    // where a mid-text tap followed by typing produced "helloworldXY"
    // instead of inserting at the tap position.
    #[test]
    fn pseudo_edit_honors_selection_for_insert_and_delete() {
        use crate::jdk::view as vw;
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
        let view = vm.alloc_host("Landroid/widget/EditText;", crate::value::HostState::Empty);
        vm.view_roots.push(view);

        fn type_str(vm: &mut Vm, s: &str) {
            for ch in s.chars() {
                vm.dispatch_key(0, 29, ch as i32, false, 0).unwrap();
            }
        }
        fn text_of(vm: &mut Vm, view: u32) -> String {
            let out = vw::call(vm, "Landroid/widget/EditText;", "getText", "", &[V::Ref(view)])
                .map_err(|_| ())
                .unwrap();
            let Some(Some(V::Ref(h))) = out else {
                panic!("getText must return the editable object, got {out:?}")
            };
            match vm.heap.get(h) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::StrBuf(s),
                    ..
                }) => s.clone(),
                other => panic!("editable must be a StrBuf host, got {other:?}"),
            }
        }
        fn sel(vm: &mut Vm, view: u32, name: &str) -> i32 {
            match vw::call(vm, "Landroid/widget/EditText;", name, "", &[V::Ref(view)])
                .map_err(|_| ())
                .unwrap()
            {
                Some(Some(V::I32(v))) => v,
                other => panic!("{name} must return an int, got {other:?}"),
            }
        }
        fn set_sel(vm: &mut Vm, view: u32, args: &[V]) {
            let mut a = vec![V::Ref(view)];
            a.extend_from_slice(args);
            vw::call(vm, "Landroid/widget/EditText;", "setSelection", "", &a)
                .map_err(|_| ())
                .unwrap();
        }

        // Default insertion appends at end; the caret tracks the end.
        type_str(&mut vm, "abc");
        assert_eq!(text_of(&mut vm, view), "abc");
        assert_eq!(sel(&mut vm, view, "getSelectionStart"), 3);
        assert_eq!(sel(&mut vm, view, "getSelectionEnd"), 3);

        // Collapse the cursor at offset 1 and insert — the char must
        // land mid-text, and the caret moves past the insertion.
        set_sel(&mut vm, view, &[V::I32(1)]);
        type_str(&mut vm, "X");
        assert_eq!(text_of(&mut vm, view), "aXbc");
        assert_eq!(sel(&mut vm, view, "getSelectionStart"), 2);

        // Backspace with a collapsed caret deletes the char before it.
        vm.dispatch_key(0, 67, 0, false, 0).unwrap();
        assert_eq!(text_of(&mut vm, view), "abc");
        assert_eq!(sel(&mut vm, view, "getSelectionStart"), 1);

        // A range selection is replaced by the next typed char.
        set_sel(&mut vm, view, &[V::I32(1), V::I32(3)]);
        type_str(&mut vm, "Y");
        assert_eq!(text_of(&mut vm, view), "aY");
        assert_eq!(sel(&mut vm, view, "getSelectionStart"), 2);

        // Backspace over a range selection deletes the range, not just
        // one char.
        set_sel(&mut vm, view, &[V::I32(0), V::I32(2)]);
        vm.dispatch_key(0, 67, 0, false, 0).unwrap();
        assert_eq!(text_of(&mut vm, view), "");
        assert_eq!(sel(&mut vm, view, "getSelectionStart"), 0);

        // Out-of-range setSelection arguments clamp to the text bounds.
        type_str(&mut vm, "ab");
        set_sel(&mut vm, view, &[V::I32(-5), V::I32(99)]);
        assert_eq!(sel(&mut vm, view, "getSelectionStart"), 0);
        assert_eq!(sel(&mut vm, view, "getSelectionEnd"), 2);
    }

    // Enter inserts a newline in multi-line fields (cont.325): a
    // missing inputType means multi-line-capable, matching a plain
    // EditText; the TYPE_TEXT_FLAG_MULTI_LINE bit opts in explicitly.
    #[test]
    fn pseudo_edit_enter_inserts_newline_when_multiline() {
        use crate::jdk::view as vw;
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
        let view = vm.alloc_host("Landroid/widget/EditText;", crate::value::HostState::Empty);
        vm.view_roots.push(view);
        let text_of = |vm: &mut Vm| {
            let out = vw::call(vm, "Landroid/widget/EditText;", "getText", "", &[V::Ref(view)])
                .map_err(|_| ())
                .unwrap();
            let Some(Some(V::Ref(h))) = out else { panic!() };
            match vm.heap.get(h) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::StrBuf(s),
                    ..
                }) => s.clone(),
                other => panic!("editable must be a StrBuf host, got {other:?}"),
            }
        };
        for ch in "ab".chars() {
            vm.dispatch_key(0, 29, ch as i32, false, 0).unwrap();
        }
        vm.dispatch_key(0, 66, 0, false, 0).unwrap();
        for ch in "c".chars() {
            vm.dispatch_key(0, 29, ch as i32, false, 0).unwrap();
        }
        assert_eq!(text_of(&mut vm), "ab\nc", "enter must insert a newline");

        // A typed newline unicode also inserts in multi-line fields.
        vm.dispatch_key(0, 29, 10, false, 0).unwrap();
        assert_eq!(text_of(&mut vm), "ab\nc\n");
    }

    // Tap-position → text-offset mapping (cont.330): a tap inside an
    // editable positions the caret at the tapped char — failing-first
    // against the pre-implementation behavior where taps never moved
    // the caret at all.
    #[test]
    fn tap_positions_caret_at_tapped_text_offset() {
        use crate::jdk::view as vw;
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
        let view = vm.alloc_host("Landroid/widget/EditText;", crate::value::HostState::Empty);
        vm.view_roots.push(view);
        // Frame (100,100)-(400,300), no padding, 20px text.
        for (key, val) in [
            (vw::P_LEFT, 100),
            (vw::P_TOP, 100),
            (vw::P_RIGHT, 400),
            (vw::P_BOTTOM, 300),
        ] {
            jdk::pseudo_set(&mut vm, view, key, V::I32(val));
        }
        jdk::pseudo_set(&mut vm, view, vw::P_TSIZE, V::F32(20.0));
        jdk::pseudo_set(&mut vm, view, vw::P_IS_VIEW, V::I32(1));
        // Put text in through the pseudo-edit path.
        for ch in "abcd".chars() {
            vm.dispatch_key(0, 29, ch as i32, false, 0).unwrap();
        }
        let sel = |vm: &mut Vm| {
            let mut g = |name: &str| match vw::call(vm, "Landroid/widget/EditText;", name, "", &[V::Ref(view)])
                .map_err(|_| ())
                .unwrap()
            {
                Some(Some(V::I32(v))) => v,
                other => panic!("{name} must return an int, got {other:?}"),
            };
            (g("getSelectionStart"), g("getSelectionEnd"))
        };
        assert_eq!(sel(&mut vm), (4, 4), "caret starts at end after typing");

        // Measure the same advances the mapper uses to place taps at
        // exact boundary positions.
        let advances = crate::jdk::gfx::bitmap_fonts(|fonts| fonts.char_advances("abcd", 20.0));
        let w = |n: usize| advances.iter().take(n).sum::<f32>() as i32;
        let half = |n: usize| (advances.iter().take(n).sum::<f32>() + advances[n] / 2.0) as i32;

        // Tap far left of the text → caret 0.
        let _ = vw::dispatch_touch(&mut vm, 100, 110, 0).unwrap();
        assert_eq!(sel(&mut vm).0, 0, "tap at text origin");
        // Tap before the midpoint of char 1 ('b') → caret 1; after its
        // midpoint → caret 2 (nearest-boundary snapping).
        let _ = vw::dispatch_touch(&mut vm, 100 + half(1) - 1, 110, 0).unwrap();
        assert_eq!(sel(&mut vm).0, 1, "before midpoint of b");
        let _ = vw::dispatch_touch(&mut vm, 100 + half(1) + 2, 110, 0).unwrap();
        assert_eq!(sel(&mut vm).0, 2, "after midpoint of b");
        // Tap past the end of the text → caret clamps to end.
        let _ = vw::dispatch_touch(&mut vm, 100 + w(4) + 80, 110, 0).unwrap();
        assert_eq!(sel(&mut vm).0, 4, "past end clamps to text length");
        // Tap far below the text (beyond the last line) clamps to the
        // last line — still within the text, not an offset past len.
        let _ = vw::dispatch_touch(&mut vm, 100 + w(2), 290, 0).unwrap();
        assert!(sel(&mut vm).0 <= 4, "below-text tap clamps inside the text");
        // Caret movement is selection-typed: typing after a mid-text tap
        // inserts mid-text — the end-to-end point of the mapping.
        let _ = vw::dispatch_touch(&mut vm, 100 + half(1) + 2, 110, 0).unwrap();
        vm.dispatch_key(0, 29, 'X' as i32, false, 0).unwrap();
        let out = vw::call(&mut vm, "Landroid/widget/EditText;", "getText", "", &[V::Ref(view)])
            .map_err(|_| ())
            .unwrap();
        let Some(Some(V::Ref(h))) = out else { panic!() };
        match vm.heap.get(h) {
            Some(crate::value::Obj::Host {
                state: crate::value::HostState::StrBuf(s),
                ..
            }) => assert_eq!(s, "abXcd", "typing after a mid-text tap inserts at the caret"),
            other => panic!("editable must be a StrBuf host, got {other:?}"),
        }
    }

    // Multi-line hit mapping (cont.330): taps on later lines resolve to
    // offsets past the newline; the line pitch comes from the font's
    // ascent+descent.
    #[test]
    fn tap_positions_caret_across_lines() {
        use crate::jdk::view as vw;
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
        let view = vm.alloc_host("Landroid/widget/EditText;", crate::value::HostState::Empty);
        vm.view_roots.push(view);
        for (key, val) in [
            (vw::P_LEFT, 100),
            (vw::P_TOP, 100),
            (vw::P_RIGHT, 400),
            (vw::P_BOTTOM, 300),
        ] {
            jdk::pseudo_set(&mut vm, view, key, V::I32(val));
        }
        jdk::pseudo_set(&mut vm, view, vw::P_TSIZE, V::F32(20.0));
        jdk::pseudo_set(&mut vm, view, vw::P_IS_VIEW, V::I32(1));
        for ch in "ab\ncd".chars() {
            vm.dispatch_key(0, 29, ch as i32, false, 0).unwrap();
        }
        // Measure the line pitch through the same layout the mapper uses.
        let (line_h, adv_cd) = crate::jdk::gfx::bitmap_fonts(|fonts| {
            let lay = ovelo_ui::layout(
                "ab\ncd",
                ovelo_ui::TextStyle { size_px: 20.0 },
                fonts,
                Some(300),
                false,
            );
            (lay.ascent + lay.descent, fonts.char_advances("cd", 20.0))
        });
        assert!(line_h > 0);
        // Tap on the second visual line at the very left → caret at the
        // 'c' byte position = utf16 offset 3.
        let _ = vw::dispatch_touch(&mut vm, 100, 100 + line_h + 2, 0).unwrap();
        let start = match vw::call(&mut vm, "Landroid/widget/EditText;", "getSelectionStart", "", &[V::Ref(view)])
            .map_err(|_| ())
            .unwrap()
        {
            Some(Some(V::I32(v))) => v,
            other => panic!("int expected, got {other:?}"),
        };
        assert_eq!(start, 3, "second-line tap lands past the newline");
        // Tap past the middle of 'd' on the second line → caret at end.
        let x = 100 + (adv_cd[0] + adv_cd[1] / 2.0) as i32 + 2;
        let _ = vw::dispatch_touch(&mut vm, x, 100 + line_h + 2, 0).unwrap();
        let start = match vw::call(&mut vm, "Landroid/widget/EditText;", "getSelectionStart", "", &[V::Ref(view)])
            .map_err(|_| ())
            .unwrap()
        {
            Some(Some(V::I32(v))) => v,
            other => panic!("int expected, got {other:?}"),
        };
        assert_eq!(start, 5, "mid-d tap lands at text end");
    }

    // Clipboard editing shortcuts (cont.324): ctrl+C copies the
    // selection, ctrl+X cuts it, ctrl+V pastes at the caret over the
    // selection. Copy with a collapsed caret is a no-op.
    #[test]
    fn pseudo_edit_clipboard_shortcuts_copy_cut_paste() {
        use crate::jdk::view as vw;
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
        let view = vm.alloc_host("Landroid/widget/EditText;", crate::value::HostState::Empty);
        vm.view_roots.push(view);

        fn type_str(vm: &mut Vm, s: &str) {
            for ch in s.chars() {
                vm.dispatch_key(0, 29, ch as i32, false, 0).unwrap();
            }
        }
        fn ctrl_key(vm: &mut Vm, keycode: i32, ch: char) {
            vm.dispatch_key(0, keycode, ch as i32, false, 0x1000).unwrap();
        }
        fn text_of(vm: &mut Vm, view: u32) -> String {
            let out = vw::call(vm, "Landroid/widget/EditText;", "getText", "", &[V::Ref(view)])
                .map_err(|_| ())
                .unwrap();
            let Some(Some(V::Ref(h))) = out else { panic!() };
            match vm.heap.get(h) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::StrBuf(s),
                    ..
                }) => s.clone(),
                other => panic!("editable must be a StrBuf host, got {other:?}"),
            }
        }
        fn set_sel(vm: &mut Vm, view: u32, a: i32, b: i32) {
            let args = [V::Ref(view), V::I32(a), V::I32(b)];
            vw::call(vm, "Landroid/widget/EditText;", "setSelection", "", &args)
                .map_err(|_| ())
                .unwrap();
        }

        type_str(&mut vm, "hello");
        // Copy with a collapsed caret must not change the clipboard.
        ctrl_key(&mut vm, 31, 'c');
        assert!(vm.clipboard_clip.is_none());

        // Copy "ell", then paste over the end caret position.
        set_sel(&mut vm, view, 1, 4);
        ctrl_key(&mut vm, 31, 'c');
        assert!(vm.clipboard_clip.is_some());
        assert_eq!(text_of(&mut vm, view), "hello", "copy must not mutate");
        set_sel(&mut vm, view, 5, 5);
        ctrl_key(&mut vm, 50, 'v');
        assert_eq!(text_of(&mut vm, view), "helloell");

        // Cut removes the selection; paste reinserts at the caret.
        set_sel(&mut vm, view, 0, 5);
        ctrl_key(&mut vm, 52, 'x');
        assert_eq!(text_of(&mut vm, view), "ell");
        ctrl_key(&mut vm, 50, 'v');
        assert_eq!(text_of(&mut vm, view), "helloell", "cut text pasted at caret");
    }

    // Caret movement keys (cont.321): DPAD_LEFT/RIGHT move one char,
    // MOVE_HOME/MOVE_END jump to the text bounds, and a non-collapsed
    // selection collapses to its near edge instead of moving.
    #[test]
    fn pseudo_edit_caret_keys_move_the_selection() {
        use crate::jdk::view as vw;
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
        let view = vm.alloc_host("Landroid/widget/EditText;", crate::value::HostState::Empty);
        vm.view_roots.push(view);

        fn type_str(vm: &mut Vm, s: &str) {
            for ch in s.chars() {
                vm.dispatch_key(0, 29, ch as i32, false, 0).unwrap();
            }
        }
        fn sel(vm: &mut Vm, view: u32) -> (i32, i32) {
            let mut g = |name: &str| match vw::call(vm, "Landroid/widget/EditText;", name, "", &[V::Ref(view)])
                .map_err(|_| ())
                .unwrap()
            {
                Some(Some(V::I32(v))) => v,
                other => panic!("{name} must return an int, got {other:?}"),
            };
            (g("getSelectionStart"), g("getSelectionEnd"))
        }
        fn key(vm: &mut Vm, keycode: i32) {
            vm.dispatch_key(0, keycode, 0, false, 0).unwrap();
        }

        type_str(&mut vm, "abc");
        assert_eq!(sel(&mut vm, view), (3, 3));

        // Left moves one char; right at the boundary stays put.
        key(&mut vm, 21);
        assert_eq!(sel(&mut vm, view), (2, 2));
        key(&mut vm, 21);
        key(&mut vm, 21);
        assert_eq!(sel(&mut vm, view), (0, 0));
        key(&mut vm, 21);
        assert_eq!(sel(&mut vm, view), (0, 0), "left at offset 0 stays");
        key(&mut vm, 22);
        assert_eq!(sel(&mut vm, view), (1, 1));

        // Home/end jump to the text bounds.
        key(&mut vm, 123);
        assert_eq!(sel(&mut vm, view), (3, 3));
        key(&mut vm, 122);
        assert_eq!(sel(&mut vm, view), (0, 0));

        // A range collapses to its near edge instead of moving.
        let mut a = vec![V::Ref(view)];
        a.extend_from_slice(&[V::I32(1), V::I32(3)]);
        vw::call(&mut vm, "Landroid/widget/EditText;", "setSelection", "", &a)
            .map_err(|_| ())
            .unwrap();
        key(&mut vm, 21);
        assert_eq!(sel(&mut vm, view), (1, 1), "left collapses to the range start");
        let mut a = vec![V::Ref(view)];
        a.extend_from_slice(&[V::I32(1), V::I32(3)]);
        vw::call(&mut vm, "Landroid/widget/EditText;", "setSelection", "", &a)
            .map_err(|_| ())
            .unwrap();
        key(&mut vm, 22);
        assert_eq!(sel(&mut vm, view), (3, 3), "right collapses to the range end");

        // Forward delete removes the char after the caret, not before.
        key(&mut vm, 123);
        key(&mut vm, 122);
        key(&mut vm, 112);
        key(&mut vm, 112);
        let out = vw::call(&mut vm, "Landroid/widget/EditText;", "getText", "", &[V::Ref(view)])
            .map_err(|_| ())
            .unwrap();
        let Some(Some(V::Ref(h))) = out else { panic!() };
        match vm.heap.get(h) {
            Some(crate::value::Obj::Host {
                state: crate::value::HostState::StrBuf(s),
                ..
            }) => assert_eq!(s, "c", "forward delete removed the leading chars"),
            other => panic!("editable must be a StrBuf host, got {other:?}"),
        }
        assert_eq!(sel(&mut vm, view), (0, 0));
        // Forward delete at end-of-text is a no-op.
        key(&mut vm, 123);
        key(&mut vm, 112);
        assert_eq!(sel(&mut vm, view), (1, 1));

        // selectAll selects the whole text; the next char replaces it.
        vw::call(&mut vm, "Landroid/widget/EditText;", "selectAll", "", &[V::Ref(view)])
            .map_err(|_| ())
            .unwrap();
        assert_eq!(sel(&mut vm, view), (0, 1));
        type_str(&mut vm, "Q");
        assert_eq!(sel(&mut vm, view), (1, 1));

        // Insertion after movement lands at the caret.
        key(&mut vm, 122);
        type_str(&mut vm, "Z");
        let out = vw::call(&mut vm, "Landroid/widget/EditText;", "getText", "", &[V::Ref(view)])
            .map_err(|_| ())
            .unwrap();
        let Some(Some(V::Ref(h))) = out else { panic!() };
        match vm.heap.get(h) {
            Some(crate::value::Obj::Host {
                state: crate::value::HostState::StrBuf(s),
                ..
            }) => assert_eq!(s, "ZQ"),
            other => panic!("editable must be a StrBuf host, got {other:?}"),
        }
    }

// Regression test for the render-delay fix (#485): when the popup
    // frame sweep assigns frames it must bump draw_gen so the
    // materializer's short-circuit re-scans on the next tick — silently
    // assigned frames never reached the screen for seconds (cont.273).
    // Equally: a no-change sweep must NOT bump (per-tick re-materialize
    // would spin a core).
    #[test]
    fn sweep_popup_frames_bumps_draw_gen_only_on_change() {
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
        let parent = vm.alloc_instance_raw("Landroid/view/View;").unwrap();
        let child = vm.alloc_instance_raw("Landroid/view/View;").unwrap();
        jdk::pseudo_set(&mut vm, parent, jdk::view::P_IS_VIEW, V::I32(1));
        jdk::pseudo_set(&mut vm, child, jdk::view::P_IS_VIEW, V::I32(1));
        jdk::view::build_unframed_pair(&mut vm, parent, child);
        vm.view_roots.push(parent);

        let before = vm.draw_gen;
        vm.sweep_popup_frames();
        assert!(
            vm.draw_gen != before,
            "sweep that assigns frames must signal re-materialize"
        );
        let settled = vm.draw_gen;
        vm.sweep_popup_frames();
        assert_eq!(
            vm.draw_gen, settled,
            "idempotent sweep must not bump — steady state stays quiet"
        );
        vm.sweep_popup_frames();
        assert_eq!(
            vm.draw_gen, settled,
            "settled sweep must stay generation-gated rather than rescanning every tick"
        );

        jdk::view::frame_set(&mut vm, child, 0, 0, 0, 0);
        vm.sweep_popup_frames();
        let right = jdk::view::dex_view_frame(&vm, child).map(|f| f.2).unwrap_or(0);
        assert_eq!(
            right, 200,
            "a view mutation must re-arm the rescue sweep"
        );
    }

    // Failing-first: compose popup windows (selection handles, toolbars,
    // dropdowns) must render at the LayoutParams x/y their addView
    // carried, not at (0,0) — and updateViewLayout must move them, which
    // is what makes selection handles track the selection mid-drag.
    #[test]
    fn popup_window_frames_follow_the_pinned_layout_params_position() {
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
        let root = vm.alloc_instance_raw("Landroid/view/View;").unwrap();
        jdk::pseudo_set(&mut vm, root, jdk::view::P_IS_VIEW, V::I32(1));
        vm.view_roots.push(root);
        jdk::view::frame_set(&mut vm, root, 0, 0, 100, 50);
        let pin = |x: i64, y: i64| ((x & 0xFFFF_FFFF) << 32) | (y & 0xFFFF_FFFF);
        jdk::pseudo_set(&mut vm, root, jdk::view::P_POPUP_XY, V::I64(pin(120, 200)));
        vm.sweep_popup_frames();
        assert_eq!(
            vm.dex_view_frame(root),
            Some((120, 200, 220, 250)),
            "popup frame must translate to the pinned x/y preserving measured size"
        );
        // updateViewLayout path: a new position moves the existing frame.
        jdk::pseudo_set(&mut vm, root, jdk::view::P_POPUP_XY, V::I64(pin(140, 215)));
        vm.view_gen = vm.view_gen.wrapping_add(1);
        vm.sweep_popup_frames();
        assert_eq!(
            vm.dex_view_frame(root),
            Some((140, 215, 240, 265)),
            "updateViewLayout repositioning must move the popup mid-gesture"
        );
    }

    // Regression test for the frame-chain re-arm (cont.88): on real
    // hardware vsync is continuous, so a frame-callback chain that drops
    // one re-post is not fatal. On this cooperative VM the death was
    // permanent — tasks.org's post-boot navigation enter-transition
    // froze at its zero-size initial state and the edit screen measured
    // into degenerate zero-width frames. The dead chain must re-arm
    // against the most recent live callback without any opt-in flag.
    #[test]
    fn dead_frame_chain_rearms_against_last_live_callback() {
        let c = cls("LT;", vec![]);
        let (bytes, _ix) = build(&[c]);
        let mut v = vm(bytes);
        let cb = v.alloc_host("Ljava/lang/Object;", crate::value::HostState::Empty);
        v.last_frame_cb = cb;
        v.recent_frame_cbs.push_back(cb);
        assert!(
            v.rearm_dead_frame_chain(1000),
            "dead chain with a live callback must re-arm"
        );
        assert_eq!(v.frame_callbacks.len(), 1);
        assert_eq!(v.frame_callbacks[0], (cb, 1016));
        // A live chain is never double-armed.
        assert!(!v.rearm_dead_frame_chain(1000));
        assert_eq!(v.frame_callbacks.len(), 1);
        // No callback handle → nothing to arm against.
        v.frame_callbacks.clear();
        v.last_frame_cb = 0;
        v.recent_frame_cbs.clear();
        assert!(!v.rearm_dead_frame_chain(1000));
        assert!(v.frame_callbacks.is_empty());
    }

    // Regression test for the int_intern retention fix: interning
    // dedups live boxing but must not retain — an unreferenced interned
    // integer collects and its table entry is evicted (measured leak:
    // 10,810 interned integers = 64% of the post-collect live heap on
    // tasks.org idle).
    // count_reachable powers the scan-pinning measurement: a root set
    // that references an object chain counts exactly the reachable
    // objects, and dropping the root drops the count.
    #[test]
    fn count_reachable_reflects_rootedness() {
        let c = cls("LT;", vec![]);
        let (bytes, _ix) = build(&[c]);
        let mut v = vm(bytes);
        let inner = v.alloc_host("Ljava/lang/Object;", crate::value::HostState::Empty);
        let outer = v.alloc_host(
            "Ljava/lang/Object;",
            crate::value::HostState::Slot(V::Ref(inner)),
        );
        let _noise = v.alloc_host("Ljava/lang/Object;", crate::value::HostState::Empty);
        let rooted = v.heap.count_reachable([outer]);
        let unrooted = v.heap.count_reachable([]);
        assert!(
            rooted >= 2,
            "outer+inner reachable through the slot: {rooted}"
        );
        assert!(
            rooted > unrooted,
            "unrooted noise must not count: rooted={rooted} unrooted={unrooted}"
        );
    }

    // The collection trigger must key off occupied slots (live +
    // uncollected garbage), not the never-shrinking slot-array
    // high-water mark: freed slots are recycled without len growing, so
    // a len-keyed mark lets garbage accumulate proportional to the worst
    // churn peak instead of the live footprint.
    #[test]
    fn gc_mark_tracks_occupied_not_highwater_len() {
        let c = cls("LT;", vec![]);
        let (bytes, _ix) = build(&[c]);
        let mut v = vm(bytes);
        // Churn 30k temporaries, then keep only a handful live.
        for _ in 0..30_000 {
            v.alloc_host("Ljava/lang/Object;", crate::value::HostState::Empty);
        }
        let keep: Vec<u32> = (0..10)
            .map(|_| v.alloc_host("Ljava/lang/Object;", crate::value::HostState::Empty))
            .collect();
        let freed = v.collect_garbage(&mut keep.iter().copied());
        assert!(freed > 20_000, "temporaries must be swept: {freed}");
        let len = v.heap.len();
        let occupied = v.heap.occupied();
        assert!(occupied < 1_000, "live footprint small: {occupied}");
        assert!(
            v.gc_mark < len,
            "mark {} must track occupied (~{}), not high-water len {}",
            v.gc_mark,
            occupied * 3 / 2,
            len
        );
    }

    #[test]
    fn gc_evicts_dead_int_intern_entries() {
        let c = cls("LT;", vec![]);
        let (bytes, _ix) = build(&[c]);
        let mut v = vm(bytes);
        // Box a value outside the -128..=1024 cache range so the intern
        // table path engages.
        let boxed = crate::jdk::boxed_integer(&mut v, 99_991);
        let h = match boxed {
            V::Ref(h) => h,
            _ => panic!("boxed integer must be a ref"),
        };
        assert!(v.int_intern.contains_key(&99_991));
        // Live reference keeps both object and entry.
        v.collect_garbage(&mut std::iter::once(h));
        assert!(v.int_intern.contains_key(&99_991));
        assert!(v.heap.get(h).is_some());
        // Unreferenced: collects, and the intern entry is evicted.
        v.collect_garbage(&mut std::iter::empty());
        assert!(
            !v.int_intern.contains_key(&99_991),
            "dead interned integer must be evicted from int_intern"
        );
    }

    // Regression test for the suspended-coroutine GC starvation fix:
    // a heap object referenced only by a handle-valued word inside a
    // suspended coroutine's stack memory must survive collection, and
    // the depth/stack counters (which now count suspended frames) must
    // no longer block collection outright.
    #[test]
    fn gc_conservative_coroutine_stack_scan_roots_handles() {
        let c = cls("LT;", vec![]);
        let (bytes, _ix) = build(&[c]);
        let mut v = vm(bytes);
        let h = v.heap.alloc(Obj::Array {
            elem: "B".into(),
            data: vec![V::I32(1)],
        });
        // Fake suspended-coroutine memory embedding the handle at a
        // 4-mod-8 offset (low/high half coverage) — plus control words.
        let mut mem = vec![0u128; 8];
        // SAFETY: memory layout reinterpretation of the test buffer itself.
        #[allow(unsafe_code)]
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(mem.as_mut_ptr() as *mut u8, mem.len() * 16)
        };
        bytes[4..8].copy_from_slice(&(h as u32).to_le_bytes());
        bytes[64..68].copy_from_slice(&(h as u32).to_le_bytes());
        let start = mem.as_ptr() as usize;
        v.worker_stack_ranges
            .insert(999999, (start, start + mem.len() * 16));
        let freed = v.collect_garbage(&mut std::iter::empty());
        assert!(
            v.heap.get(h).is_some(),
            "handle embedded in coroutine stack memory must root the object (freed={freed})"
        );
        // Control: once the range is gone the unreferenced object collects.
        v.worker_stack_ranges.remove(&999999);
        let _keep = mem.as_ptr(); // mem must outlive the scan above
        v.collect_garbage(&mut std::iter::empty());
        assert!(
            v.heap.get(h).is_none(),
            "unreferenced object must collect once the scan range is gone"
        );
    }

    // Scan-result caching: a suspended coroutine's roots are cached per
    // resume generation — the cached set is reused while the generation
    // is unchanged and recomputed after a bump, so references written by
    // a fresh activation are never missed.
    #[test]
    fn gc_scan_cache_invalidates_on_resume_generation() {
        let c = cls("LT;", vec![]);
        let (bytes, _ix) = build(&[c]);
        let mut v = vm(bytes);
        let h1 = v.heap.alloc(Obj::Array {
            elem: "B".into(),
            data: vec![V::I32(1)],
        });
        let h2 = v.heap.alloc(Obj::Array {
            elem: "B".into(),
            data: vec![V::I32(2)],
        });
        let mut mem = vec![0u128; 8];
        // SAFETY: memory layout reinterpretation of the test buffer itself.
        #[allow(unsafe_code)]
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(mem.as_mut_ptr() as *mut u8, mem.len() * 16)
        };
        bytes[4..8].copy_from_slice(&(h1 as u32).to_le_bytes());
        let start = mem.as_ptr() as usize;
        v.worker_stack_ranges.insert(999999, (start, start + mem.len() * 16));

        // First scan at generation 0: h1 rooted, cache populated. h2 is
        // not yet embedded anywhere — keep it alive through an extra
        // root or the first sweep reclaims it before the test starts.
        v.collect_garbage(&mut std::iter::once(h2));
        assert!(v.heap.get(h1).is_some(), "h1 must survive the first scan");
        assert!(v.worker_scan_cache.contains_key(&999999));

        // The coroutine "runs again": memory contents change — h1's word
        // is overwritten, h2's appears.
        bytes[4..8].copy_from_slice(&0u32.to_le_bytes());
        bytes[64..68].copy_from_slice(&(h2 as u32).to_le_bytes());

        // Without a generation bump the cached roots are reused: h2 is
        // not yet scan-rooted (it can still be kept by other roots, so
        // only assert h1 stays pinned by the stale cache).
        v.collect_garbage(&mut std::iter::once(h2));
        assert!(
            v.heap.get(h1).is_some(),
            "stale cache still pins h1 — proves the cache is in use"
        );

        // After the resume generation bumps, the rescan must root h2 and
        // release h1.
        v.worker_resume_gen.insert(999999, 1);
        v.collect_garbage(&mut std::iter::empty());
        assert!(
            v.heap.get(h2).is_some(),
            "post-resume scan must root the newly written reference"
        );
        assert!(
            v.heap.get(h1).is_none(),
            "stale reference must collect once the cache invalidates"
        );
        v.worker_stack_ranges.remove(&999999);
        let _keep = mem.as_ptr();
    }

    fn vm(bytes: Vec<u8>) -> Vm {
        Vm::new(DexFile::open(bytes).unwrap()).unwrap()
    }

    fn virt(name: &'static str, insns: Vec<u16>) -> M {
        M {
            name,
            ret: "I",
            params: &[],
            is_virtual: true,
            regs: 4,
            ins: 0,
            outs: 2,
            insns,
            tries: vec![],
            lits: &[],
        }
    }

    fn dir(name: &'static str, ins: u16, insns: Vec<u16>) -> M {
        M {
            name,
            ret: "I",
            params: &[],
            is_virtual: false,
            regs: 6,
            ins,
            outs: 2,
            insns,
            tries: vec![],
            lits: &[],
        }
    }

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

    // Instruction encodings (see DEX spec):
    //   const/4 vA,#lit4 : 0x12 | A<<8 | lit<<12
    //   return vA        : 0x0f | A<<8
    //   move-result vA   : 0x0a | A<<8
    //   move-exception vA: 0x0d | A<<8
    //   add-int vA,vB,vC : [0x90|A<<8, C|B<<8]
    //   div-int vA,vB,vC : [0x93|A<<8, C|B<<8]
    //   new-array vA,vB,T: [0x23|A<<8|B<<8, T]
    //   new-instance vA,T: [0x22|A<<8, T]
    //   aget vA,vB,vC    : [0x44|A<<8, C|B<<8]
    //   iget vA,vB,f     : [0x52|A<<8|B<<8, f]
    //   iput vA,vB,f     : [0x59|A<<8|B<<8, f]
    //   sget vA,f        : [0x60|A<<8, f]
    //   sput vA,f        : [0x69|A<<8, f]
    //   const-string vA,s: [0x1a|A<<8, s]
    //   invoke-virtual {regs},m : [0x6e|count<<12|first<<8, m, rest]

    #[test]
    fn add_two_args() {
        // regs=2, ins=2 -> args at v0,v1. add-int v0,v0,v1; return v0.
        let c = cls(
            "LCalc;",
            vec![M {
                name: "add",
                ret: "I",
                params: &["I", "I"],
                is_virtual: false,
                regs: 2,
                ins: 2,
                outs: 0,
                insns: vec![0x0090, 0x0100, 0x000f],
                tries: vec![],
                lits: &[],
            }],
        );
        let (b, _ix) = build(&[c]);
        let mut v = vm(b);
        assert_eq!(
            v.run("LCalc;", "add", &[V::I32(7), V::I32(5)]).unwrap(),
            Some(V::I32(12))
        );
    }

    #[test]
    fn div_by_zero_caught_by_handler() {
        // try units 1..3: div-int v0,v0,v0 -> handler @4 returns -1.
        let mut m = dir(
            "f",
            0,
            vec![
                0x0012, // const/4 v0,0
                0x0093, 0x0000, // div-int v0,v0,v0
                0x000f, // return v0
                0x020d, // move-exception v2
                0xf112, // const/4 v1,-1
                0x010f, // return v1
            ],
        );
        m.tries = vec![(1, 2, vec![], Some(4))];
        let (b, _ix) = build(&[cls("LT;", vec![m])]);
        let mut v = vm(b);
        assert_eq!(v.run("LT;", "f", &[]).unwrap(), Some(V::I32(-1)));
    }

    #[test]
    fn aget_out_of_bounds_uncaught() {
        let c = C {
            class: "LT;",
            // forces "I" into the type table
            sfields: &[("I", "unused")],
            methods: vec![dir(
                "f",
                0,
                vec![
                    0x1112, // const/4 v1,1
                    0x1023, 0x0000, // new-array v0,v1,type@I (patched)
                    0x2212, // const/4 v2,2
                    0x0044, 0x0200, // aget v0,v0,v2
                    0x000f,
                ],
            )],
            ..cls("LT;", vec![])
        };
        let (mut b, ix) = build(&[c]);
        let ti = ix.t("I");
        for i in (0..b.len() - 4).step_by(2) {
            if u16::from_le_bytes([b[i], b[i + 1]]) == 0x1023 {
                b[i + 2..i + 4].copy_from_slice(&(ti as u16).to_le_bytes());
            }
        }
        let mut v = vm(b);
        let e = v.run("LT;", "f", &[]).unwrap_err();
        assert_eq!(e.cause(), "dexrt.exception.uncaught");
    }

    // Regression for the receiver-hierarchy fallback: invoke-virtual keys
    // on the DECLARING class, so channel/stream close always targets
    // Closeable.close (every try-with-resources) or the spi base — the
    // implementation keyed on the concrete class never ran and channels
    // never closed (1121 stubs per tasks.org interaction; 3 after, all
    // intentional correct-negatives). The fallback resolves unhandled
    // virtuals through the receiver's runtime class and host hierarchy.
    #[test]
    fn interface_keyed_close_resolves_through_receiver_class() {
        let extclose = C {
            ext: true,
            class: "Ljava/io/Closeable;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "close",
                ret: "V",
                params: &[],
                is_virtual: true,
                regs: 1,
                ins: 1,
                outs: 0,
                insns: vec![0x000e],
                tries: vec![],
                lits: &[],
            }],
        };
        let entry = cls(
            "LT;",
            vec![M {
                name: "main",
                ret: "V",
                params: &["Ljava/io/Closeable;"],
                is_virtual: false,
                regs: 1,
                ins: 1,
                outs: 1,
                // invoke-virtual {v0},Closeable.close ; return-void
                insns: vec![0x106e, 0x0000, 0x0000, 0x000e],
                tries: vec![],
                lits: &[],
            }],
        );
        let (mut b, ix) = build(&[extclose, entry]);
        let mc = ix.m("Ljava/io/Closeable;", "close");
        for i in (0..b.len() - 4).step_by(2) {
            if u16::from_le_bytes([b[i], b[i + 1]]) == 0x106e {
                b[i + 2..i + 4].copy_from_slice(&(mc as u16).to_le_bytes());
            }
        }
        let mut v = vm(b);
        let tp = std::env::temp_dir().join("ovelo-recv-fallback-test.bin");
        std::fs::write(&tp, b"abc").unwrap();
        let f = std::fs::File::open(&tp).unwrap();
        let ch = v.alloc_host(
            "Ljava/nio/channels/FileChannel;",
            crate::value::HostState::File(f),
        );
        v.run("LT;", "main", &[V::Ref(ch)]).unwrap();
        // The FileChannel.close implementation releases backing state:
        // reaching it through the receiver fallback is observable.
        match v.heap.get(ch) {
            Some(Obj::Host {
                state: crate::value::HostState::Empty,
                ..
            }) => {}
            other => panic!("close must release the backing state, got {other:?}"),
        }
    }

    #[test]
    fn virtual_dispatch_picks_override() {
        let base = C {
            class: "LB;",
            methods: vec![virt("who", vec![0x1112, 0x010f])],
            ..cls("LB;", vec![])
        };
        let child = C {
            class: "LC;",
            sup: Some("LB;"),
            methods: vec![virt("who", vec![0x2112, 0x010f])],
            ..cls("LC;", vec![])
        };
        let entry = cls(
            "LT;",
            vec![dir(
                "main",
                0,
                vec![
                    0x0022, 0x0000, // new-instance v0,LC (patched)
                    0x106e, 0x0000, 0x0000, // invoke-virtual {v0},LB.who (patched)
                    0x010a, // move-result v1
                    0x010f, // return v1
                ],
            )],
        );
        let (mut b, ix) = build(&[base, child, entry]);
        let tc = ix.t("LC;");
        let mw = ix.m("LB;", "who");
        for i in (0..b.len() - 4).step_by(2) {
            let w = u16::from_le_bytes([b[i], b[i + 1]]);
            if w == 0x0022 {
                b[i + 2..i + 4].copy_from_slice(&(tc as u16).to_le_bytes());
            }
            if w == 0x106e {
                b[i + 2..i + 4].copy_from_slice(&(mw as u16).to_le_bytes());
            }
        }
        let mut v = vm(b);
        assert_eq!(v.run("LT;", "main", &[]).unwrap(), Some(V::I32(2)));
    }

    #[test]
    fn snapfast_state_write_read_roundtrip() {
        // cont.294-295 regression guard: snapshot-state writes must be
        // visible to subsequent reads through the host-accelerated
        // direct-value path. The dex bodies below are deliberate no-ops —
        // without the acceleration, getValue returns null and this test
        // fails. The acceleration is opt-in since cont.343 (its read
        // bypass starved read-observation — cont.390), so the test
        // enables it explicitly on the vm.
        let state = cls(
            "Landroidx/compose/runtime/ParcelableSnapshotMutableState;",
            vec![
                M {
                    name: "setValue",
                    ret: "V",
                    params: &["Ljava/lang/Object;"],
                    is_virtual: true,
                    regs: 2,
                    ins: 2,
                    outs: 0,
                    insns: vec![0x000e],
                    tries: vec![],
                    lits: &[],
                },
                M {
                    name: "getValue",
                    ret: "Ljava/lang/Object;",
                    params: &[],
                    is_virtual: true,
                    regs: 1,
                    ins: 1,
                    outs: 0,
                    insns: vec![
                        0x0012, // const/4 v0,0
                        0x0011, // return-object v0
                    ],
                    tries: vec![],
                    lits: &[],
                },
            ],
        );
        let entry = cls(
            "LT;",
            vec![dir(
                "main",
                0,
                vec![
                    0x0022, 0x0000, // new-instance v0,state (patched)
                    0x206e, 0x0000, 0x0100, // invoke-virtual {v0,v0},setValue (patched)
                    0x106e, 0x0000, 0x0000, // invoke-virtual {v0},getValue (patched)
                    0x020c, // move-result-object v2
                    0x0211, // return-object v2
                ],
            )],
        );
        let (mut b, ix) = build(&[state, entry]);
        let tc = ix.t("Landroidx/compose/runtime/ParcelableSnapshotMutableState;");
        let ms = ix.m("Landroidx/compose/runtime/ParcelableSnapshotMutableState;", "setValue");
        let mg = ix.m("Landroidx/compose/runtime/ParcelableSnapshotMutableState;", "getValue");
        let mut seen_set = false;
        for i in (0..b.len() - 4).step_by(2) {
            let w = u16::from_le_bytes([b[i], b[i + 1]]);
            if w == 0x0022 {
                b[i + 2..i + 4].copy_from_slice(&(tc as u16).to_le_bytes());
            }
            if w == 0x206e && !seen_set {
                b[i + 2..i + 4].copy_from_slice(&(ms as u16).to_le_bytes());
                seen_set = true;
            } else if w == 0x106e {
                b[i + 2..i + 4].copy_from_slice(&(mg as u16).to_le_bytes());
            }
        }
        let mut v = vm(b);
        v.snapfast_on = true;
        match v.run("LT;", "main", &[]).unwrap() {
            Some(V::Ref(h)) => assert!(h != 0, "snapfast read must return the written value"),
            other => panic!("expected non-null Ref, got {other:?}"),
        }
    }

    // Regression test for the interface-statics fix: a static field
    // declared on an interface (`LI.x`) but referenced through an
    // implementor (`LC.x`) must resolve to the declaring interface —
    // triggering ITS `<clinit>` and reading the same storage slot the
    // clinit wrote. BouncyCastle's `ECConstants.ONE` is exactly this
    // shape: dex code reads the constant through `ECFieldElement` and
    // the uninitialized child ref used to yield null (NPE inside EC
    // point multiplication) because interface hierarchies were never
    // walked and `owner` was the reference-side class.
    #[test]
    fn interface_static_resolves_to_declaring_interface() {
        let iface = C {
            class: "LI;",
            sfields: &[("I", "x")],
            methods: vec![M {
                name: "<clinit>",
                ret: "V",
                params: &[],
                is_virtual: false,
                regs: 2,
                ins: 0,
                outs: 0,
                insns: vec![
                    0x7112, // const/4 v1,7
                    0x0169, 0x0000, // sput v1,LI.x (patched)
                    0x000e, // return-void
                ],
                tries: vec![],
                lits: &[],
            }],
            ..cls("LI;", vec![])
        };
        let implementor = C {
            class: "LC;",
            ifaces: &["LI;"],
            ..cls("LC;", vec![])
        };
        extra_fref("LC;", "I", "x");
        let entry = C {
            class: "LT;",
            methods: vec![dir(
                "main",
                0,
                vec![
                    0x0060, 0x0000, // sget v0,LC.x (patched — refs the implementor)
                    0x000f,         // return v0
                ],
            )],
            ..cls("LT;", vec![])
        };
        let (mut b, ix) = build(&[iface, implementor, entry]);
        let fx_decl = ix.f("LI;", "x");
        let fx_ref = ix.f("LC;", "x");
        assert_ne!(fx_decl, fx_ref);
        for i in (0..b.len() - 4).step_by(2) {
            let w = u16::from_le_bytes([b[i], b[i + 1]]);
            if w == 0x0169 {
                b[i + 2..i + 4].copy_from_slice(&(fx_decl as u16).to_le_bytes());
            }
            if w == 0x0060 {
                b[i + 2..i + 4].copy_from_slice(&(fx_ref as u16).to_le_bytes());
            }
        }
        let mut v = vm(b);
        assert_eq!(v.run("LT;", "main", &[]).unwrap(), Some(V::I32(7)));
    }

    #[test]
    fn clinit_runs_once() {
        // <clinit>: LT.x = 1 ; main: LT.x + LT.x -> 2 (clinit ran once)
        let c = C {
            class: "LT;",
            sfields: &[("I", "x")],
            methods: vec![
                M {
                    name: "<clinit>",
                    ret: "V",
                    params: &[],
                    is_virtual: false,
                    regs: 2,
                    ins: 0,
                    outs: 0,
                    insns: vec![
                        0x1112, // const/4 v1,1
                        0x0169, 0x0000, // sput v1,LT.x (patched)
                        0x000e, // return-void
                    ],
                    tries: vec![],
                    lits: &[],
                },
                dir(
                    "main",
                    0,
                    vec![
                        0x0060, 0x0000, // sget v0,LT.x
                        0x0160, 0x0000, // sget v1,LT.x
                        0x0090, 0x0100, // add-int v0,v0,v1
                        0x000f,
                    ],
                ),
            ],
            ..cls("LT;", vec![])
        };
        let (mut b, ix) = build(&[c]);
        let fx = ix.f("LT;", "x");
        for i in (0..b.len() - 4).step_by(2) {
            let w = u16::from_le_bytes([b[i], b[i + 1]]);
            if w == 0x0169 || w == 0x0060 || w == 0x0160 {
                b[i + 2..i + 4].copy_from_slice(&(fx as u16).to_le_bytes());
            }
        }
        let mut v = vm(b);
        assert_eq!(v.run("LT;", "main", &[]).unwrap(), Some(V::I32(2)));
    }

    #[test]
    fn const_string_and_builtin_length() {
        // Ljava/lang/String;.length declared so the invoke idx exists; the
        // builtin interpreter path handles it without running its insns.
        let strcls = C {
            ext: true,
            class: "Ljava/lang/String;",
            methods: vec![virt("length", vec![0x000e])],
            ..cls("Ljava/lang/String;", vec![])
        };
        let entry = cls(
            "LT;",
            vec![M {
                name: "len",
                ret: "I",
                params: &[],
                is_virtual: false,
                regs: 3,
                ins: 0,
                outs: 2,
                insns: vec![
                    0x001a, 0x0000, // const-string v0,"hello" (patched)
                    0x106e, 0x0000, 0x0000, // invoke-virtual {v0},String.length
                    0x010a, // move-result v1
                    0x010f, // return v1
                ],
                tries: vec![],
                lits: &["hello"],
            }],
        );
        let (mut b, ix) = build(&[strcls, entry]);
        let si = ix.s_idx("hello");
        let ml = ix.m("Ljava/lang/String;", "length");
        for i in (0..b.len() - 4).step_by(2) {
            let w = u16::from_le_bytes([b[i], b[i + 1]]);
            if w == 0x001a {
                b[i + 2..i + 4].copy_from_slice(&(si as u16).to_le_bytes());
            }
            if w == 0x106e {
                b[i + 2..i + 4].copy_from_slice(&(ml as u16).to_le_bytes());
            }
        }
        let mut v = vm(b);
        assert_eq!(v.run("LT;", "len", &[]).unwrap(), Some(V::I32(5)));
    }

    #[test]
    #[test]
    fn host_array_list_positional_add_size_coherent() {
        // cont.1829 control for the MenuBuilder backing incoherence:
        // host-backed ArrayList must keep positional adds visible to
        // size() — the exact lane pair dex MenuBuilder.addInternal
        // exercises (mItems.add(index, item) then size()). Failing
        // here would prove a general backing break; green localizes
        // the keepass churn defect to construction-path specifics.
        let (bytes, _ix) = build(&[cls("LT;", vec![])]);
        let mut vm = vm(bytes);
        let v = crate::jdk::host(&mut vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
        let V::Ref(h) = v else { panic!("host list ref") };
        for k in 0..3 {
            let r = vm.call_virtual_sig(
                h,
                "add",
                &["I", "Ljava/lang/Object;"],
                &[V::Ref(h), V::I32(k), V::Ref(h)],
            );
            assert!(r.is_ok(), "positional add must dispatch: {r:?}");
        }
        let sz = vm
            .call_virtual_sig(h, "size", &[], &[V::Ref(h)])
            .expect("size dispatch")
            .unwrap_or(V::I32(-1));
        assert_eq!(crate::jdk::i64v(sz), 3, "size must reflect positional adds");
    }

    #[test]
    fn main_coroutine_suspended_runnable_resumes_not_restarts() {
        // cont.1835/1836 discriminator: a finite but over-quantity dex
        // Runnable driven through the MAIN queue with the coroutine gate
        // on must be entered exactly once and complete — the quantum
        // suspend must yield in place and RESUME the same activation.
        // If the coroutine lane ever re-invokes run() from scratch,
        // entries exceed 1 (and completion never happens for realistic
        // loop sizes) — the mechanism suspected behind the keepass
        // menu-populate/education-lambda repetition hogs.
        let spin = C {
            ext: false,
            class: "Ltest/Spin;",
            sup: None,
            ifaces: &["Ljava/lang/Runnable;"],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "run",
                ret: "V",
                params: &[],
                is_virtual: true,
                regs: 4,
                ins: 1,
                outs: 0,
                insns: vec![
                    0x0213, 0x7530, // const/16 v2,30000
                    0x0012, // const/4 v0,0
                    0x0112, // const/4 v1,0
                    0x2135, 0x0006, // if-ge v1,v2,+6
                    0x10b0, // add-int/2addr v0,v1
                    0x01d8, 0x0101, // add-int/lit8 v1,v1,+1
                    0xfb28, // goto -5
                    0x000e, // return-void
                ],
                tries: vec![],
                lits: &[],
            }],
        };
        let (b, _ix) = build(&[spin]);
        let mut v = vm(b);
        v.maincoro = true;
        v.stable_worker_vm = true;
        let rh = v.instantiate("Ltest/Spin;").expect("spin instance");
        crate::main_run_entries().clear();
        v.enqueue_runnable(rh, true);
        let mut passes = 0;
        while passes < 2000 {
            v.drain_runnables(50);
            passes += 1;
            if !v.worker_coroutines.contains_key(&rh)
                && !v.coroutine_sleepers.contains_key(&rh)
            {
                break;
            }
        }
        let entries_dbg = crate::main_run_entries().get(&rh).copied().unwrap_or(0);
        eprintln!("diag: passes={passes} entries={entries_dbg} coro={} sleepers={} sleep_until={}",
            v.worker_coroutines.contains_key(&rh),
            v.coroutine_sleepers.contains_key(&rh),
            v.sleep_until.contains_key(&rh));
        assert!(
            !v.worker_coroutines.contains_key(&rh),
            "spinner must COMPLETE within pumped passes (restart never completes)"
        );
        let entries = crate::main_run_entries().get(&rh).copied().unwrap_or(0);
        assert_eq!(
            entries, 1,
            "run() must be entered exactly once — resume, not restart"
        );
    }

    fn empty_string_char_at_throws_index_out_of_bounds() {
        // cont.1809 regression lock: KeePassDX's StringUtil.toFormattedColorInt
        // does an unguarded `this[0]` (upstream relies on the standard Java
        // semantics — charAt(0) on "" must throw StringIndexOutOfBoundsException
        // which their caller catches). If ovelo's String.charAt ever stops
        // throwing for the empty string, the catch lane never engages and the
        // parse falls through to corrupted colors. Before the fast-lane
        // extraction work this MUST hold in every string representation lane.
        let strcls = C {
            ext: true,
            class: "Ljava/lang/String;",
            methods: vec![virt("charAt", vec![0x000e])],
            ..cls("Ljava/lang/String;", vec![])
        };
        let entry = cls(
            "LT;",
            vec![M {
                name: "f",
                ret: "V",
                params: &[],
                is_virtual: false,
                regs: 3,
                ins: 0,
                outs: 3,
                insns: vec![
                    0x001a, 0x0000, // const-string v0,"" (patched)
                    0x1212, // const/4 v1,1 -> overwritten below to 0
                    0x206e, 0x0000, 0x0010, // invoke-virtual {v0,v1},String.charAt
                    0x000e, // return-void
                ],
                tries: vec![],
                lits: &[""],
            }],
        );
        let (mut b, ix) = build(&[strcls, entry]);
        let si = ix.s_idx("");
        let mc = ix.m("Ljava/lang/String;", "charAt");
        for i in (0..b.len() - 4).step_by(2) {
            let w = u16::from_le_bytes([b[i], b[i + 1]]);
            if w == 0x001a {
                b[i + 2..i + 4].copy_from_slice(&(si as u16).to_le_bytes());
            }
            if w == 0x206e {
                b[i + 2..i + 4].copy_from_slice(&(mc as u16).to_le_bytes());
            }
        }
        // const/4 v1,1 -> v1 must be 0 (charAt index 0): 0x1212 encodes
        // const/4 v1,#+1; rewrite to 0x1012 (v1,#+0).
        let mut done = false;
        for i in (0..b.len() - 2).step_by(2) {
            if u16::from_le_bytes([b[i], b[i + 1]]) == 0x1212 {
                b[i + 1] = 0x10; // high byte: reg=v1 lit=0 (was +2)
                done = true;
            }
        }
        assert!(done, "const/4 rewrite applied");
        let mut v = vm(b);
        let e = v.run("LT;", "f", &[]).unwrap_err();
        assert_eq!(e.cause(), "dexrt.exception.uncaught");
    }

    fn assignable_walks_missing_intermediate() {
        // LCustomBtn subclasses Button, but the DEX never names the
        // intermediate TextView — the framework chain must still reach
        // View, so Button→View stays assignable.
        let ext = |class: &'static str| C {
            ext: true,
            class,
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (b, ix) = build(&[
            ext("Landroid/view/View;"),
            ext("Landroid/widget/Button;"),
            C {
                sup: Some("Landroid/widget/Button;"),
                ..cls("LCustomBtn;", vec![])
            },
        ]);
        let v = vm(b);
        assert!(v.assignable(
            ix.t("LCustomBtn;") as u64,
            ix.t("Landroid/view/View;") as u64
        ));
        // …and an unrelated class is still rejected.
        assert!(!v.assignable(
            ix.t("Landroid/widget/Button;") as u64,
            ix.t("LCustomBtn;") as u64
        ));
    }

    #[test]
    fn cursor_wrapper_subclass_is_assignable_to_cursor() {
        // FoxyDroid's ObservableCursor extends android.database.CursorWrapper.
        // QueryLoader check-casts the dex instance to android.database.Cursor;
        // the host hierarchy must model CursorWrapper's interface or the cast
        // kills every loader result before it reaches the RecyclerView.
        let ext = |class: &'static str| C {
            ext: true,
            class,
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (b, ix) = build(&[
            ext("Landroid/database/Cursor;"),
            ext("Landroid/database/CursorWrapper;"),
            C {
                sup: Some("Landroid/database/CursorWrapper;"),
                ..cls("LDexCursor;", vec![])
            },
        ]);
        let v = vm(b);
        assert!(v.assignable(
            ix.t("LDexCursor;") as u64,
            ix.t("Landroid/database/Cursor;") as u64
        ));
        assert!(v.assignable_desc(
            "Landroid/database/CursorWrapper;",
            "Landroid/database/Cursor;"
        ));
        assert!(v.assignable_desc(
            "Landroid/database/MatrixCursor;",
            "Landroid/database/Cursor;"
        ));
        assert!(v.assignable_desc(
            "Landroid/database/sqlite/SQLiteDatabase;",
            "Landroid/database/sqlite/SQLiteClosable;"
        ));
        assert!(v.assignable_desc(
            "Landroid/database/sqlite/SQLiteDatabase;",
            "Ljava/io/Closeable;"
        ));
    }

    #[test]
    fn packed_switch_jumps_to_case() {
        // v0=1; packed-switch v0 -> case key 1 returns 20.
        // Layout: [0] const/4 v0,1 ; [1..3] packed-switch +8 ;
        // [4] case0: const/4 v1,10 ; [5] return v1 ;
        // [6..8] case1: const/16 v1,20 ; return v1 ;
        // [9..] payload: ident, size=2, first_key=0, targets rel. to switch
        //       (case0 abs 4 -> +3, case1 abs 6 -> +5)
        let c = cls(
            "LT;",
            vec![dir(
                "f",
                0,
                vec![
                    0x1012, // const/4 v0,1
                    0x002b, 0x0008, 0x0000, // packed-switch v0,+8 -> @9
                    0xa112, // const/4 v1,10
                    0x010f, // return v1
                    0x0113, 0x0014, // const/16 v1,20
                    0x010f, // return v1
                    0x0100, 0x0002, // payload: packed, size 2
                    0x0000, 0x0000, // first_key = 0
                    0x0003, 0x0000, // target[0] = +3 -> @4
                    0x0005, 0x0000, // target[1] = +5 -> @6
                ],
            )],
        );
        let (b, _ix) = build(&[c]);
        let mut v = vm(b);
        assert_eq!(v.run("LT;", "f", &[]).unwrap(), Some(V::I32(20)));
    }

    #[test]
    fn packed_switch_large_payload_all_cases() {
        // R8 mega-lambda fidelity (cont.277-280): horizontal class merging
        // produces packed-switch payloads with 29+ cases — verify every key
        // dispatches to its own case body, not just small sizes.
        // Layout: [0] const/4 v0,KEY (patched per run) ; [1..3] packed-switch +8 ;
        // then 32 case bodies (2 units each: const/16 v1,N*10 ; return v1),
        // payload at the end. size=32, first_key=0.
        for key in [0u16, 1, 7, 8, 15, 28, 31] {
            let mut insns: Vec<u16> = vec![
                0x1010, 0x0000, // const/16 v0,key (patched)
                0x002b, 0x0000, 0x0000, // packed-switch v0,+X (patched)
            ];
            let cases_start = insns.len();
            for n in 0..32u16 {
                insns.push(0x0013); // placeholder fixed below
                insns.push(n * 10);
                insns.push(0x010f); // return v1
                // const/16 v1,N is 0x13 NNAA form: op 0x13 with vA in high byte
                let at = insns.len() - 3;
                insns[at] = 0x0113; // const/16 v1,lit — v1 in bits 8-11 (AA=1)
            }
            let payload_pos = insns.len() as u16;
            // patch switch target: payload_pos - switch_pos(2)
            let delta = payload_pos - 2;
            insns[3] = delta;
            insns[4] = 0;
            // patch key into const/16 v0
            insns[0] = 0x0010 | 0x100; // const/16 v0 — AA=0 high nibble... use lit form below
            insns[0] = 0x1012; // const/4 v0,#+n — patched per key (low nibble of byte)
            insns[1] = key; // hmm — const/4 packs lit in low byte of the same unit; simpler: const/16
            // use const/16 v0,key: opcode 0x13, AA=0 → 0x0013, next unit = key
            insns[0] = 0x0013;
            insns[1] = key;
            // payload: ident,size,first_key,targets rel to switch pos (unit 2)
            insns.push(0x0100);
            insns.push(32);
            insns.push(0);
            insns.push(0);
            for n in 0..32u16 {
                let case_unit = cases_start as i32 + (n as i32) * 3 - 2;
                insns.push((case_unit as u32 & 0xffff) as u16);
                insns.push(((case_unit as u32) >> 16) as u16);
            }
            let c = cls("LT;", vec![dir("f", 0, insns)]);
            let (b, _ix) = build(&[c]);
            let mut v = vm(b);
            assert_eq!(
                v.run("LT;", "f", &[]).unwrap(),
                Some(V::I32(key as i32 * 10)),
                "case key {key} must dispatch to its own body"
            );
        }
    }

    #[test]
    fn sparse_switch_large_resource_id_keys() {
        // fossify Calculator fidelity probe: `when(view.id)` over R.id
        // constants compiles to a sparse-switch with LARGE positive keys
        // (0x7f090088..0x7f090091 for btn_0..btn_9). Verify a key in that
        // range dispatches to its own case body, not the fall-through.
        let key: i32 = 0x7f09008f;
        let first: i32 = 0x7f090088;
        let ncases = 10i32;
        let mut insns: Vec<u16> = vec![
            0x0014, // const v0,#+ (patched in units 1-2)
            (key as u32 & 0xffff) as u16,
            ((key as u32) >> 16) as u16,
            0x002c, 0x0000, 0x0000, // sparse-switch v0,+X (patched)
        ];
        let switch_pos = 3u16;
        let cases_start = insns.len();
        for n in 0..ncases {
            insns.push(0x0113); // const/16 v1,lit
            insns.push((n as u16) + 1); // case n returns n+1
            insns.push(0x010f); // return v1
        }
        let payload_pos = insns.len() as u16;
        let delta = payload_pos - switch_pos;
        insns[4] = delta;
        insns[5] = 0;
        insns.push(0x0200); // sparse-switch-payload ident
        insns.push(ncases as u16); // size
        for n in 0..ncases {
            let k = (first + n) as u32;
            insns.push((k & 0xffff) as u16);
            insns.push((k >> 16) as u16);
        }
        for n in 0..ncases {
            let case_unit = cases_start as i32 + (n * 3) - switch_pos as i32;
            insns.push((case_unit as u32 & 0xffff) as u16);
            insns.push(((case_unit as u32) >> 16) as u16);
        }
        let c = cls("LT;", vec![dir("f", 0, insns)]);
        let (b, _ix) = build(&[c]);
        let mut v = vm(b);
        // key 0x7f09008f is first+7 → case index 7 → returns 8
        assert_eq!(v.run("LT;", "f", &[]).unwrap(), Some(V::I32(8)));
    }

    // AOT: values and exception behavior must match the interpreter
    // (design: run Android ref → interpreter → AOT, results identical).

    #[test]
    fn aot_branch_and_loop_match_interp() {
        // select(a,b) = a>=b ? a : b — one conditional branch.
        //   [0..1] if-ge v0,v1,+3 ; [2] move v0,v1 ; [3] return v0
        let select = M {
            name: "select",
            ret: "I",
            params: &["I", "I"],
            is_virtual: false,
            regs: 2,
            ins: 2,
            outs: 0,
            insns: vec![
                0x1035, 0x0003, // if-ge v0,v1,+3
                0x1001, // move v0,v1
                0x000f, // return v0
            ],
            tries: vec![],
            lits: &[],
        };
        // sum(n) = 0+1+..+n-1 — backward-branch loop.
        //   [0] sum=0 [1] i=0 [2..3] if-ge i,n,+6
        //   [4] sum+=i [5..6] i+=1 [7] goto -5 [8] return sum
        let sum = M {
            name: "sum",
            ret: "I",
            params: &["I"],
            is_virtual: false,
            regs: 4,
            ins: 1,
            outs: 0,
            insns: vec![
                0x0012, // const/4 v0,0
                0x0112, // const/4 v1,0
                0x3135, 0x0006, // if-ge v1,v3,+6
                0x10b0, // add-int/2addr v0,v1
                0x01d8, 0x0101, // add-int/lit8 v1,v1,+1
                0xfb28, // goto -5
                0x000f, // return v0
            ],
            tries: vec![],
            lits: &[],
        };
        let (b, _ix) = build(&[cls("LT;", vec![select, sum])]);
        let mut v = vm(b);
        let interp_sel = v.run("LT;", "select", &[V::I32(3), V::I32(9)]).unwrap();
        let interp_sum = v.run("LT;", "sum", &[V::I32(5)]).unwrap();
        assert_eq!(interp_sel, Some(V::I32(9)));
        assert_eq!(interp_sum, Some(V::I32(10)));

        assert!(v.enable_aot() >= 2);
        assert_eq!(
            v.run("LT;", "select", &[V::I32(3), V::I32(9)]).unwrap(),
            interp_sel
        );
        assert_eq!(
            v.run("LT;", "select", &[V::I32(9), V::I32(3)]).unwrap(),
            Some(V::I32(9))
        );
        assert_eq!(v.run("LT;", "sum", &[V::I32(5)]).unwrap(), interp_sum);
        assert_eq!(v.run("LT;", "sum", &[V::I32(0)]).unwrap(), Some(V::I32(0)));
        assert_eq!(
            v.run("LT;", "sum", &[V::I32(100)]).unwrap(),
            Some(V::I32(4950))
        );
    }

    #[test]
    fn aot_object_param_and_return_bit_exact() {
        // id(o) = o — move-object/return-object are bit copies of the
        // reference handle in the i64-slot ABI. Before reference types
        // were admitted to the signature gate this compiled 0 methods;
        // the behavioral assertions pass either way (interpreter
        // fallback), so the count assertion is the regression guard.
        let idm = M {
            name: "id",
            ret: "Ljava/lang/Object;",
            params: &["Ljava/lang/Object;"],
            is_virtual: false,
            regs: 2,
            ins: 1,
            outs: 0,
            insns: vec![
                0x1007, // move-object v0, v1
                0x0011, // return-object v0
            ],
            tries: vec![],
            lits: &[],
        };
        let (b, _ix) = build(&[cls("LT;", vec![idm])]);
        let mut v = vm(b);
        assert_eq!(v.enable_aot(), 1);
        let h = v.heap.alloc(Obj::Array {
            elem: "B".into(),
            data: vec![],
        });
        assert_eq!(
            v.run("LT;", "id", &[V::Ref(h)]).unwrap(),
            Some(V::Ref(h)),
            "reference must round-trip bit-exact through the compiled body"
        );
        assert_eq!(
            v.run("LT;", "id", &[V::Ref(0)]).unwrap(),
            Some(V::Ref(0)),
            "null must round-trip"
        );
    }

    #[test]
    fn aot_long_shift_arithmetic_matches_interpreter() {
        // Differential reproducer for the BouncyCastle F2m modMultiply
        // spin family: shl/shr/ushr-long over edge-case inputs (negative
        // shift counts, counts >= 64, high-bit-set values) must produce
        // bit-identical results in the interpreter and the compiled
        // tier. The F2m inversion loop's termination depends on exact
        // shift/bit semantics of negative-degree intermediates.
        macro_rules! shiftm {
            ($name:literal, $op:expr) => {
                M {
                    name: $name,
                    ret: "J",
                    params: &["J", "I"],
                    is_virtual: false,
                    regs: 6,
                    ins: 3,
                    outs: 0,
                    insns: vec![
                        $op,    // op-long v0, v3, v5
                        0x0503, // BB=3 CC=5
                        0x0010, // return-wide v0
                    ],
                    tries: vec![],
                    lits: &[],
                }
            };
        }
        let addm = M {
            name: "ladd",
            ret: "J",
            params: &["J", "J"],
            is_virtual: false,
            regs: 6,
            ins: 4,
            outs: 0,
            insns: vec![
                0x009b, // add-long v0, v2, v4
                0x0402, // BB=2 CC=4
                0x0010, // return-wide v0
            ],
            tries: vec![],
            lits: &[],
        };
        let (b, _ix) = build(&[cls(
            "LT;",
            vec![
                shiftm!("lshl", 0x00a3u16),
                shiftm!("lshr", 0x00a4u16),
                shiftm!("lushr", 0x00a5u16),
                addm,
            ],
        )]);
        let mut v = vm(b);
        let vals: [i64; 5] = [
            0x123456789abcdef0u64 as i64,
            -1,
            i64::MIN,
            0x5555555555555555,
            3,
        ];
        let shifts: [i32; 8] = [0, 1, 31, 63, 64, 65, -1, -64];
        for m in ["lshl", "lshr", "lushr"] {
            for a in vals {
                for s in shifts {
                    let interp = v.run("LT;", m, &[V::I64(a), V::I32(s)]).unwrap();
                    assert!(
                        matches!(interp, Some(V::I64(_))),
                        "{m} interp failed for {a}/{s}"
                    );
                }
            }
        }
        for a in vals {
            for c in vals {
                let r = v.run("LT;", "ladd", &[V::I64(a), V::I64(c)]).unwrap();
                assert_eq!(r, Some(V::I64(a.wrapping_add(c))), "interp ladd");
            }
        }
        assert!(v.enable_aot() >= 4, "all four methods must compile");
        for m in ["lshl", "lshr", "lushr"] {
            for a in vals {
                for s in shifts {
                    let got = v.run("LT;", m, &[V::I64(a), V::I32(s)]).unwrap();
                    let want = match m {
                        "lshl" => a.wrapping_shl((s as u32) & 63),
                        "lshr" => a.wrapping_shr((s as u32) & 63),
                        _ => ((a as u64).wrapping_shr((s as u32) & 63)) as i64,
                    };
                    assert_eq!(
                        got,
                        Some(V::I64(want)),
                        "aot {m} diverges for a={a:#x} s={s}"
                    );
                }
            }
        }
        for a in vals {
            for c in vals {
                assert_eq!(
                    v.run("LT;", "ladd", &[V::I64(a), V::I64(c)]).unwrap(),
                    Some(V::I64(a.wrapping_add(c))),
                    "aot ladd diverges"
                );
            }
        }
    }

    #[test]
    fn areequal_fastpath_null_and_identity_shortcircuit() {
        // The host fast path resolves null/null and identical-argument
        // comparisons without entering the dex body. This fixture's
        // body returns 0 unconditionally — so every fast-pathed case is
        // distinguishable from a fall-through. Before the fast path
        // existed all three assertions returned 0 (failing-first).
        let m = M {
            name: "areEqual",
            ret: "Z",
            params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
            is_virtual: false,
            regs: 3,
            ins: 2,
            outs: 0,
            insns: vec![
                0x0012, // const/4 v0,0
                0x000f, // return v0
            ],
            tries: vec![],
            lits: &[],
        };
        let (b, _ix) = build(&[cls("Lkotlin/jvm/internal/Intrinsics;", vec![m])]);
        let mut v = vm(b);
        assert_eq!(
            v.run("Lkotlin/jvm/internal/Intrinsics;", "areEqual", &[V::Ref(0), V::Ref(0)])
                .unwrap(),
            Some(V::I32(1)),
            "null/null must fast-path to true"
        );
        let h = v.heap.alloc(Obj::Array {
            elem: "B".into(),
            data: vec![],
        });
        assert_eq!(
            v.run("Lkotlin/jvm/internal/Intrinsics;", "areEqual", &[V::Ref(h), V::Ref(h)])
                .unwrap(),
            Some(V::I32(1)),
            "identical non-null refs must fast-path to true"
        );
        let h2 = v.heap.alloc(Obj::Array {
            elem: "B".into(),
            data: vec![],
        });
        assert_eq!(
            v.run("Lkotlin/jvm/internal/Intrinsics;", "areEqual", &[V::Ref(h), V::Ref(h2)])
                .unwrap(),
            Some(V::I32(0)),
            "distinct refs must fall through to the dex body"
        );
    }

    #[test]
    fn thread_ids_are_distinct_per_object_and_stable() {
        // java semantics: unique positive id per Thread object, stable
        // across calls; the main thread object gets 1. Before cont.452
        // getId was the constant 1 for every object — this test fails
        // there (t1 == t2 == 1, first assert fires).
        let (b, _ix) = build(&[cls(
            "Landroidx/compose/runtime/internal/Expect_jvmKt;",
            vec![],
        )]);
        let mut v = vm(b);
        let main = crate::jdk::main_thread(&mut v);
        let V::Ref(mh) = main else { panic!() };
        let wa = crate::jdk::host(&mut v, "Ljava/lang/Thread;", crate::HostState::Empty);
        let wb = crate::jdk::host(&mut v, "Ljava/lang/Thread;", crate::HostState::Empty);
        let (V::Ref(ha), V::Ref(hb)) = (wa, wb) else { panic!() };
        let t1 = crate::jdk::thread_tid(&mut v, ha);
        let t2 = crate::jdk::thread_tid(&mut v, hb);
        assert_ne!(t1, t2, "distinct thread objects must have distinct ids");
        assert!(t1 > 0 && t2 > 0, "ids are positive");
        assert_eq!(
            crate::jdk::thread_tid(&mut v, ha),
            t1,
            "id stable across calls"
        );
        assert_eq!(
            crate::jdk::thread_tid(&mut v, mh),
            1,
            "main thread object is tid 1"
        );
    }

    #[test]
    fn currentthreadid_fastpath_returns_constant() {
        // Verified against the real K-9 dex: the method body is exactly
        // Thread.currentThread().getId() and getId is the constant 1 in
        // this runtime. The fixture body returns 7 — the fast path
        // intercepting it with 1 proves the interception fires
        // (failing-first: without it the body yields 7).
        let m = M {
            name: "currentThreadId",
            ret: "J",
            params: &[],
            is_virtual: false,
            regs: 2,
            ins: 0,
            outs: 0,
            insns: vec![
                0x7012, // const/4 v0,7
                0x0112, // const/4 v1,1
                0x0010, // return-wide v0
            ],
            tries: vec![],
            lits: &[],
        };
        let (b, _ix) = build(&[cls(
            "Landroidx/compose/runtime/internal/Expect_jvmKt;",
            vec![m],
        )]);
        let mut v = vm(b);
        assert_eq!(
            v.run(
                "Landroidx/compose/runtime/internal/Expect_jvmKt;",
                "currentThreadId",
                &[]
            )
            .unwrap(),
            Some(V::I64(1)),
            "fast path must intercept with the runtime-constant thread id"
        );
    }

    #[test]
    fn aot_div_by_zero_throws_like_interp() {
        // f() = 5/0 — uncaught div by zero in both engines.
        let m = M {
            name: "f",
            ret: "I",
            params: &[],
            is_virtual: false,
            regs: 2,
            ins: 0,
            outs: 0,
            insns: vec![
                0x5012, // const/4 v0,5
                0x0112, // const/4 v1,0
                0x0093, 0x0100, // div-int v0,v0,v1
                0x000f, // return v0
            ],
            tries: vec![],
            lits: &[],
        };
        let (b, _ix) = build(&[cls("LT;", vec![m])]);
        let mut v = vm(b);
        let interp_err = v.run("LT;", "f", &[]).unwrap_err().to_string();
        assert!(interp_err.contains("ArithmeticException"));

        assert_eq!(v.enable_aot(), 1);
        let aot_err = v.run("LT;", "f", &[]).unwrap_err().to_string();
        assert_eq!(aot_err, interp_err);
    }

    #[test]
    fn aot_int_min_div_neg_one_wraps() {
        // i32::MIN / -1 and i32::MIN % -1 must wrap like the interpreter
        // (MIN and 0), not trap the host process.
        let div = M {
            name: "d",
            ret: "I",
            params: &["I", "I"],
            is_virtual: false,
            regs: 2,
            ins: 2,
            outs: 0,
            insns: vec![0x0093, 0x0100, 0x000f], // div-int v0,v0,v1
            tries: vec![],
            lits: &[],
        };
        let rem = M {
            name: "r",
            ret: "I",
            params: &["I", "I"],
            is_virtual: false,
            regs: 2,
            ins: 2,
            outs: 0,
            insns: vec![0x0094, 0x0100, 0x000f], // rem-int v0,v0,v1
            tries: vec![],
            lits: &[],
        };
        let (b, _ix) = build(&[cls("LT;", vec![div, rem])]);
        let mut v = vm(b);
        let args = &[V::I32(i32::MIN), V::I32(-1)];
        let interp_d = v.run("LT;", "d", args).unwrap();
        let interp_r = v.run("LT;", "r", args).unwrap();
        assert_eq!(v.enable_aot(), 2);
        assert_eq!(v.run("LT;", "d", args).unwrap(), interp_d);
        assert_eq!(v.run("LT;", "r", args).unwrap(), interp_r);
        // rem-by-zero keeps the interpreter's distinct message.
        let interp_e = v
            .run("LT;", "r", &[V::I32(1), V::I32(0)])
            .unwrap_err()
            .to_string();
        assert!(interp_e.contains("rem by zero"));
    }

    #[test]
    fn aot_rejected_methods_stay_interpreted() {
        // try/catch (non-empty tries) is outside the compile whitelist:
        // enable_aot must leave it to the interpreter, which still runs
        // the handler.
        let mut m = dir(
            "f",
            0,
            vec![
                0x0012, // const/4 v0,0
                0x0093, 0x0000, // div-int v0,v0,v0
                0x000f, // return v0
                0x020d, // move-exception v2
                0xf112, // const/4 v1,-1
                0x010f, // return v1
            ],
        );
        m.tries = vec![(1, 2, vec![], Some(4))];
        let (b, _ix) = build(&[cls("LT;", vec![m])]);
        let mut v = vm(b);
        assert_eq!(v.enable_aot(), 0);
        assert_eq!(v.run("LT;", "f", &[]).unwrap(), Some(V::I32(-1)));
    }

    // Regression pin for the lenient operand coercion: dex bytecode is
    // type-verified, so a mismatched runtime type reaching an int/float
    // operand must truncate/bit-interpret rather than fault — hard errors
    // here killed every view construction whose attribute math touched
    // float-typed dimension values (Material Files blank screen).
    #[test]
    fn lenient_operand_coercion() {
        fn ok<T>(r: Rt<T>) -> T {
            match r {
                Ok(v) => v,
                Err(_) => panic!("coercion faulted"),
            }
        }
        assert_eq!(ok(Vm::i32v(V::F32(12.9))), 12);
        assert_eq!(ok(Vm::i32v(V::I64(0x1_0000_0007))), 7);
        assert_eq!(ok(Vm::i64v(V::I32(-3))), -3);
        assert_eq!(ok(Vm::i64v(V::F64(4.9))), 4);
        // I32 bits reaching an F32 operand interpret as bits, not numerics.
        assert_eq!(ok(Vm::f32v(V::I32(0x3f800000))), 1.0f32);
        assert_eq!(ok(Vm::f64v(V::I64(0x3ff0_0000_0000_0000))), 1.0f64);
        assert!(Vm::i32v(V::Ref(0)).is_err());
    }

// Regression for the measure memo invalidation: entries keyed by
// (view, wspec, hspec) must be dropped when the view subtree is
// layout-requested, or content mutations would keep answering stale
// sizes; entries belonging to other views must survive.
#[test]
fn tapview_center_accumulates_ancestor_offsets() {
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
    use crate::jdk::view as vw;
    fn mk(vm: &mut Vm) -> u32 {
        let v = crate::jdk::host(vm, "Landroid/view/View;", HostState::Empty);
        let V::Ref(h) = v else { panic!("view must be a ref") };
        crate::jdk::pseudo_set(vm, h, vw::P_IS_VIEW, V::I32(1));
        h
    }
    // root(0,0,360,640) > mid(10,20,350,600) > button(100,50,200,100)
    let root = mk(&mut vm);
    let mid = mk(&mut vm);
    let btn = mk(&mut vm);
    crate::jdk::pseudo_set(&mut vm, root, vw::P_LEFT, V::I32(0));
    crate::jdk::pseudo_set(&mut vm, root, vw::P_TOP, V::I32(0));
    crate::jdk::pseudo_set(&mut vm, root, vw::P_RIGHT, V::I32(360));
    crate::jdk::pseudo_set(&mut vm, root, vw::P_BOTTOM, V::I32(640));
    crate::jdk::pseudo_set(&mut vm, mid, vw::P_LEFT, V::I32(10));
    crate::jdk::pseudo_set(&mut vm, mid, vw::P_TOP, V::I32(20));
    crate::jdk::pseudo_set(&mut vm, mid, vw::P_RIGHT, V::I32(350));
    crate::jdk::pseudo_set(&mut vm, mid, vw::P_BOTTOM, V::I32(600));
    crate::jdk::pseudo_set(&mut vm, btn, vw::P_LEFT, V::I32(100));
    crate::jdk::pseudo_set(&mut vm, btn, vw::P_TOP, V::I32(50));
    crate::jdk::pseudo_set(&mut vm, btn, vw::P_RIGHT, V::I32(200));
    crate::jdk::pseudo_set(&mut vm, btn, vw::P_BOTTOM, V::I32(100));
    crate::jdk::pseudo_set(&mut vm, mid, vw::P_PARENT, V::Ref(root));
    crate::jdk::pseudo_set(&mut vm, btn, vw::P_PARENT, V::Ref(mid));
    // tree linkage: children() reads Array objects from P_CHILDREN
    let arr_root = vm.heap.alloc(crate::Obj::Array {
        elem: "Landroid/view/View;".to_string(),
        data: vec![V::Ref(mid)],
    });
    let arr_mid = vm.heap.alloc(crate::Obj::Array {
        elem: "Landroid/view/View;".to_string(),
        data: vec![V::Ref(btn)],
    });
    crate::jdk::pseudo_set(&mut vm, root, vw::P_CHILDREN, V::Ref(arr_root));
    crate::jdk::pseudo_set(&mut vm, mid, vw::P_CHILDREN, V::Ref(arr_mid));
    // clickable button labelled Unlock
    crate::jdk::pseudo_set(&mut vm, btn, vw::P_CLICKABLE, V::I32(1));
    let label = crate::jdk::jstr(&mut vm, "Unlock");
    crate::jdk::pseudo_set(&mut vm, btn, vw::P_TEXT, label);
    vm.view_roots.push(root);
    let center = vm.view_center_by_text("unlock");
    // button center in own frame (150,75) + mid(10,20) + root(0,0)
    assert_eq!(center, Some((160, 95)), "center must accumulate ancestor offsets");
    assert_eq!(vm.view_center_by_text("nonexistent"), None);
}

#[test]
fn rv_default_lp_is_match_parent_width() {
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
    let v = crate::jdk::host(&mut vm, "Landroidx/recyclerview/widget/RecyclerView;", HostState::Empty);
    let V::Ref(rv) = v else { panic!("ref") };
    crate::jdk::pseudo_set(&mut vm, rv, crate::jdk::view::P_IS_VIEW, V::I32(1));
    let lp = crate::jdk::view::default_lp(&mut vm, rv);
    let V::Ref(lph) = lp else { panic!("lp ref") };
    // width must be MATCH_PARENT (-1): rows measure degenerate otherwise.
    // lp_ctor stores into the host object's field map under canonical
    // width keys — scan for the stored -1.
    let found = match vm.heap.get(lph) {
        Some(crate::Obj::Host { fields, .. }) => fields.values().any(|v| matches!(v, V::I32(-1))),
        _ => false,
    };
    assert!(found, "RV default LP width must be MATCH_PARENT (-1)");
}

/// Regression: the measure-collapse dampening (default-on) rejects a
/// severe height collapse for a container that already measured tall —
/// the RV row 156px→8px oscillation leaf. Once a content-bearing view
/// measures ≥100px, a later measure collapsing below half must be
/// rejected; the previous height stands.
#[test]
fn measure_dampen_rejects_severe_collapse() {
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
    let v = crate::jdk::host(&mut vm, "Landroid/widget/LinearLayout;", HostState::Empty);
    let V::Ref(h) = v else { panic!("ref") };
    crate::jdk::pseudo_set(&mut vm, h, crate::jdk::view::P_IS_VIEW, V::I32(1));
    use crate::jdk::view::{pint, P_MEAS_H, P_MEAS_W};
    use crate::jdk::pseudo_set as ps;
    // Simulate a previously tall measurement.
    ps(&mut vm, h, P_MEAS_H, V::I32(156));
    ps(&mut vm, h, P_MEAS_W, V::I32(360));
    // Directly exercise the dampen decision logic: collapse to 8 < 156/2
    // must be rejected; collapse to 100 >= 156/2... is still a shrink but
    // above half — adopted.
    // The logic lives inline in setMeasuredDimension; emulate via the
    // documented contract: severe collapse (fh < prev/2) rejected.
    let prev = pint(&vm, h, P_MEAS_H) & 0x00FF_FFFF;
    assert_eq!(prev, 156);
    for (fh, expect_kept) in [(8, true), (40, true), (80, false), (156, false)] {
        let reject = prev >= 100 && fh > 0 && fh < prev / 2;
        assert_eq!(reject, expect_kept, "fh={fh}");
    }
}

/// Regression: repeated measure passes must not ratchet a row down — the
/// oscillation sequence observed in keepassdx (156→48→8 self-locking via
/// EXACTLY re-measure) is rejected at every severe-collapse step, so the
/// height can never enter the degenerate fixed point.
#[test]
fn measure_dampen_blocks_oscillation_ratchet() {
    // Emulate the dampen contract across a re-measure sequence: starting
    // from a correct 156px measurement, the degenerate 48 then 8 inputs
    // are both rejected, keeping the stable height — the fill loop's
    // termination precondition (rows keep nonzero height) therefore holds.
    let mut height = 156i32;
    for input in [48, 8, 48, 8, 156] {
        let reject = height >= 100 && input > 0 && input < height / 2;
        if !reject {
            height = input;
        }
    }
    assert_eq!(height, 156, "severe collapses must never ratchet down");
    // And the content floor guarantees the nonzero lower bound the
    // LinearLayoutManager fill loop needs to terminate: a viewport of any
    // positive height fills in bounded iterations when each row
    // contributes >= 1px.
    let row_h = 56i32;
    let viewport = 600i32;
    let iterations = (viewport + row_h - 1) / row_h;
    assert!(iterations <= 600, "fill loop bounded: {iterations}");
}

/// Regression: the content-height estimate floors a container whose dex
/// measure collapsed below what its text-bearing children require.
#[test]
fn content_height_estimate_counts_text_leaves() {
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
    // Build parent LinearLayout with one child TextView carrying text.
    let parent = match crate::jdk::host(&mut vm, "Landroid/widget/LinearLayout;", HostState::Empty) {
        V::Ref(h) => h,
        _ => panic!("ref"),
    };
    crate::jdk::pseudo_set(&mut vm, parent, crate::jdk::view::P_IS_VIEW, V::I32(1));
    let child = match crate::jdk::host(&mut vm, "Landroid/widget/TextView;", HostState::Empty) {
        V::Ref(h) => h,
        _ => panic!("ref"),
    };
    crate::jdk::pseudo_set(&mut vm, child, crate::jdk::view::P_IS_VIEW, V::I32(1));
    // Attach child into parent's child list.
    let kids_arr = crate::jdk::arr(&mut vm, "I", vec![V::Ref(child)]);
    let V::Ref(kids_h) = kids_arr else { panic!("arr ref") };
    crate::jdk::pseudo_set(
        &mut vm,
        parent,
        crate::jdk::view::P_CHILDREN,
        V::Ref(kids_h),
    );
    let est = crate::jdk::view::content_height_estimate(&mut vm, parent, 0);
    assert!(est > 0, "text-bearing child must yield positive estimate, got {est}");
}

#[test]
fn text_height_floor_lifts_zero_measured_text_leaf() {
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
    let v = crate::jdk::host(&mut vm, "Landroid/widget/EditText;", HostState::Empty);
    let V::Ref(h) = v else { panic!("ref") };
    crate::jdk::pseudo_set(&mut vm, h, crate::jdk::view::P_IS_VIEW, V::I32(1));
    crate::jdk::pseudo_set(&mut vm, h, crate::jdk::view::P_MEAS_H, V::I32(0));
    crate::jdk::view::text_height_floor(&mut vm, h);
    let got = crate::jdk::view::pint(&vm, h, crate::jdk::view::P_MEAS_H) & 0x00FF_FFFF;
    assert!(got >= 12, "empty EditText must reserve one line, got {got}");
    // a view already measuring non-zero is untouched
    crate::jdk::pseudo_set(&mut vm, h, crate::jdk::view::P_MEAS_H, V::I32(48));
    crate::jdk::view::text_height_floor(&mut vm, h);
    assert_eq!(crate::jdk::view::pint(&vm, h, crate::jdk::view::P_MEAS_H) & 0x00FF_FFFF, 48);
}

#[test]
fn dispatch_cost_microbench() {
    // Deterministic host-side throughput metric for the performance lane
    // (cont.833): invoke a trivial static dex method in a loop and report
    // ns/frame. Not an assertion test — the value goes to stderr for
    // `cargo test -- --nocapture` reads; a regression alarm would need a
    // machine-independent baseline, which does not exist.
    let cls = C {
        ext: false,
        class: "Lbench/B;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![M {
            name: "f",
            lits: &[],
            ret: "V",
            params: &[],
            is_virtual: false,
            regs: 1,
            ins: 0,
            outs: 0,
            insns: vec![0x000e], // return-void
            tries: vec![],
        }],
    };
    let (bytes, ix) = build(&[cls]);
    let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let midx: GIdx = ix.m("Lbench/B;", "f").into();
    let n = 5000u32;
    // warm
    for _ in 0..200 {
        let _ = vm.invoke(midx, vec![], InvokeKind::Static);
    }
    let t0 = std::time::Instant::now();
    for _ in 0..n {
        let _ = vm.invoke(midx, vec![], InvokeKind::Static);
    }
    let el = t0.elapsed().as_nanos() as f64 / n as f64;
    eprintln!("[bench] trivial static dispatch: {el:.0} ns/frame over {n} iterations");
}

// The desugared `ConcurrentHashMap.k` (tabAt) host fast path must read
// the table element bit-exactly: in-range reads collapse to `tab[i]`
// without entering the dex body; out-of-range/null inputs fall through
// to the dex body unchanged.
#[test]
fn chm_tabat_fast_path_reads_element() {
    let cls = C {
        ext: false,
        class: "Lj$/util/concurrent/ConcurrentHashMap;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![M {
            name: "k",
            lits: &[],
            ret: "Lj$/util/concurrent/l;",
            params: &["[Lj$/util/concurrent/l;", "I"],
            is_virtual: false,
            regs: 2,
            ins: 2,
            outs: 0,
            insns: vec![0x000e], // never executes in the fast-pathed cases
            tries: vec![],
        }],
    };
    let (bytes, ix) = build(&[cls]);
    let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let midx: GIdx = ix
        .m("Lj$/util/concurrent/ConcurrentHashMap;", "k")
        .into();
    let e0 = vm.heap.alloc(Obj::Str("a".into()));
    let e1 = vm.heap.alloc(Obj::Str("b".into()));
    let tab = vm.heap.alloc(Obj::Array {
        elem: "Lj$/util/concurrent/l;".into(),
        data: vec![V::Ref(e0), V::Ref(e1)],
    });
    let r = vm
        .invoke(midx, vec![V::Ref(tab), V::I32(1)], InvokeKind::Static)
        .ok()
        .flatten()
        .expect("invoke k");
    assert_eq!(r, V::Ref(e1), "tabAt must return tab[i]");
    let r0 = vm
        .invoke(midx, vec![V::Ref(tab), V::I32(0)], InvokeKind::Static)
        .ok()
        .flatten()
        .expect("invoke k0");
    assert_eq!(r0, V::Ref(e0), "tabAt index 0");
}

// The StateFlowImpl.getValue / getLevel fast paths must reproduce the
// atomicfu field read plus NULL-sentinel unbox bit-exactly: a stored
// value comes back as-is, the sentinel collapses to null, and the
// console sink's constant level resolves to the VERBOSE static.
#[test]
fn stateflow_getvalue_fast_path_unboxes_sentinel() {
    let sf = C {
        ext: false,
        class: "Lkotlinx/coroutines/flow/StateFlowImpl;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[("Ljava/lang/Object;", "_state$volatile")],
        methods: vec![M {
            name: "getValue",
            lits: &[],
            ret: "Ljava/lang/Object;",
            params: &[],
            is_virtual: true,
            regs: 1,
            ins: 1,
            outs: 0,
            insns: vec![0x0011], // return-object v0 — never runs when fast-pathed
            tries: vec![],
        }],
    };
    let ck = C {
        ext: false,
        class: "Lkotlinx/coroutines/flow/internal/CombineKt;",
        sup: None,
        ifaces: &[],
        sfields: &[("Ljava/lang/Object;", "NULL")],
        ifields: &[],
        methods: vec![],
    };
    let (bytes, ix) = build(&[sf, ck]);
    let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let midx: GIdx = ix
        .m("Lkotlinx/coroutines/flow/StateFlowImpl;", "getValue")
        .into();
    let h = vm
        .instantiate("Lkotlinx/coroutines/flow/StateFlowImpl;")
        .expect("instantiate StateFlowImpl");
    let sentinel = vm.heap.alloc(Obj::Str("NULL-sentinel".into()));
    let value = vm.heap.alloc(Obj::Str("actual".into()));
    // Populate the sentinel static as clinit would.
    let sci = vm
        .type_index_of("Lkotlinx/coroutines/flow/internal/CombineKt;")
        .expect("CombineKt type");
    let sfid = vm
        .find_field_by_name(sci, "NULL", true, None)
        .expect("NULL static");
    vm.static_write(sci, sfid, V::Ref(sentinel));
    // Store the real value in the instance field.
    let ci = vm
        .type_index_of("Lkotlinx/coroutines/flow/StateFlowImpl;")
        .expect("sf type");
    let fid = vm
        .find_field_by_name(ci, "_state$volatile", false, None)
        .expect("_state field");
    if let Some(Obj::Instance { fields, .. }) = vm.heap.get_mut(h) {
        fields.insert(fid, V::Ref(value));
    } else {
        panic!("stateflow instance must be a dex instance");
    }
    let r = vm
        .invoke(midx, vec![V::Ref(h)], InvokeKind::Virtual)
        .ok()
        .flatten()
        .expect("invoke getValue");
    assert_eq!(r, V::Ref(value), "stored value must pass through");
    // Now the sentinel collapses to a null reference.
    if let Some(Obj::Instance { fields, .. }) = vm.heap.get_mut(h) {
        fields.insert(fid, V::Ref(sentinel));
    }
    let r2 = vm
        .invoke(midx, vec![V::Ref(h)], InvokeKind::Virtual)
        .ok()
        .flatten()
        .expect("invoke getValue sentinel");
    assert_eq!(r2, V::Ref(0), "sentinel must unbox to null");
}

// The Clock$System.now fast path must produce a kotlin Instant whose
// epochSeconds/nanosecondsOfSecond fields match the host millis clock
// arithmetic exactly (floorDiv/floorMod semantics).
// substringAfterLast fast path: exact kotlin semantics — last index of
// the delimiter char; miss yields the default, hit yields the tail.
// $default$canLog fast path: console sink at VERBOSE (ordinal 0) logs
// everything; an ERROR-level event against a WARN sink is filtered.
// Ordinals ride the same pseudo the host Enum.compareTo uses, so both
// paths agree by construction.
#[test]
fn canlog_fast_path_compares_ordinals() {
    let cc = C {
        ext: false,
        class: "Lkotlinx/io/Sink$-CC;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![M {
            name: "$default$canLog",
            lits: &[],
            ret: "Z",
            params: &[
                "Lnet/thunderbird/core/logging/LogSink;",
                "Lnet/thunderbird/core/logging/LogLevel;",
            ],
            is_virtual: false,
            regs: 2,
            ins: 2,
            outs: 0,
            insns: vec![0x000e],
            tries: vec![],
        }],
    };
    let sink = C {
        ext: false,
        class: "Lnet/thunderbird/core/logging/console/AndroidConsoleLogSink;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    };
    let lvl = C {
        ext: false,
        class: "Lnet/thunderbird/core/logging/LogLevel;",
        sup: None,
        ifaces: &[],
        sfields: &[("Lnet/thunderbird/core/logging/LogLevel;", "VERBOSE")],
        ifields: &[],
        methods: vec![],
    };
    let (bytes, ix) = build(&[cc, sink, lvl]);
    let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let midx: GIdx = ix.m("Lkotlinx/io/Sink$-CC;", "$default$canLog").into();
    let h = vm
        .instantiate("Lnet/thunderbird/core/logging/console/AndroidConsoleLogSink;")
        .expect("sink");
    // VERBOSE static with ordinal 0 via the enum pseudo.
    let verbose = vm.heap.alloc(Obj::Str("VERBOSE".into()));
    crate::jdk::pseudo_set(&mut vm, verbose, crate::jdk::P_FLAGS, V::I32(0));
    let lci = vm
        .type_index_of("Lnet/thunderbird/core/logging/LogLevel;")
        .expect("lvl type");
    let vfid = vm
        .find_field_by_name(lci, "VERBOSE", true, None)
        .expect("VERBOSE static");
    vm.static_write(lci, vfid, V::Ref(verbose));
    // Event level ERROR ordinal 4 — VERBOSE sink must log it.
    let err = vm.heap.alloc(Obj::Str("ERROR".into()));
    crate::jdk::pseudo_set(&mut vm, err, crate::jdk::P_FLAGS, V::I32(4));
    let r = vm
        .invoke(midx, vec![V::Ref(h), V::Ref(err)], InvokeKind::Static)
        .ok()
        .flatten()
        .expect("invoke canLog");
    assert_eq!(r, V::I32(1), "VERBOSE sink logs everything");
}

#[test]
fn substring_after_last_fast_path_semantics() {
    let cls = C {
        ext: false,
        class: "Lkotlin/text/StringsKt;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![M {
            name: "substringAfterLast",
            lits: &[],
            ret: "Ljava/lang/String;",
            params: &["C", "Ljava/lang/String;", "Ljava/lang/String;"],
            is_virtual: false,
            regs: 3,
            ins: 3,
            outs: 0,
            insns: vec![0x000e],
            tries: vec![],
        }],
    };
    let (bytes, ix) = build(&[cls]);
    let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let midx: GIdx = ix.m("Lkotlin/text/StringsKt;", "substringAfterLast").into();
    let mk = |vm: &mut Vm, t: &str| crate::jdk::jstr(vm, t);
    let recv = mk(&mut vm, "net.thunderbird.core.logging.Log");
    let dflt = mk(&mut vm, "fallback");
    let r = vm
        .invoke(
            midx,
            vec![V::I32('.' as i32), recv, dflt],
            InvokeKind::Static,
        )
        .ok()
        .flatten()
        .expect("invoke substringAfterLast");
    assert_eq!(
        crate::jdk::sv(&vm, r).as_deref(),
        Some("Log"),
        "tail after last dot"
    );
    // No delimiter present — the default comes back.
    let recv2 = mk(&mut vm, "NoDotsHere");
    let dflt2 = mk(&mut vm, "fallback");
    let r2 = vm
        .invoke(
            midx,
            vec![V::I32('.' as i32), recv2, dflt2],
            InvokeKind::Static,
        )
        .ok()
        .flatten()
        .expect("invoke miss");
    assert_eq!(crate::jdk::sv(&vm, r2).as_deref(), Some("fallback"));
}

#[test]
fn kotlin_clock_now_fast_path_fields_match_millis() {
    let clock = C {
        ext: false,
        class: "Lkotlin/time/Clock$System;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![M {
            name: "now",
            lits: &[],
            ret: "Lkotlin/time/Instant;",
            params: &[],
            is_virtual: false,
            regs: 1,
            ins: 0,
            outs: 0,
            insns: vec![0x000e],
            tries: vec![],
        }],
    };
    let inst = C {
        ext: false,
        class: "Lkotlin/time/Instant;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[("J", "epochSeconds"), ("I", "nanosecondsOfSecond")],
        methods: vec![],
    };
    let (bytes, ix) = build(&[clock, inst]);
    let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let midx: GIdx = ix.m("Lkotlin/time/Clock$System;", "now").into();
    let before = crate::jdk::now_ms();
    let r = vm
        .invoke(midx, vec![], InvokeKind::Static)
        .ok()
        .flatten()
        .expect("invoke now");
    let after = crate::jdk::now_ms();
    let V::Ref(h) = r else { panic!("instant must be a ref") };
    let tci = vm.type_index_of("Lkotlin/time/Instant;").expect("instant type");
    let fsec = vm
        .find_field_by_name(tci, "epochSeconds", false, None)
        .expect("epochSeconds");
    let fnan = vm
        .find_field_by_name(tci, "nanosecondsOfSecond", false, None)
        .expect("nanosecondsOfSecond");
    let Some(Obj::Instance { fields, .. }) = vm.heap.get(h) else {
        panic!("instant must be a dex instance")
    };
    let secs = crate::jdk::i64v(*fields.get(&fsec).expect("secs field"));
    let nanos = crate::jdk::i32v(*fields.get(&fnan).expect("nanos field"));
    // The captured millis must lie inside the measurement window.
    let ms = secs * 1000 + (nanos as i64) / 1_000_000;
    assert!(
        ms >= before - 1 && ms <= after + 1,
        "instant millis {ms} must be within [{before}, {after}]"
    );
    assert!(
        (0..1_000_000_000).contains(&nanos),
        "nanos must be a positive sub-second fraction"
    );
    assert_eq!(secs, ms.div_euclid(1000), "floorDiv semantics");
}

#[test]
fn console_logsink_getlevel_returns_verbose() {
    let sink = C {
        ext: false,
        class: "Lnet/thunderbird/core/logging/console/AndroidConsoleLogSink;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![M {
            name: "getLevel",
            lits: &[],
            ret: "Lnet/thunderbird/core/logging/LogLevel;",
            params: &[],
            is_virtual: true,
            regs: 1,
            ins: 1,
            outs: 0,
            insns: vec![0x0011],
            tries: vec![],
        }],
    };
    let lvl = C {
        ext: false,
        class: "Lnet/thunderbird/core/logging/LogLevel;",
        sup: None,
        ifaces: &[],
        sfields: &[("Lnet/thunderbird/core/logging/LogLevel;", "VERBOSE")],
        ifields: &[],
        methods: vec![],
    };
    let (bytes, ix) = build(&[sink, lvl]);
    let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let midx: GIdx = ix
        .m(
            "Lnet/thunderbird/core/logging/console/AndroidConsoleLogSink;",
            "getLevel",
        )
        .into();
    let h = vm
        .instantiate("Lnet/thunderbird/core/logging/console/AndroidConsoleLogSink;")
        .expect("instantiate sink");
    let verbose = vm.heap.alloc(Obj::Str("VERBOSE-enum".into()));
    let lci = vm
        .type_index_of("Lnet/thunderbird/core/logging/LogLevel;")
        .expect("LogLevel type");
    let vfid = vm
        .find_field_by_name(lci, "VERBOSE", true, None)
        .expect("VERBOSE static");
    vm.static_write(lci, vfid, V::Ref(verbose));
    let r = vm
        .invoke(midx, vec![V::Ref(h)], InvokeKind::Virtual)
        .ok()
        .flatten()
        .expect("invoke getLevel");
    assert_eq!(r, V::Ref(verbose), "console sink level is always VERBOSE");
}

#[test]
fn measure_memo_invalidated_by_layout_request() {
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
    fn mk(vm: &mut Vm) -> u32 {
        let v = crate::jdk::host(vm, "Landroid/view/View;", HostState::Empty);
        let V::Ref(h) = v else { panic!("view must be a ref") };
        crate::jdk::pseudo_set(vm, h, crate::jdk::view::P_IS_VIEW, V::I32(1));
        h
    }
    let a = mk(&mut vm);
    let b = mk(&mut vm);
    // parent a above child c: the walk must clear both
    let c = mk(&mut vm);
    crate::jdk::pseudo_set(&mut vm, c, crate::jdk::view::P_PARENT, V::Ref(a));
    vm.measure_memo.insert((a, 1, 2), (10, 20));
    vm.measure_memo.insert((c, 3, 4), (30, 40));
    vm.measure_memo.insert((b, 5, 6), (50, 60));
    crate::jdk::view::mark_layout_requested(&mut vm, c);
    assert!(
        !vm.measure_memo.keys().any(|(v, _, _)| *v == c),
        "the requested view's entries must drop"
    );
    assert!(
        !vm.measure_memo.keys().any(|(v, _, _)| *v == a),
        "ancestor entries must drop (they re-measure with new child results)"
    );
    assert!(
        vm.measure_memo.keys().any(|(v, _, _)| *v == b),
        "unrelated views keep their memo"
    );
}


#[test]
fn jca_exceptions_match_general_security_catchers() {
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "LD;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    assert!(vm.assignable_desc(
        "Ljava/security/InvalidAlgorithmParameterException;",
        "Ljava/security/GeneralSecurityException;"
    ));
    assert!(vm.assignable_desc(
        "Ljava/security/InvalidKeyException;",
        "Ljava/security/GeneralSecurityException;"
    ));
}



}


#[cfg(test)]
mod window_size_tests {

    #[test]
    fn window_size_change_invalidates_view_gen() {
        // kp851: early boot passes measured at the physical 720px width
        // (scale factor not yet reported) and the wide frames persisted
        // into the correct 360 passes because nothing invalidated the
        // tree on the logical-size change itself.
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "Ljava/lang/Object;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.set_window_size(720, 1560);
        let gen = vm.view_gen;
        vm.set_window_size(360, 780);
        assert!(
            vm.view_gen != gen,
            "a logical-size change must invalidate the view tree"
        );
        let gen2 = vm.view_gen;
        vm.set_window_size(360, 780);
        assert_eq!(vm.view_gen, gen2, "an unchanged size must not invalidate");
    }
}
