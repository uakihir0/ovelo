//! Real JNI bridge: a `JNIEnv` function table of real code pointers the
//! guest `.so` calls back into the VM with, `RegisterNatives` capture, and
//! a small asm trampoline that calls native functions with AAPCS64 arg
//! placement (x0-x7 integer, d0-d7 float).

// Inherently unsafe: raw pointer interop with guest native code and
// read-only-after-init static function tables shared with it.
#![allow(unsafe_code, static_mut_refs)]
//!
//! Handles crossing the boundary:
//! * `jobject`/`jclass`/`jstring`/`jarray`/`jthrowable` = heap handle (u32)
//!   widened to a pointer-sized value; 0 is null.
//! * `jmethodID`/`jfieldID` = index into `Vm.jni_mids`/`jni_fids` + 1.
//! * Java calls into native: dex `native` method → symbol lookup →
//!   `jni_call` trampoline.

use std::ffi::c_void;

use crate::jdk;
use crate::proto_sig;
use crate::value::{HostState, Obj, V};
use crate::{gl, E, GIdx, Rt, Vm};

// Guest `.so`s can spawn real pthreads (pthread_create resolves to
// libsystem); JNI entry points reached from those threads have no
// thread-local binding, so they read the last Vm bound anywhere.
// No thread_local here: while `with_guest_tls` swaps TPIDR_EL0 to the
// guest TCB, every #[thread_local] read resolves into *guest* memory —
// a nonzero CUR_VM there would build `&mut Vm` at a wild address.
pub(crate) static VM_DEPTH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static FALLBACK_VM: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

// JNI pending exceptions are thread-local in the spec, but one host
// thread runs many cooperative Java threads and long natives can be
// offloaded onto the dedicated worker while the original invoke is
// suspended. A plain host-thread key is therefore too coarse: an
// offloaded native's exception could be consumed by whichever unrelated
// native invocation happened to resume first on the shared interpreter
// thread. Every native invocation receives a process-unique context;
// the executing native thread activates it for the duration of guest
// code. Threads that use JNI outside such an invocation (typically
// pthreads attached by the library) lazily receive their own stable
// fallback context. Values live in `Vm::jni_pending_excs` so GC roots
// every pending throwable handle.
static NEXT_EXC_CTX: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
thread_local! {
    static JNI_ACTIVE_EXC_CTX: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static JNI_THREAD_EXC_CTX: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn new_exc_ctx() -> u64 {
    loop {
        let ctx = NEXT_EXC_CTX.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if ctx != 0 {
            return ctx;
        }
    }
}

struct ExcCtxGuard {
    prev: u64,
}

impl Drop for ExcCtxGuard {
    fn drop(&mut self) {
        JNI_ACTIVE_EXC_CTX.with(|c| c.set(self.prev));
    }
}

fn activate_exc_ctx(ctx: u64) -> ExcCtxGuard {
    let prev = JNI_ACTIVE_EXC_CTX.with(|c| {
        let prev = c.get();
        c.set(ctx);
        prev
    });
    ExcCtxGuard { prev }
}

fn thread_exc_ctx() -> u64 {
    JNI_THREAD_EXC_CTX.with(|c| {
        let existing = c.get();
        if existing != 0 {
            return existing;
        }
        let ctx = new_exc_ctx();
        c.set(ctx);
        ctx
    })
}

fn current_exc_ctx() -> u64 {
    let active = JNI_ACTIVE_EXC_CTX.with(|c| c.get());
    if active != 0 {
        active
    } else {
        thread_exc_ctx()
    }
}

fn pending_exc_at(vm: &Vm, ctx: u64) -> u32 {
    vm.jni_pending_excs.get(&ctx).copied().unwrap_or(0)
}

fn take_pending_exc_at(vm: &mut Vm, ctx: u64) -> Option<u32> {
    vm.jni_pending_excs.remove(&ctx)
}

fn current_pending_exc(vm: &Vm) -> u32 {
    pending_exc_at(vm, current_exc_ctx())
}

fn set_current_pending_exc(vm: &mut Vm, h: u32) {
    let ctx = current_exc_ctx();
    if h == 0 {
        vm.jni_pending_excs.remove(&ctx);
    } else {
        vm.jni_pending_excs.insert(ctx, h);
    }
}

fn clear_current_pending_exc(vm: &mut Vm) {
    let ctx = current_exc_ctx();
    vm.jni_pending_excs.remove(&ctx);
}

fn clear_thread_pending_exc(vm: &mut Vm) {
    let ctx = JNI_THREAD_EXC_CTX.with(|c| {
        let ctx = c.get();
        c.set(0);
        ctx
    });
    if ctx != 0 {
        vm.jni_pending_excs.remove(&ctx);
    }
}

// All Vm access from JNI entry points serializes on a recursive mutex:
// a guest thread that AttachCurrentThread's and calls FindClass/etc.
// would otherwise hold a second live &mut Vm and corrupt the heap
// (observed as allocator faults during Vec/String growth).
// Recursive because call_native re-enters JNI on the same thread.
static VM_MTX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static MTX_ONCE: std::sync::Once = std::sync::Once::new();

extern "C" {
    fn pthread_mutex_init(m: *mut c_void, attr: *const c_void) -> i32;
    fn pthread_mutex_lock(m: *mut c_void) -> i32;
    fn pthread_mutex_unlock(m: *mut c_void) -> i32;
    fn pthread_mutexattr_init(a: *mut c_void) -> i32;
    fn pthread_mutexattr_settype(a: *mut c_void, t: i32) -> i32;
    #[cfg(target_os = "macos")]
    fn pthread_mutexattr_setpolicy_np(a: *mut c_void, policy: i32) -> i32;
}

// pthread_mutex_t is 64 bytes on macOS; 128 leaves room for other Unix.
// The backing store must be aligned: glibc's lock path issues futex()
// on a word inside the mutex and aborts with __libc_fatal if the
// address is unaligned — a bare [u8] only promises 1-byte alignment.
#[repr(align(16))]
struct Aligned<const N: usize>([u8; N]);
static mut MUTEX_STORAGE: Aligned<128> = Aligned([0; 128]);
static mut MUTEX_ATTR_STORAGE: Aligned<128> = Aligned([0; 128]);

// PTHREAD_MUTEX_RECURSIVE is 2 on macOS but 1 on glibc/Bionic
// (where 2 is PTHREAD_MUTEX_ERRORCHECK — relocking would fail with
// EDEADLK and Drop would then release a lock this guard never took).
#[cfg(target_os = "macos")]
const MUTEX_TYPE_RECURSIVE: i32 = 2;
#[cfg(not(target_os = "macos"))]
const MUTEX_TYPE_RECURSIVE: i32 = 1;

pub(crate) fn vm_mtx_pub() -> usize {
    vm_mtx() as usize
}

fn vm_mtx() -> *mut c_void {
    MTX_ONCE.call_once(|| unsafe {
        let a = std::ptr::addr_of_mut!(MUTEX_ATTR_STORAGE) as *mut c_void;
        pthread_mutexattr_init(a);
        pthread_mutexattr_settype(a, MUTEX_TYPE_RECURSIVE);
        // FIFO ordering is load-bearing once JNI offload is active: the
        // default FIRSTFIT policy lets the interpreter barge ahead of a
        // queued waiter on every release, so an env callback from the
        // offload worker starves forever in __psynch_mutexwait (kp476/477
        // — worker x0 exactly matched vm_mtx while the interpreter spun
        // at 100% cpu). FAIRSHARE hands the mutex directly to the first
        // queued waiter on unlock — the worker is guaranteed its window.
        #[cfg(target_os = "macos")]
        pthread_mutexattr_setpolicy_np(a, 1);
        let m = std::ptr::addr_of_mut!(MUTEX_STORAGE) as *mut c_void;
        let rc = pthread_mutex_init(m, a);
        if rc != 0 {
            eprintln!("[vmlock] pthread_mutex_init FAILED rc={rc} — mutex never existed");
            std::process::abort();
        }
        // Smoke-test recursion: a recursive mutex must relock on the
        // same thread; if attr setup silently failed (default type),
        // the second lock deadlocks — detect it with trylock semantics
        // via a zero-time check instead.
        VM_MTX.store(m as usize, std::sync::atomic::Ordering::Release);
    });
    VM_MTX.load(std::sync::atomic::Ordering::Acquire) as *mut c_void
}

/// One held level of the VM recursive mutex. The interpreter itself
/// takes this (every `invoke`), so the lock is what makes the JNI-side
/// serialization real: a guest-pthread JNI call can only touch the Vm
/// while the interpreter is inside `call_native` — where
/// `without_vm_lock` releases all levels — or between dispatches.
pub(crate) struct VmLock;
/// Mach thread id of the thread that took the mutex at depth 0→1 —
/// published so the offload watchdog can name the deadlock holder.
pub(crate) static VM_OWNER: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
impl Drop for VmLock {
    fn drop(&mut self) {
        let d = VM_DEPTH.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        if d == 1 {
            VM_OWNER.store(0, std::sync::atomic::Ordering::Relaxed);
        }
        unsafe {
            let rc = pthread_mutex_unlock(vm_mtx());
            if rc != 0 {
                // 16=EPERM: this thread does not own the mutex — the
                // canonical signature of a coroutine migrating host
                // threads while holding lock levels: the drop unlocks
                // nothing, the recursion count leaks permanently, and
                // the mutex eventually hits the 65535 EAGAIN ceiling.
                eprintln!(
                    "[vmlock] guard-drop unlock FAILED rc={rc} depth={} — 16=EPERM(thread migration leak) 22=EINVAL",
                    VM_DEPTH.load(std::sync::atomic::Ordering::Relaxed),
                );
            }
        }
    }
}
/// Set while a JNI offload is in flight: `vm_lock` inserts a short
/// sleep before fresh acquisitions so the offloaded native's JNI env
/// callbacks can win the mutex — otherwise the interpreter's
/// continuous invoke stream re-locks within nanoseconds of every
/// release and the env thread starves forever (kp451 evidence).
pub(crate) static OFFLOAD_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "macos")]
fn host_thread_id() -> u64 {
    extern "C" {
        fn pthread_threadid_np(t: usize, id: *mut u64) -> i32;
    }
    let mut id = 0u64;
    unsafe { pthread_threadid_np(0, &mut id) };
    id
}

#[cfg(target_os = "linux")]
fn host_thread_id() -> u64 {
    unsafe { libc::syscall(libc::SYS_gettid) as u64 }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn host_thread_id() -> u64 {
    extern "C" {
        fn pthread_self() -> usize;
    }
    unsafe { pthread_self() as u64 }
}

pub(crate) fn vm_lock() -> VmLock {
    if OFFLOAD_ACTIVE.load(std::sync::atomic::Ordering::Relaxed)
        && VM_DEPTH.load(std::sync::atomic::Ordering::Relaxed) == 0
    {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    unsafe {
        let rc = pthread_mutex_lock(vm_mtx());
        if rc != 0 {
            // Continuing without the lock is UB; aborting is safer.
            // The rc discriminates the failure families: 35=EAGAIN is
            // the recursive mutex's 65535 recursion-count ceiling (the
            // count grows when lock acquisitions leak past their paired
            // unlocks, or guest invoke recursion genuinely nests that
            // deep); 22=EINVAL is mutex-storage corruption.
            eprintln!(
                "[vmlock] lock FAILED rc={rc} depth={} — 35=EAGAIN(recursion ceiling 65535) 22=EINVAL(corrupt) 11=EDEADLK",
                VM_DEPTH.load(std::sync::atomic::Ordering::Relaxed),
            );
            std::process::abort();
        }
    }
    let d = VM_DEPTH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // Depth-growth telemetry: VM_DEPTH is the exact recursion count —
    // post-cont.7861 ownership discipline means only the owning thread can
    // hold levels, so the per-thread map that used to answer depth_get was
    // two global-mutex round trips per invoke of pure diagnostic overhead.
    {
        let td = d + 1;
        if td >= 1024 && td.is_power_of_two() {
            eprintln!("[vmlock] depth milestone depth={td}");
        }
    }
    if d == 0 {
        // The thread id never changes, but the naive form paid a
        // pthread_threadid_np syscall on EVERY outermost lock
        // acquisition — in the interpreter hot path that is once per
        // dex invoke. TLS-memoized, this costs one atomic store.
        thread_local! {
            static TID: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
        }
        let id = TID.with(|c| {
            let v = c.get();
            if v != 0 {
                return v;
            }
            let id = host_thread_id();
            c.set(id);
            id
        });
        VM_OWNER.store(id, std::sync::atomic::Ordering::Relaxed);
    }
    VmLock
}

/// Release every level of the VM lock this thread holds while `f`
/// runs, then re-acquire them. `call_native` uses this: the
/// interpreter cannot touch `Vm` while blocked inside guest machine
/// code, and threads the `.so` spawns need JNI — and so the lock —
/// during exactly that window.
#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
pub(crate) fn without_vm_lock<R>(f: impl FnOnce() -> R) -> R {
    // The unlock/relock count must be the mutex recursion depth held by
    // this thread. At entry that is exactly VM_DEPTH: pthread recursive
    // mutex ownership is exclusive, post-cont.7861 coroutine discipline
    // migrates only at zero net levels, and no other thread can hold any
    // level while this owner is about to release. Other threads may
    // acquire during the release window, which is why this thread's
    // contribution is subtracted before unlocking and added back only
    // after relocking.
    // Revalidate ownership rather than trusting the contract blindly:
    // VM_DEPTH is process-global, so if a future caller ever reaches this
    // helper without holding the mutex it must release nothing (the old
    // per-thread map naturally returned zero in that case).
    let tid = host_thread_id();
    let owns = VM_OWNER.load(std::sync::atomic::Ordering::Relaxed) == tid;
    let n = if owns {
        VM_DEPTH.load(std::sync::atomic::Ordering::Relaxed)
    } else {
        0
    };
    if n != 0 {
        VM_DEPTH.fetch_sub(n, std::sync::atomic::Ordering::Relaxed);
    }
    let m = vm_mtx();
    for i in 0..n {
        unsafe {
            let rc = pthread_mutex_unlock(m);
            if rc != 0 {
                eprintln!(
                    "[vmlock] unlock FAILED rc={rc} iter={i}/{n} — over-unlock corrupts the mutex (16=EPERM 22=EINVAL)"
                );
                std::process::abort();
            }
        }
    }
    if n != 0 {
        // Ownership must reflect the release window as well as the
        // re-acquisition. Nested without_vm_lock calls occur in the JNI
        // offload wait shape: the outer helper has already released every
        // level, while suspend_worker_until invokes this helper again.
        // Leaving this thread published as owner made the nested call
        // trust VM_DEPTH — which can then describe a transient JNI
        // thread's acquisition — and try to unlock a mutex owned by that
        // thread. Clear only if nobody else won the mutex first.
        let _ = VM_OWNER.compare_exchange(
            tid,
            0,
            std::sync::atomic::Ordering::Relaxed,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
    // RAII relock: if `f` unwinds (panic in guest code or a JNI env
    // callback) or the suspended coroutine is dropped without resuming,
    // linear post-f() code never runs — the levels stay released, the
    // global depth drifts negative, and every guard drop from then on
    // unlocks levels this thread never re-acquired, corrupting the
    // recursive mutex (MF boot: depth=4294967291 == -5, millions of
    // cache races). Running the relock in Drop makes it unwind-safe.
    struct Relock {
        n: u32,
        m: *mut c_void,
    }
    impl Drop for Relock {
        fn drop(&mut self) {
            for i in 0..self.n {
                unsafe {
                    let rc = pthread_mutex_lock(self.m);
                    if rc != 0 {
                        eprintln!(
                            "[vmlock] relock FAILED rc={rc} iter={i}/{} — 22=EINVAL 11=EDEADLK 16=EBUSY depth={}",
                            self.n,
                            VM_DEPTH.load(std::sync::atomic::Ordering::Relaxed),
                        );
                        std::process::abort();
                    }
                }
            }
            VM_DEPTH.fetch_add(self.n, std::sync::atomic::Ordering::Relaxed);
            // The raw pthread relock bypasses vm_lock's ownership
            // publication. Another thread can own (and finally release)
            // the mutex while this coroutine is suspended, leaving
            // VM_OWNER cleared or pointing at that thread even though
            // the relock just made THIS thread the owner again. Publish
            // it explicitly or the next without_vm_lock concludes
            // owns=false, releases nothing, and suspends while still
            // owning the lock — starving every JNI env thread.
            if self.n != 0 {
                VM_OWNER.store(host_thread_id(), std::sync::atomic::Ordering::Relaxed);
            }
        }
    }
    let relock = Relock { n, m };
    let r = f();
    drop(relock);
    r
}

/// Guard holding the VM lock; derefs to `&mut Vm` so every existing
/// `vm().heap…` call site works unchanged.
pub(crate) struct VmGuard {
    vm: &'static mut Vm,
    _lock: VmLock,
}
impl std::ops::Deref for VmGuard {
    type Target = Vm;
    fn deref(&self) -> &Vm {
        self.vm
    }
}
impl std::ops::DerefMut for VmGuard {
    fn deref_mut(&mut self) -> &mut Vm {
        self.vm
    }
}

// Track the last env-fn entry (set by `env_enter`); used to name the
// caller whose preceding work corrupted the malloc zone.
// Mutex not thread_local: env fns run under the guest TCB where
// thread_local storage resolves to guest memory.
static LAST_ENV: std::sync::Mutex<&'static str> = std::sync::Mutex::new("?");
fn last_env_get() -> &'static str {
    LAST_ENV.lock().map(|g| *g).unwrap_or("?")
}
fn last_env_set(name: &'static str) {
    if let Ok(mut g) = LAST_ENV.lock() {
        *g = name;
    }
}

/// Env-fn entry hook: `env_enter("FindClass")` at the top of each fn.
/// Under OVELO_ZONECHECK it verifies the default malloc zone every
/// entry — the LAST_ENV name then identifies whichever env call ran
/// just before the corruption was first observed.
pub(crate) fn env_enter(name: &'static str) {
    if crate::dbg_flag("OVELO_ENVCALL") {
        eprintln!("[env>] {name}");
    }
    // malloc_zone_check is a Darwin-only API; keep the whole probe macOS-gated
    // so the Linux build neither links nor runs it.
    #[cfg(target_os = "macos")]
    if crate::dbg_flag("OVELO_ZONECHECK") {
        unsafe {
            extern "C" {
                fn malloc_default_zone() -> *mut std::ffi::c_void;
                fn malloc_zone_check(zone: *mut std::ffi::c_void) -> bool;
                fn malloc_get_all_zones(
                    task: u32,
                    reader: usize,
                    zones: *mut *mut std::ffi::c_void,
                    count: *mut u32,
                ) -> i32;
                fn mach_task_self() -> u32;
            }
            // Check EVERY zone the process knows about — Rust's own
            // allocations live in a private zone that neither
            // malloc_default_zone nor guest_zone names.
            let mut zs: *mut std::ffi::c_void = std::ptr::null_mut();
            let mut n: u32 = 0;
            let nr = malloc_get_all_zones(mach_task_self(), 0, &mut zs, &mut n);
            if nr != 0 {
                eprintln!("[zonecheck] malloc_get_all_zones -> {nr}");
            }
            for i in 0..n as usize {
                let z = *(zs as *mut *mut std::ffi::c_void).add(i);
                if !malloc_zone_check(z) {
                    eprintln!(
                        "[zonecheck] BAD ZONE {z:?} on entry to {name}; previous env call: {}",
                        last_env_get()
                    );
                    std::process::abort();
                }
            }
            let _ = malloc_default_zone;
        }
    }
    check_buf_canaries(name);
    #[cfg(target_os = "macos")]
    crate::native::dbg_check_all(name);
    last_env_set(name);
}

pub(crate) fn vm() -> VmGuard {
    let lock = vm_lock();
    // FALLBACK_VM only: under the guest-TLS window any thread_local
    // read is a read of guest-controlled memory.
    let p = FALLBACK_VM.load(std::sync::atomic::Ordering::Acquire);
    VmGuard {
        vm: unsafe { &mut *(p as *mut Vm) },
        _lock: lock,
    }
}

/// Run `f` with the JNIEnv bound to `vm` — every native call holds this
/// for the duration so env functions can reach the heap.
pub(crate) fn with_vm<R>(vm: &mut Vm, f: impl FnOnce(&mut Vm) -> R) -> R {
    FALLBACK_VM.store(vm as *mut Vm as usize, std::sync::atomic::Ordering::Release);
    f(vm)
}

// ---------- trampoline ----------

#[cfg(target_arch = "aarch64")]
core::arch::global_asm!(
    ".global _ovelo_jni_call",
    ".p2align 2",
    "_ovelo_jni_call:",
    // x0=fnptr, x1=iargs[8], x2=fargs[8], x3=out[2],
    // x4=sargs[n] (AAPCS64 stack args, 8B slots), x5=n.
    // x19-x21 keep `out`/sargs/n across the call (callee-saved); lr
    // is clobbered by blr so it rides the stack beside them.
    "stp x19, x20, [sp, #-32]!",
    "stp x21, lr, [sp, #16]",
    "mov x19, x3",
    "mov x20, x4",
    "mov x21, x5",
    // Stack-arg area: round_up(n*8, 16) to keep sp 16-aligned.
    "lsl x9, x5, #3",
    "add x9, x9, #15",
    "and x9, x9, #-16",
    "sub sp, sp, x9",
    // Copy surplus args onto the stack in order.
    "mov x10, #0",
    "1:",
    "cmp x10, x21",
    "b.hs 2f",
    "ldr x11, [x20, x10, lsl #3]",
    "str x11, [sp, x10, lsl #3]",
    "add x10, x10, #1",
    "b 1b",
    "2:",
    "mov x9, x0",
    "ldp d0, d1, [x2]",
    "ldp d2, d3, [x2, #16]",
    "ldp d4, d5, [x2, #32]",
    "ldp d6, d7, [x2, #48]",
    "ldp x2, x3, [x1, #16]",
    "ldp x4, x5, [x1, #32]",
    "ldp x6, x7, [x1, #48]",
    "ldp x0, x1, [x1]",
    "blr x9",
    "str x0, [x19]",
    "str d0, [x19, #8]",
    // Pop the stack-arg area and restore.
    "lsl x9, x21, #3",
    "add x9, x9, #15",
    "and x9, x9, #-16",
    "add sp, sp, x9",
    "ldp x21, lr, [sp, #16]",
    "ldp x19, x20, [sp], #32",
    "ret",
);

#[cfg(target_arch = "aarch64")]
extern "C" {
    /// fnptr(iargs as x0-x7, fargs as d0-d7, sargs onto the stack)
    /// → out[0]=x0, out[1]=d0 bits.
    fn ovelo_jni_call(
        fnptr: usize,
        iargs: *const u64,
        fargs: *const f64,
        out: *mut u64,
        sargs: *const u64,
        snargs: u64,
    );
}

/// Call a native function: int-class args in `iargs` (≤8), float-class
/// args in `fargs` (≤8), surplus args (either class, in AAPCS64 order)
/// as 8-byte slots in `sargs`. Returns (x0, d0's bit pattern).
#[cfg(target_arch = "aarch64")]
pub(crate) fn call_native(
    fnptr: usize,
    iargs: &[u64; 8],
    fargs: &[f64; 8],
    sargs: &[u64],
) -> (u64, u64) {
    let mut out = [0u64; 2];
    if crate::dbg_flag("OVELO_ENVCALL") {
        if let Some(m) = ENV_NAMES.get() {
            let name = m.get(&fnptr).copied().unwrap_or("?");
            eprintln!("[envcall] {name}({iargs:p})");
        }
    }
    let ncall = crate::dbg_flag("OVELO_NCALL");
    if ncall {
        eprintln!(
            "[ncall] -> {fnptr:#x} off={:#x?}",
            crate::native::so_off(fnptr)
        );
    }
    without_vm_lock(|| {
        crate::native::with_guest_tls_at("jni_call", || unsafe {
            // Publish our thread's mach port so the watchdog can sample
            // this thread's pc at high rate while guest code runs.
            #[cfg(target_os = "macos")]
            {
                extern "C" {
                    fn mach_thread_self() -> u32;
                }
                crate::native::excport::JNI_ACT_PORT
                    .store(mach_thread_self(), std::sync::atomic::Ordering::Release);
                crate::native::excport::JNI_ACT_TCB.store(
                    crate::native::guest_tcb() as usize,
                    std::sync::atomic::Ordering::Release,
                );
            }
            ovelo_jni_call(
                fnptr,
                iargs.as_ptr(),
                fargs.as_ptr(),
                out.as_mut_ptr(),
                sargs.as_ptr(),
                sargs.len() as u64,
            );
            #[cfg(target_os = "macos")]
            crate::native::excport::JNI_ACT_PORT.store(0, std::sync::atomic::Ordering::Release);
        });
    });
    if ncall {
        eprintln!("[ncall] <- {fnptr:#x} ok");
    }
    (out[0], out[1])
}

/// Non-aarch64 host: no trampoline exists — guest native code cannot
/// run anyway (all guest `.so`s are aarch64).
#[cfg(not(target_arch = "aarch64"))]
pub(crate) fn call_native(
    _fnptr: usize,
    _iargs: &[u64; 8],
    _fargs: &[f64; 8],
    _sargs: &[u64],
) -> (u64, u64) {
    (0, 0)
}

// ---------- env/vm tables ----------

static mut JNI_TABLE: [u64; 240] = [0; 240];
static mut JAVAVM_TABLE: [u64; 8] = [0; 8];
/// fnptr → env-fn name for OVELO_ENVCALL tracing.
static ENV_NAMES: std::sync::OnceLock<hashbrown::HashMap<usize, &'static str>> =
    std::sync::OnceLock::new();
// JNIEnv*/JavaVM* are one more level of indirection: the guest
// dereferences the handle to get the function table address, so the
// handle must point at a cell HOLDING the table pointer, not at the
// table itself.
static mut JNI_ENV: usize = 0;
static mut JAVA_VM: usize = 0;

pub(crate) fn env_ptr() -> usize {
    std::ptr::addr_of!(JNI_ENV) as usize
}
pub(crate) fn vm_ptr() -> usize {
    std::ptr::addr_of!(JAVA_VM) as usize
}

extern "C" fn unimpl() -> u64 {
    // Read the guest return address before env_enter's own call
    // clobbers `lr`, so we can name the call site in the `.so`.
    #[cfg(target_arch = "aarch64")]
    let caller = {
        let lr: usize;
        unsafe { std::arch::asm!("mov {}, lr", out(reg) lr) };
        lr
    };
    #[cfg(not(target_arch = "aarch64"))]
    let caller = 0usize;
    env_enter("unimpl");
    eprintln!(
        "[jni] unimplemented env fn caller={caller:#x} so_off={:?}",
        crate::native::so_off(caller)
    );
    0
}

macro_rules! ef {
    ($f:expr) => {
        $f as usize as u64
    };
}

/// Fill both tables once at first use.
pub(crate) fn init_tables() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        JNI_ENV = JNI_TABLE.as_ptr() as usize;
        JAVA_VM = JAVAVM_TABLE.as_ptr() as usize;
        for s in JNI_TABLE.iter_mut() {
            *s = ef!(unimpl as *const ());
        }
        let t = &mut JNI_TABLE;
        t[4] = ef!(get_version as *const ());
        t[6] = ef!(find_class as *const ());
        t[13] = ef!(throw as *const ());
        t[14] = ef!(throw_new as *const ());
        t[15] = ef!(exception_occurred as *const ());
        t[16] = ef!(exception_describe as *const ());
        t[17] = ef!(exception_clear as *const ());
        t[19] = ef!(ret0 as *const ());
        t[20] = ef!(pop_local_frame as *const ());
        t[21] = ef!(new_ref as *const ());
        t[22] = ef!(ret0 as *const ());
        t[23] = ef!(ret0 as *const ());
        t[24] = ef!(is_same_object as *const ());
        t[25] = ef!(new_ref as *const ());
        t[26] = ef!(ret0 as *const ());
        t[27] = ef!(alloc_object as *const ());
        t[31] = ef!(get_object_class as *const ());
        t[32] = ef!(is_instance_of as *const ());
        t[33] = ef!(get_method_id as *const ());
        t[36] = ef!(call_object_method_a as *const ());
        t[39] = ef!(call_boolean_method_a as *const ());
        t[42] = ef!(call_byte_method_a as *const ());
        t[45] = ef!(call_char_method_a as *const ());
        t[48] = ef!(call_short_method_a as *const ());
        t[51] = ef!(call_int_method_a as *const ());
        t[54] = ef!(call_long_method_a as *const ());
        t[57] = ef!(call_float_method_a as *const ());
        t[60] = ef!(call_double_method_a as *const ());
        t[63] = ef!(call_void_method_a as *const ());
        t[94] = ef!(get_field_id as *const ());
        t[95] = ef!(get_object_field as *const ());
        t[96] = ef!(get_boolean_field as *const ());
        t[97] = ef!(get_byte_field as *const ());
        t[98] = ef!(get_char_field as *const ());
        t[99] = ef!(get_short_field as *const ());
        t[100] = ef!(get_int_field as *const ());
        t[101] = ef!(get_long_field as *const ());
        t[102] = ef!(get_float_field as *const ());
        t[103] = ef!(get_double_field as *const ());
        t[104] = ef!(set_object_field as *const ());
        t[105] = ef!(set_boolean_field as *const ());
        t[106] = ef!(set_byte_field as *const ());
        t[107] = ef!(set_char_field as *const ());
        t[108] = ef!(set_short_field as *const ());
        t[109] = ef!(set_int_field as *const ());
        t[110] = ef!(set_long_field as *const ());
        t[111] = ef!(set_float_field as *const ());
        t[112] = ef!(set_double_field as *const ());
        t[113] = ef!(get_static_method_id as *const ());
        t[116] = ef!(call_static_object_method_a as *const ());
        t[119] = ef!(call_static_boolean_method_a as *const ());
        t[122] = ef!(call_static_byte_method_a as *const ());
        t[125] = ef!(call_static_char_method_a as *const ());
        t[128] = ef!(call_static_short_method_a as *const ());
        t[131] = ef!(call_static_int_method_a as *const ());
        t[134] = ef!(call_static_long_method_a as *const ());
        t[137] = ef!(call_static_float_method_a as *const ());
        t[140] = ef!(call_static_double_method_a as *const ());
        t[143] = ef!(call_static_void_method_a as *const ());
        t[144] = ef!(get_static_field_id as *const ());
        t[145] = ef!(get_static_object_field as *const ());
        t[146] = ef!(get_static_boolean_field as *const ());
        t[147] = ef!(get_static_byte_field as *const ());
        t[148] = ef!(get_static_char_field as *const ());
        t[149] = ef!(get_static_short_field as *const ());
        t[150] = ef!(get_static_int_field as *const ());
        t[151] = ef!(get_static_long_field as *const ());
        t[152] = ef!(get_static_float_field as *const ());
        t[153] = ef!(get_static_double_field as *const ());
        t[154] = ef!(set_static_object_field as *const ());
        t[155] = ef!(set_static_boolean_field as *const ());
        t[156] = ef!(set_static_byte_field as *const ());
        t[157] = ef!(set_static_char_field as *const ());
        t[158] = ef!(set_static_short_field as *const ());
        t[159] = ef!(set_static_int_field as *const ());
        t[160] = ef!(set_static_long_field as *const ());
        t[161] = ef!(set_static_float_field as *const ());
        t[162] = ef!(set_static_double_field as *const ());
        t[163] = ef!(new_string as *const ());
        t[164] = ef!(get_string_length as *const ());
        t[165] = ef!(get_string_units as *const ());
        t[166] = ef!(release_string_units as *const ());
        t[167] = ef!(new_string_utf as *const ());
        t[168] = ef!(get_string_utf_length as *const ());
        t[169] = ef!(get_string_utf_chars as *const ());
        t[170] = ef!(release_string_utf_chars as *const ());
        t[171] = ef!(get_array_length as *const ());
        t[172] = ef!(new_object_array as *const ());
        t[173] = ef!(get_object_array_element as *const ());
        t[174] = ef!(set_object_array_element as *const ());
        t[175] = ef!(new_boolean_array as *const ());
        t[176] = ef!(new_byte_array as *const ());
        t[177] = ef!(new_char_array as *const ());
        t[178] = ef!(new_short_array as *const ());
        t[179] = ef!(new_int_array as *const ());
        t[180] = ef!(new_long_array as *const ());
        t[181] = ef!(new_float_array as *const ());
        t[182] = ef!(new_double_array as *const ());
        t[183] = ef!(get_boolean_array_elements as *const ());
        t[184] = ef!(get_byte_array_elements as *const ());
        t[185] = ef!(get_char_array_elements as *const ());
        t[186] = ef!(get_short_array_elements as *const ());
        t[187] = ef!(get_int_array_elements as *const ());
        t[188] = ef!(get_long_array_elements as *const ());
        t[189] = ef!(get_float_array_elements as *const ());
        t[190] = ef!(get_double_array_elements as *const ());
        t[191] = ef!(release_boolean_array_elements as *const ());
        t[192] = ef!(release_byte_array_elements as *const ());
        t[193] = ef!(release_char_array_elements as *const ());
        t[194] = ef!(release_short_array_elements as *const ());
        t[195] = ef!(release_int_array_elements as *const ());
        t[196] = ef!(release_long_array_elements as *const ());
        t[197] = ef!(release_float_array_elements as *const ());
        t[198] = ef!(release_double_array_elements as *const ());
        t[199] = ef!(get_boolean_array_region as *const ());
        t[200] = ef!(get_byte_array_region as *const ());
        t[201] = ef!(get_char_array_region as *const ());
        t[202] = ef!(get_short_array_region as *const ());
        t[203] = ef!(get_int_array_region as *const ());
        t[204] = ef!(get_long_array_region as *const ());
        t[205] = ef!(get_float_array_region as *const ());
        t[206] = ef!(get_double_array_region as *const ());
        t[207] = ef!(set_boolean_array_region as *const ());
        t[208] = ef!(set_byte_array_region as *const ());
        t[209] = ef!(set_char_array_region as *const ());
        t[210] = ef!(set_short_array_region as *const ());
        t[211] = ef!(set_int_array_region as *const ());
        t[212] = ef!(set_long_array_region as *const ());
        t[213] = ef!(set_float_array_region as *const ());
        t[214] = ef!(set_double_array_region as *const ());
        t[215] = ef!(register_natives as *const ());
        t[216] = ef!(ret0 as *const ());
        t[217] = ef!(ret0 as *const ());
        t[218] = ef!(ret0 as *const ());
        t[219] = ef!(get_java_vm as *const ());
        t[220] = ef!(get_string_region as *const ());
        t[221] = ef!(get_string_utf_region as *const ());
        t[222] = ef!(get_primitive_array_critical as *const ());
        t[223] = ef!(release_primitive_array_critical as *const ());
        t[224] = ef!(get_string_units as *const ());
        t[225] = ef!(release_string_units as *const ());
        t[226] = ef!(new_ref as *const ());
        t[227] = ef!(ret0 as *const ());
        t[228] = ef!(exception_check as *const ());
        t[229] = ef!(new_direct_byte_buffer as *const ());
        t[230] = ef!(get_direct_buffer_address as *const ());
        t[231] = ef!(get_direct_buffer_capacity as *const ());
        t[232] = ef!(ret1 as *const ());

        JAVAVM_TABLE[3] = ef!(ret0 as *const ()); // DestroyJavaVM
        JAVAVM_TABLE[4] = ef!(vm_attach as *const ());
        JAVAVM_TABLE[5] = ef!(vm_detach as *const ()); // DetachCurrentThread
        JAVAVM_TABLE[6] = ef!(vm_get_env as *const ());
        JAVAVM_TABLE[7] = ef!(vm_attach as *const ());

        let mut names = hashbrown::HashMap::new();
        for (i, n) in [
            (4, "GetVersion"),
            (6, "FindClass"),
            (13, "Throw"),
            (14, "ThrowNew"),
            (15, "ExceptionOccurred"),
            (16, "ExceptionDescribe"),
            (17, "ExceptionClear"),
            (20, "PopLocalFrame"),
            (21, "NewLocalRef"),
            (24, "IsSameObject"),
            (25, "NewGlobalRef"),
            (27, "AllocObject"),
            (31, "GetObjectClass"),
            (32, "IsInstanceOf"),
            (33, "GetMethodID"),
            (36, "CallObjectMethodA"),
            (39, "CallBooleanMethodA"),
            (42, "CallByteMethodA"),
            (45, "CallCharMethodA"),
            (48, "CallShortMethodA"),
            (51, "CallIntMethodA"),
            (54, "CallLongMethodA"),
            (57, "CallFloatMethodA"),
            (60, "CallDoubleMethodA"),
            (63, "CallVoidMethodA"),
            (94, "GetFieldID"),
            (95, "GetObjectField"),
            (100, "GetIntField"),
            (104, "SetObjectField"),
            (113, "GetStaticMethodID"),
            (116, "CallStaticObjectMethodA"),
            (143, "CallStaticVoidMethodA"),
            (144, "GetStaticFieldID"),
            (145, "GetStaticObjectField"),
            (154, "SetStaticObjectField"),
            (163, "NewString"),
            (164, "GetStringLength"),
            (167, "NewStringUTF"),
            (168, "GetStringUTFLength"),
            (169, "GetStringUTFChars"),
            (170, "ReleaseStringUTFChars"),
            (171, "GetArrayLength"),
            (172, "NewObjectArray"),
            (173, "GetObjectArrayElement"),
            (174, "SetObjectArrayElement"),
            (184, "GetByteArrayElements"),
            (187, "GetIntArrayElements"),
            (192, "ReleaseByteArrayElements"),
            (195, "ReleaseIntArrayElements"),
            (200, "GetByteArrayRegion"),
            (203, "GetIntArrayRegion"),
            (208, "SetByteArrayRegion"),
            (211, "SetIntArrayRegion"),
            (215, "RegisterNatives"),
            (219, "GetJavaVM"),
            (228, "ExceptionCheck"),
            (229, "NewDirectByteBuffer"),
            (230, "GetDirectBufferAddress"),
            (231, "GetDirectBufferCapacity"),
        ] {
            let p = JNI_TABLE[i] as usize;
            if p != ef!(unimpl as *const ()) as usize {
                names.insert(p, n);
            }
        }
        let _ = ENV_NAMES.set(names);

        // Every table entry is a host fn that guest code calls while
        // TPIDR_EL0 points at the guest TCB — wrap each in a thunk
        // that restores the host pthread block for the call's
        // duration (libSystem's TPIDR-keyed per-thread state —
        // malloc magazine, TSD, stack_chk_guard — faults on the
        // guest TCB; observed as wild derefs inside the first call).
        for s in JNI_TABLE.iter_mut().chain(JAVAVM_TABLE.iter_mut()) {
            if *s != 0 {
                *s = crate::native::host_thunk(*s as usize) as u64;
            }
        }

        // Varargs entries (Call*Method, CallNonvirtual*Method,
        // NewObject): each is a thunk → register-spill stub → Rust
        // dispatcher. `va_thunk` already includes the outer TLS-swap
        // thunk, so these are stored after the wrap loop.
        let t = &mut JNI_TABLE;
        for i in [34, 37, 40, 43, 46, 49, 52, 55, 58, 61] {
            t[i] = crate::native::va_thunk(callv_dispatch as *const () as usize, 0) as u64;
        }
        for i in [35, 38, 41, 44, 47, 50, 53, 56, 59, 62] {
            t[i] = crate::native::host_thunk(callv_v as *const () as usize) as u64;
        }
        for i in [64, 67, 70, 73, 76, 79, 82, 85, 88, 91] {
            t[i] = crate::native::va_thunk(callv_dispatch as *const () as usize, 1) as u64;
        }
        for i in [65, 68, 71, 74, 77, 80, 83, 86, 89, 92] {
            t[i] = crate::native::host_thunk(callnv_v as *const () as usize) as u64;
        }
        for i in [66, 69, 72, 75, 78, 81, 84, 87, 90, 93] {
            t[i] = crate::native::host_thunk(callnv_a as *const () as usize) as u64;
        }
        for i in [114, 117, 120, 123, 126, 129, 132, 135, 138, 141] {
            t[i] = crate::native::va_thunk(callv_dispatch as *const () as usize, 3) as u64;
        }
        t[28] = crate::native::va_thunk(callv_dispatch as *const () as usize, 2) as u64;
        t[29] = crate::native::host_thunk(new_object_v as *const () as usize) as u64;
        t[30] = crate::native::host_thunk(new_object_a as *const () as usize) as u64;
        t[10] = crate::native::host_thunk(get_superclass as *const () as usize) as u64;
        t[11] = crate::native::host_thunk(is_assignable_from as *const () as usize) as u64;
        for i in [5, 7, 8, 9, 12, 18] {
            t[i] = crate::native::host_thunk(ret0 as *const () as usize) as u64;
        }
    });
}

// ---------- small helpers ----------

extern "C" fn ret0() -> u64 {
    env_enter("ret0");
    0
}
extern "C" fn ret1() -> u64 {
    env_enter("ret1");
    1
}

pub(crate) fn cstr_ro(p: u64) -> String {
    if p == 0 {
        return String::new();
    }
    let mut s = Vec::new();
    let mut q = p as *const u8;
    unsafe {
        while *q != 0 {
            s.push(*q);
            q = q.add(1);
            // JNI strings are NUL-terminated and can legitimately be large
            // (JSON payloads, base64 blobs); the cap only guards against a
            // bad pointer walking forever through mapped memory.
            if s.len() > 16 * 1024 * 1024 {
                eprintln!("[jni] cstr_ro runaway at {p:#x} ({}+ bytes)", s.len());
                break;
            }
        }
    }
    String::from_utf8_lossy(&s).into_owned()
}

/// decode a jmethodID / jfieldID
fn mid_of(id: u64) -> Option<GIdx> {
    vm().jni_mids.get(id.checked_sub(1)? as usize).copied()
}

/// `jni_mids` entries with this tag index `jni_named` instead of the
/// dex method table — `GetMethodID` on host/JDK classes whose methods
/// only exist as builtins (Class.getDeclaredMethods, Field.get, …).
pub(crate) const GX_NAMED: GIdx = 1 << 63;

fn named_of(midx: GIdx) -> Option<(String, String, String)> {
    (midx & GX_NAMED != 0)
        .then(|| vm().jni_named.get((midx & !GX_NAMED) as usize).cloned())
        .flatten()
}
fn fid_of(id: u64) -> Option<GIdx> {
    vm().jni_fids.get(id.checked_sub(1)? as usize).copied()
}

/// jvalue → V by param descriptor char.
fn jval(slot: u64, desc: &str) -> V {
    match desc {
        "Z" | "B" | "C" | "S" | "I" => V::I32(slot as u32 as i32),
        "J" => V::I64(slot as i64),
        "F" => V::F32(f32::from_bits(slot as u32)),
        "D" => V::F64(f64::from_bits(slot)),
        _ => V::Ref(slot as u32),
    }
}

fn v_to_u64(v: V) -> u64 {
    match v {
        V::Ref(h) => h as u64,
        V::I32(i) => i as u32 as u64,
        V::I64(i) => i as u64,
        V::F32(f) => f.to_bits() as u64,
        V::F64(f) => f.to_bits(),
    }
}

/// Method proto params of a dex method id.
fn method_params(midx: GIdx) -> (String, Vec<String>, String) {
    if let Some((owner, _, sig)) = named_of(midx) {
        return (owner, split_params(&sig), sig_return(&sig));
    }
    let v = vm();
    let Some(d) = v.dex_of(midx) else {
        return (String::new(), Vec::new(), String::new());
    };
    let Ok(m) = d.method(gl(midx)) else {
        return (String::new(), Vec::new(), String::new());
    };
    let class = d.type_descriptor(m.class_idx as u32).unwrap_or_default();
    let sig = proto_sig(d, m.proto_idx as u32).unwrap_or_default();
    (class, split_params(&sig), sig_return(&sig))
}

fn split_params(sig: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(p) = sig.strip_prefix('(').and_then(|s| s.split(')').next()) else {
        return out;
    };
    let mut cur = String::new();
    let mut in_ref = false;
    for c in p.chars() {
        cur.push(c);
        match c {
            'L' if !in_ref => in_ref = true,
            ';' if in_ref => {
                in_ref = false;
                out.push(std::mem::take(&mut cur));
            }
            '[' => {}
            _ if !in_ref => {
                out.push(std::mem::take(&mut cur));
            }
            _ => {}
        }
    }
    out
}

fn sig_return(sig: &str) -> String {
    sig.split(')').nth(1).unwrap_or("V").to_string()
}

/// Collapse an interpreter result into a JNI return while preserving
/// guest throwables in the env's pending-exception slot. Native code
/// observes the zero/null return and can inspect or clear it through
/// ExceptionOccurred/ExceptionCheck/ExceptionClear.
fn jni_rt<T>(v: &mut Vm, r: Rt<T>) -> Option<T> {
    match r {
        Ok(x) => Some(x),
        Err(E::Throw(h)) => {
            set_current_pending_exc(v, h);
            None
        }
        Err(E::Vm(_)) => None,
    }
}

/// Invoke a dex/host method through the interpreter.
fn call_obj(obj: u64, mid: u64, args: &[V], is_static: bool) -> Option<V> {
    let g = mid_of(mid)?;
    let mut v = vm();
    if let Some((owner, name, sig)) = named_of(g) {
        if !is_static && name == "<init>" {
            // Constructor overloads commonly share arity (`String(String)`
            // and `String(byte[])`), so the by-name compatibility fallback
            // must keep the JNI signature instead of re-resolving loosely.
            let mut a = Vec::with_capacity(args.len() + 1);
            a.push(V::Ref(obj as u32));
            a.extend_from_slice(args);
            let r = jdk::call(&mut v, &owner, &name, &sig, &a);
            if crate::dbg_flag("OVELO_CALLVDBG") {
                eprintln!("[callv] ctor {owner}::{name}{sig} -> {:?}", r.as_ref().map(|x| x.is_some()).map_err(|_| "err"));
            }
            return jni_rt(&mut v, r).flatten().flatten();
        }
        if is_static {
            // A named static id exists only because no exact dex method
            // resolved for this signature. Static calls do not dispatch
            // dynamically, so the signature-exact builtin surface is the
            // correct target; by-name fallback conflates overloads.
            let r = jdk::call(&mut v, &owner, &name, &sig, args);
            if crate::dbg_flag("OVELO_JNIDBG") {
                eprintln!("[jni] static {owner}::{name}{sig} -> {:?}", r.as_ref().map(|x| x.is_some()).map_err(|_| "err"));
            }
            return jni_rt(&mut v, r).flatten().flatten();
        }
        let params = split_params(&sig);
        let pref: Vec<&str> = params.iter().map(String::as_str).collect();
        let res = v.call_virtual_sig_exact_rt(obj as u32, &name, &pref, &sig, args);
        if crate::dbg_flag("OVELO_JNIDBG") {
            eprintln!(
                "[jni] call {owner}::{name}{sig} obj={obj:#x} -> {:?}",
                res.as_ref().map(|x| x.is_some()).map_err(|_| "err")
            );
        }
        return jni_rt(&mut v, res).flatten();
    }
    let kind = if is_static {
        crate::InvokeKind::Static
    } else {
        crate::InvokeKind::Virtual
    };
    let mut a = Vec::with_capacity(args.len() + 1);
    if !is_static {
        a.push(V::Ref(obj as u32));
    }
    a.extend_from_slice(args);
    let r = v.invoke_pub(g, a, kind);
    jni_rt(&mut v, r).flatten()
}

/// `CallNonvirtual*Method`: invoke the exact method `mid` resolves to
/// (found on the caller-supplied `clazz`) — the object's override must
/// NOT win, or a `super.foo()` through JNI recurses forever.
fn call_obj_direct(obj: u64, mid: u64, args: &[V]) -> Option<V> {
    let g = mid_of(mid)?;
    let mut v = vm();
    if let Some((owner, name, sig)) = named_of(g) {
        // A named id means no exact dex implementation resolved when the
        // id was registered, so CallNonvirtual targets the builtin surface
        // directly. In particular it must not re-dispatch virtually to an
        // override on the receiver's subclass.
        let mut a = Vec::with_capacity(args.len() + 1);
        a.push(V::Ref(obj as u32));
        a.extend_from_slice(args);
        let r = jdk::call(&mut v, &owner, &name, &sig, &a);
        return jni_rt(&mut v, r).flatten().flatten();
    }
    let mut a = Vec::with_capacity(args.len() + 1);
    a.push(V::Ref(obj as u32));
    a.extend_from_slice(args);
    let r = v.invoke_pub(g, a, crate::InvokeKind::Direct);
    jni_rt(&mut v, r).flatten()
}

/// Method-id registration: name+sig on `clazz` (a jclass handle) → id.
fn find_method_id(clazz: u64, name_p: u64, sig_p: u64) -> u64 {
    let name = cstr_ro(name_p);
    let sig = cstr_ro(sig_p);
    if crate::dbg_flag("OVELO_JNIDBG") {
        eprintln!("[jni] GetMethodID {name}{sig} clazz={clazz:#x}");
    }
    let params = split_params(&sig);
    let pref: Vec<&str> = params.iter().map(String::as_str).collect();
    let mut v = vm();
    // A `class_obj` Host mirror (FindClass of a non-dex type) names its
    // type by descriptor — resolve THAT, not the `java.lang.Class` box.
    let desc = (clazz != 0)
        .then(|| crate::jdk::class_desc_of(&v, clazz as u32))
        .flatten();
    let ci = desc
        .as_deref()
        .and_then(|d| v.type_index_of(d))
        .or_else(|| {
            (clazz != 0)
                .then(|| v.class_for_jclass(clazz as u32))
                .flatten()
        });
    match ci.and_then(|ci| v.find_method_on_chain_sig(ci, &name, &pref).ok().flatten()) {
        Some(g) => {
            v.jni_mids.push(g);
            v.jni_mids.len() as u64
        }
        _ => {
            // Host/JDK class (java.lang.Class reflection and friends):
            // the method isn't on a dex chain but the builtin surface
            // can still answer it — register a by-name mid so the
            // cached jmethodID stays usable (Godot's JNISingleton
            // resolves its whole Java surface this way).
            let owner = desc.unwrap_or_else(|| {
                ci.and_then(|ci| v.type_desc_of(ci).ok())
                    .unwrap_or_default()
            });
            v.jni_named.push((owner.clone(), name.clone(), sig.clone()));
            let idx = (v.jni_named.len() - 1) as u64;
            v.jni_mids.push(GX_NAMED | idx);
            if crate::dbg_flag("OVELO_JNIDBG") {
                eprintln!("[jni] GetMethodID named {owner}::{name}{sig}");
            }
            v.jni_mids.len() as u64
        }
    }
}

fn find_field_id(clazz: u64, name_p: u64, sig_p: u64, is_static: bool) -> u64 {
    let name = cstr_ro(name_p);
    let sig = cstr_ro(sig_p);
    if crate::dbg_flag("OVELO_JNIDBG") {
        eprintln!("[jni] GetFieldID {name} clazz={clazz:#x}");
    }
    let mut v = vm();
    // Same as find_method_id: a Host class mirror names its type.
    let desc = (clazz != 0)
        .then(|| crate::jdk::class_desc_of(&v, clazz as u32))
        .flatten();
    let ci = desc
        .as_deref()
        .and_then(|d| v.type_index_of(d))
        .or_else(|| {
            (clazz != 0)
                .then(|| v.class_for_jclass(clazz as u32))
                .flatten()
        });
    if let Some(g) = ci.and_then(|ci| v.find_field_by_name(ci, &name, is_static, Some(&sig))) {
        if crate::dbg_flag("OVELO_JNIDBG") && is_static {
            eprintln!("[jni] GetStaticFieldID real {name}{sig}");
        }
        v.jni_fids.push(g);
        return v.jni_fids.len() as u64;
    }
    // Framework classes are host-implemented rather than dex-defined,
    // but app bytecode still carries external field references for
    // them (for example CharArrayBuffer.data). JNI lookup can use
    // those references directly so native writers and guest iget/iput
    // share the same storage slot.
    if !is_static {
        if let Some(g) = desc.as_ref().and_then(|d| {
            v.fields_by_sig
                .get(&(d.clone(), name.clone(), sig.clone()))
                .copied()
        }) {
            let g = v.canon_field(g);
            v.jni_fids.push(g);
            return v.jni_fids.len() as u64;
        }
        // No dex reference exists when only native code touches the
        // field (`FileDescriptor.descriptor` is written/read purely
        // inside JNI syscall libs). Object field storage is keyed by
        // the fid bits alone, so a stable named ref works the same as
        // for statics — as long as repeat lookups dedup to one slot.
        let owner = desc.clone().unwrap_or_default();
        if let Some(idx) = v
            .jni_named_fields
            .iter()
            .position(|(o, n, t)| *o == owner && *n == name && *t == sig)
        {
            v.jni_fids.push(GX_NAMED | idx as u64);
            return v.jni_fids.len() as u64;
        }
        v.jni_named_fields.push((owner, name.clone(), sig.clone()));
        let idx = (v.jni_named_fields.len() - 1) as u64;
        v.jni_fids.push(GX_NAMED | idx);
        return v.jni_fids.len() as u64;
    }
    let Some(ci) = ci else { return 0 };
    if is_static {
        let owner = desc.unwrap_or_else(|| v.type_desc_of(ci).ok().unwrap_or_default());
        v.jni_named_fields
            .push((owner.clone(), name.clone(), sig.clone()));
        let idx = (v.jni_named_fields.len() - 1) as u64;
        v.jni_fids.push(GX_NAMED | idx);
        if crate::dbg_flag("OVELO_JNIDBG") {
            eprintln!("[jni] GetFieldID named {owner}::{name}{sig}");
        }
        return v.jni_fids.len() as u64;
    }
    eprintln!("[jni] GetFieldID miss {name}");
    0
}

// ---------- env function impls ----------

extern "C" fn get_version(_e: u64) -> u64 {
    env_enter("get_version");
    0x0001_0008
}

extern "C" fn find_class(_e: u64, name_p: u64) -> u64 {
    env_enter("find_class");
    let name = cstr_ro(name_p);
    let dbg = crate::dbg_flag("OVELO_JNIDBG");
    if dbg {
        eprintln!("[jni] FindClass {name}");
    }
    // JNI accepts either binary names ("java/lang/String" or
    // "java.lang.String") or type descriptors ("[B", "Ljava/lang/String;").
    let desc = if name.starts_with('[')
        || (name.starts_with('L') && name.ends_with(';'))
        || (name.len() == 1 && "ZBCSIJFDV".contains(name.as_str()))
    {
        name.clone()
    } else {
        format!("L{};", name.replace('.', "/"))
    };
    let mut v = vm();
    if dbg {
        eprintln!("[jni]   type_index_of..");
    }
    let ci = v.type_index_of(&desc);
    if dbg {
        eprintln!("[jni]   ci={ci:?} -> mirror..");
    }
    match ci {
        Some(ci) => {
            let h = v.class_mirror(ci) as u64;
            if dbg {
                eprintln!("[jni]   mirror={h:#x}");
            }
            h
        }
        None => {
            // Descriptors with no dex type resolve as Class objects only
            // for things that must exist (array types "[B", primitives)
            // or prefixes the runtime hosts — the same whitelist
            // `Class.forName` uses. Arbitrary names return null so a
            // native library can detect a genuinely missing class
            // (conscrypt et al. probe "[B"/"[C" unconditionally).
            let host_known = desc.starts_with('[')
                || (desc.len() == 1 && desc != "V")
                || [
                    "Ljava/",
                    "Ljavax/",
                    "Lsun/",
                    "Lcom/sun/",
                    "Landroid/",
                    "Ldalvik/",  // hidden-api helpers FindClass VMRuntime in JNI_OnLoad; exemptions are meaningless here but the class must resolve
                    "Lkotlin/",
                    "Lkotlinx/",
                    "Lorg/json/",
                    "Lorg/xmlpull/",
                    // Same narrowed set as Class.forName — the blanket
                    // org.apache prefix fabricated mirrors for genuinely
                    // absent optional deps (log4j) and broke reflection
                    // probing semantics.
                    "Lorg/apache/http/",
                    "Lorg/apache/commons/codec/",
                    "Lorg/apache/xml/",
                    "Lorg/apache/xpath/",
                    "Lorg/apache/xalan/",
                    "Lorg/apache/xerces/",
                    "Lorg/apache/harmony/",
                ]
                .iter()
                .any(|p| desc.starts_with(p));
            if !host_known {
                eprintln!("[jni] FindClass miss {desc}");
                return 0;
            }
            let V::Ref(h) = crate::jdk::class_obj(&mut v, desc.clone()) else {
                return 0;
            };
            h as u64
        }
    }
}

extern "C" fn throw(_e: u64, obj: u64) -> u64 {
    env_enter("throw");
    let mut v = vm();
    set_current_pending_exc(&mut v, obj as u32);
    0
}
extern "C" fn throw_new(_e: u64, clazz: u64, msg: u64) -> u64 {
    env_enter("throw_new");
    let m = cstr_ro(msg);
    eprintln!("[jni] ThrowNew {m}");
    let mut v = vm();
    // ThrowNew receives the exception class but no live constructor
    // invocation. The VM's internal throwable representation carries
    // descriptor+detail directly, which preserves the object identity
    // JNI callers expect from ExceptionOccurred.
    let desc = v
        .class_descriptor_of(clazz as u32)
        .filter(|d| d.starts_with('L'))
        .unwrap_or_else(|| "Ljava/lang/RuntimeException;".into());
    let h = v.heap.alloc(Obj::Throwable {
        descriptor: desc,
        detail: m,
        fields: Default::default(),
    });
    set_current_pending_exc(&mut v, h);
    0
}
extern "C" fn exception_occurred(_e: u64) -> u64 {
    env_enter("exception_occurred");
    let v = vm();
    u64::from(current_pending_exc(&v))
}
extern "C" fn exception_describe(_e: u64) -> u64 {
    env_enter("exception_describe");
    let v = vm();
    eprintln!(
        "[jni] ExceptionDescribe: pending={:#x}",
        current_pending_exc(&v)
    );
    0
}
extern "C" fn exception_clear(_e: u64) -> u64 {
    env_enter("exception_clear");
    let mut v = vm();
    clear_current_pending_exc(&mut v);
    0
}
extern "C" fn exception_check(_e: u64) -> u64 {
    env_enter("exception_check");
    let v = vm();
    u64::from(current_pending_exc(&v) != 0)
}

extern "C" fn pop_local_frame(_e: u64, obj: u64) -> u64 {
    env_enter("pop_local_frame");
    obj
}
extern "C" fn new_ref(_e: u64, obj: u64) -> u64 {
    env_enter("new_ref");
    obj
}
extern "C" fn is_same_object(_e: u64, a: u64, b: u64) -> u64 {
    env_enter("is_same_object");
    u64::from(a == b)
}

extern "C" fn alloc_object(_e: u64, clazz: u64) -> u64 {
    env_enter("alloc_object");
    let mut v = vm();
    let ci = v.heap.class_of(clazz as u32).unwrap_or(crate::GX_NONE);
    let h = v.heap.alloc(Obj::Instance {
                             slots: Box::default(),
        class_idx: ci,
        fields: hashbrown::HashMap::new(),
    });
    h as u64
}
extern "C" fn get_object_class(_e: u64, obj: u64) -> u64 {
    env_enter("get_object_class");
    let mut v = vm();
    if let Some(ci) = v.heap.class_of(obj as u32) {
        if v.type_desc_of(ci).is_ok() {
            return v.class_mirror(ci) as u64;
        }
    }
    let desc = crate::jdk::class_of(&v, V::Ref(obj as u32));
    match crate::jdk::class_obj(&mut v, desc) {
        V::Ref(h) => h as u64,
        _ => 0,
    }
}
extern "C" fn is_instance_of(_e: u64, obj: u64, clazz: u64) -> u64 {
    env_enter("is_instance_of");
    let v = vm();
    // jni-rs type bindings use IsInstanceOf on Class mirrors to verify
    // type hierarchies. A mirror's runtime class is java.lang.Class, so
    // use the represented type in that case.
    let sub = v
        .class_descriptor_of(obj as u32)
        .unwrap_or_else(|| crate::jdk::class_of(&v, V::Ref(obj as u32)));
    match v.class_descriptor_of(clazz as u32) {
        Some(sup) => u64::from(v.assignable_desc(&sub, &sup)),
        _ => 0,
    }
}

extern "C" fn get_method_id(_e: u64, clazz: u64, name_p: u64, sig_p: u64) -> u64 {
    env_enter("get_method_id");
    find_method_id(clazz, name_p, sig_p)
}
extern "C" fn get_static_method_id(_e: u64, clazz: u64, name_p: u64, sig_p: u64) -> u64 {
    env_enter("get_static_method_id");
    find_method_id(clazz, name_p, sig_p)
}
extern "C" fn get_field_id(_e: u64, clazz: u64, name_p: u64, sig_p: u64) -> u64 {
    env_enter("get_field_id");
    find_field_id(clazz, name_p, sig_p, false)
}
extern "C" fn get_static_field_id(_e: u64, clazz: u64, name_p: u64, sig_p: u64) -> u64 {
    env_enter("get_static_field_id");
    find_field_id(clazz, name_p, sig_p, true)
}

fn jargs(params: &[String], jvalues: u64) -> Vec<V> {
    params
        .iter()
        .enumerate()
        .map(|(i, d)| {
            jval(
                unsafe { ((jvalues + 8 * i as u64) as *const u64).read() },
                d,
            )
        })
        .collect()
}

macro_rules! call_a {
    ($name:ident, $wrap:expr) => {
        extern "C" fn $name(_e: u64, obj: u64, mid: u64, jvalues: u64) -> u64 {
            let Some(g) = mid_of(mid) else { return 0 };
            let (_, params, _) = method_params(g);
            let args = jargs(&params, jvalues);
            call_obj(obj, mid, &args, false).map($wrap).unwrap_or(0)
        }
    };
}
call_a!(call_object_method_a, |v: V| v_to_u64(v));
call_a!(call_boolean_method_a, |v: V| v_to_u64(v));
call_a!(call_byte_method_a, |v: V| v_to_u64(v));
call_a!(call_char_method_a, |v: V| v_to_u64(v));
call_a!(call_short_method_a, |v: V| v_to_u64(v));
call_a!(call_int_method_a, |v: V| v_to_u64(v));
call_a!(call_long_method_a, |v: V| v_to_u64(v));
call_a!(call_float_method_a, |v: V| v_to_u64(v));
call_a!(call_double_method_a, |v: V| v_to_u64(v));
extern "C" fn call_void_method_a(_e: u64, obj: u64, mid_: u64, jvalues: u64) -> u64 {
    env_enter("call_void_method_a");
    let Some(g) = mid_of(mid_) else { return 0 };
    let (_, params, _) = method_params(g);
    let args = jargs(&params, jvalues);
    call_obj(obj, mid_, &args, false);
    0
}

macro_rules! call_static_a {
    ($name:ident) => {
        extern "C" fn $name(_e: u64, _clazz: u64, mid: u64, jvalues: u64) -> u64 {
            let Some(g) = mid_of(mid) else { return 0 };
            let (_, params, _) = method_params(g);
            let args = jargs(&params, jvalues);
            call_obj(0, mid, &args, true).map(v_to_u64).unwrap_or(0)
        }
    };
}
call_static_a!(call_static_object_method_a);
call_static_a!(call_static_boolean_method_a);
call_static_a!(call_static_byte_method_a);
call_static_a!(call_static_char_method_a);
call_static_a!(call_static_short_method_a);
call_static_a!(call_static_int_method_a);
call_static_a!(call_static_long_method_a);
call_static_a!(call_static_float_method_a);
call_static_a!(call_static_double_method_a);
call_static_a!(call_static_void_method_a);

// ---------- varargs Call*Method / NewObject ----------

/// Arg streams for the register-spill stub: GP varargs land in saved
/// x3-x7 then the caller stack; FP varargs in saved d0-d7, then the
/// same stack stream (interleaved by argument order once registers
/// run out — stack index is shared).
struct VaRegs {
    gp: [u64; 5],
    gn: usize,
    fp: [u64; 8],
    stack: u64,
    gi: usize,
    fi: usize,
    si: usize,
}
impl VaRegs {
    unsafe fn next_gp(&mut self) -> u64 {
        if self.gi < self.gn {
            let v = self.gp[self.gi];
            self.gi += 1;
            v
        } else {
            let v = ((self.stack as *const u64).add(self.si)).read();
            self.si += 1;
            v
        }
    }
    unsafe fn next_fp(&mut self) -> u64 {
        if self.fi < 8 {
            let v = self.fp[self.fi];
            self.fi += 1;
            v
        } else {
            let v = ((self.stack as *const u64).add(self.si)).read();
            self.si += 1;
            v
        }
    }
}

fn va_jargs(params: &[String], va: &mut VaRegs) -> Vec<V> {
    params
        .iter()
        .map(|d| match d.as_str() {
            // C variadic promotion passes a jfloat as a double.
            "F" => V::F32(f64::from_bits(unsafe { va.next_fp() }) as f32),
            "D" => jval(unsafe { va.next_fp() }, d),
            _ => jval(unsafe { va.next_gp() }, d),
        })
        .collect()
}

/// Shared body for the varargs/`va_list`/`jvalue[]` call entries.
/// kind: 0 = Call*Method(env,obj,mid,..), 1 = CallNonvirtual*Method
/// (env,obj,clazz,mid,..), 2 = NewObject(env,clazz,mid,..).
fn callv_run(obj: u64, mid: u64, args: &[V], new_obj: u64, nv: bool) -> u64 {
    if mid_of(mid).is_none() {
        eprintln!("[jni] callv: bad mid {mid:#x}");
        return new_obj;
    }
    if new_obj != 0 {
        // NewObject: <init> is a void instance method on the fresh object.
        call_obj(new_obj, mid, args, false);
        // JNI constructors report failure by returning null with the
        // exception pending; handing out the half-built object lets
        // null-checking native code treat construction as successful.
        let v = vm();
        return if current_pending_exc(&v) == 0 { new_obj } else { 0 };
    }
    if nv {
        call_obj_direct(obj, mid, args).map(v_to_u64).unwrap_or(0)
    } else {
        call_obj(obj, mid, args, false).map(v_to_u64).unwrap_or(0)
    }
}

/// Register-dump varargs dispatcher — called by the `emit_va` stub with
/// a saved x0-x7 + d0-d7 buffer and the caller's stack-args pointer.
extern "C" fn callv_dispatch(regs: u64, stack: u64, kind: u64) -> u64 {
    env_enter("callv");
    unsafe {
        let r = regs as *const u64;
        let (obj_or_clazz, mid, gn) = match kind {
            1 => (r.add(1).read(), r.add(3).read(), 4usize), // env,obj,clazz,mid,...
            _ => (r.add(1).read(), r.add(2).read(), 5usize), // env,obj/clazz,mid,...
        };
        let gp_start = 8 - gn;
        let mut va = VaRegs {
            gp: [0; 5],
            gn,
            fp: [0; 8],
            stack,
            gi: 0,
            fi: 0,
            si: 0,
        };
        for (i, slot) in va.gp.iter_mut().enumerate().take(gn) {
            *slot = r.add(gp_start + i).read();
        }
        for (i, slot) in va.fp.iter_mut().enumerate() {
            *slot = r.add(8 + i).read();
        }
        let Some(g) = mid_of(mid) else {
            eprintln!("[jni] callv: bad mid {mid:#x}");
            return 0;
        };
        let dbgcv = crate::dbg_flag("OVELO_CALLVDBG");
        let mut mname = String::new();
        if dbgcv {
            #[allow(unused_mut)]
            let mut v = vm();
            mname = v.describe_method(g).to_string();
        }
        let (_, params, _) = method_params(g);
        let args = va_jargs(&params, &mut va);
        if dbgcv {
            eprintln!("[callv] {mname} args={:?}", &args[..args.len().min(6)]);
        }
        if kind == 3 {
            // CallStatic*Method: same register layout as instance kind 0
            // (env, clazz, mid, ...) — only the receiver/is_static differ.
            return call_obj(0, mid, &args, true).map(v_to_u64).unwrap_or(0);
        }
        if kind == 2 {
            // NewObject: allocate, run <init>, return the object.
            let mut v = vm();
            let Some(ci) = v.class_for_jclass(obj_or_clazz as u32) else {
                return 0;
            };
            let h = v.heap.alloc(Obj::Instance {
                                     slots: Box::default(),
                class_idx: ci,
                fields: hashbrown::HashMap::new(),
            }) as u64;
            drop(v);
            callv_run(0, mid, &args, h, false)
        } else {
            callv_run(obj_or_clazz, mid, &args, 0, kind == 1)
        }
    }
}

/// Bionic aarch64 `va_list`: {stack, gr_top, vr_top, gr_offs, vr_offs}
/// — 32 bytes, passed by reference. GP slots are 8B at gr_top+gr_offs
/// (offs ≤ 0, +8 each); VR slots are 16B at vr_top+vr_offs (+16 each);
/// past the end both streams continue on `stack` (8B each, sequential).
struct VaList {
    stack: u64,
    gr_top: u64,
    vr_top: u64,
    gr_offs: i64,
    vr_offs: i64,
}
impl VaList {
    unsafe fn load(p: u64) -> Self {
        let q = p as *const u64;
        // gr_offs/vr_offs are 4-byte ints at byte offsets 24 and 28.
        Self {
            stack: q.read(),
            gr_top: q.add(1).read(),
            vr_top: q.add(2).read(),
            gr_offs: ((p + 24) as *const i32).read() as i64,
            vr_offs: ((p + 28) as *const i32).read() as i64,
        }
    }
    unsafe fn next_gp(&mut self) -> u64 {
        if self.gr_offs < 0 {
            let v = ((self.gr_top as i64 + self.gr_offs) as *const u64).read();
            self.gr_offs += 8;
            v
        } else {
            let v = (self.stack as *const u64).read();
            self.stack += 8;
            v
        }
    }
    unsafe fn next_fp(&mut self) -> u64 {
        if self.vr_offs < 0 {
            let v = ((self.vr_top as i64 + self.vr_offs) as *const u64).read();
            self.vr_offs += 16;
            v
        } else {
            let v = (self.stack as *const u64).read();
            self.stack += 8;
            v
        }
    }
}

fn valist_jargs(params: &[String], va: &mut VaList) -> Vec<V> {
    params
        .iter()
        .map(|d| match d.as_str() {
            // C variadic promotion passes a jfloat as a double.
            "F" => V::F32(f64::from_bits(unsafe { va.next_fp() }) as f32),
            "D" => jval(unsafe { va.next_fp() }, d),
            _ => jval(unsafe { va.next_gp() }, d),
        })
        .collect()
}

extern "C" fn callv_v(_e: u64, obj: u64, mid: u64, va_p: u64) -> u64 {
    env_enter("callv_v");
    let Some(g) = mid_of(mid) else {
        return 0;
    };
    let (_, params, _) = method_params(g);
    let mut va = unsafe { VaList::load(va_p) };
    let args = valist_jargs(&params, &mut va);
    call_obj(obj, mid, &args, false).map(v_to_u64).unwrap_or(0)
}
extern "C" fn callnv_v(_e: u64, obj: u64, _clazz: u64, mid: u64, va_p: u64) -> u64 {
    env_enter("callnv_v");
    let Some(g) = mid_of(mid) else {
        return 0;
    };
    let (_, params, _) = method_params(g);
    let mut va = unsafe { VaList::load(va_p) };
    let args = valist_jargs(&params, &mut va);
    call_obj_direct(obj, mid, &args).map(v_to_u64).unwrap_or(0)
}
extern "C" fn callnv_a(_e: u64, obj: u64, _clazz: u64, mid: u64, jvalues: u64) -> u64 {
    env_enter("callnv_a");
    let Some(g) = mid_of(mid) else {
        return 0;
    };
    let (_, params, _) = method_params(g);
    let args = jargs(&params, jvalues);
    call_obj_direct(obj, mid, &args).map(v_to_u64).unwrap_or(0)
}

fn new_object_body(clazz: u64, mid: u64, args: &[V]) -> u64 {
    let mut v = vm();
    let Some(ci) = v.class_for_jclass(clazz as u32) else {
        return 0;
    };
    let h = v.heap.alloc(Obj::Instance {
                             slots: Box::default(),
        class_idx: ci,
        fields: hashbrown::HashMap::new(),
    }) as u64;
    drop(v);
    call_obj(h, mid, args, false);
    let v = vm();
    if current_pending_exc(&v) == 0 { h } else { 0 }
}
extern "C" fn new_object_v(_e: u64, clazz: u64, mid: u64, va_p: u64) -> u64 {
    env_enter("new_object_v");
    let Some(g) = mid_of(mid) else {
        return 0;
    };
    let (_, params, _) = method_params(g);
    let mut va = unsafe { VaList::load(va_p) };
    let args = valist_jargs(&params, &mut va);
    new_object_body(clazz, mid, &args)
}
extern "C" fn new_object_a(_e: u64, clazz: u64, mid: u64, jvalues: u64) -> u64 {
    env_enter("new_object_a");
    let Some(g) = mid_of(mid) else {
        return 0;
    };
    let (_, params, _) = method_params(g);
    let args = jargs(&params, jvalues);
    new_object_body(clazz, mid, &args)
}

extern "C" fn get_superclass(_e: u64, clazz: u64) -> u64 {
    env_enter("get_superclass");
    let mut v = vm();
    let Some(ci) = v.class_for_jclass(clazz as u32) else {
        return 0;
    };
    let Ok(own) = v.type_desc_of(ci) else {
        return 0;
    };
    let Some(sd) = v.super_desc(&own) else {
        return 0;
    };
    match v.type_index_of(&sd) {
        Some(s) => v.class_mirror(s) as u64,
        None => 0,
    }
}
extern "C" fn is_assignable_from(_e: u64, sub: u64, sup: u64) -> u64 {
    env_enter("is_assignable_from");
    let v = vm();
    match (
        v.class_descriptor_of(sub as u32),
        v.class_descriptor_of(sup as u32),
    ) {
        (Some(a), Some(b)) => {
            let r = v.assignable_desc(&a, &b);
            if crate::dbg_flag("OVELO_JNIDBG") {
                eprintln!("[jni] IsAssignableFrom {a} -> {b} = {r}");
            }
            u64::from(r)
        }
        x => {
            if crate::dbg_flag("OVELO_JNIDBG") {
                eprintln!("[jni] IsAssignableFrom unresolved {x:?}");
            }
            0
        }
    }
}

fn field_get_v(obj: u64, id: u64) -> V {
    let Some(g) = fid_of(id) else {
        return V::I32(0);
    };
    let v = vm();
    let f = v.canon_field(g);
    match v.heap.get(obj as u32) {
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
            fields.get(&f).copied().unwrap_or(V::I32(0))
        }
        _ => V::I32(0),
    }
}
fn field_set_v(obj: u64, id: u64, val: u64) {
    let Some(g) = fid_of(id) else { return };
    let mut v = vm();
    let f = v.canon_field(g);
    let val = match v.field_type_desc(f).as_deref() {
        Some("Z" | "B" | "C" | "S" | "I") => V::I32(val as i32),
        Some("J") => V::I64(val as i64),
        Some("F") => V::F32(f32::from_bits(val as u32)),
        Some("D") => V::F64(f64::from_bits(val)),
        Some(_) => V::Ref(val as u32),
        None => V::I64(val as i64),
    };
    v.write_instance_field(obj as u32, f, val);
}
fn static_get_v(_clazz: u64, id: u64) -> V {
    let Some(g) = fid_of(id) else {
        return V::I32(0);
    };
    if g & GX_NAMED != 0 {
        let mut v = vm();
        let Some((owner, name, sig)) = v.jni_named_fields.get((g & !GX_NAMED) as usize).cloned()
        else {
            return V::I32(0);
        };
        if owner == "Landroid/content/Context;" && name.ends_with("_SERVICE") {
            let service = match name.as_str() {
                "INPUT_METHOD_SERVICE" => "input_method",
                "WINDOW_SERVICE" => "window",
                "CLIPBOARD_SERVICE" => "clipboard",
                "ACTIVITY_SERVICE" => "activity",
                "ALARM_SERVICE" => "alarm",
                "NOTIFICATION_SERVICE" => "notification",
                "CONNECTIVITY_SERVICE" => "connectivity",
                "AUDIO_SERVICE" => "audio",
                "VIBRATOR_SERVICE" => "vibrator",
                "LAYOUT_INFLATER_SERVICE" => "layout_inflater",
                "POWER_SERVICE" => "power",
                "DISPLAY_SERVICE" => "display",
                "UI_MODE_SERVICE" => "uimode",
                "JOB_SCHEDULER_SERVICE" => "jobscheduler",
                _ => "",
            };
            return crate::jdk::jstr(&mut v, service);
        }
        // Host-implemented classes carry real static state the generic
        // stub must not invent: primitive-wrapper TYPE fields are the
        // primitive Class mirrors (jnidispatch's core-ID probing reads
        // Void.TYPE first and aborts JNI_OnLoad when the value is a
        // garbage stub), charset/byte-order singletons likewise. Serve
        // the host static table before falling back to stub objects.
        if let Some(val) = crate::jdk::sfield(&mut v, &owner, &name, &sig) {
            return val;
        }
        if sig.starts_with("()") || sig.starts_with('L') {
            return crate::jdk::stub_ret(&mut v, &sig);
        }
        return V::I32(0);
    }
    vm().sget_pub(g).unwrap_or(V::I32(0))
}
fn static_set_v(_clazz: u64, id: u64, val: u64) {
    let Some(g) = fid_of(id) else { return };
    let mut v = vm();
    // JNI hands every value across the boundary as a raw u64; the dex
    // static slot must carry the field-typed representation or the
    // guest sget reads garbage. Object fields in particular need the
    // heap-handle `Ref` form — storing the raw bits as I64 left JNA's
    // FFITypes pointers unreadable to dex bytecode (the `null receiver
    // on Pointer.share` chain after the variadic-ABI fix), exactly as
    // the instance-field path already converts (cont.5461).
    let f = v.canon_field(g);
    let typed = match v.field_type_desc(f).as_deref() {
        Some("Z" | "B" | "C" | "S" | "I") => V::I32(val as i32),
        Some("J") => V::I64(val as i64),
        Some("F") => V::F32(f32::from_bits(val as u32)),
        Some("D") => V::F64(f64::from_bits(val)),
        Some(_) => V::Ref(val as u32),
        None => V::I64(val as i64),
    };
    v.sput_pub(g, typed);
    if crate::dbg_flag("OVELO_JNIDBG") {
        let desc = v.field_type_desc(f).unwrap_or_default();
        let named = g & GX_NAMED != 0;
        eprintln!("[jni] sput#{id} named={named} type={desc} val={val:#x}");
    }
}

macro_rules! getf {
    ($n:ident) => {
        extern "C" fn $n(_e: u64, obj: u64, id: u64) -> u64 {
            v_to_u64(field_get_v(obj, id))
        }
    };
}
getf!(get_object_field);
getf!(get_boolean_field);
getf!(get_byte_field);
getf!(get_char_field);
getf!(get_short_field);
getf!(get_int_field);
getf!(get_long_field);
getf!(get_float_field);
getf!(get_double_field);

macro_rules! setf {
    ($n:ident) => {
        extern "C" fn $n(_e: u64, obj: u64, id: u64, val: u64) {
            field_set_v(obj, id, val)
        }
    };
}
setf!(set_object_field);
setf!(set_boolean_field);
setf!(set_byte_field);
setf!(set_char_field);
setf!(set_short_field);
setf!(set_int_field);
setf!(set_long_field);
setf!(set_float_field);
setf!(set_double_field);

macro_rules! gets {
    ($n:ident) => {
        extern "C" fn $n(_e: u64, clazz: u64, id: u64) -> u64 {
            v_to_u64(static_get_v(clazz, id))
        }
    };
}
gets!(get_static_object_field);
gets!(get_static_boolean_field);
gets!(get_static_byte_field);
gets!(get_static_char_field);
gets!(get_static_short_field);
gets!(get_static_int_field);
gets!(get_static_long_field);
gets!(get_static_float_field);
gets!(get_static_double_field);

macro_rules! sets {
    ($n:ident) => {
        extern "C" fn $n(_e: u64, clazz: u64, id: u64, val: u64) {
            static_set_v(clazz, id, val)
        }
    };
}
sets!(set_static_object_field);
sets!(set_static_boolean_field);
sets!(set_static_byte_field);
sets!(set_static_char_field);
sets!(set_static_short_field);
sets!(set_static_int_field);
sets!(set_static_long_field);
sets!(set_static_float_field);
sets!(set_static_double_field);

// ---------- strings ----------

fn jni_string(s: u64) -> Option<String> {
    jdk::sv(&vm(), V::Ref(s as u32))
}

extern "C" fn new_string_utf(_e: u64, p: u64) -> u64 {
    env_enter("new_string_utf");
    let s = cstr_ro(p);
    if crate::dbg_flag("OVELO_JNISTR") {
        eprintln!("[jnistr] new_string_utf {s:?}");
    }
    vm().heap.alloc_str(&s) as u64
}
extern "C" fn new_string(_e: u64, p: u64, len: u64) -> u64 {
    env_enter("new_string");
    if p == 0 || len > 16 * 1024 * 1024 {
        return 0;
    }
    let units = unsafe { std::slice::from_raw_parts(p as *const u16, len as usize) };
    let s = String::from_utf16_lossy(units);
    vm().heap.alloc_str(&s) as u64
}
extern "C" fn get_string_length(_e: u64, s: u64) -> u64 {
    env_enter("get_string_length");
    jni_string(s).map(|x| x.chars().count() as u64).unwrap_or(0)
}
extern "C" fn get_string_utf_length(_e: u64, s: u64) -> u64 {
    env_enter("get_string_utf_length");
    let Some(x) = jni_string(s) else {
        return 0;
    };
    // Modified UTF-8 byte count: NUL is 2 bytes and supplementary
    // characters are two 3-byte units, so this is not `x.len()`.
    x.encode_utf16()
        .map(|u| match u {
            0 => 2,
            1..=0x7F => 1,
            0x80..=0x7FF => 2,
            _ => 3,
        })
        .sum()
}
extern "C" fn get_string_utf_chars(_e: u64, s: u64, _copy: u64) -> u64 {
    env_enter("get_string_utf_chars");
    let Some(x) = jni_string(s) else {
        return 0;
    };
    let mut out = Vec::with_capacity(x.len() + 1);
    for u in x.encode_utf16() {
        mutf8_unit(&mut out, u);
    }
    let buf = libc_malloc(out.len() + 1) as *mut u8;
    if buf.is_null() {
        return 0;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(out.as_ptr(), buf, out.len());
        *buf.add(out.len()) = 0;
    }
    buf as u64
}
extern "C" fn release_string_utf_chars(_e: u64, _s: u64, p: u64) -> u64 {
    env_enter("release_string_utf_chars");
    if p != 0 {
        libc_free(p as usize);
    }
    0
}

/// `GetStringChars`/`GetStringCritical`: UTF-16 buffer, NUL-terminated.
extern "C" fn get_string_units(_e: u64, s: u64, _copy: u64) -> u64 {
    env_enter("get_string_units");
    let Some(x) = jni_string(s) else {
        return 0;
    };
    let u16s: Vec<u16> = x.encode_utf16().collect();
    let buf = libc_malloc((u16s.len() + 1) * 2) as *mut u16;
    if buf.is_null() {
        return 0;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(u16s.as_ptr(), buf, u16s.len());
        *buf.add(u16s.len()) = 0;
    }
    buf as u64
}
extern "C" fn release_string_units(_e: u64, _s: u64, p: u64) {
    env_enter("release_string_units");
    if p != 0 {
        libc_free(p as usize);
    }
}
extern "C" fn get_string_region(_e: u64, s: u64, start: u64, len: u64, buf: u64) {
    env_enter("get_string_region");
    let Some(x) = jni_string(s) else {
        return;
    };
    let u16s: Vec<u16> = x.encode_utf16().collect();
    if !crate::native::guest_dst_ok(buf as usize, len as usize * 2) {
        eprintln!("[guestptr] get_string_region: write {buf:#x}+{len}*2 not guest/stack/image");
        return;
    }
    for i in 0..len as usize {
        let v = u16s.get(start as usize + i).copied().unwrap_or(0);
        unsafe { *((buf + i as u64 * 2) as *mut u16) = v };
    }
}
/// One UTF-16 code unit in modified UTF-8 — each unit encodes
/// independently (surrogate pairs become two 3-byte sequences, never
/// merged), and NUL is 0xC0 0x80.
fn mutf8_unit(out: &mut Vec<u8>, u: u16) {
    match u {
        0 => out.extend_from_slice(&[0xC0, 0x80]),
        1..=0x7F => out.push(u as u8),
        0x80..=0x7FF => out.extend_from_slice(&[0xC0 | (u >> 6) as u8, 0x80 | (u & 0x3F) as u8]),
        _ => out.extend_from_slice(&[
            0xE0 | (u >> 12) as u8,
            0x80 | ((u >> 6) & 0x3F) as u8,
            0x80 | (u & 0x3F) as u8,
        ]),
    }
}

extern "C" fn get_string_utf_region(_e: u64, s: u64, start: u64, len: u64, buf: u64) {
    env_enter("get_string_utf_region");
    let Some(x) = jni_string(s) else {
        return;
    };
    let u16s: Vec<u16> = x.encode_utf16().collect();
    let lo = (start as usize).min(u16s.len());
    let hi = (start as usize + len as usize).min(u16s.len());
    let mut out = Vec::with_capacity((hi - lo) * 3);
    for &u in &u16s[lo..hi] {
        mutf8_unit(&mut out, u);
    }
    if !crate::native::guest_dst_ok(buf as usize, out.len()) {
        eprintln!(
            "[guestptr] get_string_utf_region: write {buf:#x}+{} not guest/stack/image",
            out.len()
        );
        return;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(out.as_ptr(), buf as *mut u8, out.len());
    }
}

// ---------- arrays ----------

fn arr_data(h: u32) -> Option<Vec<V>> {
    match vm().heap.get(h) {
        Some(Obj::Array { data, .. }) => Some(data.clone()),
        _ => None,
    }
}

extern "C" fn get_array_length(_e: u64, a: u64) -> u64 {
    env_enter("get_array_length");
    arr_data(a as u32).map(|d| d.len() as u64).unwrap_or(0)
}
extern "C" fn new_object_array(_e: u64, len: u64, _clazz: u64, init: u64) -> u64 {
    env_enter("new_object_array");
    let mut v = vm();
    let h = v.heap.alloc(Obj::Array {
        elem: "Ljava/lang/Object;".into(),
        data: vec![V::Ref(init as u32); len as usize],
    });
    h as u64
}
extern "C" fn get_object_array_element(_e: u64, a: u64, i: u64) -> u64 {
    env_enter("get_object_array_element");
    arr_data(a as u32)
        .and_then(|d| d.get(i as usize).copied())
        .map(v_to_u64)
        .unwrap_or(0)
}
extern "C" fn set_object_array_element(_e: u64, a: u64, i: u64, v: u64) {
    env_enter("set_object_array_element");
    if let Some(Obj::Array { data, .. }) = vm().heap.get_mut(a as u32) {
        if let Some(slot) = data.get_mut(i as usize) {
            *slot = V::Ref(v as u32);
        }
    }
}

macro_rules! new_arr {
    ($n:ident, $elem:expr, $v:expr) => {
        extern "C" fn $n(_e: u64, len: u64) -> u64 {
            let mut v = vm();
            let h = v.heap.alloc(Obj::Array {
                elem: $elem.into(),
                data: vec![$v; len as usize],
            });
            h as u64
        }
    };
}
new_arr!(new_boolean_array, "Z", V::I32(0));
new_arr!(new_byte_array, "B", V::I32(0));
new_arr!(new_char_array, "C", V::I32(0));
new_arr!(new_short_array, "S", V::I32(0));
new_arr!(new_int_array, "I", V::I32(0));
new_arr!(new_long_array, "J", V::I64(0));
new_arr!(new_float_array, "F", V::F32(0.0));
new_arr!(new_double_array, "D", V::F64(0.0));

/// element byte width for the typed array accessors
fn elem_size(h: u32) -> usize {
    match vm().heap.get(h) {
        Some(Obj::Array { elem, .. }) => match elem.as_str() {
            "J" | "D" => 8,
            "I" | "F" | "C" | "S" => match elem.as_str() {
                "C" | "S" => 2,
                _ => 4,
            },
            "Z" | "B" => 1,
            _ => 8,
        },
        _ => 8,
    }
}
fn elem_bits(v: V, size: usize) -> u64 {
    match (v, size) {
        (V::Ref(h), _) => h as u64,
        (V::I64(i), _) => i as u64,
        (V::F64(f), _) => f.to_bits(),
        (V::F32(f), _) => f.to_bits() as u64,
        (V::I32(i), 8) => i as u32 as u64,
        (V::I32(i), _) => i as u32 as u64 & ((1u64 << (size * 8)) - 1),
    }
}
fn bits_elem(bits: u64, elem: &str) -> V {
    match elem {
        "J" => V::I64(bits as i64),
        "D" => V::F64(f64::from_bits(bits)),
        "F" => V::F32(f32::from_bits(bits as u32)),
        _ => V::I32(bits as u32 as i32),
    }
}

// Elements are packed at their native width — a jint array hands the
// native a contiguous `int32_t*`, not an array of 8-byte slots.
fn get_elems(a: u64, _copy: u64) -> u64 {
    let h = a as u32;
    let Some(d) = arr_data(h) else { return 0 };
    let sz = elem_size(h);
    let buf = libc_malloc(d.len() * sz) as u64;
    for (i, v) in d.iter().enumerate() {
        // Exactly `sz` bytes per element — a u64 store would run past
        // the malloc'd block.
        unsafe {
            let bytes = elem_bits(*v, sz).to_le_bytes();
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), (buf + (i * sz) as u64) as *mut u8, sz);
        }
    }
    buf
}
fn release_elems(a: u64, buf: u64, mode: u64) {
    let h = a as u32;
    if mode != 2 {
        let sz = elem_size(h);
        if let Some(Obj::Array { data, elem }) = vm().heap.get_mut(h) {
            let e = elem.clone();
            for (i, slot) in data.iter_mut().enumerate() {
                // Read exactly `sz` bytes — a u64 read at a narrow
                // stride would touch memory past the buffer's end.
                let bits = unsafe {
                    let mut b = [0u8; 8];
                    std::ptr::copy_nonoverlapping(
                        (buf + (i * sz) as u64) as *const u8,
                        b.as_mut_ptr(),
                        sz,
                    );
                    u64::from_le_bytes(b)
                };
                *slot = bits_elem(bits & (u64::MAX >> (64 - sz * 8).min(63)), &e);
            }
        }
    }
    if mode != 1 && buf != 0 {
        libc_free(buf as usize);
    }
}

/// Buffers handed to guest code live in the guest zone — a guest-side
/// overrun then damages guest metadata, not the Rust heap.
/// Under OVELO_BUFDBG every allocation gets a magic tail that is
/// verified on free and on every env entry, naming the env call that
/// first saw an overrun.
fn libc_malloc(n: usize) -> usize {
    let dbg = crate::dbg_flag("OVELO_BUFDBG");
    if !dbg {
        return crate::native::guest_malloc(n);
    }
    let p = crate::native::guest_malloc(n + 8);
    if p == 0 {
        return 0;
    }
    // p+n isn't necessarily 8-aligned — use unaligned access.
    unsafe { ((p + n) as *mut u64).write_unaligned(0xdead_beef_cafe_f00d) };
    if let Ok(mut b) = bufs().lock() {
        b.insert(p, n);
    }
    p
}
fn libc_free(p: usize) {
    if p == 0 {
        return;
    }
    let n = bufs().lock().ok().and_then(|mut b| b.remove(&p));
    if let Some(n) = n {
        let m = unsafe { ((p + n) as *const u64).read_unaligned() };
        if m != 0xdead_beef_cafe_f00d {
            eprintln!(
                "[bufdbg] canary dead at {p:#x}+{n} on free; last env {}",
                last_env_get()
            );
        }
    }
    crate::native::guest_free(p)
}
fn bufs() -> &'static std::sync::Mutex<hashbrown::HashMap<usize, usize>> {
    static B: std::sync::OnceLock<std::sync::Mutex<hashbrown::HashMap<usize, usize>>> =
        std::sync::OnceLock::new();
    B.get_or_init(|| std::sync::Mutex::new(hashbrown::HashMap::new()))
}
fn check_buf_canaries(name: &'static str) {
    if std::env::var_os("OVELO_BUFDBG").is_none() {
        return;
    }
    if let Ok(b) = bufs().lock() {
        for (&p, &n) in b.iter() {
            let m = unsafe { ((p + n) as *const u64).read_unaligned() };
            if m != 0xdead_beef_cafe_f00d {
                eprintln!(
                    "[bufdbg] overrun: buf {p:#x}+{n} bad on entry to {name}; previous env {}",
                    last_env_get()
                );
            }
        }
    }
}

macro_rules! ga {
    ($n:ident) => {
        extern "C" fn $n(_e: u64, a: u64, copy: u64) -> u64 {
            get_elems(a, copy)
        }
    };
}
ga!(get_boolean_array_elements);
ga!(get_byte_array_elements);
ga!(get_char_array_elements);
ga!(get_short_array_elements);
ga!(get_int_array_elements);
ga!(get_long_array_elements);
ga!(get_float_array_elements);
ga!(get_double_array_elements);

macro_rules! ra {
    ($n:ident) => {
        extern "C" fn $n(_e: u64, a: u64, buf: u64, mode: u64) {
            release_elems(a, buf, mode)
        }
    };
}
ra!(release_boolean_array_elements);
ra!(release_byte_array_elements);
ra!(release_char_array_elements);
ra!(release_short_array_elements);
ra!(release_int_array_elements);
ra!(release_long_array_elements);
ra!(release_float_array_elements);
ra!(release_double_array_elements);

/// `GetPrimitiveArrayCritical` — same buffer contract as
/// `Get*ArrayElements`; libgdx uses it for its scratch float arrays.
extern "C" fn get_primitive_array_critical(_e: u64, a: u64, copy: u64) -> u64 {
    env_enter("get_primitive_array_critical");
    get_elems(a, copy)
}
extern "C" fn release_primitive_array_critical(_e: u64, a: u64, buf: u64, mode: u64) {
    env_enter("release_primitive_array_critical");
    release_elems(a, buf, mode)
}

fn get_region(a: u64, start: u64, len: u64, out: u64) {
    let h = a as u32;
    let Some(d) = arr_data(h) else { return };
    let sz = elem_size(h);
    if !crate::native::guest_dst_ok(out as usize, len as usize * sz) {
        eprintln!("[guestptr] get_region: write {out:#x}+{len}*{sz} not guest/stack/image");
        return;
    }
    for i in 0..len as usize {
        let v = d.get(start as usize + i).copied().unwrap_or(V::I32(0));
        // Write exactly `sz` bytes — a full u64 store at a narrower
        // stride spills into the caller's buffer past the last element.
        unsafe {
            let bytes = elem_bits(v, sz).to_le_bytes();
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), (out + (i * sz) as u64) as *mut u8, sz);
        }
    }
}
fn set_region(a: u64, start: u64, len: u64, inp: u64) {
    let h = a as u32;
    let sz = elem_size(h);
    if let Some(Obj::Array { data, elem }) = vm().heap.get_mut(h) {
        let e = elem.clone();
        for i in 0..len as usize {
            let bits = unsafe {
                let mut b = [0u8; 8];
                std::ptr::copy_nonoverlapping(
                    (inp + (i * sz) as u64) as *const u8,
                    b.as_mut_ptr(),
                    sz,
                );
                u64::from_le_bytes(b)
            };
            if let Some(slot) = data.get_mut(start as usize + i) {
                *slot = bits_elem(bits & (u64::MAX >> (64 - sz * 8).min(63)), &e);
            }
        }
    }
}

macro_rules! gr {
    ($n:ident) => {
        extern "C" fn $n(_e: u64, a: u64, start: u64, len: u64, out: u64) {
            get_region(a, start, len, out)
        }
    };
}
gr!(get_boolean_array_region);
gr!(get_byte_array_region);
gr!(get_char_array_region);
gr!(get_short_array_region);
gr!(get_int_array_region);
gr!(get_long_array_region);
gr!(get_float_array_region);
gr!(get_double_array_region);

macro_rules! sr {
    ($n:ident) => {
        extern "C" fn $n(_e: u64, a: u64, start: u64, len: u64, inp: u64) {
            set_region(a, start, len, inp)
        }
    };
}
sr!(set_boolean_array_region);
sr!(set_byte_array_region);
sr!(set_char_array_region);
sr!(set_short_array_region);
sr!(set_int_array_region);
sr!(set_long_array_region);
sr!(set_float_array_region);
sr!(set_double_array_region);

// ---------- misc ----------

extern "C" fn register_natives(_e: u64, clazz: u64, methods: u64, n: u64) -> u64 {
    env_enter("register_natives");
    if crate::dbg_flag("OVELO_JNIDBG") {
        eprintln!("[jni] RegisterNatives clazz={clazz:#x} n={n}");
    }
    let mut v = vm();
    let desc = v
        .class_for_jclass(clazz as u32)
        .and_then(|ci| v.type_desc_of(ci).ok())
        .unwrap_or_default();
    // RegisterNatives applies to the most recently loaded lib — the one
    // whose JNI_OnLoad is running.
    let Some(lib) = v.natives.last_mut() else {
        return 0;
    };
    for i in 0..n as usize {
        let (name_p, sig_p, fn_p) = unsafe {
            (
                ((methods + 24 * i as u64) as *const u64).read(),
                ((methods + 24 * i as u64 + 8) as *const u64).read(),
                ((methods + 24 * i as u64 + 16) as *const u64).read(),
            )
        };
        let name = cstr_ro(name_p);
        let sig = cstr_ro(sig_p);
        lib.registered
            .insert((desc.clone(), name, sig), fn_p as usize);
    }
    0
}

extern "C" fn get_java_vm(_e: u64, out: u64) -> u64 {
    env_enter("get_java_vm");
    if out != 0 {
        unsafe { *(out as *mut usize) = vm_ptr() };
    }
    0
}
extern "C" fn vm_get_env(_vm: u64, out: u64, _ver: u64) -> u64 {
    env_enter("vm_get_env");
    // (*penv) = the JNIEnv handle (cell holding the function table).
    if out != 0 {
        unsafe { *(out as *mut usize) = env_ptr() };
    }
    0
}
extern "C" fn vm_attach(_vm: u64, a: u64, _b: u64) -> u64 {
    env_enter("vm_attach");
    // AttachCurrentThread(vm, &env, args) — single-threaded VM:
    // every thread is the main thread, so just hand back JNIEnv*.
    if a != 0 {
        unsafe { *(a as *mut usize) = env_ptr() };
    }
    0
}

extern "C" fn vm_detach(_vm: u64) -> u64 {
    env_enter("vm_detach");
    // Detach discards the detaching thread's fallback JNI context. A
    // pending exception must die with that thread rather than surfacing
    // later in an unrelated Java/native invocation.
    let mut v = vm();
    clear_thread_pending_exc(&mut v);
    0
}

extern "C" fn new_direct_byte_buffer(_e: u64, addr: u64, cap: u64) -> u64 {
    env_enter("new_direct_byte_buffer");
    if !crate::native::guest_dst_ok(addr as usize, cap as usize) {
        eprintln!("[guestptr] new_direct_byte_buffer: {addr:#x}+{cap} not guest/stack/image");
    }
    let mut v = vm();
    let ci = v
        .type_index_of("Ljava/nio/ByteBuffer;")
        .unwrap_or(crate::GX_NONE);
    let mut fields = hashbrown::HashMap::new();
    fields.insert(jdk::P_DATA as u64, V::I64(addr as i64));
    fields.insert(jdk::P_FLAGS as u64, V::I64(cap as i64));
    let h = v.heap.alloc(Obj::Host {
        class_idx: ci,
        desc: "Ljava/nio/ByteBuffer;".into(),
        fields,
        state: HostState::Empty,
    });
    h as u64
}
extern "C" fn get_direct_buffer_address(_e: u64, buf: u64) -> u64 {
    env_enter("get_direct_buffer_address");
    jdk::pseudo_get(&vm(), buf as u32, jdk::P_DATA)
        .map(v_to_u64)
        .unwrap_or(0)
}
extern "C" fn get_direct_buffer_capacity(_e: u64, buf: u64) -> u64 {
    env_enter("get_direct_buffer_capacity");
    jdk::pseudo_get(&vm(), buf as u32, jdk::P_FLAGS)
        .map(v_to_u64)
        .unwrap_or(0)
}

// ---------- Java → native dispatch ----------

/// JNI name mangling per spec (short and long forms).
fn mangle(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '/' | '.' => out.push('_'),
            '_' => out.push_str("_1"),
            ';' => out.push_str("_2"),
            '[' => out.push_str("_3"),
            c if c.is_alphanumeric() => out.push(c),
            c => out.push_str(&format!("_0{:04x}", c as u32)),
        }
    }
    out
}

/// Find the native implementation of a dex method in loaded libs:
/// `Java_` symbol first, then the RegisterNatives table.
pub(crate) fn native_addr(vm: &Vm, class: &str, name: &str, sig: &str) -> Option<usize> {
    let cls = class.trim_start_matches('L').trim_end_matches(';');
    let short = format!("Java_{}_{}", mangle(cls), mangle(name));
    let params = split_params(sig).concat();
    let long = format!("{short}__{}", mangle(&params));
    for lib in &vm.natives {
        if let Some(&a) = lib.exports.get(&short).or_else(|| lib.exports.get(&long)) {
            return Some(a);
        }
        if let Some(&a) =
            lib.registered
                .get(&(class.to_string(), name.to_string(), sig.to_string()))
        {
            return Some(a);
        }
    }
    None
}

/// `System.loadLibrary(name)` / `Runtime.load(path)`: pull the arm64
/// `.so` out of the APK, map it, run initializers, then `JNI_OnLoad`.
/// libGDX's loader tries `lib<name>arm64.so` before `lib<name>.so`, so
/// both spellings are candidates; `load()`'s absolute path reduces to
/// its basename inside `lib/arm64-v8a/`.
pub(crate) fn load_native_lib(vm: &mut Vm, arg: &str, absolute: bool) -> Rt<Option<usize>> {
    init_tables();
    // Publish the VM before any native code runs: library constructors
    // and JNI_OnLoad can spawn guest threads that attach and call env
    // functions before the first method-invocation `with_vm` — foreign
    // threads have no TLS binding and read exactly this fallback (a
    // null read hard-panics; rsdroid's logging init hit it).
    FALLBACK_VM.store(vm as *mut Vm as usize, std::sync::atomic::Ordering::Release);
    crate::native::set_file_roots(
        &vm.guest_root,
        &vm.external_root,
        vm.guest_package.as_deref(),
    );
    let cands: Vec<String> = if absolute {
        let base = arg.rsplit('/').next().unwrap_or(arg);
        vec![format!("lib/arm64-v8a/{base}")]
    } else {
        let stripped = arg.strip_suffix("arm64").unwrap_or(arg);
        vec![
            format!("lib/arm64-v8a/lib{arg}.so"),
            format!("lib/arm64-v8a/lib{stripped}.so"),
        ]
    };
    let found = vm
        .apk_res
        .as_ref()
        .and_then(|r| cands.iter().find_map(|p| r.read(p).map(|b| (p.clone(), b))));
    let Some((path, bytes)) = found else {
        eprintln!("[jni] loadLibrary {arg}: no arm64 .so in apk");
        return Ok(None);
    };
    // libglide-webp's JNI_OnLoad corrupts the host heap (native code
    // shares our address space; crash surfaces in a later host malloc
    // ~50% of runs). PNG thumbnails never reach the webp decoder, so
    // skipping loses nothing; OVELO_SKIP_LIBS adds more lib names
    // (comma-separated substring match), OVELO_NO_SKIP_LIBS=1 disables.
    let skip: Vec<String> = std::env::var("OVELO_SKIP_LIBS")
        .map(|s| {
            s.split(',')
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .collect()
        })
        .unwrap_or_default();
    // libgojni (gomobile): the Go runtime boots on load and dies at the
    // raw-syscall wall (cont.7495 — svc interposition does not exist),
    // killing the whole process before any guest code runs. Its entire
    // JNI surface used by feeder (parseBodyBytes/parseBodyString) is
    // host-implemented in jdk::gofeed, so skipping loses nothing and
    // saves the app.
    let inherently_unloadable = path.contains("glide-webp") || path.contains("libgojni");
    let denied = if crate::dbg_flag("OVELO_NO_SKIP_LIBS") {
        skip.iter().any(|n| path.contains(n.as_str()))
    } else {
        inherently_unloadable || skip.iter().any(|n| path.contains(n.as_str()))
    };
    if denied {
        eprintln!("[jni] loadLibrary {arg}: {path} skipped (denylist)");
        return Ok(None);
    }
    // DT_NEEDED deps live beside the requested lib in the APK; each
    // dep is mapped before the dependent so its exports are in the
    // global scope when the dependent relocates.
    let libs = {
        let res = vm.apk_res.as_ref();
        if let Some(r) = res {
            crate::native::set_apk_reader(&**r as *const _ as usize);
        }
        let mut lookup = |soname: &str| -> Option<Vec<u8>> {
            res.and_then(|r| r.read(&format!("lib/arm64-v8a/{soname}")))
        };
        match crate::native::load_tree(&path, &bytes, &mut lookup) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[jni] load_so {path}: {e}");
                return Ok(None);
            }
        }
    };
    let mut libs = libs;
    let Some(lib) = libs.pop() else {
        // Soname already mapped (e.g. as a dep of an earlier lib) —
        // JNI_OnLoad runs once per image, so nothing to do.
        eprintln!("[jni] loadLibrary {arg}: already loaded");
        return Ok(vm
            .natives
            .iter()
            .find_map(|l| cands.contains(&l.name).then(|| l.base())));
    };
    if !libs.is_empty() {
        eprintln!("[jni] deps loaded: {}", libs.len());
        vm.natives.extend(libs);
    }
    let onload = lib.exports.get("JNI_OnLoad").copied();
    eprintln!(
        "[jni] loaded {path} exports={} onload={onload:?} base={:#x} span={:#x}",
        lib.exports.len(),
        lib.base(),
        lib.span(),
    );
    let base = lib.base();
    vm.natives.push(lib);
    if let Some(addr) = onload {
        let iargs = [vm_ptr() as u64, 0, 0, 0, 0, 0, 0, 0];
        let fargs = [0f64; 8];
        let exc_ctx = new_exc_ctx();
        let (rc, _) = {
            let _exc_guard = activate_exc_ctx(exc_ctx);
            with_vm(vm, |_| call_native(addr, &iargs, &fargs, &[]))
        };
        eprintln!("[jni] JNI_OnLoad -> {rc:#x}");
        // JNI_OnLoad is itself a native invocation. A Java callback or
        // explicit Throw/ThrowNew that is still pending when it returns
        // must surface at System.loadLibrary/Runtime.load rather than
        // remaining invisibly latched in the JNI context.
        if let Some(h) = take_pending_exc_at(vm, exc_ctx) {
            return Err(E::Throw(h));
        }
    }
    Ok(Some(base))
}

/// JNI dispatch with worker-coroutine offload. Long native calls —
/// KeePass vault Argon2 KDFs block ~1.8s wall inside libargon2 — freeze
/// the cooperative VM completely when run inline: the interpreter's
/// single host thread sits in guest machine code and no drain activation
/// can run, so StateFlow collectors never process emissions produced
/// during the window (investigating.md cont.454-463 — the Finished-drop
/// leaf). When the caller executes on a yieldable worker coroutine, run
/// the native function on a spawned host thread and suspend the worker
/// until completion; the scheduler keeps pumping other work meanwhile.
/// Known limitation: native code that synchronously calls back into JNI
/// env functions can deadlock against the suspended invoke chain's VM
/// lock levels — pure-compute libraries (argon2/aes) never call back.
/// Disable with OVELO_JNI_OFFLOAD=0.
#[cfg(target_arch = "aarch64")]
fn call_native_offloadable(
    vm: &mut Vm,
    addr: usize,
    iargs: &[u64; 8],
    fargs: &[f64; 8],
    sargs: &[u64],
    exc_ctx: u64,
) -> (u64, u64) {
    static OFFLOAD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let enabled = *OFFLOAD.get_or_init(|| {
        // Default-on since the suspend-release + fairshare fixes: blocking
        // the whole cooperative VM inside a seconds-long native (argon2
        // KDF) is what dropped the StateFlow Finished emission and froze
        // every concurrent coroutine. OVELO_JNI_OFFLOAD=0 restores the
        // legacy inline behavior for bisection.
        std::env::var("OVELO_JNI_OFFLOAD").map(|v| v != "0").unwrap_or(true)
    });
    let r = vm.cur_runnable;
    if !enabled || r == 0 || !vm.worker_yielders.contains_key(&r) {
        return with_vm(vm, |_| {
            let _exc_guard = activate_exc_ctx(exc_ctx);
            call_native(addr, iargs, fargs, sargs)
        });
    }
    let ia = *iargs;
    let fa = *fargs;
    let sa = sargs.to_vec();
    let shared = std::sync::Arc::new([
        std::sync::atomic::AtomicU64::new(0),
        std::sync::atomic::AtomicU64::new(0),
        std::sync::atomic::AtomicU64::new(0),
    ]);
    // One dedicated offload worker for the process: pre-warms its guest
    // TCB and sigaltstack ONCE outside any native call, then serves jobs
    // from a channel. Per-call std::thread::spawn crashed intermittently
    // inside libsystem before the first TLS step (kp450/452/456/457 —
    // fixed pc, `ldr x9,[x3]` on garbage) — a race in concurrent spawn+
    // TLS setup; serializing all offload work on one pre-warmed thread
    // removes the race class entirely and is strictly cheaper.
    type Job = (
        usize,
        [u64; 8],
        [f64; 8],
        Vec<u64>,
        u64,
        std::sync::Arc<[std::sync::atomic::AtomicU64; 3]>,
    );
    static TX: std::sync::OnceLock<std::sync::mpsc::Sender<Job>> = std::sync::OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Job>();
        std::thread::spawn(move || {
            #[cfg(target_os = "macos")]
            crate::native::ensure_sigaltstack();
            // Pre-warm: create this thread's guest TCB outside any job so
            // no first-call allocation happens inside a native window.
            crate::native::with_guest_tls_at("jni_offload_warm", || {});
            #[cfg(target_os = "macos")]
            {
                extern "C" {
                    fn mach_thread_self() -> u32;
                }
                let port = unsafe { mach_thread_self() };
                crate::native::OFFLOAD_WORKER_PORT
                    .store(port as u64, std::sync::atomic::Ordering::Relaxed);
            }
            if crate::dbg_flag("OVELO_NCALL") {
                eprintln!("[ncall] offload worker ready");
            }
            while let Ok((addr, ia, fa, sa, exc_ctx, sh)) = rx.recv() {
                if crate::dbg_flag("OVELO_NCALL") {
                    eprintln!("[ncall] offload {addr:#x} thread-entry");
                    eprintln!(
                        "[ncall] offload {addr:#x} args ia={:x?} sa_len={}",
                        &ia[..],
                        sa.len()
                    );
                    if !sa.is_empty() {
                        eprintln!("[ncall] offload {addr:#x} sa={:x?}", &sa[..8.min(sa.len())]);
                    }
                }
                // No host-side work may run inside the TLS window:
                // with the guest TCB swapped in, pthread/TSD-dependent
                // host code (eprintln's stdio lock!) reads garbage and
                // crashes inside libsystem — the intermittent fixed-pc
                // segv that killed kp450/452/456/457/462. Print outside.
                if crate::dbg_flag("OVELO_NCALL") {
                    eprintln!("[ncall] offload {addr:#x} tls-ok pre-call");
                }
                let mut out = [0u64; 2];
                let _exc_guard = activate_exc_ctx(exc_ctx);
                crate::native::with_guest_tls_at("jni_offload", || unsafe {
                    ovelo_jni_call(
                        addr,
                        ia.as_ptr(),
                        fa.as_ptr(),
                        out.as_mut_ptr(),
                        sa.as_ptr(),
                        sa.len() as u64,
                    );
                });
                if crate::dbg_flag("OVELO_NCALL") {
                    eprintln!("[ncall] offload {addr:#x} post-call");
                }
                sh[0].store(out[0], std::sync::atomic::Ordering::Relaxed);
                sh[1].store(out[1], std::sync::atomic::Ordering::Relaxed);
                sh[2].store(1, std::sync::atomic::Ordering::Release);
                if crate::dbg_flag("OVELO_NCALL") {
                    eprintln!("[ncall] offload {addr:#x} native-complete");
                }
            }
        });
        tx
    });
    let sh = shared.clone();
    let _ = tx.send((addr, ia, fa, sa, exc_ctx, sh));
    OFFLOAD_ACTIVE.store(true, std::sync::atomic::Ordering::Relaxed);
    if crate::dbg_flag("OVELO_NCALL") {
        eprintln!("[ncall] offload {addr:#x} spawned");
    }
    // The wait must release every VM lock level this thread holds: the
    // suspended invoke frames keep their guards alive on the coroutine
    // stack, so the recursive mutex never becomes unowned while we
    // wait — any JNI env callback from the native (argon2 performs
    // them even in init paths) would deadlock against us. This is the
    // same release/re-acquire machinery `call_native` relies on.
    crate::native::arm_offload_watchdog(addr, std::sync::Arc::clone(&shared));
    without_vm_lock(|| {
        loop {
            if shared[2].load(std::sync::atomic::Ordering::Acquire) != 0 {
                break;
            }
            if crate::dbg_flag("OVELO_NCALL") {
                static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if n.is_multiple_of(200) {
                    eprintln!("[ncall] offload {addr:#x} wait-cycle {n}");
                }
            }
            if !crate::jdk::suspend_worker_until(vm, crate::jdk::now_ms() as u64 + 2) {
                // Lost the yielder mid-wait (should not happen) — fall
                // back to a spin so the dex frame still completes.
                while shared[2].load(std::sync::atomic::Ordering::Acquire) == 0 {
                    std::thread::yield_now();
                }
                break;
            }
        }
    });
    OFFLOAD_ACTIVE.store(false, std::sync::atomic::Ordering::Relaxed);
    (
        shared[0].load(std::sync::atomic::Ordering::Relaxed),
        shared[1].load(std::sync::atomic::Ordering::Relaxed),
    )
}

#[cfg(not(target_arch = "aarch64"))]
fn call_native_offloadable(
    vm: &mut Vm,
    addr: usize,
    iargs: &[u64; 8],
    fargs: &[f64; 8],
    sargs: &[u64],
    exc_ctx: u64,
) -> (u64, u64) {
    with_vm(vm, |_| {
        let _exc_guard = activate_exc_ctx(exc_ctx);
        call_native(addr, iargs, fargs, sargs)
    })
}

/// Marshal dex args and call the native function. `iargs[0..2]` are the
/// env + receiver/class — params occupy int regs x2-x7 and float regs
/// d0-d7; anything beyond rides the AAPCS64 stack area (`sargs`, in
/// argument order). Long/double are single 64-bit slots each; a float
/// stack arg keeps its value in the low half of its 8-byte slot.
pub(crate) fn dispatch_native(
    vm: &mut Vm,
    addr: usize,
    class: &str,
    ret: &str,
    is_static: bool,
    args: &[V],
) -> Rt<Option<V>> {
    #[cfg(target_os = "macos")]
    crate::native::check_all_zones("dispatch_native");
    let mut iargs = [0u64; 8];
    let mut fargs = [0f64; 8];
    let mut sargs: Vec<u64> = Vec::new();
    iargs[0] = env_ptr() as u64;
    iargs[1] = if is_static {
        vm.type_index_of(class)
            .map(|ci| vm.class_mirror(ci) as u64)
            .unwrap_or(0)
    } else {
        match args.first() {
            Some(V::Ref(h)) => *h as u64,
            _ => 0,
        }
    };
    let mut ii = 2usize;
    let mut fi = 0usize;
    let params = if is_static {
        args
    } else {
        &args[1.min(args.len())..]
    };
    for v in params {
        match v {
            V::F32(f) => {
                if fi < 8 {
                    // AAPCS64 passes jfloat in the low 32 bits of an
                    // s/d register pair, not as a promoted double bit
                    // pattern (JNI fixed prototypes are not variadic).
                    fargs[fi] = f64::from_bits(f.to_bits() as u64);
                    fi += 1;
                } else {
                    sargs.push(f.to_bits() as u64);
                }
            }
            V::F64(f) => {
                if fi < 8 {
                    fargs[fi] = *f;
                    fi += 1;
                } else {
                    sargs.push(f.to_bits());
                }
            }
            other => {
                if ii < 8 {
                    iargs[ii] = v_to_u64(*other);
                    ii += 1;
                } else {
                    sargs.push(v_to_u64(*other));
                }
            }
        }
    }
    let exc_ctx = new_exc_ctx();
    let (x0, d0) = call_native_offloadable(vm, addr, &iargs, &fargs, &sargs, exc_ctx);
    // The invocation context travels with the native even when the
    // worker-coroutine offload executes it on another host thread. Any
    // exception still pending at return belongs to exactly this invoke,
    // so propagate it to the dex caller rather than letting another
    // native invocation on the shared interpreter thread consume it.
    if let Some(h) = take_pending_exc_at(vm, exc_ctx) {
        return Err(E::Throw(h));
    }
    Ok(Some(match ret {
        "V" => return Ok(None),
        "Z" | "B" | "C" | "S" | "I" => V::I32(x0 as u32 as i32),
        "J" => V::I64(x0 as i64),
        "F" => V::F32(f32::from_bits(d0 as u32)),
        "D" => V::F64(f64::from_bits(d0)),
        _ => V::Ref(x0 as u32),
    }))
}

#[cfg(test)]
fn jni_test_vm_lock() -> std::sync::MutexGuard<'static, ()> {
    // `with_vm` publishes the test VM through one process-global fallback
    // slot; Rust's parallel test runner would otherwise let these small
    // tests overwrite one another mid-assertion.
    static JNI_TEST_VM_MTX: std::sync::Mutex<()> = std::sync::Mutex::new(());
    JNI_TEST_VM_MTX
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn without_vm_lock_relock_republishes_owner() {
    // Regression pin for the AnkiDroid boot deadlock: the relock path uses
    // raw pthread_mutex_lock, so an env thread that briefly owns the VM
    // lock during the release window used to leave VM_OWNER cleared even
    // after this thread re-acquired its recursion levels. The next
    // without_vm_lock then released nothing and suspended while owning
    // the mutex, starving every JNI env thread.
    let _serialize = jni_test_vm_lock();
    let base = VM_DEPTH.load(std::sync::atomic::Ordering::Relaxed);
    let outer1 = vm_lock();
    let outer2 = vm_lock();
    assert_eq!(
        VM_DEPTH.load(std::sync::atomic::Ordering::Relaxed),
        base + 2
    );
    let tid = host_thread_id();
    without_vm_lock(|| {
        std::thread::spawn(|| {
            let transient = vm_lock();
            drop(transient);
        })
        .join()
        .expect("transient VM-lock thread completes");
    });
    assert_eq!(
        VM_DEPTH.load(std::sync::atomic::Ordering::Relaxed),
        base + 2,
        "all recursion levels re-acquired"
    );
    assert_eq!(
        VM_OWNER.load(std::sync::atomic::Ordering::Relaxed),
        tid,
        "raw relock must publish the restored owner"
    );
    drop(outer2);
    drop(outer1);
    assert_eq!(VM_DEPTH.load(std::sync::atomic::Ordering::Relaxed), base);
}

#[test]
fn nested_without_vm_lock_ignores_foreign_owner() {
    // Regression pin for the AnkiDroid reviewer abort: JNI offload nests
    // without_vm_lock (the outer wait releases every level, then the
    // coroutine suspension helper enters it again). While the outer call's
    // levels are released, VM_OWNER must not still name this thread; if a
    // transient JNI thread owns the mutex, the nested helper must release
    // zero levels rather than treating the global depth as its own.
    let _serialize = jni_test_vm_lock();
    let base = VM_DEPTH.load(std::sync::atomic::Ordering::Relaxed);
    let outer = vm_lock();
    let tid = host_thread_id();
    without_vm_lock(|| {
        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let transient = std::thread::spawn(move || {
            let guard = vm_lock();
            held_tx.send(()).expect("held notification sends");
            release_rx.recv().expect("release notification arrives");
            drop(guard);
        });
        held_rx.recv().expect("transient thread acquires the VM lock");
        assert_ne!(
            VM_OWNER.load(std::sync::atomic::Ordering::Relaxed),
            tid,
            "outer release window must not publish this thread as owner"
        );
        without_vm_lock(|| {});
        release_tx.send(()).expect("release notification sends");
        transient.join().expect("transient VM-lock thread completes");
    });
    assert_eq!(
        VM_DEPTH.load(std::sync::atomic::Ordering::Relaxed),
        base + 1,
        "outer recursion level re-acquired"
    );
    drop(outer);
    assert_eq!(VM_DEPTH.load(std::sync::atomic::Ordering::Relaxed), base);
}

#[test]
fn call_static_float_method_bit_exact_roundtrip() {
    // float jvalue pin (cont.7325): JNI jfloat narrows to 32 bits —
    // NaN payloads, negative zero, and subnormals must survive the
    // f32/f64 conversion boundaries in both directions. Graphics and
    // sensor natives corrupt visibly when the conversion truncates or
    // re-extends incorrectly.
    use ovelo_dex::testdex::{build, C, M};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![M {
            name: "ident",
            lits: &[],
            ret: "F",
            params: &["F"],
            is_virtual: false,
            regs: 1,
            ins: 1,
            outs: 0,
            insns: vec![
                0x000f, // return v0 (the float param)
            ],
            tries: vec![],
        }],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        let ci = v.type_index_of("Ltest/T;").unwrap();
        let g = v
            .find_method_on_chain_sig(ci, "ident", &["F"])
            .expect("resolution ok")
            .expect("ident resolves");
        v.jni_mids.push(g);
        let mid = v.jni_mids.len() as u64;
        drop(v);
        for bits in [
            0.0f32.to_bits(),
            (-0.0f32).to_bits(),
            f32::NAN.to_bits(),
            f32::INFINITY.to_bits(),
            1u32, // smallest subnormal
            0.1f32.to_bits(),
        ] {
            let jvalues: [u64; 1] = [bits as u64];
            let got = call_static_float_method_a(0, 0, mid, jvalues.as_ptr() as u64);
            assert_eq!(got as u32, bits, "bit-exact for {bits:#x}");
        }
    });
}

#[test]
fn static_int_field_roundtrip_through_jni() {
    // static field pin (cont.7324): GetStaticIntField/SetStaticIntField
    // carry native configuration into class-level state (feature flags,
    // native library version counters). Typed conversion must be exact
    // or dex-side sget sees corrupted values.
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[("I", "counter")],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        let ci = v.type_index_of("Ltest/T;").unwrap();
        let g = v
            .find_field_by_name(ci, "counter", true, Some("I"))
            .expect("static field resolves");
        v.jni_fids.push(g);
        let fid = v.jni_fids.len() as u64;
        drop(v);
        assert_eq!(get_static_int_field(0, 0, fid), 0, "fresh static zero");
        set_static_int_field(0, 0, fid, 77);
        assert_eq!(get_static_int_field(0, 0, fid) as i32, 77, "roundtrip");
        set_static_int_field(0, 0, fid, i32::MIN as u64);
        assert_eq!(
            get_static_int_field(0, 0, fid) as i32,
            i32::MIN,
            "i32::MIN bit-exact"
        );
    });
}

#[test]
fn call_static_double_method_bit_exact_roundtrip() {
    // double jvalue pin (cont.7323): JNI doubles cross as bit patterns
    // in jvalue.d — NaN payloads, negative zero, and subnormals must
    // survive intact because crypto/sensor/math natives depend on
    // exactness. The method is pure pass-through so any bit flip is
    // isolated to the marshalling layer.
    use ovelo_dex::testdex::{build, C, M};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![M {
            name: "ident",
            lits: &[],
            ret: "D",
            params: &["D"],
            is_virtual: false,
            regs: 2,
            ins: 2,
            outs: 0,
            insns: vec![
                0x0010, // return-wide v0 (the param pair)
            ],
            tries: vec![],
        }],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        let ci = v.type_index_of("Ltest/T;").unwrap();
        let g = v
            .find_method_on_chain_sig(ci, "ident", &["D"])
            .expect("resolution ok")
            .expect("ident resolves");
        v.jni_mids.push(g);
        let mid = v.jni_mids.len() as u64;
        drop(v);
        for bits in [
            0.0f64.to_bits(),
            (-0.0f64).to_bits(),
            f64::NAN.to_bits(),
            f64::INFINITY.to_bits(),
            1u64, // smallest subnormal
            0.1f64.to_bits(),
        ] {
            let jvalues: [u64; 1] = [bits];
            let got = call_static_double_method_a(0, 0, mid, jvalues.as_ptr() as u64);
            assert_eq!(got, bits, "bit-exact for {bits:#x}");
        }
    });
}

#[test]
fn virtual_dispatch_through_jni_resolves_override() {
    // virtual dispatch pin (cont.7322): JNI CallIntMethod with a mid
    // resolved on a base class must dispatch to the receiver's ACTUAL
    // override — the same dynamic-dispatch rule as dex invoke-virtual.
    // Native code calling back into overridden guest methods (the
    // standard Android callback pattern) breaks silently otherwise.
    use ovelo_dex::testdex::{build, C, M};
    let mk = |val: u16| M {
        name: "who",
        lits: &[],
        ret: "I",
        params: &[],
        is_virtual: true,
        regs: 2,
        ins: 1,
        outs: 0,
        insns: vec![
            0x12 | ((val << 12) & 0xF000), // const/4 v0, #val (nibble lit)
            0x000f,                        // return v0
        ],
        tries: vec![],
    };
    let (bytes, _ix) = build(&[
        C {
            ext: false,
            class: "LBase;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![mk(1)],
        },
        C {
            ext: false,
            class: "LSub;",
            sup: Some("LBase;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![mk(2)],
        },
    ]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        let base_ci = v.type_index_of("LBase;").unwrap();
        let sub_ci = v.type_index_of("LSub;").unwrap();
        let g = v
            .find_method_on_chain_sig(base_ci, "who", &[])
            .expect("resolution ok")
            .expect("who resolves on base");
        v.jni_mids.push(g);
        let mid = v.jni_mids.len() as u64;
        let obj = v.heap.alloc(Obj::Instance {
            class_idx: sub_ci,
            fields: hashbrown::HashMap::new(),
            slots: Box::default(),
        }) as u64;
        drop(v);
        let got = call_int_method_a(0, obj, mid, 0);
        assert_eq!(got, 2, "base mid dispatches to the subclass override");
    });
}

#[test]
fn interpreter_throw_inside_jni_call_becomes_pending() {
    // exception propagation pin (cont.7321): when dex bytecode throws
    // mid-invocation (here a real div-by-zero ArithmeticException),
    // the JNI call must return the zero value AND pend the exception —
    // the guest native checks ExceptionCheck and either handles or
    // returns. A crash or a swallowed exception both break error
    // semantics across the boundary.
    use ovelo_dex::testdex::{build, C, M};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![M {
            name: "boom",
            lits: &[],
            ret: "I",
            params: &[],
            is_virtual: false,
            regs: 2,
            ins: 0,
            outs: 0,
            insns: vec![
                0x1012, // const/4 v0, #1
                0x0112, // const/4 v1, #0
                0x0093, 0x0100, // div-int v0, v0, v1  (throws)
                0x000f, // return v0 (unreachable)
            ],
            tries: vec![],
        }],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        let ci = v.type_index_of("Ltest/T;").unwrap();
        let g = v
            .find_method_on_chain_sig(ci, "boom", &[])
            .expect("resolution ok")
            .expect("boom resolves");
        v.jni_mids.push(g);
        let mid = v.jni_mids.len() as u64;
        drop(v);
        exception_clear(0);
        let got = call_static_int_method_a(0, 0, mid, 0);
        assert_eq!(got, 0, "throwing call returns JNI zero value");
        assert_eq!(exception_check(0), 1, "exception pended for the native");
        let v = vm();
        let pending = current_pending_exc(&v);
        assert!(
            matches!(v.heap.get(pending), Some(Obj::Throwable { descriptor, .. }) if descriptor == "Ljava/lang/ArithmeticException;"),
            "ArithmeticException materialized"
        );
        drop(v);
        exception_clear(0);
    });
}

#[test]
fn instance_field_roundtrip_through_jni() {
    // instance field pin (cont.7320): GetIntField/SetIntField are how
    // native libs store per-object state (android view tags, ssl
    // contexts). The typed conversion matters — values must land in
    // the dex-typed slot representation or the guest's own iget reads
    // garbage.
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[("I", "x")],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        let ci = v.type_index_of("Ltest/T;").unwrap();
        let g = v
            .find_field_by_name(ci, "x", false, Some("I"))
            .expect("field resolves");
        v.jni_fids.push(g);
        let fid = v.jni_fids.len() as u64;
        let obj = v.heap.alloc(Obj::Instance {
            class_idx: ci,
            fields: hashbrown::HashMap::new(),
            slots: Box::default(),
        }) as u64;
        drop(v);
        assert_eq!(get_int_field(0, obj, fid), 0, "fresh field zero");
        set_int_field(0, obj, fid, 0xDEADBEEFu32 as u64);
        assert_eq!(
            get_int_field(0, obj, fid) as i32,
            0xDEADBEEFu32 as i32,
            "bit-exact roundtrip incl sign bit"
        );
        set_int_field(0, obj, fid, -7i64 as u64);
        assert_eq!(get_int_field(0, obj, fid) as i32, -7, "negative roundtrip");
        // object isolation — a second instance must not share the slot
        let mut v = vm();
        let obj2 = v.heap.alloc(Obj::Instance {
            class_idx: ci,
            fields: hashbrown::HashMap::new(),
            slots: Box::default(),
        }) as u64;
        drop(v);
        assert_eq!(get_int_field(0, obj2, fid), 0, "instances isolated");
    });
}

#[test]
fn call_static_long_method_marshals_wide_args() {
    // wide jvalue marshalling pin (cont.7319): JNI jlong args arrive
    // as 8-byte jvalue slots and must land in the dex wide register
    // PAIR correctly — a split/ordering error corrupts every 64-bit
    // value crossing JNI (file offsets, timestamps, pointers).
    use ovelo_dex::testdex::{build, C, M};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![M {
            name: "addone",
            lits: &[],
            ret: "J",
            params: &["J"],
            is_virtual: false,
            regs: 4,
            ins: 2,
            outs: 0,
            insns: vec![
                0x0016, 0x0001, // const-wide/16 v0, #1
                0x009b, 0x0002, // add-long v0, v2, v0
                0x0010, // return-wide v0
            ],
            tries: vec![],
        }],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        let ci = v.type_index_of("Ltest/T;").unwrap();
        let g = v
            .find_method_on_chain_sig(ci, "addone", &["J"])
            .expect("resolution ok")
            .expect("addone resolves");
        v.jni_mids.push(g);
        let mid = v.jni_mids.len() as u64;
        drop(v);
        let jvalues: [u64; 1] = [0x4000_0000_0000]; // beyond i32 range
        let got = call_static_long_method_a(0, 0, mid, jvalues.as_ptr() as u64);
        assert_eq!(got, 0x4000_0000_0001, "wide value roundtrips intact +1");
        let jvalues2: [u64; 1] = [-1i64 as u64];
        let got2 = call_static_long_method_a(0, 0, mid, jvalues2.as_ptr() as u64);
        assert_eq!(got2 as i64, 0, "negative wide arg marshals correctly");
    });
}

#[test]
fn call_static_int_method_invokes_dex_bytecode_through_jni() {
    // JNI invocation chain pin (cont.7318): the deepest JNI path —
    // jvalue unmarshalling, mid resolution, interpreter dispatch of
    // real dex bytecode, and result wrapping. The method computes
    // arg+1 in actual dex instructions, so the whole chain must be
    // correct end-to-end, not just the plumbing.
    use ovelo_dex::testdex::{build, C, M};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![M {
            name: "addone",
            lits: &[],
            ret: "I",
            params: &["I"],
            is_virtual: false,
            regs: 2,
            ins: 1,
            outs: 0,
            insns: vec![
                0x1012, // const/4 v0, #1
                0x0090, 0x0001, // add-int v0, v1, v0
                0x000f, // return v0
            ],
            tries: vec![],
        }],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        let ci = v.type_index_of("Ltest/T;").unwrap();
        let g = v
            .find_method_on_chain_sig(ci, "addone", &["I"])
            .expect("resolution ok")
            .expect("addone resolves");
        v.jni_mids.push(g);
        let mid = v.jni_mids.len() as u64;
        drop(v);
        let jvalues: [u64; 1] = [41];
        let got = call_static_int_method_a(0, 0, mid, jvalues.as_ptr() as u64);
        assert_eq!(got, 42, "dex bytecode executed through JNI chain");
        // negative argument — two's complement through jvalue read
        let jvalues2: [u64; 1] = [-5i64 as u64];
        let got2 = call_static_int_method_a(0, 0, mid, jvalues2.as_ptr() as u64);
        assert_eq!(got2 as i32, -4, "negative args marshal correctly");
    });
}

#[test]
fn throw_new_sets_pending_with_message_and_descriptor() {
    // ThrowNew pin (cont.7316): the native error-reporting path —
    // the pending throwable must carry the caller's detail message
    // verbatim and a sane class descriptor even when the jclass
    // argument doesn't resolve (defensive fallback), and it must be
    // observable through ExceptionOccurred immediately.
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let msg = b"boom-detail\0";
        let rc = throw_new(0, 0, msg.as_ptr() as u64);
        assert_eq!(rc, 0, "ThrowNew returns 0 (success) per JNI spec");
        let pending = exception_occurred(0);
        assert_ne!(pending, 0, "throwable pending immediately");
        let v = vm();
        match v.heap.get(pending as u32) {
            Some(Obj::Throwable { descriptor, detail, .. }) => {
                assert_eq!(detail, "boom-detail", "detail message verbatim");
                assert!(
                    descriptor.starts_with('L') && descriptor.ends_with(';'),
                    "valid descriptor shape, got {descriptor}"
                );
            }
            other => panic!("pending must be a Throwable, got {other:?}"),
        }
        drop(v);
        exception_clear(0);
    });
}

#[test]
fn direct_byte_buffer_address_capacity_roundtrip() {
    // NewDirectByteBuffer pin (cont.7315): the zero-copy channel
    // between native heap and guest nio — GetDirectBufferAddress must
    // hand back the exact native pointer and capacity the exact size,
    // or every direct-buffer consumer (ssl, codecs, sqlite) reads the
    // wrong memory.
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let backing = crate::native::guest_malloc(4096);
        assert_ne!(backing, 0, "guest backing allocated");
        let h = new_direct_byte_buffer(0, backing as u64, 4096);
        assert_ne!(h, 0, "buffer object allocated");
        assert_eq!(
            get_direct_buffer_address(0, h),
            backing as u64,
            "address roundtrips exactly"
        );
        assert_eq!(
            get_direct_buffer_capacity(0, h),
            4096,
            "capacity roundtrips exactly"
        );
        crate::native::guest_free(backing);
    });
}

#[test]
fn primitive_array_critical_commit_abort_semantics() {
    // GetPrimitiveArrayCritical/ReleasePrimitiveArrayCritical pin
    // (cont.7314): release mode semantics — mode 0 copies back and
    // frees, JNI_ABORT(2) discards writes. Media/graphics natives use
    // the critical path to avoid copies; inverted mode handling either
    // loses frame data (abort copying back) or corrupts memory.
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        // mode 0: writes copy back
        let a = new_int_array(0, 2);
        let buf = get_primitive_array_critical(0, a, 0);
        assert_ne!(buf, 0, "critical buffer non-null");
        unsafe {
            (buf as *mut i32).write_unaligned(111);
            ((buf + 4) as *mut i32).write_unaligned(222);
        }
        release_primitive_array_critical(0, a, buf, 0);
        let mut out = [0i32; 2];
        get_int_array_region(0, a, 0, 2, out.as_mut_ptr() as u64);
        assert_eq!(out, [111, 222], "mode 0 copies writes back");
        // mode 2 (JNI_ABORT): writes discarded
        let b = new_int_array(0, 2);
        let buf2 = get_primitive_array_critical(0, b, 0);
        unsafe {
            (buf2 as *mut i32).write_unaligned(999);
        }
        release_primitive_array_critical(0, b, buf2, 2);
        let mut out2 = [7i32; 2];
        get_int_array_region(0, b, 0, 2, out2.as_mut_ptr() as u64);
        assert_eq!(out2, [0, 0], "JNI_ABORT discards writes");
    });
}

#[test]
fn object_array_init_fill_and_element_roundtrip() {
    // object array pin (cont.7313): NewObjectArray fills every slot
    // with the init object (JNI spec — NOT null), and element
    // get/set must roundtrip references exactly. String arrays for
    // native argv/envp construction depend on both halves.
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let a = new_object_array(0, 3, 0, 0);
        assert_ne!(a, 0);
        assert_eq!(get_array_length(0, a), 3);
        // null init → null-filled
        assert_eq!(get_object_array_element(0, a, 0), 0, "null-init slot null");
        // store a string and roundtrip
        let s = "elem".as_bytes().to_vec();
        let mut s = s;
        s.push(0);
        let str_h = new_string_utf(0, s.as_ptr() as u64);
        set_object_array_element(0, a, 1, str_h);
        assert_eq!(
            get_object_array_element(0, a, 1),
            str_h,
            "element roundtrips exact reference"
        );
        assert_eq!(get_object_array_element(0, a, 0), 0, "neighbor unaffected");
        assert_eq!(get_object_array_element(0, a, 2), 0, "tail unaffected");
        // non-null init fills all slots
        let b = new_object_array(0, 2, 0, str_h);
        assert_eq!(get_object_array_element(0, b, 0), str_h, "init fill slot 0");
        assert_eq!(get_object_array_element(0, b, 1), str_h, "init fill slot 1");
    });
}

#[test]
fn byte_array_width_packing_roundtrip() {
    // byte array width pin (cont.7312): jbyte arrays pack at 1-byte
    // stride — a stride bug here corrupts every binary blob exchange
    // (protobuf, compressed data, crypto). Width masking matters too:
    // values must roundtrip as exact bytes with no leakage into
    // neighbors.
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let a = new_byte_array(0, 8);
        assert_ne!(a, 0);
        assert_eq!(get_array_length(0, a), 8);
        let src: [u8; 8] = [0x00, 0xFF, 0x80, 0x7F, 1, 2, 3, 0xAA];
        set_byte_array_region(0, a, 0, 8, src.as_ptr() as u64);
        let mut out = [0u8; 8];
        get_byte_array_region(0, a, 0, 8, out.as_mut_ptr() as u64);
        assert_eq!(out, src, "byte-exact roundtrip incl high-bit values");
        // single-byte window in the middle must not leak to neighbors
        let one: [u8; 1] = [0x55];
        set_byte_array_region(0, a, 3, 1, one.as_ptr() as u64);
        let mut out2 = [0u8; 8];
        get_byte_array_region(0, a, 0, 8, out2.as_mut_ptr() as u64);
        assert_eq!(out2[3], 0x55, "window write landed");
        assert_eq!(out2[2], 0x80, "left neighbor untouched");
        assert_eq!(out2[4], 1, "right neighbor untouched");
    });
}

#[test]
fn int_array_region_roundtrip_and_zero_init() {
    // primitive array region pin (cont.7311): NewIntArray /
    // SetIntArrayRegion / GetIntArrayRegion are the standard bulk
    // data path for native image/audio/buffer processing. Elements
    // must pack at 4-byte stride (not 8-byte slots), negative values
    // must survive the roundtrip in two's complement, and fresh
    // arrays must read zero-initialized.
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let a = new_int_array(0, 4);
        assert_ne!(a, 0, "array allocated");
        assert_eq!(get_array_length(0, a), 4, "length");
        // zero-init readback
        let mut zeros = [1i32; 4];
        get_int_array_region(0, a, 0, 4, zeros.as_mut_ptr() as u64);
        assert_eq!(zeros, [0; 4], "fresh array zero-initialized");
        // set region with negatives + boundary values
        let src: [i32; 4] = [-1, i32::MIN, i32::MAX, 42];
        set_int_array_region(0, a, 0, 4, src.as_ptr() as u64);
        let mut out = [0i32; 4];
        get_int_array_region(0, a, 0, 4, out.as_mut_ptr() as u64);
        assert_eq!(out, src, "full roundtrip preserves bits incl negatives");
        // partial window: overwrite middle two only
        let mid: [i32; 2] = [100, 200];
        set_int_array_region(0, a, 1, 2, mid.as_ptr() as u64);
        let mut out2 = [0i32; 4];
        get_int_array_region(0, a, 0, 4, out2.as_mut_ptr() as u64);
        assert_eq!(out2, [-1, 100, 200, 42], "partial window respected");
        // partial read window
        let mut out3 = [0i32; 2];
        get_int_array_region(0, a, 2, 2, out3.as_mut_ptr() as u64);
        assert_eq!(out3, [200, 42], "partial read window");
    });
}

#[test]
fn string_utf_marshalling_roundtrip_modified_utf8() {
    // JNI string marshalling pin (cont.7310): NewStringUTF /
    // GetStringUTFChars / GetStringUTFLength form the hottest
    // string path in every JNI app. JNI uses MODIFIED UTF-8 — NUL
    // encodes as 2 bytes (C0 80) and supplementary characters as
    // surrogate pairs — so lengths and roundtrips must follow MUTF-8,
    // not standard UTF-8.
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let ascii = b"hello\0";
        let h = new_string_utf(0, ascii.as_ptr() as u64);
        assert_ne!(h, 0, "string allocated");
        assert_eq!(get_string_length(0, h), 5, "char count");
        assert_eq!(get_string_utf_length(0, h), 5, "ascii mutf8 == utf8 len");
        let chars_p = get_string_utf_chars(0, h, 0);
        assert_ne!(chars_p, 0, "chars buffer allocated");
        let roundtrip = cstr_ro(chars_p);
        assert_eq!(roundtrip, "hello", "ascii roundtrips exactly");
        release_string_utf_chars(0, h, chars_p);

        let uni = "héllo".as_bytes().to_vec();
        let mut uni = uni;
        uni.push(0);
        let h2 = new_string_utf(0, uni.as_ptr() as u64);
        assert_eq!(get_string_length(0, h2), 5, "non-ascii char count");
        // é is U+00E9 → 2 bytes in both UTF-8 and MUTF-8
        assert_eq!(get_string_utf_length(0, h2), 6, "mutf8 byte count");
        let chars2 = get_string_utf_chars(0, h2, 0);
        assert_eq!(cstr_ro(chars2), "héllo", "non-ascii roundtrips");
        release_string_utf_chars(0, h2, chars2);
    });
}

#[test]
fn get_java_vm_and_env_handles_are_stable_and_distinct() {
    // GetJavaVM / GetEnv / AttachCurrentThread pin (cont.7309): every
    // JNI library caches the JavaVM at JNI_OnLoad and later threads
    // re-acquire JNIEnv through it — unstable or aliasing handles
    // corrupt every re-entrant native binding.
    let mut vmout: usize = 0;
    get_java_vm(0, &mut vmout as *mut usize as u64);
    assert_ne!(vmout, 0, "JavaVM handle non-null");
    let mut vmout2: usize = 0;
    get_java_vm(0, &mut vmout2 as *mut usize as u64);
    assert_eq!(vmout, vmout2, "JavaVM handle stable across calls");
    let mut envout: usize = 0;
    vm_get_env(vmout as u64, &mut envout as *mut usize as u64, 0);
    assert_ne!(envout, 0, "JNIEnv handle non-null");
    assert_ne!(envout, vmout, "JNIEnv and JavaVM are distinct handles");
    let mut envout2: usize = 0;
    vm_attach(vmout as u64, &mut envout2 as *mut usize as u64, 0);
    assert_eq!(envout, envout2, "attach yields the same JNIEnv (single-threaded VM)");
}

#[test]
fn is_same_object_compares_handle_identity() {
    // IsSameObject pin (cont.7308): JNI references are handles, and
    // identity comparison is defined over them — two references to the
    // same object compare equal even if the reference values differ,
    // and distinct objects never compare equal. Our handle space is
    // direct (ref == object), so identity IS equality — pin both
    // directions so a future indirect-handle redesign is forced to
    // preserve the semantic.
    assert_eq!(is_same_object(0, 7, 7), 1, "same handle is same object");
    assert_eq!(is_same_object(0, 7, 8), 0, "distinct handles differ");
    assert_eq!(is_same_object(0, 0, 0), 1, "null is same as null");
    assert_eq!(is_same_object(0, 0, 5), 0, "null differs from live");
}

#[test]
fn exception_occurred_check_clear_lifecycle() {
    // JNI exception lifecycle pin (cont.7307): after a native frame
    // raises, the guest inspects with ExceptionOccurred/ExceptionCheck
    // and clears with ExceptionClear before continuing — a broken
    // lifecycle makes every error-handling JNI path (nearly all of
    // libandroid_runtime) either leak phantom exceptions or swallow
    // real ones.
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        assert_eq!(exception_check(0), 0, "no exception pending initially");
        assert_eq!(exception_occurred(0), 0, "occurred reads null when clean");
        let mut v = vm();
        let thrown = crate::jdk::jstr(&mut v, "marker");
        let V::Ref(thrown_h) = thrown else { panic!("string ref") };
        set_current_pending_exc(&mut v, thrown_h);
        drop(v);
        assert_eq!(exception_check(0), 1, "check observes pending");
        assert_eq!(
            exception_occurred(0),
            u64::from(thrown_h),
            "occurred returns the exact pending object"
        );
        assert_eq!(exception_check(0), 1, "occurred does not consume");
        exception_clear(0);
        assert_eq!(exception_check(0), 0, "clear drops pending state");
        assert_eq!(exception_occurred(0), 0, "post-clear occurred is null");
    });
}

#[test]
fn split_params_parses_mixed_descriptor_lists() {
    // split_params pin (cont.7317): jvalue marshalling indexes the
    // parsed parameter list — a mis-split here shifts every argument
    // in every JNI call (worse than a total failure because most
    // calls still "work"). Arrays of references must keep their
    // brackets, primitives must split individually.
    assert_eq!(split_params("(I)C"), vec!["I"]);
    assert_eq!(split_params("()V"), Vec::<String>::new());
    assert_eq!(split_params("(Ljava/lang/String;I)V"), vec!["Ljava/lang/String;", "I"]);
    assert_eq!(split_params("([I[J)V"), vec!["[I", "[J"]);
    assert_eq!(
        split_params("([[Ljava/lang/String;Ljava/lang/Object;)V"),
        vec!["[[Ljava/lang/String;", "Ljava/lang/Object;"]
    );
    assert_eq!(split_params("(ZBSIJFD)V"), vec!["Z", "B", "S", "I", "J", "F", "D"]);
    assert_eq!(split_params("malformed"), Vec::<String>::new(), "no parens → empty");
}

#[test]
fn sig_return_extracts_return_descriptor() {
    // sig_return pin (cont.7306): JNI signatures carry the return type
    // after the ')' — boxing, register widths, and CallXxxMethod
    // dispatch all key off this extraction. Object descriptors keep
    // their full L...; shape, arrays keep brackets, void is "V".
    assert_eq!(sig_return("(I)C"), "C");
    assert_eq!(sig_return("()V"), "V");
    assert_eq!(sig_return("(Ljava/lang/String;)Ljava/lang/Object;"), "Ljava/lang/Object;");
    assert_eq!(sig_return("(J)[B"), "[B");
    assert_eq!(sig_return("(ID)[[I"), "[[I");
    assert_eq!(sig_return("broken-no-paren"), "V", "malformed falls back to void");
}

#[test]
fn cstr_ro_reads_nul_terminated_bytes_and_null_is_empty() {
    // cstr_ro pin (cont.7305): the workhorse behind every native shim
    // string argument — a bad read here corrupts dlopen paths, JNI
    // names, and file paths alike. Null must be empty (never a walk
    // through unmapped page zero) and the read must stop at the NUL.
    assert_eq!(cstr_ro(0), "", "null pointer is empty");
    let bytes = b"lib/arm64-v8a/libfoo.so\0TRAILING-GARBAGE";
    assert_eq!(
        cstr_ro(bytes.as_ptr() as u64),
        "lib/arm64-v8a/libfoo.so",
        "stops at NUL terminator"
    );
    let empty = b"\0rest";
    assert_eq!(cstr_ro(empty.as_ptr() as u64), "", "leading NUL is empty");
    let nonascii = "café-\u{2603}".as_bytes();
    let mut buf = nonascii.to_vec();
    buf.push(0);
    assert_eq!(
        cstr_ro(buf.as_ptr() as u64),
        "café-\u{2603}",
        "utf8 bytes survive lossless"
    );
}

#[test]
fn virtual_jni_builtin_throw_becomes_pending_exception() {
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        let text = jdk::jstr(&mut v, "abcd");
        let V::Ref(text_h) = text else { panic!("string ref") };
        v.jni_named.push(("Ljava/lang/String;".into(), "charAt".into(), "(I)C".into()));
        v.jni_mids.push(GX_NAMED);
        let mid = v.jni_mids.len() as u64;
        drop(v);
        let got = call_obj(text_h as u64, mid, &[V::I32(4)], false);
        assert!(got.is_none(), "throwing builtin returns the JNI zero value");
        assert_eq!(exception_check(0), 1, "ExceptionCheck observes the builtin throw");
        let v = vm();
        let pending = current_pending_exc(&v);
        assert_ne!(pending, 0, "String.charAt throw must be pending for JNI");
        assert!(
            matches!(v.heap.get(pending), Some(Obj::Throwable { descriptor, .. }) if descriptor == "Ljava/lang/StringIndexOutOfBoundsException;"),
            "pending exception keeps the builtin throwable object"
        );
    });
}

#[test]
fn object_static_write_stores_ref_not_raw_bits() {
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[("Lcom/sun/jna/Pointer;", "ffi_type_void")],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        let ci = v.type_index_of("Ltest/T;").unwrap();
        let g = v
            .find_field_by_name(ci, "ffi_type_void", true, Some("Lcom/sun/jna/Pointer;"))
            .expect("static field resolves");
        v.jni_fids.push(g);
        let fid = v.jni_fids.len() as u64;
        drop(v);
        static_set_v(0, fid, 0xBEEF);
        let mut v = vm();
        let got = v.sget_pub(g).expect("static slot populated");
        // The dex bytecode sget consumes object fields as heap-handle
        // refs; storing the raw JNI u64 as I64 made the pointer
        // unreadable to the FFIType clinit (cont.5461).
        assert!(
            matches!(got, V::Ref(0xBEEF)),
            "object static must store V::Ref, got {got:?}"
        );
    });
}

#[test]
fn named_static_void_type_serves_primitive_class_mirror() {
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        v.jni_named_fields.push((
            "Ljava/lang/Void;".into(),
            "TYPE".into(),
            "Ljava/lang/Class;".into(),
        ));
        let idx = (v.jni_named_fields.len() - 1) as u64;
        v.jni_fids.push(GX_NAMED | idx);
        let fid = v.jni_fids.len() as u64;
        drop(v);
        let got = static_get_v(0, fid);
        let v = vm();
        let V::Ref(h) = got else { panic!("TYPE must be a class object ref") };
        assert_ne!(h, 0);
        // The primitive void class mirror carries the "V" descriptor —
        // jnidispatch's core-ID init aborts JNI_OnLoad outright when this
        // read returns a generic stub object instead.
        let desc = crate::jdk::class_desc_of(&v, h);
        assert_eq!(desc.as_deref(), Some("V"), "Void.TYPE is the void primitive class");
    });
}

#[test]
fn named_virtual_jni_call_reaches_host_class_mirror() {
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        let mirror = jdk::class_obj(&mut v, "Lcom/example/HostOnly;".into());
        let V::Ref(mirror_h) = mirror else { panic!("class mirror ref") };
        v.jni_named.push(("Ljava/lang/Class;".into(), "getName".into(), "()Ljava/lang/String;".into()));
        v.jni_mids.push(GX_NAMED);
        let mid = v.jni_mids.len() as u64;
        drop(v);
        let got = call_obj(mirror_h as u64, mid, &[], false).expect("Class.getName through JNI");
        let v = vm();
        let V::Ref(name_h) = got else { panic!("name ref") };
        assert_eq!(jdk::s(&v, name_h).as_deref(), Some("com.example.HostOnly"));
    });
}

#[test]
fn named_virtual_jni_call_reaches_host_string_receiver() {
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        let text = jdk::jstr(&mut v, "abcd");
        let V::Ref(text_h) = text else { panic!("string ref") };
        v.jni_named.push(("Ljava/lang/String;".into(), "length".into(), "()I".into()));
        v.jni_mids.push(GX_NAMED);
        let mid = v.jni_mids.len() as u64;
        drop(v);
        let got = call_obj(text_h as u64, mid, &[], false);
        assert!(matches!(got, Some(V::I32(4))), "String.length through JNI");
    });
}

#[test]
fn named_static_jni_call_preserves_exact_signature() {
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let sig = "(Landroid/graphics/Typeface;IZ)Landroid/graphics/Typeface;";
        let mut v = vm();
        v.jni_named.push(("Landroid/graphics/Typeface;".into(), "create".into(), sig.into()));
        v.jni_mids.push(GX_NAMED);
        let mid = v.jni_mids.len() as u64;
        drop(v);
        let created = call_obj(0, mid, &[V::Ref(0), V::I32(800), V::I32(0)], true)
            .expect("weighted Typeface through JNI");
        let V::Ref(tf) = created else { panic!("typeface ref") };
        let mut v = vm();
        let weight = jdk::call(
            &mut v,
            "Landroid/graphics/Typeface;",
            "getWeight",
            "()I",
            &[V::Ref(tf)],
        );
        assert!(matches!(weight, Ok(Some(Some(V::I32(800))))), "exact weight overload survived JNI");
    });
}

#[test]
fn jni_constructor_throw_returns_null_with_pending_exception() {
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        let clazz = jdk::class_obj(&mut v, "Ljava/math/BigInteger;".into());
        let V::Ref(clazz_h) = clazz else { panic!("class mirror ref") };
        v.jni_named.push((
            "Ljava/math/BigInteger;".into(),
            "<init>".into(),
            "(Ljava/lang/String;)V".into(),
        ));
        v.jni_mids.push(GX_NAMED);
        let mid = v.jni_mids.len() as u64;
        let bad = jdk::jstr(&mut v, "not-a-number");
        drop(v);
        let constructed = new_object_body(clazz_h as u64, mid, &[bad]);
        assert_eq!(constructed, 0, "throwing constructor must return null");
        assert_eq!(exception_check(0), 1, "constructor exception remains pending");
        let v = vm();
        let pending = current_pending_exc(&v);
        assert!(
            matches!(v.heap.get(pending), Some(Obj::Throwable { descriptor, .. }) if descriptor == "Ljava/lang/NumberFormatException;"),
            "constructor throwable is visible through ExceptionOccurred state"
        );
    });
}

#[test]
fn jni_pending_exceptions_are_isolated_by_invocation_context() {
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let mut v = vm();
        let first = v.heap.alloc(Obj::Throwable {
            descriptor: "Ljava/lang/RuntimeException;".into(),
            detail: "first".into(),
            fields: Default::default(),
        });
        let second = v.heap.alloc(Obj::Throwable {
            descriptor: "Ljava/lang/IllegalStateException;".into(),
            detail: "second".into(),
            fields: Default::default(),
        });
        let ctx_a = new_exc_ctx();
        let ctx_b = new_exc_ctx();
        {
            let _guard = activate_exc_ctx(ctx_a);
            set_current_pending_exc(&mut v, first);
        }
        {
            let _guard = activate_exc_ctx(ctx_b);
            assert_eq!(current_pending_exc(&v), 0, "fresh invocation starts clean");
            set_current_pending_exc(&mut v, second);
        }
        {
            let _guard = activate_exc_ctx(ctx_a);
            assert_eq!(current_pending_exc(&v), first, "first context retains its own exception");
        }
        v.collect_garbage(&mut std::iter::empty());
        assert!(
            matches!(v.heap.get(first), Some(Obj::Throwable { .. }))
                && matches!(v.heap.get(second), Some(Obj::Throwable { .. })),
            "GC roots pending throwables from every JNI context"
        );
        assert_eq!(take_pending_exc_at(&mut v, ctx_b), Some(second));
        assert_eq!(take_pending_exc_at(&mut v, ctx_a), Some(first));
        assert!(v.jni_pending_excs.is_empty(), "consumed contexts do not leak entries");
    });
}

#[test]
fn jni_throw_new_creates_exception_object_in_current_context() {
    use ovelo_dex::testdex::{build, C};
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "Ltest/T;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut host_vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let _jni_test_vm_lock = jni_test_vm_lock();
    with_vm(&mut host_vm, |_v| {
        let msg = b"boom\0";
        let mut storage = msg.to_vec();
        let ptr = storage.as_mut_ptr() as u64;
        assert_eq!(throw_new(0, 0, ptr), 0);
        let occurred = exception_occurred(0) as u32;
        assert_ne!(occurred, 0, "ThrowNew produces a real throwable object");
        let v = vm();
        assert!(
            matches!(v.heap.get(occurred), Some(Obj::Throwable { descriptor, detail, .. }) if descriptor == "Ljava/lang/RuntimeException;" && detail == "boom"),
            "ThrowNew preserves the default class and detail message"
        );
        drop(v);
        assert_eq!(exception_clear(0), 0);
        assert_eq!(exception_check(0), 0);
    });
}

/// Regression for the kp476/477 mutex starvation: with the interpreter
/// re-acquiring the VM mutex in a tight loop (the dex invoke stream
/// pattern), a second thread that queues for the same mutex MUST
/// acquire it promptly. FIRSTFIT barging made this test hang forever;
/// the FAIRSHARE policy guarantees the handoff. Runs the race for a
/// bounded wall-clock budget and asserts the waiter wins at least once
/// among many hold/release cycles.
#[test]
fn vm_mutex_starvation_regression() {
    use std::sync::atomic::Ordering::Relaxed;
    static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static WON: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    STOP.store(false, Relaxed);
    WON.store(0, Relaxed);
    // Hold-and-release churn mimicking the interpreter.
    let churn = std::thread::spawn(|| {
        while !STOP.load(Relaxed) {
            unsafe {
                pthread_mutex_lock(vm_mtx());
                pthread_mutex_unlock(vm_mtx());
            }
        }
    });
    // The waiter: same pattern — under FIRSTFIT it could starve
    // indefinitely; the test fails if it cannot complete even a handful
    // of acquire/release cycles in time.
    let waiter = std::thread::spawn(|| {
        for _ in 0..64 {
            unsafe {
                if pthread_mutex_lock(vm_mtx()) != 0 {
                    break;
                }
                pthread_mutex_unlock(vm_mtx());
            }
            WON.fetch_add(1, Relaxed);
        }
    });
    let t0 = std::time::Instant::now();
    while WON.load(Relaxed) < 64 && t0.elapsed() < std::time::Duration::from_secs(10) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    STOP.store(true, Relaxed);
    let _ = churn.join();
    let _ = waiter.join();
    assert!(
        WON.load(Relaxed) >= 64,
        "waiter starved: only {} of 64 acquisitions completed in 10s",
        WON.load(Relaxed)
    );
}

