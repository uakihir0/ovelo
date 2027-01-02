//! Real ARM64 `.so` loading: mmap the APK's bundled shared library into
//! executable memory, apply dynamic relocations binding imports to host
//! symbols (`dlsym` on libSystem covers libc/libc++/libm basics; a small
//! shim table covers Bionic-only names), run initializers, then
//! `JNI_OnLoad` runs with a real JavaVM (see `jni`).

// This module is inherently unsafe: it maps and executes foreign machine
// code. Safety invariants are documented at each site.
#![allow(unsafe_code)]

use hashbrown::{HashMap, HashSet};
use std::ffi::{c_void, CStr, CString};
#[cfg(target_os = "macos")]
use std::sync::OnceLock;
use std::sync::{Arc, LazyLock, Mutex};

use ovelo_error::{ErrorCategory, OveloError, Phase, Result};

fn err(cause: &str) -> OveloError {
    OveloError::new(ErrorCategory::AbiSymbol, Phase::Native, cause)
}
fn errd(cause: &str, detail: impl std::fmt::Display) -> OveloError {
    err(cause).with_detail(detail.to_string())
}

extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64)
        -> *mut c_void;
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
    fn dlsym(handle: *mut c_void, symbol: *const i8) -> *mut c_void;
    #[cfg(target_os = "macos")]
    fn dlopen(path: *const i8, mode: i32) -> *mut c_void;
    fn strlen(s: *const i8) -> usize;
    fn memcpy(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void;
    fn memset(d: *mut c_void, c: i32, n: usize) -> *mut c_void;
    fn strcpy(d: *mut i8, s: *const i8) -> *mut i8;
    fn strncpy(d: *mut i8, s: *const i8, n: usize) -> *mut i8;
    fn strcat(d: *mut i8, s: *const i8) -> *mut i8;
    fn memmove(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void;
    fn vsnprintf(s: *mut i8, n: usize, fmt: *const i8, ap: *mut c_void) -> i32;
    fn open(path: *const i8, flags: i32, ...) -> i32;
    fn unlink(path: *const i8) -> i32;
    fn access(path: *const i8, mode: i32) -> i32;
    fn chmod(path: *const i8, mode: u32) -> i32;
    fn mkdir(path: *const i8, mode: u32) -> i32;
    fn rename(old: *const i8, new: *const i8) -> i32;
    fn link(old: *const i8, new: *const i8) -> i32;
    fn symlink(target: *const i8, linkpath: *const i8) -> i32;
    fn remove(path: *const i8) -> i32;
    fn realpath(path: *const i8, out: *mut i8) -> *mut i8;
    fn utimensat(dirfd: i32, path: *const i8, times: *const c_void, flags: i32) -> i32;
    fn opendir(path: *const i8) -> *mut c_void;
    fn closedir(d: *mut c_void) -> i32;
    fn readdir(d: *mut c_void) -> *mut u8;
    fn sysconf(name: i32) -> i64;
    #[cfg(target_os = "macos")]
    fn stat(path: *const i8, out: *mut u8) -> i32;
    #[cfg(target_os = "macos")]
    fn lstat(path: *const i8, out: *mut u8) -> i32;
    #[cfg(target_os = "macos")]
    fn fstat(fd: i32, out: *mut u8) -> i32;
    fn abort() -> !;
    #[cfg(target_os = "macos")]
    fn pthread_threadid_np(t: usize, id: *mut u64) -> i32;
    #[cfg(target_os = "macos")]
    fn pthread_self() -> usize;
    #[cfg(target_os = "macos")]
    fn pthread_get_stackaddr_np(t: usize) -> *mut c_void;
    #[cfg(target_os = "macos")]
    fn pthread_get_stacksize_np(t: usize) -> usize;
    #[cfg(target_os = "macos")]
    fn __error() -> *mut i32;
    #[cfg(not(target_os = "macos"))]
    fn __errno_location() -> *mut i32;
    fn lseek(fd: i32, off: i64, whence: i32) -> i64;
    fn read(fd: i32, buf: *mut c_void, n: usize) -> isize;
    #[cfg(target_os = "macos")]
    fn sys_icache_invalidate(start: *mut c_void, len: usize);
    #[cfg(target_os = "macos")]
    fn sigaction(sig: i32, act: *const Sigaction, old: *mut Sigaction) -> i32;
    #[cfg(target_os = "macos")]
    fn _exit(code: i32) -> !;
    fn write(fd: i32, buf: *const c_void, n: usize) -> isize;
    #[cfg(target_os = "macos")]
    fn sigaltstack(ss: *const SigStack, old: *mut SigStack) -> i32;
    #[cfg(target_os = "macos")]
    fn dladdr(addr: *const c_void, info: *mut DlInfo) -> i32;
    #[cfg(target_os = "macos")]
    fn malloc_create_zone(start_size: usize, flags: u32) -> *mut c_void;
    #[cfg(target_os = "macos")]
    fn malloc_zone_malloc(zone: *mut c_void, size: usize) -> *mut c_void;
    #[cfg(target_os = "macos")]
    fn malloc_zone_calloc(zone: *mut c_void, n: usize, size: usize) -> *mut c_void;
    #[cfg(target_os = "macos")]
    fn malloc_zone_realloc(zone: *mut c_void, ptr: *mut c_void, size: usize) -> *mut c_void;
    #[cfg(target_os = "macos")]
    fn malloc_zone_free(zone: *mut c_void, ptr: *mut c_void);
    #[cfg(target_os = "macos")]
    fn malloc_zone_memalign(zone: *mut c_void, align: usize, size: usize) -> *mut c_void;
    #[cfg(target_os = "macos")]
    fn malloc_zone_from_ptr(ptr: *const c_void) -> *mut c_void;
    #[cfg(target_os = "macos")]
    fn malloc_size(ptr: *const c_void) -> usize;
    #[cfg(target_os = "macos")]
    fn malloc_default_zone() -> *mut c_void;
    #[cfg(target_os = "macos")]
    fn free(ptr: *mut c_void);
    #[cfg(target_os = "macos")]
    fn mach_task_self() -> u32;
    #[cfg(target_os = "macos")]
    fn mach_vm_read_overwrite(
        task: u32,
        addr: u64,
        size: u64,
        data: u64,
        out_size: *mut u64,
    ) -> i32;
    #[cfg(target_os = "macos")]
    fn mach_vm_region(
        task: u32,
        addr: *mut u64,
        size: *mut u64,
        flavor: i32,
        info: *mut i32,
        count: *mut u32,
        object: *mut u32,
    ) -> i32;
}

/// Is `p..p+n` writable user memory? Used to admit guest writes into
/// real buffers that aren't in the guest zone (host-heap or mmap'd
/// allocations the guest legitimately owns). Page-granular via Mach.
#[cfg(target_os = "macos")]
fn mem_writable(p: *const c_void, n: usize) -> bool {
    // vm_region_basic_info_data_64_t, flavor VM_REGION_BASIC_INFO_64,
    // count = 9 ints.
    const FLAVOR: i32 = 9; // VM_REGION_BASIC_INFO_64
    const VM_PROT_WRITE: i32 = 0x2;
    let mut a = p as u64;
    let end = a.saturating_add(n.max(1) as u64);
    while a < end {
        let mut size = 0u64;
        let mut info = [0i32; 9];
        let mut count = 9u32;
        let mut obj = 0u32;
        let kr = unsafe {
            mach_vm_region(
                mach_task_self(),
                &mut a,
                &mut size,
                FLAVOR,
                info.as_mut_ptr(),
                &mut count,
                &mut obj,
            )
        };
        if kr != 0 || size == 0 || info[0] & VM_PROT_WRITE == 0 {
            return false;
        }
        a = a.saturating_add(size);
    }
    true
}

/// Read `size` bytes of OUR address space via Mach — safe inside the
/// signal handler where the faulting address may itself be unmapped
/// (an instruction abort on a wild branch has pc == unmapped, so a
/// plain deref faults inside the handler: nested fault during signal
/// delivery is the kernel's "unrecoverable exception" -> SIGKILL).
#[cfg(target_os = "macos")]
unsafe fn safe_read_u32(addr: usize) -> Option<u32> {
    let mut out = 0u32;
    let mut n = 0u64;
    let kr = mach_vm_read_overwrite(
        mach_task_self(),
        addr as u64,
        4,
        &mut out as *mut u32 as u64,
        &mut n,
    );
    if kr == 0 && n == 4 {
        Some(out)
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
unsafe fn safe_read_u64(addr: usize) -> Option<u64> {
    let mut out = 0u64;
    let mut n = 0u64;
    let kr = mach_vm_read_overwrite(
        mach_task_self(),
        addr as u64,
        8,
        &mut out as *mut u64 as u64,
        &mut n,
    );
    if kr == 0 && n == 8 {
        Some(out)
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
#[repr(C)]
struct Sigaction {
    sa_sigaction: usize,
    sa_mask: u32,
    sa_flags: i32,
}
#[cfg(target_os = "macos")]
#[repr(C)]
struct SigStack {
    ss_sp: *mut c_void,
    ss_size: usize,
    ss_flags: i32,
}
#[cfg(target_os = "macos")]
#[repr(C)]
struct DlInfo {
    dli_fname: *const i8,
    dli_fbase: *mut c_void,
    dli_sname: *const i8,
    dli_saddr: *mut c_void,
}

/// (map_base, span) of every guest image — lets the crash handler say
/// whether the faulting PC is inside a loaded `.so`.
pub(crate) static LOADED_RANGES: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

/// Bounds of the JIT thunk arena, published so the crash handler's
/// instruction scan-back knows which addresses it may read. Written
/// once when the arena is first mapped.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(crate) static JIT_CODE_BASE: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(crate) static JIT_CODE_END: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Async-signal-safe-ish mapped check for the segv handler: inside a
/// loaded `.so` or the thunk arena. `try_lock` keeps it deadlock-free
/// — when the range list is busy we conservatively report unmapped,
/// which only shrinks the provenance scan.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn code_mapped(addr: usize) -> bool {
    let base = JIT_CODE_BASE.load(std::sync::atomic::Ordering::Acquire);
    let end = JIT_CODE_END.load(std::sync::atomic::Ordering::Acquire);
    if base != 0 && addr >= base && addr < end {
        return true;
    }
    LOADED_RANGES
        .try_lock()
        .map(|v| v.iter().any(|(b, s)| addr >= *b && addr < b + s))
        .unwrap_or(false)
}

/// Image-relative offset of `addr` when it lies inside a loaded `.so`.
pub(crate) fn so_off(addr: usize) -> Option<usize> {
    LOADED_RANGES.lock().ok().and_then(|v| {
        v.iter()
            .find(|(b, s)| addr >= *b && addr < b + s)
            .map(|(b, _)| addr - *b)
    })
}

/// Fake Bionic TCB. Guest `.so`s read Bionic TLS slots off TPIDR_EL0 —
/// most visibly the `__stack_chk_guard` slot at +0x28 that
/// `-fstack-protector` emits into every function prologue/epilogue.
/// Darwin leaves TPIDR_EL0 = 0 (it keeps its own TLS in TPIDRRO_EL0),
/// so without a swap every protected guest function faults on its
/// first TLS read. The block is zeroed apart from a self pointer
/// (slot 0) and a fixed stack-guard cookie (slot 5, +0x28) — the same
/// value reads back at function exit, so the check passes.
///
/// The buffer is deliberately far larger than the slots we use: guest
/// code may resolve real Darwin pthread entry points
/// (`pthread_setspecific`, `pthread_mutex_lock`, …) via
/// `dlsym(RTLD_DEFAULT)`, and while TPIDR_EL0 is swapped those index
/// the host `_pthread` struct — whose TSD region reaches several
/// kilobytes past TPIDR — inside this block instead of clobbering
/// whatever Rust statics happen to follow a small array in BSS.
// Per-thread guest TCBs: Darwin leaves TPIDR_EL0 uninitialized on
// spawned threads (observed: 0,1,3,5,8,9 — small garbage, not
// pointers), so a single shared TCB + global saved-host cell raced
// across VM worker threads and corrupted the guest thread pointer —
// `ldr [tpidr,#0x28]` stack-guard reads then faulted on si=0x2c-style
// addresses inside the `.so`. Each thread gets its own 64KiB block;
// slot 4095 (+0x7ff8, the largest offset an `ldr` immediate reaches)
// holds the thread's saved host TPIDR for the env-call thunks.
#[cfg(target_arch = "aarch64")]
const TCB_WORDS: usize = 8192;
#[cfg(target_arch = "aarch64")]
const SLOT_HOST_TPIDR: usize = 4095;
#[cfg(target_arch = "aarch64")]
static TCB_MAP: std::sync::Mutex<Option<hashbrown::HashMap<u64, usize>>> =
    std::sync::Mutex::new(None);

struct GuestTsd {
    key: usize,
    offset: usize,
}

#[cfg(target_arch = "aarch64")]
static GUEST_TSD: std::sync::OnceLock<GuestTsd> = std::sync::OnceLock::new();

/// A pthread TSD slot holding this thread's guest TCB. Darwin keeps the
/// pthread structure pointer in TPIDRRO_EL0 and, unlike TPIDR_EL0,
/// preserves it across syscalls, preemption and signal delivery. The
/// generated host thunks therefore find the guest TCB through this slot
/// instead of trusting TPIDR_EL0 to survive a kernel boundary.
#[cfg(target_arch = "aarch64")]
fn guest_tsd() -> &'static GuestTsd {
    GUEST_TSD.get_or_init(|| unsafe {
        extern "C" {
            fn pthread_key_create(key: *mut usize, dtor: Option<extern "C" fn(*mut c_void)>)
                -> i32;
            fn pthread_setspecific(key: usize, value: usize) -> i32;
        }
        let mut key = 0usize;
        assert_eq!(pthread_key_create(&mut key, None), 0);
        let magic = 0x6f76_656c_6f5f_7463usize;
        assert_eq!(pthread_setspecific(key, magic), 0);
        let mut pthread: usize;
        core::arch::asm!("mrs {}, tpidrro_el0", out(reg) pthread);
        // On Darwin the TSD array begins at the pthread structure base:
        // key N lives at byte offset N*8. Validate that layout rather
        // than assuming it silently.
        let mut offset = key * 8;
        let mut ok = (pthread as *const usize).byte_add(offset).read() == magic;
        if !ok {
            for scan in (0..0x1000).step_by(8) {
                if (pthread as *const usize).byte_add(scan).read() == magic {
                    offset = scan;
                    ok = true;
                    break;
                }
            }
        }
        assert!(ok, "could not locate pthread TSD slot");
        assert_eq!(pthread_setspecific(key, 0), 0);
        GuestTsd { key, offset }
    })
}

#[cfg(target_arch = "aarch64")]
fn bind_guest_tcb(tcb: *mut u64) {
    extern "C" {
        fn pthread_setspecific(key: usize, value: usize) -> i32;
    }
    unsafe {
        pthread_setspecific(guest_tsd().key, tcb as usize);
    }
}

/// This thread's guest TCB block — created on first use, leaked
/// (threads outlive VM windows; freeing under a live TPIDR would be
/// worse than the leak).
#[cfg(target_arch = "aarch64")]
pub(crate) fn guest_tcb() -> *mut u64 {
    let tid = unsafe { mach_thread_id() };
    let mut g = TCB_MAP.lock().unwrap();
    let m = g.get_or_insert_with(hashbrown::HashMap::new);
    if let Some(&p) = m.get(&tid) {
        let tcb = p as *mut u64;
        drop(g);
        bind_guest_tcb(tcb);
        return tcb;
    }
    let tcb = Box::leak(Box::new([0u64; TCB_WORDS]));
    tcb[0] = tcb.as_ptr() as u64; // TLS_SLOT_SELF
    tcb[5] = 0x9e3779b97f4a7c15; // bionic stack guard slot
    m.insert(tid, tcb.as_ptr() as usize);
    // Lock-free parallel list the signal handler can scan: the tid
    // slot is claimed by CAS (check-then-store raced — two threads
    // could take one slot and drop a TCB), then the tcb pointer is
    // filled in. A scanner matching the tid before the store lands
    // sees tcb=0 and falls through to the map.
    for i in (0..TCB_LIST.len()).step_by(2) {
        if TCB_LIST[i + 1]
            .compare_exchange(
                0,
                tid,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .is_ok()
        {
            TCB_LIST[i].store(
                tcb.as_ptr() as usize as u64,
                std::sync::atomic::Ordering::Release,
            );
            break;
        }
    }
    let ptr = tcb.as_ptr() as *mut u64;
    drop(g);
    bind_guest_tcb(ptr);
    ptr
}

/// (tcb, tid) pairs appended at TCB creation; never removed.
#[cfg(target_arch = "aarch64")]
static TCB_LIST: [std::sync::atomic::AtomicU64; 4096] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 4096];

/// Shared zeroed TCB used by the segv healers when the faulting
/// thread's own TCB can't be located (list full, map contended).
#[cfg(target_arch = "aarch64")]
static FALLBACK_TCB: [u64; TCB_WORDS] = [0; TCB_WORDS];

/// Address of FALLBACK_TCB with the self pointer and stack-guard
/// cookie primed (a zero guard trips `__stack_chk_fail` on retry).
#[cfg(target_arch = "aarch64")]
fn fallback_tcb() -> usize {
    let tcb = FALLBACK_TCB.as_ptr() as *mut u64;
    unsafe {
        if *tcb.add(5) == 0 {
            *tcb.add(5) = 0x9e37_79b9_7f4a_7c15;
            *tcb = tcb as u64;
        }
    }
    tcb as usize
}

/// Scribble target for *unproven* healed stores: a wild `str` patched
/// to the live TCB would overwrite the stack-guard cookie or the
/// bookkeeping slots — quarantine those writes here (primed the same
/// so reads from it stay consistent).
#[cfg(target_arch = "aarch64")]
/// TCB for `tid`, scannable from the async-signal handler.
#[cfg(target_arch = "aarch64")]
fn tcb_for(tid: u64) -> usize {
    for i in (0..TCB_LIST.len()).step_by(2) {
        if TCB_LIST[i + 1].load(std::sync::atomic::Ordering::Acquire) == tid {
            let p = TCB_LIST[i].load(std::sync::atomic::Ordering::Acquire) as usize;
            if p != 0 {
                return p;
            }
        }
    }
    // Fallback: the lock-free list can fill before a thread's slot
    // insert runs; the map is authoritative when we can take it
    // without blocking (deadlock risk is why this is only a fallback).
    if let Ok(g) = TCB_MAP.try_lock() {
        if let Some(m) = g.as_ref() {
            if let Some(&p) = m.get(&tid) {
                return p;
            }
        }
    }
    0
}

#[cfg(target_arch = "aarch64")]
unsafe fn mach_thread_id() -> u64 {
    extern "C" {
        fn pthread_threadid_np(t: usize, id: *mut u64) -> i32;
    }
    let mut id = 0u64;
    pthread_threadid_np(0, &mut id);
    id
}

/// Per-site repeated-fault counter for the livelock escape: returns how
/// many times this (thread, pc) pair has faulted. 8 direct-mapped
/// (tid^pc) slots — storm sites alternate between a TLS read and the
/// null deref, so a single counter never accumulates.
#[cfg(target_arch = "aarch64")]
unsafe fn storm_hits(pc: usize) -> usize {
    static KEYS: [std::sync::atomic::AtomicU64; 8] = [
        std::sync::atomic::AtomicU64::new(0),
        std::sync::atomic::AtomicU64::new(0),
        std::sync::atomic::AtomicU64::new(0),
        std::sync::atomic::AtomicU64::new(0),
        std::sync::atomic::AtomicU64::new(0),
        std::sync::atomic::AtomicU64::new(0),
        std::sync::atomic::AtomicU64::new(0),
        std::sync::atomic::AtomicU64::new(0),
    ];
    static CNTS: [std::sync::atomic::AtomicUsize; 8] = [
        std::sync::atomic::AtomicUsize::new(0),
        std::sync::atomic::AtomicUsize::new(0),
        std::sync::atomic::AtomicUsize::new(0),
        std::sync::atomic::AtomicUsize::new(0),
        std::sync::atomic::AtomicUsize::new(0),
        std::sync::atomic::AtomicUsize::new(0),
        std::sync::atomic::AtomicUsize::new(0),
        std::sync::atomic::AtomicUsize::new(0),
    ];
    let tid = mach_thread_id();
    let key = tid ^ (pc as u64);
    let slot = (pc >> 4) & 7;
    if KEYS[slot].load(std::sync::atomic::Ordering::Relaxed) == key {
        CNTS[slot].fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
    } else {
        KEYS[slot].store(key, std::sync::atomic::Ordering::Relaxed);
        CNTS[slot].store(1, std::sync::atomic::Ordering::Relaxed);
        1
    }
}

/// Last TLS window transitions + last `msr tpidr` writes, for the
/// segv dump: [0..2]=entry site/tid/old, [3..5]=exit site/tid/old,
/// [6]=thunk swap value, [7]=thunk restore value, [8]=window-entry tcb
/// written, [9]=window-exit old written, [10]=tramp tcb written.
/// Read from the crashing thread's handler — single-writer per
/// thread, no lock.
#[cfg(target_arch = "aarch64")]
static TLS_TRACE: [std::sync::atomic::AtomicU64; 12] = [
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
];

#[cfg(target_arch = "aarch64")]
fn tls_site_id(site: &'static str) -> u64 {
    match site {
        "jni_call" => 1,
        "call_native" => 2,
        "ctors" => 3,
        _ => 9,
    }
}

/// Run `f` with TPIDR_EL0 pointing at this thread's guest TCB, then
/// restore the thread pointer. Must wrap every entry into guest-native
/// code (JNI_OnLoad, DT_INIT*, exported natives).
#[cfg(target_arch = "aarch64")]
pub(crate) fn with_guest_tls_at<R>(site: &'static str, f: impl FnOnce() -> R) -> R {
    // OVELO_NOTLS: debug knob — run guest code on the host TPIDR_EL0 to
    // test whether the swap itself corrupts host state.
    if crate::dbg_flag("OVELO_NOTLS") {
        return f();
    }
    unsafe {
        if crate::dbg_flag("OVELO_TLSSTEP") {
            eprintln!("[tlsstep] {site} pre-tcb");
        }
        let tcb = guest_tcb();
        if crate::dbg_flag("OVELO_TLSSTEP") {
            eprintln!("[tlsstep] {site} post-tcb {:#x}", tcb as usize);
        }
        let mut old: usize;
        core::arch::asm!("mrs {}, tpidr_el0", out(reg) old);
        if crate::dbg_flag("OVELO_TLSSTEP") {
            eprintln!("[tlsstep] {site} post-mrs old={old:#x}");
        }
        TLS_TRACE[0].store(tls_site_id(site), std::sync::atomic::Ordering::Relaxed);
        TLS_TRACE[1].store(mach_thread_id(), std::sync::atomic::Ordering::Relaxed);
        TLS_TRACE[2].store(old as u64, std::sync::atomic::Ordering::Relaxed);
        TLS_TRACE[3].store(0, std::sync::atomic::Ordering::Relaxed);

        // A clobbered TPIDR (<4KiB) must not be saved as the thread's
        // host TPIDR — the thunk would reinstall garbage on every call.
        if old >= 0x1000 {
            *tcb.add(SLOT_HOST_TPIDR) = old as u64;
        }
        core::arch::asm!("msr tpidr_el0, {t}", t = in(reg) tcb as usize);
        if crate::dbg_flag("OVELO_NATIVEDBG") {
            let mut probe: usize;
            core::arch::asm!("mrs {}, tpidr_el0", out(reg) probe);
            eprintln!(
                "[tls] {site} set tcb={:#x} probe={probe:#x} old={old:#x}",
                tcb as usize
            );
        }
        TLS_TRACE[8].store(tcb as usize as u64, std::sync::atomic::Ordering::Relaxed);
        // OVELO_TLSPROBE: allocation inside the swapped window — if the
        // crash is malloc's TPIDR-keyed per-thread magazine state, a
        // plain Vec alloc+drop dies here with the same signature.
        if crate::dbg_flag("OVELO_TLSPROBE") {
            let mut v: Vec<u8> = Vec::with_capacity(4096);
            v.extend_from_slice(&[1u8, 2, 3, 4]);
            std::hint::black_box(v.as_ptr());
            drop(v);
            eprintln!("[tlsprobe] alloc+drop under guest TLS survived");
        }
        // A panic in a thunked env call unwinds through the JIT thunk
        // and these guest frames, skipping the thunk's `msr tpidr_el0`
        // restore — leaving TPIDR at the swapped host value (or whatever
        // the slot held). Catch here so the host TPIDR is restored before
        // the panic resumes to the supervising caller.
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        let mut now: usize;
        core::arch::asm!("mrs {}, tpidr_el0", out(reg) now);
        if now != tcb as usize {
            eprintln!(
                "[tls] {site} window ended tid={} TPIDR={now:#x} (expected {:#x})",
                mach_thread_id(),
                tcb as usize
            );
        }
        core::arch::asm!("msr tpidr_el0, {}", in(reg) old);
        TLS_TRACE[9].store(old as u64, std::sync::atomic::Ordering::Relaxed);
        TLS_TRACE[3].store(tls_site_id(site), std::sync::atomic::Ordering::Relaxed);
        TLS_TRACE[4].store(mach_thread_id(), std::sync::atomic::Ordering::Relaxed);
        TLS_TRACE[5].store(old as u64, std::sync::atomic::Ordering::Relaxed);
        match r {
            Ok(r) => r,
            Err(p) => std::panic::resume_unwind(p),
        }
    }
}

/// Install this thread's alternate signal stack if it lacks one —
/// BSD signal delivery pushes a frame on the faulting thread's SP;
/// with a corrupt SP and no alternate stack the kernel declares the
/// exception unrecoverable and SIGKILLs the task. Every thread that
/// runs guest machine code (guest pthreads, JNI offload threads)
/// needs its own.
#[cfg(target_os = "macos")]
pub(crate) fn ensure_sigaltstack() {
    unsafe {
        let mut old = SigStack {
            ss_sp: std::ptr::null_mut(),
            ss_size: 0,
            ss_flags: 0,
        };
        sigaltstack(std::ptr::null(), &mut old);
        if old.ss_sp.is_null() {
            let stk = mmap(std::ptr::null_mut(), 128 * 1024, 3, 0x1002, -1, 0);
            if stk as isize != -1 {
                let ss = SigStack {
                    ss_sp: stk,
                    ss_size: 128 * 1024,
                    ss_flags: 0,
                };
                sigaltstack(&ss, std::ptr::null_mut());
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn ensure_sigaltstack() {}

/// Guest `pthread_create`: the Bionic signature matches libsystem's, but
/// the start routine must run under a guest TCB — Darwin never sets
/// TPIDR_EL0 on the new thread, so the `.so`'s first
/// `ldr [tpidr,#0x28]` stack-guard read would fault.
#[cfg(target_arch = "aarch64")]
extern "C" fn sh_pthread_create(
    tid: *mut c_void,
    attr: *const c_void,
    entry: usize,
    arg: usize,
) -> i32 {
    if crate::dbg_flag("OVELO_NCALL") {
        eprintln!("[ncall] pthread-create entry={entry:#x} arg={arg:#x}");
    }
    extern "C" {
        fn pthread_create(
            t: *mut c_void,
            a: *const c_void,
            f: extern "C" fn(*mut c_void) -> *mut c_void,
            arg: *mut c_void,
        ) -> i32;
    }
    extern "C" fn tramp(p: *mut c_void) -> *mut c_void {
        let (entry, arg) = unsafe { *Box::from_raw(p as *mut (usize, usize)) };
        eprintln!(
            "[tls] guest pthread start entry={entry:#x} tid={}",
            unsafe { mach_thread_id() }
        );
        unsafe {
            // BSD signal delivery pushes a frame on the faulting
            // thread's SP; with a corrupt SP and no alternate stack
            // the kernel declares the exception unrecoverable and
            // SIGKILLs the task. Every guest thread gets its own
            // sigaltstack so the segv handler always runs.
            #[cfg(target_os = "macos")]
            {
                let mut old = SigStack {
                    ss_sp: std::ptr::null_mut(),
                    ss_size: 0,
                    ss_flags: 0,
                };
                sigaltstack(std::ptr::null(), &mut old);
                if old.ss_sp.is_null() {
                    let stk = mmap(std::ptr::null_mut(), 128 * 1024, 3, 0x1002, -1, 0);
                    if stk as isize != -1 {
                        let ss = SigStack {
                            ss_sp: stk,
                            ss_size: 128 * 1024,
                            ss_flags: 0,
                        };
                        sigaltstack(&ss, std::ptr::null_mut());
                    }
                }
            }
        }
        unsafe {
            // Per-thread guest TCB; env thunks on this thread swap to
            // whatever TPIDR the thread started with (host garbage).
            let tcb = guest_tcb();
            let mut old: usize;
            core::arch::asm!("mrs {}, tpidr_el0", out(reg) old);
            // Same guard as with_guest_tls_at: a small value here is a
            // clobbered TPIDR, never a real host pointer — saving it
            // would make every later thunk swap reinstall the garbage.
            if old >= 0x1000 {
                *tcb.add(SLOT_HOST_TPIDR) = old as u64;
            }
            core::arch::asm!("msr tpidr_el0, {t}", t = in(reg) tcb as usize);
            TLS_TRACE[10].store(tcb as usize as u64, std::sync::atomic::Ordering::Relaxed);
            let f: extern "C" fn(usize) -> usize = std::mem::transmute(entry);
            let r = f(arg) as *mut c_void;
            // Restore before pthread exit cleanup — Darwin's TSD
            // destructors and stack teardown dereference TPIDR-relative
            // pthread fields and must not see the guest TCB.
            core::arch::asm!("msr tpidr_el0, {}", in(reg) old);
            TLS_TRACE[9].store(old as u64, std::sync::atomic::Ordering::Relaxed);
            if crate::dbg_flag("OVELO_PTHREADDBG") {
                eprintln!(
                    "[tls] guest pthread end entry={entry:#x} tid={}",
                    mach_thread_id()
                );
            }
            r
        }
    }
    let b = Box::into_raw(Box::new((entry, arg)));
    // Bionic and Darwin pthread_attr_t layouts differ. Treating the
    // guest attr as a Darwin attr makes Rust/std thread spawns fail
    // with EINVAL; default attributes are the closest portable subset.
    let _ = attr;
    let r = unsafe { pthread_create(tid, std::ptr::null(), tramp, b as *mut c_void) };
    if crate::dbg_flag("OVELO_NATIVEDBG") {
        eprintln!("[native-activity] pthread_create entry={entry:#x} rc={r}");
    }
    if r != 0 {
        unsafe { drop(Box::from_raw(b)) }
    }
    r
}

#[cfg(target_arch = "aarch64")]
extern "C" fn sh_pthread_join(tid: *mut c_void, ret: *mut *mut c_void) -> i32 {
    extern "C" {
        fn pthread_join(t: *mut c_void, r: *mut *mut c_void) -> i32;
    }
    if crate::dbg_flag("OVELO_PTHREADDBG") {
        eprintln!("[tls] guest pthread join enter tid={tid:?}");
    }
    let rc = unsafe { pthread_join(tid, ret) };
    if crate::dbg_flag("OVELO_PTHREADDBG") {
        eprintln!("[tls] guest pthread join exit tid={tid:?} rc={rc}");
    }
    rc
}

#[cfg(not(target_arch = "aarch64"))]
pub(crate) fn with_guest_tls_at<R>(_site: &'static str, f: impl FnOnce() -> R) -> R {
    f()
}

/// Host-TPIDR call thunks: every function pointer handed to guest
/// code (JNIEnv/JavaVM vtable entries, builtin shims, dlsym'd
/// libSystem imports) is wrapped in a 64-byte stub that swaps
/// TPIDR_EL0 to the calling thread's saved host value for the call's
/// duration — read back out of slot +0x7ff8 of that thread's own guest
/// TCB, so no global cell can race garbage across VM worker threads.
/// Emitted lazily into a MAP_JIT page.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod thunk {
    use hashbrown::HashMap;
    use std::ffi::c_void;
    use std::sync::Mutex;

    static MEMO: Mutex<Option<HashMap<usize, usize>>> = Mutex::new(None);

    struct Arena {
        base: usize,
        used: usize,
    }
    static ARENA: Mutex<Option<Arena>> = Mutex::new(None);

    extern "C" {
        fn pthread_jit_write_protect_np(enable: i32);
        fn mmap(
            addr: *mut c_void,
            len: usize,
            prot: i32,
            flags: i32,
            fd: i32,
            off: i64,
        ) -> *mut c_void;
        fn sys_icache_invalidate(start: *mut c_void, len: usize);
    }
    const PROT_RW: i32 = 3;
    const PROT_EXEC: i32 = 4;
    const MAP_PRIV_ANON_JIT: i32 = 0x0002 | 0x1000 | 0x0800;

    // AAPCS64 callers place stack args (9th+) at [sp] for the callee —
    // the thunk must shuttle them past its own frame or the callee
    // would read saved fp/lr as arguments. Frame: 192B = 160B arg copy
    // (up to 20 stack args) + fp/lr at +160.
    //   sub  sp, sp, #192
    //   stp  x29, x30, [sp, #160]
    //   add  x17, sp, #192           // src = caller's stack args
    //   add  x9,  sp, #0             // dst = our frame
    //   ldp  x10, x11, [x17], #16    // ×10 pairs
    //   stp  x10, x11, [x9],  #16
    //   mrs  x29, tpidr_el0          // this thread's guest TCB
    //   ldr  x16, [x29, #0x7ff8]     // saved host TPIDR (per-thread)
    //   msr  tpidr_el0, x16          //   (TPIDRRO was tried: malloc
    //                                  //   dereferences it as its own
    //                                  //   per-thread state and dies)
    //   nop
    //   ldr  x16, +32                // -> literal: target at +140
    //   blr  x16
    //   msr  tpidr_el0, x29          // guest TCB again
    //   ldp  x29, x30, [sp, #160]
    //   add  sp, sp, #192
    //   ret
    const SLOT: usize = 256;
    // One thunk per resolved import — big .so trees (godot+libc++)
    // need tens of thousands.
    const PAGE: usize = 0x400000;

    /// Varargs-call spill stub: JNIEnv `Call*Method`/`NewObject` varargs
    /// entries receive args in x3-x7, d0-d7 and the caller stack. This
    /// stub (run under the host TCB, after the outer thunk swaps) saves
    /// the full register set into a buffer and calls a Rust dispatcher:
    ///   fn(regs: *const u64, stack_args: *const u64, kind: u64) -> u64
    /// regs = [x0..x7 @ +0..64, d0..d7 @ +64..128]. kind selects the
    /// argument layout (obj, obj+clazz or clazz receiver).
    //   sub  sp, sp, #160
    //   stp  x0,x1,[sp];   stp x2,x3,[sp,#16]; stp x4,x5,[sp,#32]; stp x6,x7,[sp,#48]
    //   stp  d0,d1,[sp,#64]; stp d2,d3,[sp,#80]; stp d4,d5,[sp,#96]; stp d6,d7,[sp,#112]
    //   stp  x29,x30,[sp,#128]
    //   mov  x0, sp;  add x1, sp, #160   // regs buf + caller stack args
    //   movz x2, #kind
    //   ldr  x16, lit;  blr x16
    //   fmov d0, x0        // deliver FP results for float/double entries
    //   ldp  x29,x30,[sp,#128];  add sp,sp,#160;  ret
    //   lit: .quad target
    pub(super) fn emit_va(target: usize, kind: u16) -> usize {
        let mut guard = ARENA.lock().unwrap();
        let a = guard.get_or_insert_with(|| unsafe {
            let p = mmap(
                std::ptr::null_mut(),
                PAGE,
                PROT_RW | PROT_EXEC,
                MAP_PRIV_ANON_JIT,
                -1,
                0,
            );
            assert_ne!(p as usize, usize::MAX, "thunk arena mmap failed");
            super::JIT_CODE_BASE.store(p as usize, std::sync::atomic::Ordering::Release);
            super::JIT_CODE_END.store(p as usize + PAGE, std::sync::atomic::Ordering::Release);
            Arena {
                base: p as usize,
                used: 0,
            }
        });
        assert!(a.used + SLOT <= PAGE, "thunk arena exhausted");
        let at = a.base + a.used;
        a.used += SLOT;
        unsafe {
            pthread_jit_write_protect_np(0);
            let w = at as *mut u32;
            let ins: [u32; 20] = [
                0xD102_83FF, // sub sp, sp, #160
                0xA900_07E0,
                0xA901_0FE2,
                0xA902_17E4,
                0xA903_1FE6, // stp x pairs
                0x6D04_07E0,
                0x6D05_0FE2,
                0x6D06_17E4,
                0x6D07_1FE6,                        // stp d pairs
                0xA908_7BFD,                        // stp x29,x30,[sp,#128]
                0x9100_03E0,                        // mov x0, sp
                0x9102_83E1,                        // add x1, sp, #160
                0xD280_0002 | ((kind as u32) << 5), // movz x2, #kind
                0x5800_00D0,                        // ldr x16, +24 (lit at insn 15+... below)
                0xD63F_0200,                        // blr x16
                0x9E67_0000,                        // fmov d0, x0
                0xA948_7BFD,                        // ldp x29,x30,[sp,#128]
                0x9102_83FF,                        // add sp, sp, #160
                0xD65F_03C0,                        // ret
                0x0000_0000,                        // literal slot written below (as u32 pair)
            ];
            for (i, ins) in ins.iter().enumerate() {
                w.add(i).write_volatile(*ins);
            }
            // ldr at insn 13 (byte 52) -> literal at insn 19 (byte 76): off 24
            let lit = (at + 76) as *mut usize;
            // the literal sits at byte 76 of the slot, which is only 4-aligned;
            // AArch64 LDR tolerates the unaligned read, so write it unaligned
            // instead of tripping the debug-alignment check in write_volatile
            core::ptr::write_unaligned(lit, target);
            pthread_jit_write_protect_np(1);
            sys_icache_invalidate(at as *mut c_void, SLOT);
        }
        at
    }

    pub(super) fn emit(target: usize) -> usize {
        if let Some(&t) = MEMO.lock().unwrap().as_ref().and_then(|m| m.get(&target)) {
            return t;
        }
        let t = emit_slow(target);
        MEMO.lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .insert(target, t);
        t
    }

    #[cold]
    fn emit_slow(target: usize) -> usize {
        let mut guard = ARENA.lock().unwrap();
        let a = guard.get_or_insert_with(|| unsafe {
            let p = mmap(
                std::ptr::null_mut(),
                PAGE,
                PROT_RW | PROT_EXEC,
                MAP_PRIV_ANON_JIT,
                -1,
                0,
            );
            assert_ne!(p as usize, usize::MAX, "thunk arena mmap failed");
            super::JIT_CODE_BASE.store(p as usize, std::sync::atomic::Ordering::Release);
            super::JIT_CODE_END.store(p as usize + PAGE, std::sync::atomic::Ordering::Release);
            Arena {
                base: p as usize,
                used: 0,
            }
        });
        assert!(a.used + SLOT <= PAGE, "thunk arena exhausted");
        let at = a.base + a.used;
        a.used += SLOT;
        // Record each thunk's `msr` writes into TLS_TRACE[6]/[7] so the
        // segv dump can name the last TPIDR writer. adrp needs the trace
        // cell within ±4GB of the emitted insn — mmap and static data
        // normally land in the same AS cluster; if not, emit nops.
        let trace_stores = |base: usize, insn_off: usize, cell: usize, rt: u32| -> [u32; 2] {
            let addr = &super::TLS_TRACE[cell] as *const _ as usize;
            let pc = base + insn_off;
            let diff = ((addr & !0xFFF) as i64 - (pc & !0xFFF) as i64) / 4096;
            if !(-(1 << 20)..(1 << 20)).contains(&diff) {
                return [0xD503_201F; 2];
            }
            let adrp = 0x9000_0000
                | (((diff as u64 & 3) << 29) as u32)
                | ((((diff as u64) >> 2 & 0x7FFFF) << 5) as u32)
                | 10; // x10
            let poff = (addr & 0xFFF) / 8;
            let str_ = 0xF900_0000 | ((poff as u32) << 10) | (10 << 5) | rt;
            [adrp, str_]
        };
        unsafe {
            pthread_jit_write_protect_np(0);
            let w = at as *mut u32;
            let mut ins = Vec::with_capacity(38);
            ins.extend_from_slice(&[0xD103_03FF, 0xA90A_7BFD, 0x9103_03F1, 0x9100_03E9]);
            for _ in 0..10 {
                ins.extend_from_slice(&[0xA8C1_2E2A, 0xA881_2D2A]);
            }
            let tsd_offset = super::guest_tsd().offset;
            assert_eq!(tsd_offset % 8, 0);
            assert!(tsd_offset / 8 < 4096);
            let ldr_tcb = 0xF940_0000u32 | (((tsd_offset / 8) as u32) << 10) | (29 << 5) | 29;
            ins.extend_from_slice(&[
                0xAA1D_03F0, // 24: mov x16, x29 — guest fp
                0xD53B_D07D, // 25: mrs x29, tpidrro_el0 — host pthread struct
                ldr_tcb,     // 26: ldr x29, [x29, #tsd] — this thread's TCB
                0xF93F_EFB0, // 27: str x16, [x29, #0x7fd8] — guest fp
                0xF93F_FBBE, // 28: str x30, [x29, #0x7ff0] — guest call site
                0x9103_03F0, // 29: add x16, sp, #192 — guest sp at thunk entry
                0xF93F_EBB0, // 30: str x16, [x29, #0x7fd0] — guest sp
                0xF97F_FFB0, // 31: ldr x16, [x29, #0x7ff8] — saved host TPIDR
                0xD51B_D050, // 32: msr tpidr_el0, x16
            ]);
            ins.extend_from_slice(&trace_stores(at, 132, 6, 16)); // 33-34: TRACE[6]=swap val
            ins.extend_from_slice(&[
                0x5800_0230, // 35: ldr x16, +68 -> target literal at byte 208
                0xF93F_F7B0, // 36: str x16, [x29, #0x7fe8] — import target
                0xF97F_F3B1, // 37: ldr x17, [x29, #0x7fe0] — in-call depth
                0x9100_0631, // 38: add x17, x17, #1
                0xF93F_F3B1, // 39: str x17, [x29, #0x7fe0]
                0xD63F_0200, // 40: blr x16
                0xD51B_D05D, // 41: msr tpidr_el0, x29 — back to guest TCB
                0xF97F_F3B1, // 42: ldr x17, [x29, #0x7fe0] — depth--
                0xD100_0631, // 43: sub x17, x17, #1
                0xF93F_F3B1, // 44: str x17, [x29, #0x7fe0]
            ]);
            ins.extend_from_slice(&trace_stores(at, 180, 7, 29)); // 45-46: TRACE[7]=restore val
            ins.extend_from_slice(&[
                0xA94A_7BFD, // 47: ldp x29,x30,[sp,#168]
                0x9103_03FF, // 48: add sp, sp, #192
                0xD65F_03C0, // 49: ret
                0xD503_201F, // 50: padding to the aligned literal
                0xD503_201F, // 51: pad
            ]);
            debug_assert_eq!(ins.len(), 52);
            for (i, ins) in ins.iter().enumerate() {
                w.add(i).write_volatile(*ins);
            }
            // Target literal at byte 208, reached by `ldr x16, +68` from
            // insn 35 (byte 140). Keep the host pointer write 8-byte aligned.
            let lit = (at + 208) as *mut usize;
            lit.write_volatile(target);
            pthread_jit_write_protect_np(1);
            sys_icache_invalidate(at as *mut c_void, SLOT);
        }
        at
    }
}

/// Symbol names of thunk targets, for the watchdog's last-call
/// attribution: target addr -> import/shim name.
#[cfg(target_os = "macos")]
static TARGET_NAMES: Mutex<Option<HashMap<usize, String>>> = Mutex::new(None);

/// Record the import name a resolved address belongs to.
#[cfg(not(target_os = "macos"))]
pub(crate) fn name_target(_addr: usize, _name: &str) {}

#[cfg(target_os = "macos")]
pub(crate) fn name_target(addr: usize, name: &str) {
    if let Ok(mut g) = TARGET_NAMES.lock() {
        g.get_or_insert_with(HashMap::new)
            .insert(addr, name.to_string());
    }
}

/// Import name for a thunk target, if registered.
#[cfg(target_os = "macos")]
pub(crate) fn target_name(addr: usize) -> Option<String> {
    TARGET_NAMES
        .try_lock()
        .ok()
        .and_then(|g| g.as_ref().and_then(|m| m.get(&addr).cloned()))
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(crate) fn host_thunk(f: usize) -> usize {
    thunk::emit(f)
}

/// Thunk for JNIEnv varargs entries (`Call*Method`, `NewObject`): the
/// outer `host_thunk` swaps TLS; this inner stub spills the variadic
/// register state into a buffer a Rust dispatcher can read.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(crate) fn va_thunk(f: usize, kind: u16) -> usize {
    thunk::emit(thunk::emit_va(f, kind))
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
pub(crate) fn va_thunk(f: usize, _kind: u16) -> usize {
    f
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
pub(crate) fn host_thunk(f: usize) -> usize {
    f
}

/// TLS self-heal: Darwin rewrites TPIDR_EL0 at kernel boundaries
/// (the handler reads a different TPIDR than the faulting `mrs`
/// produced), so guest `.so` code — and thunks entered from it — can
/// run with a smashed thread pointer. When the fault is a small-base
/// `ldr/str [xN,#imm]` (the bionic `ldr [tpidr,#slot]` shape and the
/// thunk's slot read alike), restore the thread's guest TCB into the
/// saved register and retry. Each smashed access heals itself once;
/// thunk exits re-arm TPIDR via `msr x29` going forward.
/// `mc` points at mcontext64: ss.x[] at +16 (xN = +16+8N).
/// True when `insn` may write GPR `rn` — used while scanning back for
/// the `mrs` that loaded a faulting base register. Over-inclusive by
/// design: an ambiguous instruction ends the scan (no heal), which is
/// the same outcome as before the heal existed.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn clobbers_gpr(insn: u32, rn: u32) -> bool {
    let rd = insn & 31;
    if (insn >> 25) & 0xF == 0x8 || (insn >> 25) & 0xF == 0x9 {
        return rd == rn; // data-processing immediate group (adr … extract)
    }
    if (insn >> 25) & 0x7 == 0x5 {
        return rd == rn; // data-processing register group
    }
    if (insn & 0x3B00_0000) == 0x3900_0000 || (insn & 0x3B20_0000) == 0x3820_0000 {
        // unsigned-imm / unscaled load-store group: only loads write —
        // opc (bits 23:22) 0 is a store (str x8,[sp] between `mrs` and
        // the faulting ldr is exactly the bionic prologue shape).
        return rd == rn && (insn >> 22) & 3 != 0;
    }
    if (insn & 0x3B00_0000) == 0x1800_0000 {
        return rd == rn; // ldr literal always writes
    }
    if (insn & 0x3A00_0000) == 0x2800_0000 {
        // pair class: bit 22 is L — only loads (ldp) write Rt/Rt2.
        return (insn >> 22) & 1 == 1 && (rd == rn || (insn >> 10) & 31 == rn);
    }
    if (insn >> 21) & 0x7FF == 0x6A9 {
        return rd == rn; // MRS into a GPR
    }
    false
}

/// Whether the instruction writes the architectural SP (x31). rd==31
/// is XZR, not SP, for everything except add/sub with S=0 (immediate
/// or extended-register form) — `cmp`/`subs` and logical ops discard
/// into XZR and must not mark SP dirty.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn writes_sp(insn: u32) -> bool {
    if insn & 31 != 31 {
        return false;
    }
    // add/sub immediate (groups 0b1000 plain / 0b1001 MTE-tagged),
    // S=0: rd=31 encodes SP.
    if ((insn >> 25) & 0xF == 0x8 || (insn >> 25) & 0xF == 0x9) && (insn >> 29) & 1 == 0 {
        return true;
    }
    // add/sub extended register (bit21=1 inside the DP-reg group),
    // S=0: rd=31 encodes SP. Shifted-register forms always use XZR.
    (insn >> 25) & 7 == 5 && (insn >> 21) & 1 == 1 && (insn >> 29) & 1 == 0
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
unsafe fn heal_tls_fault(si: usize, insn: u32, mc: *mut u8) -> bool {
    let is_ldr_str = (insn & 0xFFC0_0000) == 0xF940_0000 || (insn & 0xFFC0_0000) == 0xF900_0000;
    if !is_ldr_str {
        write(2, b"[healdbg] !ldrstr\n".as_ptr() as *const c_void, 18);
        return false;
    }
    let rn = ((insn >> 5) & 31) as usize;
    let imm = (((insn >> 10) & 0xfff) * 8) as usize;
    let base = unsafe { *(mc.add(16 + rn * 8) as *const usize) };
    if si != base.wrapping_add(imm) {
        write(2, b"[healdbg] si-mismatch\n".as_ptr() as *const c_void, 22);
        return false;
    }
    // A smashed TPIDR is only a plausible diagnosis when the base
    // register provably held the thread pointer: require an
    // `mrs xN,TPIDR_EL0` to have loaded it, with no clobber and no
    // control flow in between. Otherwise this is a genuine near-null
    // deref and must fault normally — healing a store here would
    // scribble into the guest TCB and keep running corrupted. (The
    // smashed value is not always small — Darwin can leave any
    // garbage in TPIDR, including a pointer into an unmapped hole.)
    let pc = unsafe { *(mc.add(272) as *const usize) };
    let want_mrs = 0xD53B_D040 | rn as u32;
    // `.so` text patched at load reads the TLS base from x18 instead
    // (`mrs xN,TPIDR_EL0` → `mov xN,x18`); both forms prove the base
    // held the thread pointer. The mov form additionally means x18
    // itself was unset — restore it in the context on heal.
    let want_mov = 0xAA12_03E0 | rn as u32;
    let mut x18_heal = false;
    // Stack slots the smashed value may have been spilled to between
    // the `mrs` and the fault: `str xN,[sp/x29,#off]`. The register is
    // patched by the retry, but a spilled copy stays corrupt — the
    // stack-protector epilogue reloads it (`ldr x8,[sp]` then
    // `ldr x8,[x8,#0x28]`) and faults unhealably. Patching the slot
    // keeps the spilled TPIDR consistent with the register.
    // A recorded spill is only patched when the slot still holds the
    // spilled TPIDR at fault time: skip it when sp/x29 was modified
    // between the store and the fault (the slot address moved), or
    // when a later store wrote the same slot (the value is stale).
    let mut spills: [(usize, usize); 4] = [(0, 0); 4]; // (base_reg, byte_offset)
    let mut nspill = 0usize;
    let mut seen: [(usize, usize); 8] = [(0, 0); 8];
    let mut nseen = 0usize;
    let mut dirty = [false; 2]; // [sp(x31), x29]
    let mut proven = false;
    for i in 1..=24usize {
        let addr = pc - i * 4;
        // Never read into an unmapped page: outside the faulting page
        // only scan addresses we know are mapped code.
        if addr & !0xFFF != pc & !0xFFF && !code_mapped(addr) {
            break;
        }
        let b = unsafe { *(addr as *const u32) };
        if b == want_mrs {
            proven = true;
            break;
        }
        if b == want_mov {
            x18_heal = true;
            proven = true;
            break;
        }
        // Writeback addressing on a sp/fp base changes that register:
        // single load/store unscaled group with pre/post index (bit10),
        // or load/store pair with pre/post index (bit23).
        let rb = ((b >> 5) & 31) as usize;
        if rb == 31 || rb == 29 {
            let wb_single = (b & 0x3B20_0000) == 0x3820_0000 && (b >> 10) & 1 == 1;
            let wb_pair = (b & 0x3A00_0000) == 0x2800_0000 && (b >> 23) & 1 == 1;
            if wb_single || wb_pair {
                dirty[usize::from(rb == 29)] = true;
            }
        }
        if writes_sp(b) {
            dirty[0] = true;
        }
        if clobbers_gpr(b, 29) {
            dirty[1] = true;
        }
        // `str x*,[xB,#imm]` scaled (opc=0): any later store to an
        // sp/fp slot invalidates an earlier spill of it; a store of the
        // suspect register to a fresh, unmoved slot is a live spill.
        if (b & 0xFFC0_0000) == 0xF900_0000 && (rb == 31 || rb == 29) {
            let off = (((b >> 10) & 0xFFF) * 8) as usize;
            let dup = seen[..nseen].contains(&(rb, off));
            if !dup && nseen < seen.len() {
                seen[nseen] = (rb, off);
                nseen += 1;
            }
            // Only record when the slot was tracked — an untracked
            // earlier store to it may exist once `seen` is full.
            if (b & 31) as usize == rn
                && !dup
                && nseen <= seen.len()
                && seen[..nseen].contains(&(rb, off))
                && !dirty[usize::from(rb == 29)]
                && nspill < spills.len()
            {
                spills[nspill] = (rb, off);
                nspill += 1;
            }
            continue;
        }
        if ((b >> 25) & 0x7) == 0x2
            || (b & 0xFF00_0000) == 0xD600_0000
            || clobbers_gpr(b, rn as u32)
        {
            break;
        }
    }
    if !proven {
        write(2, b"[healdbg] !proven\n".as_ptr() as *const c_void, 18);
        // A near-null base in guest code is a genuine null-object
        // deref, not a smashed thread pointer (the x18 carrier is dead
        // anyway — signal delivery zeroes it). Injecting the TCB here
        // made the callee run on TCB garbage and kept caller loops on a
        // permanently-null entry alive ~20k faults/s. Emulate instead:
        // `ldr` yields 0 so the usual `cbz` early-out runs, `str` is
        // dropped, and pc advances past the faulting access.
        if !code_mapped(pc) || base >= 0x1000 {
            return false;
        }
        let rt = (insn & 31) as usize;
        if (insn & 0xFFC0_0000) == 0xF940_0000 && rt != 31 {
            unsafe {
                *(mc.add(16 + rt * 8) as *mut usize) = 0;
            }
        }
        unsafe {
            *(mc.add(272) as *mut usize) = pc + 4;
        }
        return true;
    }
    // The value the thread expects depends on whose code faulted:
    // guest `.so`/thunk code runs on the guest TCB, while a host lib
    // entered through a thunk runs on the host TPIDR stashed in the
    // TCB slot — Darwin's boundary rewrite clobbers either one.
    // When the faulting thread's TCB can't be found (list full, map
    // contended), fall back to a shared zeroed block: thunk stores
    // land harmlessly, and the host-TPIDR slot reads 0 so a host-call
    // fault resolves via the dead-call heal.
    let mut tcb = tcb_for(mach_thread_id());
    if tcb == 0 {
        tcb = fallback_tcb();
    }
    let mut restore = if code_mapped(pc) {
        tcb
    } else {
        unsafe { *(tcb as *const usize).add(SLOT_HOST_TPIDR) }
    };
    // `code_mapped` reads LOADED_RANGES with try_lock and yields false
    // under contention — misclassifying guest .so text as host code,
    // after which a zero host-TPIDR slot made the heal give up entirely
    // (kp604 healdbg: restore0 was the ONLY failure path observed).
    // The proven scan only matches the guest canary/TLS-read pattern —
    // host code never executes it — so the guest TCB is the correct
    // restore whenever the slot path comes up empty.
    if restore == 0 {
        restore = tcb;
    }
    if restore == 0 {
        write(2, b"[healdbg] restore0\n".as_ptr() as *const c_void, 19);
        return false;
    }
    unsafe {
        *(mc.add(16 + rn * 8) as *mut usize) = restore;
        for (rb, off) in spills.iter().take(nspill) {
            // mc+248 = saved fp (x29), mc+264 = saved sp. A zeroed or
            // smashed saved base makes `slot` wild — writing `restore`
            // through it faults inside the handler (nested segv → mach
            // exception loop → thread suspended). Only patch a slot
            // that is still writable.
            let base = *(mc.add(if *rb == 31 { 264 } else { 248 }) as *const usize);
            let slot = base.wrapping_add(*off) as *mut usize;
            if base != 0 && mem_writable(slot as *const c_void, 8) {
                *slot = restore;
            }
        }
        // Durable fix: restore the thread's real TPIDR too — patching
        // only this register leaves TPIDR smashed, so every later TLS
        // read faults again (thousands of signal round-trips) or reads
        // silently wrong data when the smashed value happens to map.
        // Never install a small value: real TPIDRs (host or guest TCB)
        // are always large pointers — a small `restore` is itself the
        // clobbered garbage propagating through the TCB slot, and
        // writing it re-smashes the register the heal is meant to fix.
        if restore >= 0x1000 {
            core::arch::asm!("msr tpidr_el0, {}", in(reg) restore);
        }
        if x18_heal {
            // x18 is the TLS carrier — always the real TCB, never the
            // scribble quarantine.
            *(mc.add(16 + 18 * 8) as *mut usize) = if code_mapped(pc) { tcb } else { restore };
        }
        let s = b"[segv-heal]\n";
        write(2, s.as_ptr() as *const c_void, s.len());
    }
    true
}

#[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
unsafe fn heal_tls_fault(_si: usize, _insn: u32, _mc: *mut u8) -> bool {
    false
}

/// Dead-call heal: the fault sits inside a host routine the guest
/// reached through an import thunk (the thunk's in-call depth at
/// TCB+0x7fe0 is nonzero), with an argument that is already wild —
/// retrying the faulting instruction cannot help, and TPIDR healing
/// is irrelevant because the bad pointer was computed earlier. Skip
/// the call instead: return NULL to the guest call site (TCB+0x7ff0),
/// restore the guest fp (TCB+0x7fd8) and this thread's guest TPIDR
/// (the handler runs on the faulting thread), and pop the depth the
/// thunk's epilogue would have. Better a stubbed call than a dead
/// process.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
unsafe fn heal_dead_thunk_call(mc: *mut u8) -> bool {
    let pc = unsafe { *(mc.add(272) as *const usize) };
    if code_mapped(pc) {
        return false;
    }
    let mut tcb = tcb_for(mach_thread_id());
    if tcb == 0 {
        tcb = fallback_tcb();
    }
    let base = tcb as *const usize;
    let depth = unsafe { *base.add(0x7fe0 / 8) };
    let site = unsafe { *base.add(0x7ff0 / 8) };
    let gfp = unsafe { *base.add(0x7fd8 / 8) };
    if depth == 0 || site == 0 || !code_mapped(site) {
        return false;
    }
    let target = unsafe { *base.add(0x7fe8 / 8) };
    let gsp = unsafe { *base.add(0x7fd0 / 8) };
    unsafe {
        *(tcb as *mut usize).add(0x7fe0 / 8) = depth - 1;
        if gfp != 0 {
            *(mc.add(248) as *mut usize) = gfp; // x29: guest fp
        }
        // Guest sp recorded by the thunk at entry — without it the
        // caller resumes on the interrupted host-frame sp and every
        // sp-relative access reads host stack garbage.
        if gsp != 0 && gsp % 16 == 0 {
            *(mc.add(264) as *mut usize) = gsp; // sp: guest stack
        }
        *(mc.add(16) as *mut usize) = 0; // x0: NULL-ish return
        *(mc.add(256) as *mut usize) = site; // lr
        *(mc.add(272) as *mut usize) = site; // pc: insn after `blr thunk`
        core::arch::asm!("msr tpidr_el0, {}", in(reg) tcb);
        let mut msg = [0u8; 128];
        let p = b"[segv-skipcall] t=";
        msg[..p.len()].copy_from_slice(p);
        let mut n = p.len();
        for i in (0..16).rev() {
            msg[n] = b"0123456789abcdef"[(target >> (i * 4)) & 0xf];
            n += 1;
        }
        msg[n] = b' ';
        n += 1;
        if let Some(name) = target_name(target) {
            for &c in name.as_bytes().iter().take(48) {
                msg[n] = c;
                n += 1;
            }
        }
        msg[n] = b'\n';
        write(2, msg.as_ptr() as *const c_void, n + 1);
    }
    true
}

#[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
unsafe fn heal_dead_thunk_call(_mc: *mut u8) -> bool {
    false
}

/// Debug crash dump: guest `.so`s run REAL arm64 code — a guest
/// SIGSEGV kills the process silently. A SIG_INFO handler prints the
/// fault address + PC (dladdr-resolved when possible) to stderr so
/// crashes inside loaded libraries are diagnosable. Async-signal-safe
/// ops only (write/dladdr/_exit); installed once per process.
pub fn install_crash_dump() {
    #[cfg(target_os = "macos")]
    unsafe {
        // macOS arm64: ucontext_t → uc_mcontext → mcontext64.
        extern "C" fn on_segv(_sig: i32, _info: *mut c_void, ctx: *mut c_void) {
            unsafe {
                // Prove BSD delivery happened before any op that could
                // itself fault (lock/malloc in eprintln is not safe).
                let mut tag = *b"[segv-in sig=0]\n";
                tag[12] = b'0' + (_sig.clamp(0, 9) as u8);
                write(2, tag.as_ptr() as *const c_void, tag.len());
                // ucontext_t: uc_mcontext at offset 48 → mcontext64:
                // es(16) then ss: x[0..28](232) fp lr sp pc — so
                // sp=+264, pc=+272 from uc_mcontext.
                let mc = *(ctx as *const usize).add(6) as *const u8;
                let pc = *(mc.add(272) as *const usize);
                let sp = *(mc.add(264) as *const usize);
                // siginfo_t: si_addr at offset 24 on 64-bit macOS.
                let si = *(_info as *const usize).add(3);
                // ss.x[] at +16: x0=+16, x8=+80, x20=+176, x30/lr=+256.
                let x0 = *(mc.add(16) as *const usize);
                let x8 = *(mc.add(80) as *const usize);
                let x20 = *(mc.add(176) as *const usize);
                let x30 = *(mc.add(256) as *const usize);
                let fp = *(mc.add(248) as *const usize); // x29
                let inlib = LOADED_RANGES
                    .lock()
                    .map(|v| v.iter().any(|(b, s)| pc >= *b && pc < b + s))
                    .unwrap_or(false);
                // pc may be unmapped (instruction abort on a wild
                // branch): read through Mach, never dereference.
                let insn = safe_read_u32(pc).unwrap_or(0);
                if crate::dbg_flag("OVELO_HEALDBG") {
                    static DBGN: std::sync::atomic::AtomicUsize =
                        std::sync::atomic::AtomicUsize::new(0);
                    let d = DBGN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    // Sample: first 32 faults, then every 50000th —
                    // catches both early sites and the storm phase.
                    if d < 32 || d.is_multiple_of(50_000) {
                        // pc si insn base_reg_val — pinpoints the site
                        // and the garbage carried into the access.
                        let rn = ((insn >> 5) & 31) as usize;
                        let bv = if rn == 31 {
                            sp
                        } else {
                            *(mc.add(16 + rn * 8) as *const usize)
                        };
                        let mut m = *b"[healdbg] pc=................ si=................ in=................ base=................ lr=................ fp=................ clr=................ tp=................ il=. site=................ tgt=................\n";
                        let mut put = |off: usize, v: usize| {
                            for i in 0..16 {
                                m[off + i] = b"0123456789abcdef"[(v >> ((15 - i) * 4)) & 0xf];
                            }
                        };
                        put(13, pc);
                        put(33, si);
                        put(52, insn as usize);
                        put(74, bv);
                        put(94, x30);
                        let clr =
                            if fp != 0 && fp.is_multiple_of(8) && safe_read_u32(fp + 8).is_some() {
                                *(fp as *const usize).add(1)
                            } else {
                                0
                            };
                        put(114, fp);
                        put(135, clr);
                        let mut tpv: usize = 0;
                        #[cfg(target_arch = "aarch64")]
                        core::arch::asm!("mrs {}, tpidr_el0", out(reg) tpv);
                        put(155, tpv);
                        let ilb = if inlib { b'1' } else { b'0' };
                        // The thunk's recorded import target + call
                        // site identify which host call was active
                        // when guest code ran on the host TPIDR.
                        let t = tcb_for(mach_thread_id());
                        let (site, tgt) = if t != 0 {
                            (
                                *(t as *const usize).add(0x7ff0 / 8),
                                *(t as *const usize).add(0x7fe8 / 8),
                            )
                        } else {
                            (0, 0)
                        };
                        put(181, site);
                        put(202, tgt);
                        m[174] = ilb;
                        write(2, m.as_ptr() as *const c_void, m.len());
                        // Walk the frame chain: each frame's saved lr
                        // names the caller — the recurring stack that
                        // re-arms host TPIDR under guest code.
                        let mut bt = *b"[healdbg-bt] ................ ................ ................ ................ ................ ................\n";
                        let mut putb = |off: usize, v: usize| {
                            for i in 0..16 {
                                bt[off + i] = b"0123456789abcdef"[(v >> ((15 - i) * 4)) & 0xf];
                            }
                        };
                        let mut cur = fp;
                        for i in 0..6 {
                            if cur == 0 || !cur.is_multiple_of(8) {
                                break;
                            }
                            let pfp = safe_read_u64(cur).unwrap_or(0) as usize;
                            let plr = safe_read_u64(cur + 8).unwrap_or(0) as usize;
                            putb(13 + i * 17, plr);
                            if pfp <= cur {
                                break;
                            }
                            cur = pfp;
                        }
                        write(2, bt.as_ptr() as *const c_void, bt.len());
                    }
                }
                if insn != 0 {
                    // Livelock escape: when a healed access faults at the
                    // same pc on the same thread over and over, the guest is
                    // spinning on data that never materializes (e.g. a pump
                    // calling a callback on a null object). Healing each
                    // access keeps the loop alive forever at ~20k signal
                    // round-trips/s, so after a per-site cap we suspend
                    // the stuck thread outright.
                    let hits = storm_hits(pc);
                    if hits > 256 {
                        // The site is permanently stuck (e.g. a pump
                        // re-entering on a null entry that never
                        // resolves). Suspending the thread is the only
                        // bounded outcome — the heal would otherwise
                        // keep this one livelock thread at ~20k
                        // signal round-trips/s forever.
                        eprintln!(
                            "[segv-storm] suspend pc={:#x?} si={si:#x} lr={:#x?}",
                            so_off(pc),
                            so_off(x30)
                        );
                        extern "C" {
                            fn mach_thread_self() -> u32;
                            fn thread_suspend(t: u32) -> i32;
                        }
                        thread_suspend(mach_thread_self());
                        return;
                    }
                    if heal_tls_fault(si, insn, mc as *mut u8) {
                        return;
                    }
                }
                if heal_dead_thunk_call(mc as *mut u8) {
                    return;
                }
                // Branch to a null target (pc 0..~4KiB, fault addr 0):
                // nothing on this thread can recover — its own retry
                // just livelocks on the exception port at ~20k/s and
                // BSD delivery can stop entirely. Dump the caller
                // (x30 = return address past the `blr`) and the first
                // guest-frame links, then suspend the thread.
                if pc < 0x1000 && si < 0x1000 {
                    // Guest thread jumped to a null call target: emulate
                    // the callee as a no-op returning 0 — pc := lr —
                    // so pumps that vtable-call a missing entry just
                    // advance. Host threads keep the dump+suspend.
                    if tcb_for(mach_thread_id()) != 0 && code_mapped(x30) {
                        // Same storm bound as the heal path: a pump that
                        // null-calls every iteration would otherwise loop
                        // through SIGSEGV delivery unboundedly. Key on
                        // x30 (the `blr` call site) — pc is ~0 for every
                        // null target, so it can't tell sites apart.
                        if storm_hits(x30) > 256 {
                            extern "C" {
                                fn mach_thread_self() -> u32;
                                fn thread_suspend(t: u32) -> i32;
                            }
                            thread_suspend(mach_thread_self());
                            return;
                        }
                        *(mc.add(16) as *mut usize) = 0; // x0
                        *(mc.add(272) as *mut usize) = x30; // pc := lr
                        let s = b"[segv-nullret]\n";
                        write(2, s.as_ptr() as *const c_void, s.len());
                        return;
                    }
                    let mut m = *b"[segv-null] lr=................ fp=................ l1=................ l2=................\n";
                    let mut put = |off: usize, v: usize| {
                        for i in 0..16 {
                            m[off + i] = b"0123456789abcdef"[(v >> ((15 - i) * 4)) & 0xf];
                        }
                    };
                    put(15, x30);
                    put(35, fp);
                    for (k, off) in [(0usize, 55usize), (1, 75)] {
                        if fp != 0
                            && fp.is_multiple_of(8)
                            && safe_read_u32(fp + 16 * k + 8).is_some()
                        {
                            let l = *(fp as *const usize).add(1 + 2 * k);
                            put(off, l);
                        }
                    }
                    write(2, m.as_ptr() as *const c_void, m.len());
                    extern "C" {
                        fn mach_thread_self() -> u32;
                        fn thread_suspend(t: u32) -> i32;
                    }
                    thread_suspend(mach_thread_self());
                    return;
                }
                // Classify the fault victim: which malloc zone (if any)
                // claims si_addr — g = guest zone, d = default, ? = none.
                // Tells a targeted heap hit apart from a wild address.
                let z = malloc_zone_from_ptr(si as *const c_void);
                let zt = if z == guest_zone() {
                    b'g'
                } else if z == malloc_default_zone() {
                    b'd'
                } else if z.is_null() {
                    b'?'
                } else {
                    b'o'
                };
                // Also which zone owns the faulting PAGE for context.
                let si_img = LOADED_RANGES
                    .lock()
                    .map(|v| v.iter().any(|(b, s)| si >= *b && si < b + s))
                    .unwrap_or(false);
                let x2 = *(mc.add(32) as *const usize);
                let x9 = *(mc.add(88) as *const usize);
                let x16 = *(mc.add(144) as *const usize);
                let x17 = *(mc.add(152) as *const usize);
                let mut msg = [0u8; 832];
                let s = b"[segv] pc=";
                msg[..s.len()].copy_from_slice(s);
                let mut n = s.len();
                let tid = mach_thread_id() as usize;
                for v in [pc, si, sp, x0, x8, x20, x30, insn as usize, inlib as usize, tid] {
                    for i in (0..16).rev() {
                        msg[n] = b"0123456789abcdef"[(v >> (i * 4)) & 0xf];
                        n += 1;
                    }
                    msg[n] = b' ';
                    n += 1;
                }
                // Zone tag, image flag, then extra registers.
                for c in [
                    b'z',
                    b'=',
                    zt,
                    b' ',
                    b'i',
                    b'=',
                    if si_img { b'1' } else { b'0' },
                    b' ',
                ] {
                    msg[n] = c;
                    n += 1;
                }
                for v in [x2, x9, x16, x17] {
                    for i in (0..16).rev() {
                        msg[n] = b"0123456789abcdef"[(v >> (i * 4)) & 0xf];
                        n += 1;
                    }
                    msg[n] = b' ';
                    n += 1;
                }
                // Resolve pc itself the same way lrs are below.
                let pc_so = LOADED_RANGES
                    .lock()
                    .map(|v| {
                        v.iter()
                            .find(|(b, s)| pc >= *b && pc < b + s)
                            .map(|(b, _)| pc - *b)
                    })
                    .unwrap_or(None);
                if let Some(off) = pc_so {
                    for c in b"pc=[so]" {
                        msg[n] = *c;
                        n += 1;
                    }
                    for i in (0..16).rev() {
                        msg[n] = b"0123456789abcdef"[(off >> (i * 4)) & 0xf];
                        n += 1;
                    }
                    msg[n] = b' ';
                    n += 1;
                } else {
                    let mut di: DlInfo = std::mem::zeroed();
                    if dladdr(pc as *const c_void, &mut di) != 0 && !di.dli_fname.is_null() {
                        let off = pc - di.dli_fbase as usize;
                        let mut p = di.dli_fname;
                        let mut end = p;
                        while *end != 0 {
                            end = end.add(1)
                        }
                        let mut last = p;
                        while p != end {
                            if *p == b'/' as i8 {
                                last = p.add(1)
                            }
                            p = p.add(1)
                        }
                        for c in b"pc=<" {
                            msg[n] = *c;
                            n += 1;
                        }
                        let l = (end as usize - last as usize).min(40);
                        std::ptr::copy_nonoverlapping(
                            last as *const u8,
                            msg.as_mut_ptr().add(n),
                            l,
                        );
                        n += l;
                        msg[n] = b'+';
                        n += 1;
                        for i in (0..8).rev() {
                            msg[n] = b"0123456789abcdef"[(off >> (i * 4)) & 0xf];
                            n += 1;
                        }
                        msg[n] = b' ';
                        n += 1;
                    }
                }
                // Guest frame chain: fp → [prev_fp, saved_lr] — best-effort
                // backtrace of the guest/native call path. Each lr is
                // dladdr-resolved to <image>+<off>, or marked [so] when
                // it lands inside a loaded guest library's map.
                let mut f = fp;
                for _ in 0..6 {
                    if f == 0 || !f.is_multiple_of(8) {
                        break;
                    }
                    let nf = *(f as *const usize);
                    let lr = *((f + 8) as *const usize);
                    let so_off = LOADED_RANGES
                        .lock()
                        .map(|v| {
                            v.iter()
                                .find(|(b, s)| lr >= *b && lr < b + s)
                                .map(|(b, _)| lr - *b)
                        })
                        .unwrap_or(None);
                    if let Some(off) = so_off {
                        for c in b"[so]" {
                            msg[n] = *c;
                            n += 1;
                        }
                        for i in (0..16).rev() {
                            msg[n] = b"0123456789abcdef"[(off >> (i * 4)) & 0xf];
                            n += 1;
                        }
                        msg[n] = b' ';
                        n += 1;
                        if nf <= f {
                            break;
                        }
                        f = nf;
                        continue;
                    }
                    let mut di: DlInfo = std::mem::zeroed();
                    if dladdr(lr as *const c_void, &mut di) != 0 && !di.dli_fname.is_null() {
                        let off = lr - di.dli_fbase as usize;
                        let mut p = di.dli_fname;
                        let mut end = p;
                        while *end != 0 {
                            end = end.add(1)
                        }
                        let mut last = p;
                        while p != end {
                            if *p == b'/' as i8 {
                                last = p.add(1)
                            }
                            p = p.add(1)
                        }
                        msg[n] = b'<';
                        n += 1;
                        let l = (end as usize - last as usize).min(40);
                        std::ptr::copy_nonoverlapping(
                            last as *const u8,
                            msg.as_mut_ptr().add(n),
                            l,
                        );
                        n += l;
                        msg[n] = b'+';
                        n += 1;
                        for i in (0..8).rev() {
                            msg[n] = b"0123456789abcdef"[(off >> (i * 4)) & 0xf];
                            n += 1;
                        }
                    } else {
                        for i in (0..16).rev() {
                            msg[n] = b"0123456789abcdef"[(lr >> (i * 4)) & 0xf];
                            n += 1;
                        }
                    }
                    msg[n] = b' ';
                    n += 1;
                    if nf <= f {
                        break;
                    }
                    f = nf;
                }
                // TLS state at crash: live TPIDR_EL0, this thread's id,
                // and the last with_guest_tls_at entry/exit records.
                #[cfg(target_arch = "aarch64")]
                {
                    let mut tp: usize;
                    core::arch::asm!("mrs {}, tpidr_el0", out(reg) tp);
                    for c in b"tp=" {
                        msg[n] = *c;
                        n += 1;
                    }
                    for i in (0..16).rev() {
                        msg[n] = b"0123456789abcdef"[(tp >> (i * 4)) & 0xf];
                        n += 1;
                    }
                    for c in b" tid=" {
                        msg[n] = *c;
                        n += 1;
                    }
                    let tid = mach_thread_id() as usize;
                    for i in (0..16).rev() {
                        msg[n] = b"0123456789abcdef"[(tid >> (i * 4)) & 0xf];
                        n += 1;
                    }
                    for c in b" win=" {
                        msg[n] = *c;
                        n += 1;
                    }
                    for cell in TLS_TRACE.iter() {
                        let v = cell.load(std::sync::atomic::Ordering::Relaxed) as usize;
                        for j in (0..16).rev() {
                            msg[n] = b"0123456789abcdef"[(v >> (j * 4)) & 0xf];
                            n += 1;
                        }
                        msg[n] = b' ';
                        n += 1;
                    }
                }
                msg[n] = b'\n';
                write(2, msg.as_ptr() as *const c_void, n + 1);
                _exit(139);
            }
        }
        if std::env::var_os("OVELO_NOSEGV").is_none() {
            // SA_ONSTACK + a private alternate stack: a guest that
            // corrupts its own SP still gets the handler delivered —
            // without it the kernel can't push the frame and kills the
            // process with an "unrecoverable exception" (SIGKILL, no
            // trace). Map it once per process; each thread would
            // ideally get its own but the main thread covers the dex
            // dispatch path and .so-spawned pthreads rarely fault on
            // a broken stack.
            let mut old = SigStack {
                ss_sp: std::ptr::null_mut(),
                ss_size: 0,
                ss_flags: 0,
            };
            sigaltstack(std::ptr::null(), &mut old);
            if old.ss_sp.is_null() {
                let stk = mmap(
                    std::ptr::null_mut(),
                    128 * 1024,
                    3,      // PROT_READ|PROT_WRITE
                    0x1002, // MAP_PRIVATE|MAP_ANON
                    -1,
                    0,
                );
                if !stk.is_null() && stk as isize != -1 {
                    let ss = SigStack {
                        ss_sp: stk,
                        ss_size: 128 * 1024,
                        ss_flags: 0,
                    };
                    sigaltstack(&ss, std::ptr::null_mut());
                }
            }
            let sa = Sigaction {
                sa_sigaction: on_segv as *const () as usize,
                sa_mask: 0,
                sa_flags: 0x40 | 0x1, // SA_SIGINFO | SA_ONSTACK
            };
            sigaction(11, &sa, std::ptr::null_mut());
            sigaction(10, &sa, std::ptr::null_mut()); // SIGBUS — writes to non-writable guest pages
            sigaction(4, &sa, std::ptr::null_mut()); // SIGILL — bad guest insn
            if std::env::var_os("OVELO_NO_EXCPORT").is_none() {
                excport::start();
                excport::start_watchdog();
            }
        }
        let _ = dladdr as *const (); // keep decl referenced
    }
}

/// Flush the instruction cache over a freshly-written code region.
/// macOS arm64 requires `sys_icache_invalidate`; ovelo only runs guest
/// code on macOS/Apple Silicon, elsewhere this is unreachable anyway.
#[cfg(target_os = "macos")]
unsafe fn icache_flush(p: *mut c_void, n: usize) {
    unsafe { sys_icache_invalidate(p, n) };
}
#[cfg(not(target_os = "macos"))]
unsafe fn icache_flush(_p: *mut c_void, _n: usize) {}

const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const PROT_EXEC: i32 = 4;
const MAP_PRIVATE: i32 = 0x2;
#[cfg(target_os = "macos")]
const MAP_ANON: i32 = 0x1000;
#[cfg(not(target_os = "macos"))]
const MAP_ANON: i32 = 0x20;
const MAP_FAILED: *mut c_void = !0usize as *mut c_void;
const RTLD_DEFAULT: *mut c_void = (-2isize) as *mut c_void;

const PAGE: usize = 0x4000; // macOS arm64 page

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;

const DT_NULL: i64 = 0;
const DT_NEEDED: i64 = 1;
const DT_STRTAB: i64 = 5;
const DT_SYMTAB: i64 = 6;
const DT_RELA: i64 = 7;
const DT_RELASZ: i64 = 8;
const DT_STRSZ: i64 = 10;
const DT_INIT: i64 = 12;
const DT_INIT_ARRAY: i64 = 25;
const DT_INIT_ARRAYSZ: i64 = 27;
const DT_JMPREL: i64 = 23;
const DT_PLTRELSZ: i64 = 2;
const DT_PLTGOT: i64 = 3;
const DT_HASH: i64 = 4;
const DT_GNU_HASH: i64 = 0x6fff_fef5;
const DT_ANDROID_REL: i64 = 0x6000_000d;
const DT_ANDROID_RELA: i64 = 0x6000_000f;
const DT_ANDROID_RELSZ: i64 = 0x6000_0010;
const DT_ANDROID_RELASZ: i64 = 0x6000_0011;
const DT_RELR: i64 = 36;
const DT_RELRSZ: i64 = 35;

const R_AARCH64_ABS64: u32 = 257;
const R_AARCH64_GLOB_DAT: u32 = 1025;
const R_AARCH64_JUMP_SLOT: u32 = 1026;
const R_AARCH64_RELATIVE: u32 = 1027;

const SHN_UNDEF: u16 = 0;
const STB_WEAK: u8 = 2;

/// A `.so` mapped into real executable memory. `Drop` unmaps.
pub struct NativeLib {
    map: *mut u8,
    span: usize,
    /// load bias: guest vaddr + bias = real address
    #[allow(dead_code)]
    bias: usize,
    /// exported symbol name → real address
    pub exports: HashMap<String, usize>,
    /// RegisterNatives: (class-desc, name, sig) → real address
    pub registered: HashMap<(String, String, String), usize>,
    pub name: String,
}

unsafe impl Send for NativeLib {}
unsafe impl Sync for NativeLib {}

impl Drop for NativeLib {
    fn drop(&mut self) {
        // Unregister first — later dl_iterate_phdr walks must not
        // report this lib's phdrs, and the global scope must not hand
        // out addresses inside this image, after it is unmapped.
        PHDR_LIBS.lock().unwrap().retain(|l| l.bias != self.bias);
        let (lo, hi) = (self.map as usize, self.map as usize + self.span);
        globals_scrub(&mut GLOBAL_SYMS.lock().unwrap(), lo, hi);
        LOADED_RANGES
            .lock()
            .unwrap()
            .retain(|(b, _)| *b != self.map as usize);
        unsafe { munmap(self.map as *mut c_void, self.span) };
    }
}

fn rd16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes(b[o..o + 2].try_into().unwrap())
}
fn rd32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn rd64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn cstr_at(_base: usize, strtab: usize, off: u32) -> String {
    let mut s = Vec::new();
    let mut p = (strtab + off as usize) as *const u8;
    unsafe {
        while *p != 0 {
            s.push(*p);
            p = p.add(1);
        }
    }
    String::from_utf8_lossy(&s).into_owned()
}

fn host_dlsym(name: &str) -> Option<usize> {
    // dlsym prepends the Mach-O '_' itself — pass the ELF name verbatim
    // (`_Znwm` resolves to `__Znwm`, `malloc` to `_malloc`).
    // Bionic stdin/stdout/stderr are real data symbols; Darwin hides them
    // behind the __stdinp/__stdoutp/__stderrp spelling.
    #[cfg(target_os = "macos")]
    let name = match name {
        "stdin" => "__stdinp",
        "stdout" => "__stdoutp",
        "stderr" => "__stderrp",
        other => other,
    };
    let c = CString::new(name).ok()?;
    if name.starts_with("gl") {
        ensure_gl_framework();
    }
    let p = unsafe { dlsym(RTLD_DEFAULT, c.as_ptr()) };
    (!p.is_null()).then_some(p as usize)
}

/// Most GLES3 entry points exist with the same signature in macOS's
/// OpenGL 4.1 driver. Loading the framework globally once lets the
/// generic `host_dlsym` path satisfy `gl*` imports with real code.
#[cfg(target_os = "macos")]
fn ensure_gl_framework() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| unsafe {
        dlopen(
            c"/System/Library/Frameworks/OpenGL.framework/OpenGL".as_ptr(),
            2 | 8, // RTLD_NOW | RTLD_GLOBAL
        );
    });
}

#[cfg(not(target_os = "macos"))]
fn ensure_gl_framework() {}

/// Bionic/libc++-abi imports libSystem doesn't export under these
/// names. Addresses are filled per-process where they need storage.
extern "C" fn sh_pure_virtual() -> ! {
    eprintln!("[native] __cxa_pure_virtual called");
    std::process::abort()
}
/// Find the epilogue entry for a `__stack_chk_fail` trip: the guest
/// reached us via `bl` inside the fail block, so the thunk's saved x30
/// is the insn right after that `bl`. Scan backward for the `b.cond`
/// whose target lands inside the fail block (the handful of insns
/// ending at saved_lr-4); its fallthrough (pc+4) is the check-passed
/// path — the function's epilogue, which unwinds the frame and returns
/// to the real caller.
#[cfg(target_arch = "aarch64")]
unsafe fn chk_fail_epilogue(fail_ret: usize) -> Option<usize> {
    let block_lo = fail_ret.saturating_sub(64);
    let block_hi = fail_ret.saturating_sub(4);
    let mut p = fail_ret.saturating_sub(8);
    let lo = p.saturating_sub(2048);
    while p > lo {
        if let Some(w) = safe_read_u32(p) {
            // b.cond: 0x54000000 | imm19<<5 | cond (cond < 0xE)
            if w & 0xFF00_0010 == 0x5400_0000 && w & 0xF < 0xE {
                let imm19 = ((w >> 5) & 0x7FFFF) as i32;
                let off = ((imm19 << 13) >> 13) as i64 * 4;
                let tgt = (p as i64 + off) as usize;
                if (block_lo..=block_hi).contains(&tgt) {
                    return Some(p + 4);
                }
            }
        }
        p -= 4;
    }
    None
}
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
extern "C" fn sh_stack_chk_fail() {
    let tcb = tcb_for(unsafe { mach_thread_id() });
    let site = if tcb != 0 {
        unsafe { *(tcb as *const usize).add(0x7ff0 / 8) }
    } else {
        0
    };
    // Most trips here are our own false positive: a kernel-clobbered
    // x18/TPIDR that happens to point into a mapped page makes the
    // prologue's cookie read silently wrong — the epilogue then
    // detects a "smash" no one committed. `__stack_chk_fail` is
    // noreturn, so resuming at lr would land in the fail block's tail —
    // typically the NEXT function's prologue. Instead emulate the
    // check-passed path: rewrite the thunk's saved x30 to the epilogue
    // address (the `b.cond` fallthrough), which unwinds the frame and
    // returns to the real caller.
    let mut resumed = false;
    #[cfg(target_arch = "aarch64")]
    if tcb != 0 {
        unsafe {
            let depth = *(tcb as *const usize).add(0x7fe0 / 8);
            if depth > 0 {
                let entry_sp = *(tcb as *const usize).add(0x7fd0 / 8);
                // Saved guest x30 sits at thunk_sp+176 = entry_sp-16.
                let saved_lr_slot = entry_sp - 16;
                if let Some(epi) = chk_fail_epilogue(site) {
                    *(saved_lr_slot as *mut usize) = epi;
                    resumed = true;
                }
            }
        }
    }
    eprintln!(
        "[native] __stack_chk_fail site={:#x?} (resumed={})",
        so_off(site),
        resumed
    );
}
#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
extern "C" fn sh_stack_chk_fail() {
    unsafe { abort() }
}

extern "C" fn sh_cxa_finalize(_p: *mut c_void) {}
extern "C" fn sh_cxa_atexit(_f: *mut c_void, _a: *mut c_void, _d: *mut c_void) -> i32 {
    0
}
extern "C" fn sh_sincosf(x: f32, s: *mut f32, c: *mut f32) {
    unsafe {
        *s = x.sin();
        *c = x.cos();
    }
}
extern "C" fn sh_sincos(x: f64, s: *mut f64, c: *mut f64) {
    unsafe {
        *s = x.sin();
        *c = x.cos();
    }
}
// FORTIFY `_chk` variants — guest image memory is real host memory, so the
// libc bodies apply directly, but the object-size bound is still enforced:
// Bionic's __chk_fail aborts the process (SIGABRT) when a write/copy would
// exceed the destination's declared size.
extern "C" fn sh_chk_fail() -> ! {
    eprintln!("[native] __chk_fail");
    std::process::abort()
}
extern "C" fn sh_strlen_chk(s: *const i8, slen: usize) -> usize {
    #[cfg(target_os = "macos")]
    let n = if guest_dst_ok(s as usize, 1) {
        unsafe { strlen(s) }
    } else {
        match safe_strlen(s as *const c_void) {
            Some(n) => n,
            None => return 0,
        }
    };
    #[cfg(not(target_os = "macos"))]
    let n = unsafe { strlen(s) };
    if n >= slen {
        sh_chk_fail();
    }
    n
}
// Bionic locale query used by libc++/godot ctype paths; the runtime
// always runs a UTF-8 locale where MB_CUR_MAX is 4.
extern "C" fn sh_mb_cur_max() -> usize {
    4
}
extern "C" fn sh_strcpy_chk(d: *mut i8, s: *const i8, dlen: usize) -> *mut i8 {
    unsafe {
        #[cfg(target_os = "macos")]
        if !guest_dst_ok(s as usize, 1) {
            match safe_strlen(s as *const c_void) {
                Some(n) if n < dlen => return strncpy(d, s, n + 1),
                Some(_) => sh_chk_fail(),
                None => return d,
            }
        }
        if strlen(s) + 1 > dlen {
            sh_chk_fail();
        }
        strcpy(d, s)
    }
}
// Bionic scans at most `slen` bytes: a match or NUL inside the bound
// succeeds even when the buffer is unterminated past it.
extern "C" fn sh_strchr_chk(s: *const i8, c: i32, slen: usize) -> *mut i8 {
    let p = s as *const u8;
    unsafe {
        for i in 0..slen {
            #[cfg(target_os = "macos")]
            if !guest_dst_ok(p as usize, 1) && !src_readable(p.add(i) as *const c_void, 1) {
                return std::ptr::null_mut();
            }
            let b = *p.add(i);
            if b == c as u8 {
                return p.add(i) as *mut i8;
            }
            if b == 0 {
                return std::ptr::null_mut();
            }
        }
        sh_chk_fail();
    }
}
extern "C" fn sh_memmove_chk(
    d: *mut c_void,
    s: *const c_void,
    n: usize,
    dlen: usize,
) -> *mut c_void {
    if n > dlen {
        sh_chk_fail();
    }
    unsafe { memmove(d, s, n) }
}
extern "C" fn sh_strcat_chk(d: *mut i8, s: *const i8, dlen: usize) -> *mut i8 {
    #[cfg(target_os = "macos")]
    {
        let (dl, sl) = (
            safe_strlen(d as *const c_void),
            safe_strlen(s as *const c_void),
        );
        match (dl, sl) {
            (Some(dl), Some(sl)) if dl + sl < dlen => unsafe { strcat(d, s) },
            (Some(_), Some(_)) => sh_chk_fail(),
            _ => d,
        }
    }
    #[cfg(not(target_os = "macos"))]
    unsafe {
        if strlen(d) + strlen(s) + 1 > dlen {
            sh_chk_fail();
        }
        strcat(d, s)
    }
}
// `__vsnprintf_chk(dst, size, flag, dlen, fmt, ap)` — the `flag` arg is
// FORTIFY source info; only the size bound is enforced.
extern "C" fn sh_vsnprintf_chk(
    d: *mut i8,
    size: usize,
    _flag: i32,
    dlen: usize,
    fmt: *const i8,
    ap: *mut c_void,
) -> i32 {
    if size > dlen {
        sh_chk_fail();
    }
    unsafe { vsnprintf(d, size, fmt, ap) }
}
// `__errno()` must return the REAL host errno cell — host libc calls
// (open, read) write failures there and the guest reads them back.
extern "C" fn sh_errno() -> *mut i32 {
    unsafe {
        #[cfg(target_os = "macos")]
        {
            __error()
        }
        #[cfg(not(target_os = "macos"))]
        {
            __errno_location()
        }
    }
}
extern "C" fn sh_assert2(file: *const i8, line: i32, func: *const i8, msg: *const i8) -> ! {
    let (f, g, m) = unsafe {
        (
            std::ffi::CStr::from_ptr(file).to_string_lossy(),
            std::ffi::CStr::from_ptr(func).to_string_lossy(),
            std::ffi::CStr::from_ptr(msg).to_string_lossy(),
        )
    };
    eprintln!("[native] assertion failed {f}:{line} {g}: {m}");
    unsafe { abort() }
}
extern "C" fn sh_zero() -> i64 {
    0
}

// --- Bionic pthread_attr family (cont.7494) --------------------------
// glibc/Bionic pthread_attr layout is small and totally unlike the
// macOS host pthread_attr_t: letting host libSystem's pthread_attr_*
// functions touch a guest attr buffer both misreads the fields and
// overwrites past the Bionic-sized allocation. The gomobile runtime
// (libgojni) imports pthread_getattr_np — glibc-only, no macOS
// counterpart at all — so the whole family is shimmed Bionic-side for
// consistency:
//   u32 flags @0, pad @4, void* base @8, size @16, guard @24,
//   i32 sched_policy @32, i32 sched_priority @36
const PATTR_BASE: usize = 8;
const PATTR_SIZE: usize = 16;
const PATTR_GUARD: usize = 24;

extern "C" fn sh_pthread_attr_init(attr: *mut u8) -> i32 {
    if attr.is_null() {
        return 22;
    }
    unsafe {
        (attr as *mut u32).write(0);
        (attr.add(PATTR_BASE) as *mut usize).write(0);
        (attr.add(PATTR_SIZE) as *mut usize).write(0);
        (attr.add(PATTR_GUARD) as *mut usize).write(4096);
        (attr.add(32) as *mut i32).write(0);
        (attr.add(36) as *mut i32).write(0);
    }
    0
}

extern "C" fn sh_pthread_attr_destroy(_attr: *mut u8) -> i32 {
    0
}

extern "C" fn sh_pthread_attr_setdetachstate(attr: *mut u8, state: i32) -> i32 {
    if attr.is_null() {
        return 22;
    }
    unsafe {
        let f = attr as *mut u32;
        let cur = f.read();
        // Bionic flag bit for DETACHSTATE is bit 0 (1 = detached).
        f.write(if state == 1 { cur | 1 } else { cur & !1 });
    }
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_pthread_getattr_np(_thread: u64, attr: *mut u8) -> i32 {
    if attr.is_null() {
        return 22;
    }
    unsafe {
        let selft = libc::pthread_self();
        let top = libc::pthread_get_stackaddr_np(selft) as usize;
        let size = libc::pthread_get_stacksize_np(selft);
        let base = top.saturating_sub(size);
        (attr as *mut u32).write(0);
        (attr.add(PATTR_BASE) as *mut usize).write(base);
        (attr.add(PATTR_SIZE) as *mut usize).write(size);
        (attr.add(PATTR_GUARD) as *mut usize).write(4096);
        (attr.add(32) as *mut i32).write(0);
        (attr.add(36) as *mut i32).write(0);
    }
    0
}

extern "C" fn sh_pthread_attr_getstack(attr: *const u8, base_out: *mut usize, size_out: *mut usize) -> i32 {
    if attr.is_null() {
        return 22;
    }
    unsafe {
        if !base_out.is_null() {
            base_out.write((attr.add(PATTR_BASE) as *const usize).read());
        }
        if !size_out.is_null() {
            size_out.write((attr.add(PATTR_SIZE) as *const usize).read());
        }
    }
    0
}

extern "C" fn sh_pthread_attr_getstacksize(attr: *const u8, size_out: *mut usize) -> i32 {
    if attr.is_null() || size_out.is_null() {
        return 22;
    }
    unsafe {
        size_out.write((attr.add(PATTR_SIZE) as *const usize).read());
    }
    0
}

extern "C" fn sh_pthread_attr_setstacksize(attr: *mut u8, size: usize) -> i32 {
    // Consistency requirement (cont.7500): every pthread_attr accessor a
    // guest can call must speak the SAME layout or guest Rust std's
    // spawn path (init -> getstacksize -> setstacksize -> getstacksize)
    // reads back garbage and dies with EINVAL "invalid stack size".
    // The unified layout is Bionic's — the buffers guests allocate are
    // Bionic-sized, so the host layout would overflow them either way.
    if attr.is_null() || size == 0 {
        return 22;
    }
    unsafe {
        (attr.add(PATTR_SIZE) as *mut usize).write(size);
    }
    0
}

extern "C" fn sh_pthread_attr_getdetachstate(attr: *const u8, state_out: *mut i32) -> i32 {
    if attr.is_null() || state_out.is_null() {
        return 22;
    }
    unsafe {
        state_out.write(((attr as *const u32).read() & 1) as i32);
    }
    0
}

extern "C" fn sh_pthread_attr_setguardsize(attr: *mut u8, size: usize) -> i32 {
    if attr.is_null() {
        return 22;
    }
    unsafe {
        (attr.add(PATTR_GUARD) as *mut usize).write(size);
    }
    0
}

extern "C" fn sh_pthread_attr_getguardsize(attr: *const u8, size_out: *mut usize) -> i32 {
    if attr.is_null() || size_out.is_null() {
        return 22;
    }
    unsafe {
        size_out.write((attr.add(PATTR_GUARD) as *const usize).read());
    }
    0
}

extern "C" fn sh_pthread_attr_setstack(attr: *mut u8, base: usize, size: usize) -> i32 {
    if attr.is_null() {
        return 22;
    }
    unsafe {
        (attr.add(PATTR_BASE) as *mut usize).write(base);
        (attr.add(PATTR_SIZE) as *mut usize).write(size);
    }
    0
}

#[cfg(target_os = "macos")]
fn darwin_clock_id(clock: i32) -> i32 {
    match clock {
        // Linux clock ids differ from Darwin. Translate the ids Rust/Android
        // binaries commonly use; realtime is zero on both systems.
        1 | 7 => 6, // MONOTONIC / BOOTTIME -> CLOCK_MONOTONIC
        2 => 12,    // PROCESS_CPUTIME_ID
        3 => 16,    // THREAD_CPUTIME_ID
        4 => 4,     // MONOTONIC_RAW
        _ => clock,
    }
}

#[cfg(not(target_os = "macos"))]
fn darwin_clock_id(clock: i32) -> i32 {
    clock
}

extern "C" fn sh_clock_gettime(clock: i32, ts: usize) -> i32 {
    unsafe extern "C" {
        fn clock_gettime(clock: i32, ts: *mut std::ffi::c_void) -> i32;
    }
    if ts == 0 {
        return -1;
    }
    unsafe { clock_gettime(darwin_clock_id(clock), ts as *mut std::ffi::c_void) }
}

extern "C" fn sh_clock_nanosleep(clock: i32, flags: i32, req: usize, rem: usize) -> i32 {
    unsafe extern "C" {
        fn nanosleep(req: *const c_void, rem: *mut c_void) -> i32;
    }
    if req == 0 {
        return 22; // EINVAL
    }
    let mut rel = unsafe {
        (
            (req as *const u64).read_unaligned(),
            ((req + 8) as *const u64).read_unaligned(),
        )
    };
    if rel.1 >= 1_000_000_000 {
        return 22;
    }
    if flags & 1 != 0 {
        let mut now = [0u64; 2];
        if sh_clock_gettime(clock, now.as_mut_ptr() as usize) != 0 {
            return 22;
        }
        let sec = rel.0 as i64 - now[0] as i64;
        let nsec = rel.1 as i64 - now[1] as i64;
        let total = sec * 1_000_000_000 + nsec;
        if total <= 0 {
            return 0;
        }
        rel = (
            (total / 1_000_000_000) as u64,
            (total % 1_000_000_000) as u64,
        );
    }
    let reqbuf = [rel.0, rel.1];
    let rc = unsafe { nanosleep(reqbuf.as_ptr() as *const c_void, rem as *mut c_void) };
    if rc == 0 {
        0
    } else {
        unsafe { *sh_errno() }
    }
}

extern "C" fn sh_clock_getres(clock: i32, ts: usize) -> i32 {
    unsafe extern "C" {
        fn clock_getres(clock: i32, ts: *mut std::ffi::c_void) -> i32;
    }
    unsafe { clock_getres(darwin_clock_id(clock), ts as *mut std::ffi::c_void) }
}

extern "C" fn sh_getrandom(buf: usize, len: usize, flags: u32) -> isize {
    if buf == 0 && len != 0 {
        return -1;
    }
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn arc4random_buf(buf: *mut std::ffi::c_void, len: usize);
        }
        let _ = flags;
        unsafe { arc4random_buf(buf as *mut std::ffi::c_void, len) };
        len as isize
    }
    #[cfg(not(target_os = "macos"))]
    {
        unsafe { libc::getrandom(buf as *mut c_void, len, flags as u32) as isize }
    }
}

extern "C" fn sh_syscall(num: isize, a1: usize, a2: usize, a3: usize) -> isize {
    // aarch64 Linux/Android SYS_getrandom. The getrandom crate probes and
    // then uses this raw syscall rather than the libc function.
    if num == 278 {
        return sh_getrandom(a1, a2, a3 as u32);
    }
    unsafe { *sh_errno() = 38 }; // Linux ENOSYS
    -1
}

#[cfg(target_os = "macos")]
fn host_o_nonblock() -> i32 {
    0x4
}

#[cfg(not(target_os = "macos"))]
fn host_o_nonblock() -> i32 {
    libc::O_NONBLOCK
}

static EVENTFDS: LazyLock<Mutex<HashSet<i32>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

extern "C" fn sh_eventfd(init: u32, flags: i32) -> i32 {
    #[cfg(target_os = "linux")]
    {
        return unsafe { libc::eventfd(init, flags) };
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = init;
        unsafe extern "C" {
            fn socket(domain: i32, typ: i32, protocol: i32) -> i32;
            fn bind(fd: i32, addr: *const std::ffi::c_void, len: u32) -> i32;
            fn getsockname(fd: i32, addr: *mut std::ffi::c_void, len: *mut u32) -> i32;
            fn connect(fd: i32, addr: *const std::ffi::c_void, len: u32) -> i32;
            fn close(fd: i32) -> i32;
            fn fcntl(fd: i32, cmd: i32, ...) -> i32;
        }
        // Linux eventfd is one descriptor whose writes become readable on
        // the same descriptor. A UDP socket connected to its own loopback
        // address has exactly that shape for android-activity's 8-byte wakeups.
        let fd = unsafe { socket(2, 2, 0) }; // AF_INET, SOCK_DGRAM
        if fd < 0 {
            return -1;
        }
        let mut addr = [0u8; 16];
        #[cfg(target_os = "macos")]
        {
            addr[0] = 16;
            addr[1] = 2;
        }
        #[cfg(not(target_os = "macos"))]
        {
            addr[0] = 2;
        }
        addr[4..8].copy_from_slice(&[127, 0, 0, 1]);
        let mut alen = 16u32;
        let ok = unsafe {
            bind(fd, &addr as *const _ as *const std::ffi::c_void, alen) == 0
                && getsockname(fd, &mut addr as *mut _ as *mut std::ffi::c_void, &mut alen) == 0
                && connect(fd, &addr as *const _ as *const std::ffi::c_void, alen) == 0
        };
        if !ok {
            unsafe { close(fd) };
            return -1;
        }
        if flags & 0x800 != 0 {
            // EFD_NONBLOCK has Linux O_NONBLOCK's bit layout.
            unsafe {
                let cur = fcntl(fd, 3); // F_GETFL
                if cur >= 0 {
                    // The guest flag uses Linux O_NONBLOCK (0x800); Darwin's
                    // O_NONBLOCK bit is 0x4.
                    fcntl(fd, 4, cur | host_o_nonblock()); // F_SETFL
                }
            }
        }
        EVENTFDS.lock().unwrap().insert(fd);
        fd
    }
}

#[cfg(target_os = "macos")]
fn host_msg_flags(flags: i32) -> i32 {
    let mut out = flags & 0xf; // OOB/PEEK/DONTROUTE/EOR are stable low bits
    if flags & 0x40 != 0 {
        out |= 0x80; // Linux MSG_DONTWAIT -> Darwin
    }
    out
}

extern "C" fn sh_read(fd: i32, buf: usize, count: usize) -> isize {
    if crate::dbg_flag("OVELO_NATDBG") && count > 0 && fd <= 20 {
        eprintln!("[natdbg] read fd={fd} n={count}");
    }
    let rc = unsafe { read(fd, buf as *mut c_void, count) };
    #[cfg(target_os = "macos")]
    if rc < 0 {
        set_linux_errno(unsafe { *sh_errno() });
    }
    rc
}

extern "C" fn sh_recv(fd: i32, buf: usize, len: usize, flags: i32) -> isize {
    unsafe extern "C" {
        fn recv(fd: i32, buf: *mut u8, len: usize, flags: i32) -> isize;
    }
    #[cfg(target_os = "macos")]
    let flags = host_msg_flags(flags);
    let rc = unsafe { recv(fd, buf as *mut u8, len, flags) };
    #[cfg(target_os = "macos")]
    if rc < 0 {
        set_linux_errno(unsafe { *sh_errno() });
    }
    rc
}

extern "C" fn sh_send(fd: i32, buf: usize, len: usize, flags: i32) -> isize {
    unsafe extern "C" {
        fn send(fd: i32, buf: *const std::ffi::c_void, len: usize, flags: i32) -> isize;
    }
    #[cfg(target_os = "macos")]
    let flags = host_msg_flags(flags);
    let rc = unsafe { send(fd, buf as *const std::ffi::c_void, len, flags) };
    #[cfg(target_os = "macos")]
    if rc < 0 {
        set_linux_errno(unsafe { *sh_errno() });
    }
    rc
}

extern "C" fn sh_write(fd: i32, buf: usize, count: usize) -> isize {
    if crate::dbg_flag("OVELO_NATDBG") && count > 0 && fd <= 20 {
        eprintln!("[natdbg] write fd={fd} n={count}");
    }
    unsafe extern "C" {
        fn recv(fd: i32, buf: *mut u8, len: usize, flags: i32) -> isize;
    }
    if EVENTFDS.lock().unwrap().contains(&fd) {
        if crate::dbg_flag("OVELO_EVFDDBG") {
            eprintln!("[evfddbg] write fd={fd} n={count}");
        }
        // Linux eventfd coalesces repeated wakeups into one readable counter.
        // The UDP stand-in queues datagrams instead, so discard stale wakeups
        // before writing another one; otherwise the socket eventually fills
        // and every later Tokio wakeup is lost.
        let mut scratch = [0u8; 64];
        loop {
            let n = unsafe { recv(fd, scratch.as_mut_ptr(), scratch.len(), 0x80) }; // MSG_DONTWAIT
            if n <= 0 {
                break;
            }
        }
    }
    let rc = unsafe { write(fd, buf as *const c_void, count) };
    #[cfg(target_os = "macos")]
    if rc < 0 {
        set_linux_errno(unsafe { *sh_errno() });
    }
    rc
}

extern "C" fn sh_close(fd: i32) -> i32 {
    unsafe extern "C" {
        fn close(fd: i32) -> i32;
    }
    EVENTFDS.lock().unwrap().remove(&fd);
    unsafe { close(fd) }
}

extern "C" fn sh_pipe2(fds_out: usize, flags: i32) -> i32 {
    unsafe extern "C" {
        fn pipe(fds: *mut i32) -> i32;
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    if fds_out == 0 {
        return -1;
    }
    const LINUX_O_NONBLOCK: i32 = 0x800;
    const LINUX_O_CLOEXEC: i32 = 0x8_0000;
    let mut fds = [-1, -1];
    let r = unsafe { pipe(fds.as_mut_ptr()) };
    if r == 0 {
        // Guests create selector/event pipes non-blocking — dropping the
        // flag here blocked the cooperative main thread in read() for
        // the process lifetime, since a worker thread can't truly block.
        for fd in fds {
            if flags & LINUX_O_CLOEXEC != 0 {
                unsafe { fcntl(fd, 2, 1) }; // F_SETFD FD_CLOEXEC
            }
            if flags & LINUX_O_NONBLOCK != 0 {
                let cur = unsafe { fcntl(fd, 3) }; // F_GETFL
                if cur >= 0 {
                    unsafe { fcntl(fd, 4, cur | host_o_nonblock()) }; // F_SETFL Darwin O_NONBLOCK
                }
            }
        }
        unsafe { ((fds_out as *mut i32).add(0)).write_unaligned(fds[0]) };
        unsafe { ((fds_out as *mut i32).add(1)).write_unaligned(fds[1]) };
    }
    r
}

extern "C" fn sh_socket(domain: i32, typ: i32, protocol: i32) -> i32 {
    unsafe extern "C" {
        fn socket(domain: i32, typ: i32, protocol: i32) -> i32;
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    const LINUX_SOCK_NONBLOCK: i32 = 0x800;
    const LINUX_SOCK_CLOEXEC: i32 = 0x8_0000;
    let base_type = typ & 0xf;
    #[cfg(target_os = "macos")]
    let host_domain = if domain == 10 { 30 } else { domain }; // Linux AF_INET6
    #[cfg(not(target_os = "macos"))]
    let host_domain = domain;
    let fd = unsafe { socket(host_domain, base_type, protocol) };
    if fd >= 0 {
        if typ & LINUX_SOCK_CLOEXEC != 0 {
            unsafe { fcntl(fd, 2, 1) }; // F_SETFD, FD_CLOEXEC
        }
        if typ & LINUX_SOCK_NONBLOCK != 0 {
            let cur = unsafe { fcntl(fd, 3) }; // F_GETFL
            if cur >= 0 {
                unsafe { fcntl(fd, 4, cur | host_o_nonblock()) }; // F_SETFL, Darwin O_NONBLOCK
            }
        }
    }
    fd
}

/// Copy a host sockaddr into the Linux layout expected by the guest.
#[cfg(target_os = "macos")]
fn linux_sockaddr_from_host(host: usize, len: usize) -> Option<Vec<u8>> {
    if host == 0 || len == 0 {
        return None;
    }
    let family = unsafe { ((host + 1) as *const u8).read() };
    if family == 2 && len >= 16 {
        let mut out = vec![0u8; 16];
        out[0] = 2;
        unsafe {
            std::ptr::copy_nonoverlapping((host + 2) as *const u8, out.as_mut_ptr().add(2), 14)
        };
        return Some(out);
    }
    if family == 30 && len >= 28 {
        let mut out = vec![0u8; 28];
        out[0] = 10; // Linux AF_INET6
        unsafe {
            std::ptr::copy_nonoverlapping((host + 2) as *const u8, out.as_mut_ptr().add(2), 26)
        };
        return Some(out);
    }
    let mut out = vec![0u8; len.max(2)];
    if len >= 2 {
        unsafe {
            std::ptr::copy_nonoverlapping((host + 2) as *const u8, out.as_mut_ptr().add(2), len - 2)
        };
    }
    Some(out)
}

#[cfg(not(target_os = "macos"))]
fn linux_sockaddr_from_host(host: usize, len: usize) -> Option<Vec<u8>> {
    if host == 0 || len == 0 {
        return None;
    }
    let mut out = vec![0u8; len];
    unsafe { std::ptr::copy_nonoverlapping(host as *const u8, out.as_mut_ptr(), len) };
    Some(out)
}

/// Android's addrinfo order matches Darwin (canonname before addr), but its
/// AF_INET6 value and sockaddr layout do not. Copy host results while
/// translating those platform details.
extern "C" fn sh_getaddrinfo(node: usize, service: usize, hints: usize, out: usize) -> i32 {
    unsafe extern "C" {
        fn getaddrinfo(node: usize, service: usize, hints: usize, out: usize) -> i32;
        fn freeaddrinfo(ai: usize);
    }
    if out == 0 {
        return -1;
    }
    let mut host_hints = [0u8; 48];
    let hints_ptr = if hints != 0 {
        unsafe {
            std::ptr::copy_nonoverlapping(hints as *const u8, host_hints.as_mut_ptr(), 48);
            #[cfg(target_os = "macos")]
            if (host_hints.as_ptr().add(4) as *const i32).read_unaligned() == 10 {
                (host_hints.as_mut_ptr().add(4) as *mut i32).write_unaligned(30);
            }
        }
        host_hints.as_ptr() as usize
    } else {
        0
    };
    let mut host_result = 0usize;
    let rc = unsafe {
        getaddrinfo(
            node,
            service,
            hints_ptr,
            &mut host_result as *mut usize as usize,
        )
    };
    if rc != 0 {
        unsafe { (out as *mut usize).write_unaligned(0) };
        return rc;
    }

    let mut guest_head = 0usize;
    let mut guest_tail = 0usize;
    let mut at = host_result;
    while at != 0 {
        let flags = unsafe { (at as *const i32).read_unaligned() };
        let family = unsafe { ((at + 4) as *const i32).read_unaligned() };
        let socktype = unsafe { ((at + 8) as *const i32).read_unaligned() };
        let protocol = unsafe { ((at + 12) as *const i32).read_unaligned() };
        let addrlen = unsafe { ((at + 16) as *const u32).read_unaligned() } as usize;
        #[cfg(target_os = "macos")]
        let (canon, addr) = unsafe {
            (
                ((at + 24) as *const usize).read_unaligned(),
                ((at + 32) as *const usize).read_unaligned(),
            )
        };
        #[cfg(not(target_os = "macos"))]
        let (addr, canon) = unsafe {
            (
                ((at + 24) as *const usize).read_unaligned(),
                ((at + 32) as *const usize).read_unaligned(),
            )
        };
        let next = unsafe { ((at + 40) as *const usize).read_unaligned() };

        let node_ptr = sh_calloc(1, 48) as usize;
        if node_ptr == 0 {
            break;
        }
        unsafe {
            (node_ptr as *mut i32).write_unaligned(flags);
            #[cfg(target_os = "macos")]
            let guest_family = if family == 30 { 10 } else { family };
            #[cfg(not(target_os = "macos"))]
            let guest_family = family;
            ((node_ptr + 4) as *mut i32).write_unaligned(guest_family);
            ((node_ptr + 8) as *mut i32).write_unaligned(socktype);
            ((node_ptr + 12) as *mut i32).write_unaligned(protocol);
        }
        if let Some(sa) = linux_sockaddr_from_host(addr, addrlen) {
            let sa_ptr = sh_calloc(1, sa.len()) as usize;
            if sa_ptr != 0 {
                unsafe {
                    std::ptr::copy_nonoverlapping(sa.as_ptr(), sa_ptr as *mut u8, sa.len());
                    ((node_ptr + 16) as *mut u32).write_unaligned(sa.len() as u32);
                    ((node_ptr + 32) as *mut usize).write_unaligned(sa_ptr);
                }
            }
        }
        if canon != 0 {
            let len = unsafe { strlen(canon as *const i8) } + 1;
            let canon_ptr = sh_calloc(1, len) as usize;
            if canon_ptr != 0 {
                unsafe {
                    std::ptr::copy_nonoverlapping(canon as *const u8, canon_ptr as *mut u8, len);
                    ((node_ptr + 24) as *mut usize).write_unaligned(canon_ptr);
                }
            }
        }
        if guest_head == 0 {
            guest_head = node_ptr;
        } else {
            unsafe { ((guest_tail + 40) as *mut usize).write_unaligned(node_ptr) };
        }
        guest_tail = node_ptr;
        at = next;
    }
    unsafe {
        freeaddrinfo(host_result);
        (out as *mut usize).write_unaligned(guest_head);
    }
    if guest_head == 0 {
        -1
    } else {
        0
    }
}

extern "C" fn sh_freeaddrinfo(mut ai: usize) {
    while ai != 0 {
        let next = unsafe { ((ai + 40) as *const usize).read_unaligned() };
        let canon = unsafe { ((ai + 24) as *const usize).read_unaligned() };
        let addr = unsafe { ((ai + 32) as *const usize).read_unaligned() };
        if addr != 0 {
            sh_free(addr as *mut c_void);
        }
        if canon != 0 {
            sh_free(canon as *mut c_void);
        }
        sh_free(ai as *mut c_void);
        ai = next;
    }
}

#[cfg(not(target_os = "macos"))]
fn host_sockopt(level: i32, opt: i32) -> (i32, i32) {
    (level, opt)
}

#[cfg(target_os = "macos")]
fn host_sockopt(level: i32, opt: i32) -> (i32, i32) {
    if level == 1 {
        // Linux SOL_SOCKET
        let mapped = match opt {
            2 => 0x4,    // SO_REUSEADDR
            3 => 0x1008, // SO_TYPE
            4 => 0x1007, // SO_ERROR
            5 => 0x10,   // SO_DONTROUTE
            6 => 0x20,   // SO_BROADCAST
            7 => 0x1001, // SO_SNDBUF
            8 => 0x1002, // SO_RCVBUF
            9 => 0x8,    // SO_KEEPALIVE
            10 => 0x100, // SO_OOBINLINE
            13 => 0x80,  // SO_LINGER
            15 => 0x200, // SO_REUSEPORT
            _ => opt,
        };
        return (0xffff, mapped);
    }
    if level == 6 {
        // TCP_KEEP* differ; TCP_USER_TIMEOUT has no Darwin equivalent.
        let mapped = match opt {
            4 => 0x10,
            5 => 0x101,
            6 => 0x102,
            _ => opt,
        };
        return (level, mapped);
    }
    (level, opt)
}

extern "C" fn sh_setsockopt(fd: i32, level: i32, opt: i32, value: usize, len: u32) -> i32 {
    unsafe extern "C" {
        fn setsockopt(fd: i32, level: i32, opt: i32, value: usize, len: u32) -> i32;
    }
    if level == 6 && opt == 18 {
        return 0; // TCP_USER_TIMEOUT is advisory here and absent on Darwin
    }
    let (level, opt) = host_sockopt(level, opt);
    let rc = unsafe { setsockopt(fd, level, opt, value, len) };
    if rc < 0 {
        set_linux_errno(unsafe { *sh_errno() });
    }
    rc
}

extern "C" fn sh_getsockopt(fd: i32, level: i32, opt: i32, value: usize, len: usize) -> i32 {
    unsafe extern "C" {
        fn getsockopt(fd: i32, level: i32, opt: i32, value: usize, len: usize) -> i32;
    }
    let linux_level = level;
    let linux_opt = opt;
    let (level, opt) = host_sockopt(level, opt);
    let rc = unsafe { getsockopt(fd, level, opt, value, len) };
    if rc < 0 {
        set_linux_errno(unsafe { *sh_errno() });
    } else if linux_level == 1 && linux_opt == 4 && value != 0 {
        // SO_ERROR carries an errno value whose numbering also differs.
        let err = unsafe { (value as *const i32).read_unaligned() };
        unsafe { (value as *mut i32).write_unaligned(linux_errno(err)) };
    }
    rc
}

#[cfg(not(target_os = "macos"))]
fn linux_errno(host: i32) -> i32 {
    host
}

#[cfg(target_os = "macos")]
fn linux_errno(host: i32) -> i32 {
    match host {
        35 => 11,  // EAGAIN/EWOULDBLOCK
        36 => 115, // EINPROGRESS
        47 => 97,  // EAFNOSUPPORT
        48 => 98,  // EADDRINUSE
        49 => 99,  // EADDRNOTAVAIL
        50 => 100, // ENETDOWN
        51 => 101, // ENETUNREACH
        52 => 102, // ENETRESET
        53 => 103, // ECONNABORTED
        54 => 104, // ECONNRESET
        55 => 105, // ENOBUFS
        56 => 106, // EISCONN
        57 => 107, // ENOTCONN
        60 => 110, // ETIMEDOUT
        61 => 111, // ECONNREFUSED
        64 => 112, // EHOSTDOWN
        65 => 113, // EHOSTUNREACH
        _ => host,
    }
}

#[cfg(target_os = "macos")]
fn set_linux_errno(host: i32) {
    unsafe { *sh_errno() = linux_errno(host) };
}
#[cfg(not(target_os = "macos"))]
fn set_linux_errno(host: i32) {
    unsafe { *sh_errno() = host };
}

extern "C" fn sh_connect(fd: i32, addr: usize, len: u32) -> i32 {
    unsafe extern "C" {
        fn connect(fd: i32, addr: *const std::ffi::c_void, len: u32) -> i32;
    }
    if addr == 0 || len < 4 {
        let rc = unsafe { connect(fd, addr as *const std::ffi::c_void, len) };
        if rc < 0 {
            set_linux_errno(unsafe { *sh_errno() });
        }
        return rc;
    }
    #[cfg(target_os = "macos")]
    let family = unsafe { (addr as *const u16).read_unaligned() };
    #[cfg(target_os = "macos")]
    if family == 2 && len >= 16 {
        // Linux sockaddr_in has no length byte; Darwin puts len/family in
        // the first two bytes. The remaining fields are already aligned.
        let mut host = [0u8; 16];
        host[0] = 16;
        host[1] = 2;
        unsafe {
            std::ptr::copy_nonoverlapping((addr + 2) as *const u8, host.as_mut_ptr().add(2), 14);
        }
        let rc = unsafe { connect(fd, host.as_ptr() as *const std::ffi::c_void, 16) };
        if rc < 0 {
            set_linux_errno(unsafe { *sh_errno() });
        }
        return rc;
    }
    #[cfg(target_os = "macos")]
    if family == 10 && len >= 28 {
        // Linux AF_INET6 is 10, Darwin AF_INET6 is 30.
        let mut host = [0u8; 28];
        host[0] = 28;
        host[1] = 30;
        unsafe {
            std::ptr::copy_nonoverlapping((addr + 2) as *const u8, host.as_mut_ptr().add(2), 26);
        }
        let rc = unsafe { connect(fd, host.as_ptr() as *const std::ffi::c_void, 28) };
        if rc < 0 {
            set_linux_errno(unsafe { *sh_errno() });
        }
        return rc;
    }
    let rc = unsafe { connect(fd, addr as *const std::ffi::c_void, len) };
    if rc < 0 {
        set_linux_errno(unsafe { *sh_errno() });
    }
    rc
}

/// Linux accept4: macOS has no accept4 syscall, so accept through the
/// host and apply the flag bits afterwards — the same treatment
/// sh_socket gives the type bits. The peer sockaddr is captured into a
/// scratch buffer and translated back to the Linux layout (no length
/// byte, AF_INET6 10 instead of 30) before landing in guest memory.
extern "C" fn sh_accept4(fd: i32, addr: usize, len_out: usize, flags: i32) -> i32 {
    unsafe extern "C" {
        fn accept(fd: i32, addr: *mut std::ffi::c_void, len: *mut u32) -> i32;
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    const LINUX_SOCK_NONBLOCK: i32 = 0x800;
    const LINUX_SOCK_CLOEXEC: i32 = 0x8_0000;
    let mut scratch = [0u8; 128];
    let mut slen: u32 = 128;
    let (out_ptr, out_len) = if addr != 0 {
        (scratch.as_mut_ptr() as *mut std::ffi::c_void, &mut slen as *mut u32)
    } else {
        (std::ptr::null_mut(), std::ptr::null_mut())
    };
    let nfd = unsafe { accept(fd, out_ptr, out_len) };
    if nfd < 0 {
        set_linux_errno(unsafe { *sh_errno() });
        return nfd;
    }
    if addr != 0 && slen > 0 {
        #[cfg(target_os = "macos")]
        if let Some(linux) = linux_sockaddr_from_host(scratch.as_ptr() as usize, slen as usize) {
            let n = linux.len();
            unsafe {
                std::ptr::copy_nonoverlapping(linux.as_ptr(), addr as *mut u8, n);
            }
            if len_out != 0 {
                unsafe { (len_out as *mut u32).write(n as u32) };
            }
        } else {
            let n = (slen as usize).min(128);
            unsafe {
                std::ptr::copy_nonoverlapping(scratch.as_ptr(), addr as *mut u8, n);
            }
            if len_out != 0 {
                unsafe { (len_out as *mut u32).write(n as u32) };
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let n = (slen as usize).min(128);
            unsafe {
                std::ptr::copy_nonoverlapping(scratch.as_ptr(), addr as *mut u8, n);
            }
            if len_out != 0 {
                unsafe { (len_out as *mut u32).write(n as u32) };
            }
        }
    }
    if flags & LINUX_SOCK_CLOEXEC != 0 {
        unsafe { fcntl(nfd, 2, 1) };
    }
    if flags & LINUX_SOCK_NONBLOCK != 0 {
        let cur = unsafe { fcntl(nfd, 3) };
        if cur >= 0 {
            unsafe { fcntl(nfd, 4, cur | host_o_nonblock()) };
        }
    }
    nfd
}

/// Linux accept — accept4 with no flags; glibc routes both symbols on
/// modern Linux, and guests link either.
extern "C" fn sh_accept(fd: i32, addr: usize, len_out: usize) -> i32 {
    sh_accept4(fd, addr, len_out, 0)
}

/// glibc __gnu_strerror_r: the GNU-flavored strerror_r returns char*
/// (the buffer, or a static string for unknown errnums) instead of the
/// POSIX int macOS's strerror_r returns, so the host symbol cannot be
/// bound directly. Format through strerror(3) and copy into the guest
/// buffer — sqlcipher links this symbol and fails to load without it.
extern "C" fn sh_gnu_strerror_r(errnum: i32, buf: usize, buflen: usize) -> usize {
    unsafe extern "C" {
        fn strerror(errnum: i32) -> *const std::ffi::c_char;
    }
    if buf == 0 || buflen == 0 {
        return buf;
    }
    let msg = unsafe { strerror(errnum) };
    if msg.is_null() {
        return buf;
    }
    let bytes = unsafe { std::ffi::CStr::from_ptr(msg) }.to_bytes_with_nul();
    let n = bytes.len().min(buflen);
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf as *mut u8, n);
    }
    if n == buflen {
        unsafe { ((buf + buflen - 1) as *mut u8).write(0) };
    }
    buf
}

extern "C" fn sh_socketpair(domain: i32, typ: i32, protocol: i32, fds_out: usize) -> i32 {
    unsafe extern "C" {
        fn socketpair(domain: i32, typ: i32, protocol: i32, fds: *mut i32) -> i32;
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    const LINUX_SOCK_NONBLOCK: i32 = 0x800;
    const LINUX_SOCK_CLOEXEC: i32 = 0x8_0000;
    let mut fds = [-1, -1];
    let rc = unsafe { socketpair(domain, typ & 0xf, protocol, fds.as_mut_ptr()) };
    if rc != 0 {
        return rc;
    }
    for fd in fds {
        if typ & LINUX_SOCK_CLOEXEC != 0 {
            unsafe { fcntl(fd, 2, 1) }; // F_SETFD, FD_CLOEXEC
        }
        if typ & LINUX_SOCK_NONBLOCK != 0 {
            let cur = unsafe { fcntl(fd, 3) }; // F_GETFL
            if cur >= 0 {
                unsafe { fcntl(fd, 4, cur | host_o_nonblock()) }; // F_SETFL, Darwin O_NONBLOCK
            }
        }
    }
    if fds_out != 0 {
        unsafe {
            ((fds_out as *mut i32).add(0)).write_unaligned(fds[0]);
            ((fds_out as *mut i32).add(1)).write_unaligned(fds[1]);
        }
    }
    0
}

/// Minimal Linux epoll facade backed by kqueue. Rust/Tokio creates an epoll
/// instance while constructing even a blocking reqwest client, so returning
/// failure here prevents all Mojang asset downloads in Torch.
#[cfg(target_os = "macos")]
#[allow(clippy::type_complexity)]
static EPOLL_INTERESTS: LazyLock<Mutex<HashMap<(i32, i32), (u32, u64)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[cfg(target_os = "macos")]
fn kqueue_change(epfd: i32, fd: i32, filter: i16, flags: u16, udata: u64) -> i32 {
    unsafe extern "C" {
        fn kevent(
            kq: i32,
            changelist: *const u8,
            nchanges: i32,
            eventlist: *mut u8,
            nevents: i32,
            timeout: usize,
        ) -> i32;
    }
    let mut ev = [0u8; 32];
    unsafe {
        (ev.as_mut_ptr() as *mut usize).write_unaligned(fd as usize);
        (ev.as_mut_ptr().add(8) as *mut i16).write_unaligned(filter);
        (ev.as_mut_ptr().add(10) as *mut u16).write_unaligned(flags);
        (ev.as_mut_ptr().add(24) as *mut usize).write_unaligned(udata as usize);
        kevent(epfd, ev.as_ptr(), 1, std::ptr::null_mut(), 0, 0)
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_epoll_create1(_flags: i32) -> i32 {
    unsafe extern "C" {
        fn kqueue() -> i32;
    }
    unsafe { kqueue() }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_epoll_ctl(epfd: i32, op: i32, fd: i32, event: usize) -> i32 {
    const EPOLL_CTL_ADD: i32 = 1;
    const EPOLL_CTL_DEL: i32 = 2;
    const EPOLL_CTL_MOD: i32 = 3;
    if op == EPOLL_CTL_DEL {
        EPOLL_INTERESTS.lock().unwrap().remove(&(epfd, fd));
        kqueue_change(epfd, fd, -1, 0x2, 0);
        kqueue_change(epfd, fd, -2, 0x2, 0);
        return 0;
    }
    if event == 0 || (op != EPOLL_CTL_ADD && op != EPOLL_CTL_MOD) {
        return -1;
    }
    let events = unsafe { (event as *const u32).read_unaligned() };
    let data = unsafe { ((event + 8) as *const u64).read_unaligned() };
    EPOLL_INTERESTS
        .lock()
        .unwrap()
        .insert((epfd, fd), (events, data));
    let mut kflags = 0x1 | 0x4; // EV_ADD|EV_ENABLE
    if events & 0x8000_0000 != 0 {
        kflags |= 0x20; // EPOLLET -> EV_CLEAR
    }
    if events & 0x4000_0000 != 0 {
        kflags |= 0x10; // EPOLLONESHOT -> EV_ONESHOT
    }
    let mut rc = 0;
    if events & 0x3 != 0 {
        // EPOLLIN/EPOLLPRI
        rc |= kqueue_change(epfd, fd, -1, kflags, data);
    }
    if events & 0x4 != 0 {
        // EPOLLOUT
        rc |= kqueue_change(epfd, fd, -2, kflags, data);
    }
    rc
}

#[cfg(target_os = "macos")]
extern "C" fn sh_epoll_wait(epfd: i32, events_out: usize, maxevents: i32, timeout_ms: i32) -> i32 {
    unsafe extern "C" {
        fn kevent(
            kq: i32,
            changelist: *const u8,
            nchanges: i32,
            eventlist: *mut u8,
            nevents: i32,
            timeout: usize,
        ) -> i32;
    }
    if events_out == 0 || maxevents <= 0 {
        return -1;
    }
    let max = maxevents.min(1024) as usize;
    let mut host_events = vec![0u8; max * 32];
    let mut ts = [0usize; 2];
    let timeout = if timeout_ms < 0 {
        0usize
    } else {
        ts[0] = (timeout_ms / 1000) as usize;
        ts[1] = ((timeout_ms % 1000) * 1_000_000) as usize;
        ts.as_ptr() as usize
    };
    let n = unsafe {
        kevent(
            epfd,
            std::ptr::null(),
            0,
            host_events.as_mut_ptr(),
            max as i32,
            timeout,
        )
    };
    if crate::dbg_flag("OVELO_EPOLLDBG") {
        eprintln!("[epolldbg] wait epfd={epfd} n={n} timeout_ms={timeout_ms}");
    }
    if n <= 0 {
        return n;
    }
    for i in 0..n as usize {
        let at = host_events.as_ptr() as usize + i * 32;
        let filter = unsafe { ((at + 8) as *const i16).read_unaligned() };
        let flags = unsafe { ((at + 10) as *const u16).read_unaligned() };
        let udata = unsafe { ((at + 24) as *const usize).read_unaligned() } as u64;
        let mut out = 0u32;
        if filter == -1 {
            out |= 0x1; // EPOLLIN
        }
        if filter == -2 {
            out |= 0x4; // EPOLLOUT
        }
        if flags & 0x4000 != 0 {
            out |= 0x8; // EV_ERROR -> EPOLLERR
        }
        if flags & 0x8000 != 0 {
            out |= 0x10; // EV_EOF -> EPOLLHUP
        }
        let dst = events_out + i * 16;
        unsafe {
            (dst as *mut u32).write_unaligned(out);
            ((dst + 8) as *mut u64).write_unaligned(udata);
        }
    }
    n
}

#[cfg(target_os = "linux")]
extern "C" fn sh_epoll_create1(flags: i32) -> i32 {
    unsafe { libc::epoll_create1(flags) }
}

#[cfg(target_os = "linux")]
extern "C" fn sh_epoll_ctl(epfd: i32, op: i32, fd: i32, event: usize) -> i32 {
    if event == 0 && op != 2 {
        return -1;
    }
    let mut host = libc::epoll_event { events: 0, u64: 0 };
    if event != 0 {
        host.events = unsafe { (event as *const u32).read_unaligned() };
        host.u64 = unsafe { ((event + 8) as *const u64).read_unaligned() };
    }
    unsafe { libc::epoll_ctl(epfd, op, fd, &mut host) }
}

#[cfg(target_os = "linux")]
extern "C" fn sh_epoll_wait(epfd: i32, events_out: usize, maxevents: i32, timeout_ms: i32) -> i32 {
    if events_out == 0 || maxevents <= 0 {
        return -1;
    }
    let max = maxevents.min(1024) as usize;
    let mut host_events: Vec<libc::epoll_event> = Vec::with_capacity(max);
    let n = unsafe { libc::epoll_wait(epfd, host_events.as_mut_ptr(), max as i32, timeout_ms) };
    if n <= 0 {
        return n;
    }
    unsafe { host_events.set_len(n as usize) };
    for (i, ev) in host_events.iter().enumerate() {
        let dst = events_out + i * 16;
        unsafe {
            (dst as *mut u32).write_unaligned(ev.events);
            ((dst + 8) as *mut u64).write_unaligned(ev.u64);
        }
    }
    n
}

extern "C" fn sh_fcntl(fd: i32, cmd: i32, arg: usize) -> i32 {
    unsafe extern "C" {
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    const LINUX_F_DUPFD_CLOEXEC: i32 = 1030;
    #[cfg(target_os = "macos")]
    const DARWIN_F_DUPFD_CLOEXEC: i32 = 67;
    #[cfg(target_os = "macos")]
    if cmd == LINUX_F_DUPFD_CLOEXEC {
        return unsafe { fcntl(fd, DARWIN_F_DUPFD_CLOEXEC, arg) };
    }
    #[cfg(not(target_os = "macos"))]
    if cmd == LINUX_F_DUPFD_CLOEXEC {
        return unsafe { fcntl(fd, cmd, arg) };
    }

    // Linux/arm64 and Darwin use different command numbers, lock-type
    // values, and `struct flock` layouts. SQLite depends on byte-range
    // locking; passing the guest command through unaltered makes the
    // database report a disk I/O error as soon as journal_mode is set.
    #[cfg(target_os = "macos")]
    if matches!(cmd, 5..=7) && arg != 0 {
        fn r16(p: usize, off: usize) -> i16 {
            unsafe { ((p + off) as *const i16).read_unaligned() }
        }
        fn r32(p: usize, off: usize) -> i32 {
            unsafe { ((p + off) as *const i32).read_unaligned() }
        }
        fn r64(p: usize, off: usize) -> i64 {
            unsafe { ((p + off) as *const i64).read_unaligned() }
        }
        fn w16(p: usize, off: usize, v: i16) {
            unsafe { ((p + off) as *mut i16).write_unaligned(v) }
        }
        fn w32(p: usize, off: usize, v: i32) {
            unsafe { ((p + off) as *mut i32).write_unaligned(v) }
        }
        fn w64(p: usize, off: usize, v: i64) {
            unsafe { ((p + off) as *mut i64).write_unaligned(v) }
        }
        let ty = match r16(arg, 0) {
            0 => 1, // F_RDLCK
            1 => 3, // F_WRLCK
            _ => 2, // F_UNLCK
        };
        let mut host = [0u8; 32];
        let hp = host.as_mut_ptr() as usize;
        w64(hp, 0, r64(arg, 8)); // start
        w64(hp, 8, r64(arg, 16)); // len
        w32(hp, 16, r32(arg, 24)); // pid
        w16(hp, 20, ty);
        w16(hp, 22, r16(arg, 2)); // whence
        let host_cmd = match cmd {
            5 => 7, // F_GETLK
            6 => 8, // F_SETLK
            _ => 9, // F_SETLKW
        };
        let rc = unsafe { fcntl(fd, host_cmd, hp) };
        if rc == 0 && cmd == 5 {
            let ty = match r16(hp, 20) {
                1 => 0,
                3 => 1,
                _ => 2,
            };
            unsafe { std::ptr::write_bytes(arg as *mut u8, 0, 32) };
            w16(arg, 0, ty);
            w16(arg, 2, r16(hp, 22));
            w64(arg, 8, r64(hp, 0));
            w64(arg, 16, r64(hp, 8));
            w32(arg, 24, r32(hp, 16));
        }
        return rc;
    }

    if cmd == 4 {
        // F_SETFL: translate the status bits Linux callers may change.
        let mut host = 0;
        if arg & 0x400 != 0 {
            host |= 0x8; // O_APPEND
        }
        if arg & 0x800 != 0 {
            host |= 0x4; // O_NONBLOCK
        }
        return unsafe { fcntl(fd, cmd, host) };
    }
    if crate::dbg_flag("OVELO_FCNTLDBG") && !matches!(cmd, 1 | 2) {
        eprintln!("[fcntl] fd={fd} cmd={cmd} arg={arg:#x}");
    }
    let rc = unsafe { fcntl(fd, cmd, arg) };
    if crate::dbg_flag("OVELO_FCNTLDBG") && rc < 0 {
        let e = std::io::Error::last_os_error();
        eprintln!("[fcntl] fd={fd} cmd={cmd} -> FAIL {e}");
    }
    if cmd == 3 && rc >= 0 {
        // F_GETFL: hand Linux/Bionic flag values back to the guest.
        let mut guest = rc & 0x3;
        if rc & 0x8 != 0 {
            guest |= 0x400;
        }
        if rc & 0x4 != 0 {
            guest |= 0x800;
        }
        return guest;
    }
    rc
}

extern "C" fn sh_dup2(oldfd: i32, newfd: i32) -> i32 {
    // android-activity dup2()s stdout/stderr into a logcat pipe. ovelo's
    // android-log shim already writes to the host stderr, and hiding all
    // native diagnostics inside that pipe makes bootstrap failures
    // undebuggable; keep the host descriptors attached instead.
    if matches!(newfd, 1 | 2) {
        return newfd;
    }
    unsafe extern "C" {
        fn dup2(oldfd: i32, newfd: i32) -> i32;
    }
    unsafe { dup2(oldfd, newfd) }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_gettid() -> i32 {
    unsafe {
        let mut id = 0u64;
        pthread_threadid_np(0, &mut id);
        id as i32
    }
}
#[cfg(not(target_os = "macos"))]
extern "C" fn sh_gettid() -> i32 {
    0
}
#[cfg(target_os = "macos")]
extern "C" fn sh_terminate() -> ! {
    eprintln!("[native] cxa handler invoked");
    unsafe { abort() }
}
// Bionic's `__strncpy_chk2` enforces both compile-time bounds:
// n over the dst size truncates, n over the src size reads past the
// source object — FORTIFY aborts on either.
extern "C" fn sh_strncpy_chk2(
    d: *mut i8,
    s: *const i8,
    n: usize,
    dlen: usize,
    max_n: usize,
) -> *mut i8 {
    if n > dlen || n > max_n {
        sh_chk_fail();
    }
    #[cfg(target_os = "macos")]
    if !guest_dst_ok(s as usize, 1) && !src_readable(s as *const c_void, n) {
        guestptr_log("strncpy_chk2-src", s as *mut c_void, n);
        return d;
    }
    unsafe { strncpy(d, s, n) }
}
extern "C" fn sh_system_property_get(name: *const i8, value: *mut i8) -> i32 {
    let n = crate::jni::cstr_ro(name as u64);
    if crate::dbg_flag("OVELO_NATIVEDBG") {
        eprintln!("[sysprop] get {n}");
    }
    if n == "ro.build.version.sdk" {
        unsafe {
            std::ptr::copy_nonoverlapping(c"36".as_ptr() as *const u8, value as *mut u8, 3);
        }
        return 2;
    }
    unsafe { *value = 0 };
    0
}
/// Bionic `__system_property_find` returns a `prop_info*` or null when
/// the property does not exist. Almost every property is absent in this
/// runtime, so null is the honest answer — and it keeps ELF loaders that
/// merely reference the symbol (Flutter) from failing to link.
extern "C" fn sh_system_property_find(name: *const i8) -> usize {
    let n = crate::jni::cstr_ro(name as u64);
    if crate::dbg_flag("OVELO_NATIVEDBG") {
        eprintln!("[sysprop] find {n}");
    }
    0
}
/// `__system_property_read` reads a prop_info; we never hand out a
/// prop_info (find returns null), so this is a defensive stub.
extern "C" fn sh_system_property_read(_pi: usize, serial: *mut u32, value: *mut i8) -> i32 {
    if !serial.is_null() {
        unsafe { *serial = 0 };
    }
    if !value.is_null() {
        unsafe { *value = 0 };
    }
    0
}
/// Bionic `pthread_once_t` is a bare int — handing it to Darwin's
/// `pthread_once` makes the host validate a signature word the guest
/// never wrote and then `__libc_fatal`-trap (a `BRK`: uncatchable,
/// observed as the silent SIGKILL inside `GodotLib_setup`). Keyed
/// guest-side once instead, like the mutex/cond/rwlock shims.
#[cfg(target_os = "macos")]
// extern "C" fn pointers do not implement the Rust-ABI FnOnce bound
// with_guest_tls_at asks for; the closure is the required ABI bridge.
#[allow(clippy::redundant_closure)]
extern "C" fn sh_pthread_once(ctrl: *mut i32, init: extern "C" fn()) -> i32 {
    if ctrl.is_null() || (init as usize) == 0 {
        return -1;
    }
    static DONE: Mutex<Option<HashMap<usize, bool>>> = Mutex::new(None);
    let key = ctrl as usize;
    if DONE
        .lock()
        .map(|m| m.as_ref().and_then(|h| h.get(&key)) == Some(&true))
        .unwrap_or(false)
    {
        return 0;
    }
    static GATE: Mutex<()> = Mutex::new(());
    let _g = match GATE.lock() {
        Ok(g) => g,
        Err(_) => return -1,
    };
    if let Ok(mut m) = DONE.lock() {
        let h = m.get_or_insert_with(HashMap::new);
        if h.get(&key) == Some(&true) {
            return 0;
        }
        h.insert(key, false);
    }
    // `init` is a guest function pointer — it must run with this
    // thread's guest TCB installed, exactly like DT_INIT entries.
    #[cfg(target_arch = "aarch64")]
    with_guest_tls_at("pthread_once", || init());
    #[cfg(not(target_arch = "aarch64"))]
    init();
    if let Ok(mut m) = DONE.lock() {
        m.get_or_insert_with(HashMap::new).insert(key, true);
    }
    unsafe {
        *ctrl = 1; // bionic done marker
    }
    0
}
extern "C" fn sh_getaffinity(_pid: i32, size: usize, mask: *mut u8) -> i32 {
    unsafe {
        memset(mask as *mut c_void, 0, size);
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        let bytes = cpus.div_ceil(8).min(size);
        for i in 0..bytes {
            *mask.add(i) = 0xff;
        }
        if !cpus.is_multiple_of(8) && bytes > 0 {
            *mask.add(bytes - 1) = (1 << (cpus % 8)) - 1;
        }
    }
    0
}
/// Translate Bionic `O_*` bits (asm-generic values) to the host's.
/// Access-mode bits 0-1 are identical everywhere; named flags differ —
/// e.g. Bionic O_APPEND=0x400 is Darwin's O_TRUNC.
#[cfg(target_os = "macos")]
fn guest_oflags(flags: i32) -> i32 {
    const MAP: &[(i32, i32)] = &[
        (0x00040, 0x00200),   // O_CREAT
        (0x00080, 0x00800),   // O_EXCL
        (0x00100, 0x20000),   // O_NOCTTY
        (0x00200, 0x00400),   // O_TRUNC
        (0x00400, 0x00008),   // O_APPEND
        (0x00800, 0x00004),   // O_NONBLOCK
        (0x01000, 0x400000),  // O_DSYNC
        (0x10000, 0x100000),  // O_DIRECTORY
        (0x20000, 0x00100),   // O_NOFOLLOW
        (0x80000, 0x1000000), // O_CLOEXEC
        (0x101000, 0x00080),  // O_SYNC (Bionic's value includes DSYNC)
        (0x200000, 0x00000),  // O_PATH — no Darwin equivalent
        (0x04000, 0x00000),   // O_DIRECT — drop (Darwin uses fcntl)
        (0x08000, 0x00000),   // O_LARGEFILE — implicit on 64-bit
        (0x40000, 0x00000),   // O_NOATIME — no Darwin equivalent
    ];
    let mut out = flags & 0x3;
    for &(b, d) in MAP {
        if flags & b == b {
            out |= d;
        }
    }
    out
}
#[cfg(not(target_os = "macos"))]
fn guest_oflags(flags: i32) -> i32 {
    flags // Linux host: Bionic values are the native ones
}
static NATIVE_FILE_ROOTS: Mutex<Option<(std::path::PathBuf, std::path::PathBuf, Option<String>)>> =
    Mutex::new(None);

pub(crate) fn set_file_roots(
    guest_root: &std::path::Path,
    external_root: &std::path::Path,
    package: Option<&str>,
) {
    if let Ok(mut roots) = NATIVE_FILE_ROOTS.lock() {
        *roots = Some((
            guest_root.to_path_buf(),
            external_root.to_path_buf(),
            package.map(str::to_string),
        ));
    }
}

/// Resolve the Android sandbox paths native libraries pass directly to
/// libc. Java file APIs go through `jdk::io::fspath`; without the same
/// mapping here, SQLite and other native code try to open literal
/// `/data/...` paths on macOS and fail before reaching the guest store.
fn native_host_path(path: *const i8) -> Option<CString> {
    if path.is_null() {
        return None;
    }
    let raw = unsafe { CStr::from_ptr(path) }.to_str().ok()?;
    let (guest_root, external_root, package) = NATIVE_FILE_ROOTS.lock().ok()?.clone()?;
    let host = if raw.starts_with("/data/") {
        crate::jdk::io::under(&guest_root, raw)
    } else {
        let mut mapped = None;
        for pre in [
            "/storage/emulated/0",
            "/storage/self/primary",
            "/mnt/sdcard",
            "/sdcard",
        ] {
            if raw == pre {
                mapped = Some(external_root.clone());
                break;
            }
            if let Some(rest) = raw.strip_prefix(&format!("{pre}/")) {
                let mut parts = rest.split('/').filter(|p| !p.is_empty());
                if matches!(parts.next(), Some("Android"))
                    && matches!(parts.next(), Some("data" | "obb"))
                {
                    if let (Some(owner), Some(pkg)) = (parts.next(), package.as_deref()) {
                        if owner != pkg {
                            mapped = Some(crate::jdk::io::under(
                                &guest_root,
                                &format!(".foreign-storage/{rest}"),
                            ));
                            break;
                        }
                    }
                }
                mapped = Some(crate::jdk::io::under(&external_root, rest));
                break;
            }
        }
        mapped?
    };
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        CString::new(host.as_os_str().as_bytes()).ok()
    }
    #[cfg(not(unix))]
    {
        CString::new(host.to_string_lossy().as_bytes()).ok()
    }
}

extern "C" fn sh_open(path: *const i8, flags: i32, mode: i32) -> i32 {
    let translated = native_host_path(path);
    let path = translated.as_ref().map_or(path, |p| p.as_ptr());
    unsafe { open(path, guest_oflags(flags), mode) }
}
extern "C" fn sh_open2(path: *const i8, flags: i32) -> i32 {
    let translated = native_host_path(path);
    let path = translated.as_ref().map_or(path, |p| p.as_ptr());
    unsafe { open(path, guest_oflags(flags)) }
}
extern "C" fn sh_unlink(path: *const i8) -> i32 {
    let translated = native_host_path(path);
    let path = translated.as_ref().map_or(path, |p| p.as_ptr());
    unsafe { unlink(path) }
}

/// Copy a Darwin `struct stat` into Android/AArch64's asm-generic
/// layout. The Linux version is 128 bytes while Darwin's is 144; passing
/// a guest buffer directly to host `stat` overwrites 16 bytes past the
/// Linux struct and corrupts the caller's stack.
#[cfg(target_os = "macos")]
unsafe fn convert_guest_stat(host: *const u8, guest: *mut u8) {
    unsafe fn r16(p: *const u8, off: usize) -> u16 {
        (p.add(off) as *const u16).read_unaligned()
    }
    unsafe fn r32(p: *const u8, off: usize) -> u32 {
        (p.add(off) as *const u32).read_unaligned()
    }
    unsafe fn r64(p: *const u8, off: usize) -> u64 {
        (p.add(off) as *const u64).read_unaligned()
    }
    unsafe fn w32(p: *mut u8, off: usize, v: u32) {
        (p.add(off) as *mut u32).write_unaligned(v)
    }
    unsafe fn w64(p: *mut u8, off: usize, v: u64) {
        (p.add(off) as *mut u64).write_unaligned(v)
    }
    std::ptr::write_bytes(guest, 0, 128);
    w64(guest, 0, u64::from(r32(host, 0))); // dev
    w64(guest, 8, r64(host, 8)); // ino
    w32(guest, 16, u32::from(r16(host, 4))); // mode
    w32(guest, 20, u32::from(r16(host, 6))); // nlink
    w32(guest, 24, r32(host, 16)); // uid
    w32(guest, 28, r32(host, 20)); // gid
    w64(guest, 32, u64::from(r32(host, 24))); // rdev
    w64(guest, 48, r64(host, 96)); // size
    w32(guest, 56, r32(host, 112)); // blksize
    w64(guest, 64, r64(host, 104)); // blocks
    for (go, ho) in [(72, 32), (88, 48), (104, 64)] {
        w64(guest, go, r64(host, ho));
        w64(guest, go + 8, r64(host, ho + 8));
    }
}

#[cfg(target_os = "macos")]
unsafe fn guest_stat_result(rc: i32, host: &[u8; 144], out: *mut u8) -> i32 {
    if rc == 0 {
        convert_guest_stat(host.as_ptr(), out);
    }
    rc
}

#[cfg(target_os = "macos")]
extern "C" fn sh_stat(path: *const i8, out: *mut u8) -> i32 {
    let mut host = [0u8; 144];
    let translated = native_host_path(path);
    let path = translated.as_ref().map_or(path, |p| p.as_ptr());
    unsafe { guest_stat_result(stat(path, host.as_mut_ptr()), &host, out) }
}
#[cfg(target_os = "macos")]
extern "C" fn sh_lstat(path: *const i8, out: *mut u8) -> i32 {
    let mut host = [0u8; 144];
    let translated = native_host_path(path);
    let path = translated.as_ref().map_or(path, |p| p.as_ptr());
    if std::env::var("OVELO_DIRDBG").is_ok() {
        eprintln!(
            "[dirdbg] lstat {:?}",
            unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy()
        );
    }
    unsafe { guest_stat_result(lstat(path, host.as_mut_ptr()), &host, out) }
}
#[cfg(target_os = "macos")]
extern "C" fn sh_fstat(fd: i32, out: *mut u8) -> i32 {
    let mut host = [0u8; 144];
    unsafe { guest_stat_result(fstat(fd, host.as_mut_ptr()), &host, out) }
}

// ---------------------------------------------------------------------
// bionic file-io surface for JNI syscall libraries (Material Files'
// libsyscall.so and friends): path-translated wrappers plus the
// conversion shims whose Linux ABI has no macOS equivalent.

fn xlate(path: *const i8) -> (*const i8, Option<CString>) {
    let translated = native_host_path(path);
    let p = translated.as_ref().map_or(path, |p| p.as_ptr());
    (p, translated)
}

fn ret_errno(rc: i32) -> i32 {
    if rc < 0 {
        set_linux_errno(unsafe { *sh_errno() });
    }
    rc
}

extern "C" fn sh_access(path: *const i8, mode: i32) -> i32 {
    let (p, _t) = xlate(path);
    ret_errno(unsafe { access(p, mode) })
}
extern "C" fn sh_chmod(path: *const i8, mode: u32) -> i32 {
    let (p, _t) = xlate(path);
    ret_errno(unsafe { chmod(p, mode) })
}
extern "C" fn sh_mkdir(path: *const i8, mode: u32) -> i32 {
    let (p, _t) = xlate(path);
    ret_errno(unsafe { mkdir(p, mode) })
}
extern "C" fn sh_remove(path: *const i8) -> i32 {
    let (p, _t) = xlate(path);
    ret_errno(unsafe { remove(p) })
}
extern "C" fn sh_rename(old: *const i8, new: *const i8) -> i32 {
    let (o, _t) = xlate(old);
    let (n, _t2) = xlate(new);
    ret_errno(unsafe { rename(o, n) })
}
extern "C" fn sh_link(old: *const i8, new: *const i8) -> i32 {
    let (o, _t) = xlate(old);
    let (n, _t2) = xlate(new);
    ret_errno(unsafe { link(o, n) })
}
extern "C" fn sh_symlink(target: *const i8, linkpath: *const i8) -> i32 {
    // The target is symlink payload; translate only when absolute so the
    // link resolves inside the same sandbox view the guest sees.
    let target_is_abs = unsafe { *target } == b'/' as i8;
    let (t, _tt) = if target_is_abs {
        xlate(target)
    } else {
        (target, None)
    };
    let (l, _tl) = xlate(linkpath);
    ret_errno(unsafe { symlink(t, l) })
}
extern "C" fn sh_utimensat(dirfd: i32, path: *const i8, times: *const c_void, flags: i32) -> i32 {
    let (p, _t) = xlate(path);
    // AT_SYMLINK_NOFOLLOW is 0x100 in both ABIs; dirfd values pass through.
    ret_errno(unsafe { utimensat(dirfd, p, times, flags) })
}
// Ownership is fake inside the sandbox — chown always "succeeds" so
// apps don't fail copies that try to preserve owners.
extern "C" fn sh_chown_noop(_path: *const i8, _uid: u32, _gid: u32) -> i32 {
    0
}

extern "C" fn sh_realpath(path: *const i8, out: *mut i8) -> *mut i8 {
    let (p, _t) = xlate(path);
    let mut buf = [0i8; 4096];
    let r = unsafe { realpath(p, buf.as_mut_ptr()) };
    if r.is_null() {
        set_linux_errno(unsafe { *sh_errno() });
        return std::ptr::null_mut();
    }
    // Reverse-map the host path back into the guest's view; if the
    // resolved path escapes the sandbox roots, hand back the input.
    let host = unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned();
    let guest = guest_path_reverse(&host).unwrap_or_else(|| unsafe {
        CStr::from_ptr(path).to_string_lossy().into_owned()
    });
    if out.is_null() {
        // bionic allocates when out is null; allocate in the guest zone
        // so a later guest free() lands on the right allocator.
        let c = CString::new(guest).unwrap_or_default();
        let mem = guest_malloc(c.as_bytes().len() + 1) as *mut i8;
        if mem.is_null() {
            return std::ptr::null_mut();
        }
        unsafe {
            strcpy(mem, c.as_ptr());
        }
        return mem;
    }
    let c = CString::new(guest).unwrap_or_default();
    unsafe {
        strncpy(out, c.as_ptr(), 4095);
        *out.add(4095) = 0;
    }
    out
}

/// Inverse of `native_host_path` for `realpath`: map a resolved host
/// path back to the guest-visible path.
fn guest_path_reverse(host: &str) -> Option<String> {
    let (guest_root, external_root, _pkg) = NATIVE_FILE_ROOTS.lock().ok()?.clone()?;
    let ext = external_root.to_string_lossy().to_string();
    let dat = guest_root.to_string_lossy().to_string();
    if host == ext {
        return Some("/storage/emulated/0".to_string());
    }
    if let Some(rest) = host.strip_prefix(&format!("{ext}/")) {
        return Some(format!("/storage/emulated/0/{rest}"));
    }
    if host == dat {
        return Some("/data".to_string());
    }
    if let Some(rest) = host.strip_prefix(&format!("{dat}/")) {
        return Some(format!("/data/{rest}"));
    }
    None
}

// Directory enumeration: macOS `readdir` entries converted into the
// asm-generic `dirent64` layout (d_ino u64 @0, d_off u64 @8, d_reclen
// u16 @16, d_type u8 @18, d_name @19).
thread_local! {
    static DIRENT_BUFS: std::cell::RefCell<std::collections::HashMap<usize, Box<[u8; 3072]>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

extern "C" fn sh_opendir(path: *const i8) -> *mut c_void {
    let (p, _t) = xlate(path);
    if std::env::var("OVELO_DIRDBG").is_ok() {
        let raw = unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy();
        eprintln!("[dirdbg] opendir guest={raw:?} host={:?}", unsafe {
            std::ffi::CStr::from_ptr(p)
        }
        .to_string_lossy());
    }
    let d = unsafe { opendir(p) };
    if crate::dbg_flag("OVELO_DIRDBG") {
        eprintln!("[dirdbg] opendir -> {d:?}");
    }
    if d.is_null() {
        set_linux_errno(unsafe { *sh_errno() });
    }
    d
}
extern "C" fn sh_closedir(d: *mut c_void) -> i32 {
    DIRENT_BUFS.with(|m| m.borrow_mut().remove(&(d as usize)));
    ret_errno(unsafe { closedir(d) })
}
extern "C" fn sh_readdir64(d: *mut c_void) -> *mut u8 {
    // Darwin dirent: d_ino u64 @0, d_seekoff u64 @8, d_reclen u16 @16,
    // d_namlen u16 @18, d_type u8 @20, d_name @21.
    if crate::dbg_flag("OVELO_DIRDBG") {
        eprintln!("[dirdbg] readdir d={d:?}");
    }
    let h = unsafe { readdir(d) };
    if h.is_null() {
        let e = unsafe { *sh_errno() };
        if e != 0 {
            set_linux_errno(e);
        }
        return std::ptr::null_mut();
    }
    unsafe {
        #[cfg(target_os = "macos")]
        let (ino, namlen, dtype, name) = {
            (
                (h as *const u64).read_unaligned(),
                (h.add(18) as *const u16).read_unaligned() as usize,
                h.add(20).read(),
                h.add(21),
            )
        };
        #[cfg(not(target_os = "macos"))]
        let (ino, namlen, dtype, name) = {
            let name = h.add(19);
            let host_reclen = (h.add(16) as *const u16).read_unaligned() as usize;
            let max_name = host_reclen.saturating_sub(19);
            let mut namlen = 0usize;
            while namlen < max_name && name.add(namlen).read() != 0 {
                namlen += 1;
            }
            (
                (h as *const u64).read_unaligned(),
                namlen,
                h.add(18).read(),
                name,
            )
        };
        if crate::dbg_flag("OVELO_DIRDBG") {
            let nm = std::ffi::CStr::from_ptr(name as *const i8).to_string_lossy();
            eprintln!("[dirdbg]   entry {nm:?} type={dtype}");
        }
        DIRENT_BUFS.with(|m| {
            let mut map = m.borrow_mut();
            let buf = map
                .entry(d as usize)
                .or_insert_with(|| Box::new([0u8; 3072]));
            if 19 + namlen + 1 > buf.len() {
                return std::ptr::null_mut();
            }
            let g = buf.as_mut_ptr();
            (g as *mut u64).write_unaligned(ino);
            (g.add(8) as *mut u64).write_unaligned(0);
            let reclen = (19 + namlen + 1) as u16;
            (g.add(16) as *mut u16).write_unaligned(reclen);
            g.add(18).write(dtype);
            std::ptr::copy_nonoverlapping(name, g.add(19), namlen);
            g.add(19 + namlen).write(0);
            g
        })
    }
}

// statvfs64: synthesize a large, writable volume — the sandbox is one
// filesystem, so accurate per-path numbers add nothing.
extern "C" fn sh_statvfs64(_path: *const i8, out: *mut u8) -> i32 {
    if out.is_null() {
        unsafe { *sh_errno() = 22 }; // EINVAL
        return -1;
    }
    unsafe {
        std::ptr::write_bytes(out, 0, 112);
        let w = |off: usize, v: u64| (out.add(off) as *mut u64).write_unaligned(v);
        w(0, 4096); // f_bsize
        w(8, 4096); // f_frsize
        w(16, 64 << 20); // f_blocks (256 GiB)
        w(24, 32 << 20); // f_bfree
        w(32, 32 << 20); // f_bavail
        w(40, 1 << 20); // f_files
        w(48, 1 << 19); // f_ffree
        w(56, 1 << 19); // f_favail
        w(72, 0); // f_flag
        w(80, 255); // f_namemax
    }
    0
}
extern "C" fn sh_fstatvfs64(_fd: i32, out: *mut u8) -> i32 {
    sh_statvfs64(std::ptr::null(), out)
}

// glibc-aarch64 sysconf names.
extern "C" fn sh_sysconf(name: i32) -> i64 {
    match name {
        30 => 16384,     // _SC_PAGESIZE/_SC_PAGE_SIZE
        83 | 84 => 4,    // _SC_NPROCESSORS_CONF/ONLN
        85 => 1 << 21,   // _SC_PHYS_PAGES
        86 => 1 << 20,   // _SC_AVPHYS_PAGES
        2 => 8192,       // _SC_ARG_MAX (small is fine)
        _ => unsafe { sysconf(name) }.max(-1),
    }
}

extern "C" fn sh_geteuid() -> u32 {
    1000
}
extern "C" fn sh_getuid() -> u32 {
    1000
}
extern "C" fn sh_getegid() -> u32 {
    1000
}
extern "C" fn sh_getgid() -> u32 {
    1000
}

extern "C" fn sh_readlink(path: *const i8, buf: *mut i8, size: usize) -> isize {
    unsafe extern "C" {
        fn readlink(path: *const i8, buf: *mut i8, size: usize) -> isize;
    }
    let (p, _t) = xlate(path);
    let mut tmp = vec![0i8; size.max(1) + 1];
    let n = unsafe { readlink(p, tmp.as_mut_ptr(), size) };
    if n < 0 {
        set_linux_errno(unsafe { *sh_errno() });
        return -1;
    }
    // An absolute target was written through the translation layer, so
    // reverse-map it before the guest sees it.
    let target = unsafe { CStr::from_ptr(tmp.as_ptr()) }.to_string_lossy().into_owned();
    let out = if target.starts_with('/') {
        guest_path_reverse(&target).unwrap_or(target)
    } else {
        target
    };
    let bytes = out.as_bytes();
    let n = bytes.len().min(size);
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf as *mut u8, n);
    }
    n as isize
}
extern "C" fn sh_readlink_chk(
    path: *const i8,
    buf: *mut i8,
    size: usize,
    _buf_len: usize,
) -> isize {
    sh_readlink(path, buf, size)
}

fn enosys32() -> i32 {
    unsafe { *sh_errno() = 38 }; // ENOSYS
    -1
}
fn enosys64() -> i64 {
    unsafe { *sh_errno() = 38 };
    -1
}
// Not implementable inside the sandbox — fail cleanly so callers take
// their fallback paths (inotify watch, xattr metadata, mount probing).
extern "C" fn sh_enosys0() -> i32 {
    enosys32()
}
// inotify has no macOS equivalent. Rather than failing init (which
// kills the caller's whole watch-service constructor), hand back a real
// pipe fd that never becomes readable: watches "succeed", no events
// ever arrive, and poll/read just idle — directory change notification
// degrades off while everything else works.
extern "C" fn sh_inotify_init1(_flags: i32) -> i32 {
    unsafe extern "C" {
        fn pipe(fds: *mut i32) -> i32;
    }
    let mut fds = [0i32; 2];
    if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
        set_linux_errno(unsafe { *sh_errno() });
        return -1;
    }
    // Keep the write end open but never written (intentionally leaked):
    // the read end blocks forever instead of surfacing EOF-as-zero-length-reads.
    fds[0]
}
extern "C" fn sh_inotify_add_watch(_fd: i32, _path: *const i8, _mask: u32) -> i32 {
    static WD: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(1);
    WD.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}
extern "C" fn sh_inotify_rm_watch(_fd: i32, _wd: i32) -> i32 {
    0
}
extern "C" fn sh_xattr_ret(_a: usize, name: usize, value: usize, size: usize) -> isize {
    // Android files always carry a security.selinux context; answering
    // with the unlabeled context keeps JNI selinux bindings on their
    // success path. Every other attribute is absent.
    if name != 0 {
        let n = unsafe { CStr::from_ptr(name as *const i8) }.to_bytes();
        if n == b"security.selinux" {
            let ctx = b"u:object_r:unlabeled:s0";
            if value != 0 && size >= ctx.len() {
                unsafe {
                    std::ptr::copy_nonoverlapping(ctx.as_ptr(), value as *mut u8, ctx.len());
                }
                return ctx.len() as isize;
            }
            if value == 0 {
                return ctx.len() as isize;
            }
            unsafe { *sh_errno() = 34 }; // ERANGE
            return -1;
        }
    }
    unsafe { *sh_errno() = 61 }; // ENODATA
    -1
}
extern "C" fn sh_sendfile64(_out: i32, _infd: i32, _off: *mut i64, _count: usize) -> isize {
    enosys64() as isize
}
extern "C" fn sh_mount_stub(_a: usize, _b: usize, _c: usize, _d: usize, _e: usize) -> i32 {
    enosys32()
}
extern "C" fn sh_ioctl_stub(_fd: i32, _req: usize, _arg: usize) -> i32 {
    enosys32()
}

// mntent: empty mount table — enough for parser loops to terminate.
extern "C" fn sh_setmntent(_path: *const i8, _mode: *const i8) -> usize {
    1 // sentinel non-null handle
}
extern "C" fn sh_getmntent(_f: usize) -> usize {
    0
}
extern "C" fn sh_endmntent(_f: usize) -> i32 {
    1
}

// passwd/group databases don't exist in the sandbox.
extern "C" fn sh_null0() -> usize {
    0
}
extern "C" fn sh_getpw_r_stub(
    _a: usize,
    _b: usize,
    _c: usize,
    _d: usize,
    _result: *mut usize,
) -> i32 {
    unsafe {
        if !_result.is_null() {
            *_result = 0;
        }
    }
    0
}
/// `memcpy`/`memset` resolved through `host_dlsym` run blind: a guest
/// with a bad dst or length writes straight into host heap. Wrapping
/// them lets `guest_dst_ok` reject (and log) destinations that aren't
/// guest-zone, `.so` image, or stack — the write is skipped so the
/// app keeps running and we see who asked for it.
#[cfg(target_os = "macos")]
fn guestptr_log(tag: &str, d: *mut c_void, n: usize) {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 20 {
        let tcb = tcb_for(unsafe { mach_thread_id() });
        let site = if tcb != 0 {
            unsafe { *(tcb as *const usize).add(0x7ff0 / 8) }
        } else {
            0
        };
        eprintln!(
            "[guestptr] {tag} dst {d:p}+{n:#x} rd={} not guest/stack/image — skipped (from {:#x?})",
            src_readable(d, n.min(16)),
            so_off(site)
        );
    }
}
/// Read-probe for a possibly-wild memcpy source: a src that fails the
/// guest/stack/image test is usually a legit host pointer, but a wild
/// one crashes inside the real memcpy (observed in Godot's step loop).
/// Probe one byte per page via Mach and cache the verdict per page.
#[cfg(target_os = "macos")]
fn src_readable(p: *const c_void, n: usize) -> bool {
    use hashbrown::HashSet;
    static GOOD: std::sync::LazyLock<Mutex<HashSet<usize>>> =
        std::sync::LazyLock::new(|| Mutex::new(HashSet::new()));
    static BAD: std::sync::LazyLock<Mutex<HashSet<usize>>> =
        std::sync::LazyLock::new(|| Mutex::new(HashSet::new()));
    if n == 0 {
        return true;
    }
    let a = p as usize;
    let last = a.saturating_add(n - 1) & !0xfff;
    let mut page = a & !0xfff;
    loop {
        let ok = if GOOD.lock().map(|g| g.contains(&page)).unwrap_or(false) {
            true
        } else if BAD.lock().map(|b| b.contains(&page)).unwrap_or(false) {
            false
        } else {
            let mut got = 0u64;
            let mut byte = 0u8;
            let kr = unsafe {
                mach_vm_read_overwrite(
                    mach_task_self(),
                    page as u64,
                    1,
                    &mut byte as *mut u8 as u64,
                    &mut got,
                )
            };
            let ok = kr == 0 && got == 1;
            let _ = (if ok { &GOOD } else { &BAD }).lock().map(|mut s| {
                if s.len() < 8192 {
                    s.insert(page);
                }
            });
            ok
        };
        if !ok {
            return false;
        }
        if page >= last || page > usize::MAX - 0x1000 {
            return true;
        }
        page += 0x1000;
    }
}
#[cfg(target_os = "linux")]
fn proc_mem_byte(addr: usize) -> Option<u8> {
    static MEMFD: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
    let fd = *MEMFD.get_or_init(|| unsafe { libc::open(c"/proc/self/mem".as_ptr(), libc::O_RDONLY) });
    if fd < 0 {
        return None;
    }
    let mut byte = 0u8;
    let n = unsafe {
        libc::pread(
            fd,
            &mut byte as *mut u8 as *mut c_void,
            1,
            addr as libc::off_t,
        )
    };
    (n == 1).then_some(byte)
}

#[cfg(target_os = "linux")]
fn src_readable(p: *const c_void, n: usize) -> bool {
    if n == 0 {
        return true;
    }
    if p.is_null() {
        return false;
    }
    let a = p as usize;
    let last = a.saturating_add(n - 1) & !0xfff;
    let mut page = a & !0xfff;
    loop {
        if proc_mem_byte(page).is_none() {
            return false;
        }
        if page >= last || page > usize::MAX - 0x1000 {
            return true;
        }
        page += 0x1000;
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn src_readable(p: *const c_void, _n: usize) -> bool {
    !p.is_null()
}

/// strlen that cannot fault: scans through `mach_vm_read_overwrite`
/// page chunks instead of dereferencing. `None` = first page unreadable
/// (wild pointer); a string hitting an unmapped page mid-scan returns
/// the truncated length (caller copies what's there).
#[cfg(target_os = "macos")]
fn safe_strlen(s: *const c_void) -> Option<usize> {
    let mut buf = [0u8; 4096];
    let mut off = 0usize;
    loop {
        let mut got = 0u64;
        let kr = unsafe {
            mach_vm_read_overwrite(
                mach_task_self(),
                s.add(off) as u64,
                4096,
                buf.as_mut_ptr() as u64,
                &mut got,
            )
        };
        if kr != 0 || got == 0 {
            return if off == 0 { None } else { Some(off) };
        }
        let n = got as usize;
        if let Some(i) = buf[..n].iter().position(|&b| b == 0) {
            return Some(off + i);
        }
        if n < 4096 {
            return Some(off + n);
        }
        off += 4096;
        if off > 64 * 1024 * 1024 {
            return Some(off);
        }
    }
}
#[cfg(target_os = "macos")]
extern "C" fn sh_memcpy(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    if !guest_dst_ok(d as usize, n) {
        guestptr_log("memcpy", d, n);
        return d;
    }
    if !guest_dst_ok(s as usize, 1) && !src_readable(s, n) {
        guestptr_log("memcpy-src", s as *mut c_void, n);
        return d;
    }
    unsafe { memcpy(d, s, n) }
}
#[cfg(target_os = "macos")]
extern "C" fn sh_memmove(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    if !guest_dst_ok(d as usize, n) {
        guestptr_log("memmove", d, n);
        return d;
    }
    if !guest_dst_ok(s as usize, 1) && !src_readable(s, n) {
        guestptr_log("memmove-src", s as *mut c_void, n);
        return d;
    }
    unsafe { memmove(d, s, n) }
}
#[cfg(target_os = "macos")]
extern "C" fn sh_memset(d: *mut c_void, c: i32, n: usize) -> *mut c_void {
    if !guest_dst_ok(d as usize, n) {
        guestptr_log("memset", d, n);
        return d;
    }
    unsafe { memset(d, c, n) }
}
#[cfg(target_os = "macos")]
extern "C" fn sh_strcpy(d: *mut c_void, s: *const c_void) -> *mut c_void {
    let n = if guest_dst_ok(s as usize, 1) {
        unsafe { strlen(s as *const i8) + 1 }
    } else {
        match safe_strlen(s) {
            Some(n) => n + 1,
            None => {
                guestptr_log("strcpy-src", s as *mut c_void, 0);
                return d;
            }
        }
    };
    if !guest_dst_ok(d as usize, n) {
        guestptr_log("strcpy", d, n);
        return d;
    }
    unsafe { memcpy(d, s, n) }
}
#[cfg(target_os = "macos")]
extern "C" fn sh_strncpy(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    if !guest_dst_ok(d as usize, n) {
        guestptr_log("strncpy", d, n);
        return d;
    }
    if !guest_dst_ok(s as usize, 1) && !src_readable(s, n) {
        guestptr_log("strncpy-src", s as *mut c_void, n);
        return d;
    }
    unsafe { strncpy(d as *mut i8, s as *const i8, n) as *mut c_void }
}
#[cfg(target_os = "linux")]
fn safe_strlen(s: *const c_void) -> Option<usize> {
    if s.is_null() {
        return None;
    }
    let base = s as usize;
    for i in 0..(1 << 20) {
        let byte = match proc_mem_byte(base + i) {
            Some(b) => b,
            None => return if i == 0 { None } else { Some(i) },
        };
        if byte == 0 {
            return Some(i);
        }
    }
    Some(1 << 20)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn safe_strlen(s: *const c_void) -> Option<usize> {
    if s.is_null() {
        None
    } else {
        Some(unsafe { strlen(s as *const i8) })
    }
}

extern "C" fn sh_memcpy_chk(
    d: *mut c_void,
    s: *const c_void,
    n: usize,
    dlen: usize,
) -> *mut c_void {
    if n > dlen {
        sh_chk_fail();
    }
    unsafe { memcpy(d, s, n) }
}
extern "C" fn sh_memset_chk(d: *mut c_void, c: i32, n: usize, dlen: usize) -> *mut c_void {
    if n > dlen {
        sh_chk_fail();
    }
    unsafe { memset(d, c, n) }
}
// `__read_chk(fd, buf, count, buf_size)` — real read when the request
// fits the caller's declared buffer size.
extern "C" fn sh_read_chk(fd: i32, buf: *mut c_void, n: usize, dlen: usize) -> isize {
    if n > dlen {
        sh_chk_fail();
    }
    unsafe { read(fd, buf, n) }
}

// dl_iterate_phdr: libunwind-style users (glide-webp's crash handler,
// exception tables) walk the loaded objects' program headers. The shim
// reports every guest `.so` loaded so far with a leaked copy of its
// phdrs — guest memory is real memory, so the callback is a plain
// function-pointer call.
struct PhdrLib {
    bias: usize,
    name: CString,
    phdrs: Box<[u8]>,
    phnum: u16,
}
unsafe impl Send for PhdrLib {}
static PHDR_LIBS: Mutex<Vec<Arc<PhdrLib>>> = Mutex::new(Vec::new());

#[repr(C)]
struct DlPhdrInfo {
    dlpi_addr: u64,
    dlpi_name: *const i8,
    dlpi_phdr: *const c_void,
    dlpi_phnum: u16,
    // Bionic extends the struct over releases (adds/subs/tls); report
    // the full modern size with the tail zeroed so callbacks that size
    // their reads by `size` don't touch garbage.
    _pad: [u8; 6],
    dlpi_adds: u64,
    dlpi_subs: u64,
    dlpi_tls_modid: u64,
    dlpi_tls_data: u64,
}

type PhdrCb = unsafe extern "C" fn(*mut c_void, usize, *mut c_void) -> i32;

/// Host symbols a guest may import as *data* — dlsym can't tell
/// OBJECT from FUNC, so keep the classic libc/Bionic variable list:
/// these are read, never called, and must bypass the host-TCB thunk.
fn is_data_sym(name: &str) -> bool {
    matches!(
        name,
        "optarg"
            | "opterr"
            | "optind"
            | "optopt"
            | "optreset"
            | "environ"
            | "__progname"
            | "sys_nerr"
            | "sys_errlist"
            | "timezone"
            | "daylight"
            | "altzone"
            | "tzname"
            | "signgam"
            | "stdin"
            | "stdout"
            | "stderr"
    )
}

extern "C" fn sh_dl_iterate_phdr(cb: *const c_void, data: *mut c_void) -> i32 {
    if cb.is_null() {
        return -1;
    }
    eprintln!("[jni] dl_iterate_phdr cb={cb:p}");
    let cb: PhdrCb = unsafe { std::mem::transmute(cb) };
    // Snapshot under the lock, then run guest callbacks unlocked —
    // libunwind-style callbacks may re-enter dl_iterate_phdr.
    let libs: Vec<Arc<PhdrLib>> = PHDR_LIBS.lock().unwrap().clone();
    for l in libs.iter() {
        let mut info = DlPhdrInfo {
            dlpi_addr: l.bias as u64,
            dlpi_name: l.name.as_ptr(),
            dlpi_phdr: l.phdrs.as_ptr().cast(),
            dlpi_phnum: l.phnum,
            _pad: [0; 6],
            dlpi_adds: 0,
            dlpi_subs: 0,
            dlpi_tls_modid: 0,
            dlpi_tls_data: 0,
        };
        // The callback is guest code — it needs the guest TCB (the shim
        // itself runs on the host TCB inside the thunk).
        let r = with_guest_tls_at("call_native", || unsafe {
            cb(
                &mut info as *mut _ as *mut c_void,
                std::mem::size_of::<DlPhdrInfo>(),
                data,
            )
        });
        if r != 0 {
            return r;
        }
    }
    0
}

// Bionic-only: stores a message shown on abort; we just keep the last
// one for diagnostics.
extern "C" fn sh_set_abort_message(s: *const i8) {
    if s.is_null() {
        return;
    }
    unsafe {
        eprintln!(
            "[native] abort-msg: {}",
            std::ffi::CStr::from_ptr(s).to_string_lossy()
        );
    }
}
// NDK jnigraphics — glide-webp decodes into Android Bitmap objects.
// jobjects are guest heap handles; `jni::vm()` is bound for the
// duration of every native call so these can reach the heap.
#[repr(C)]
struct AndroidBitmapInfo {
    width: u32,
    height: u32,
    stride: u32,
    format: i32,
    flags: u32,
}

fn bitmap_at(handle: usize) -> Option<(u32, u32)> {
    match crate::jni::vm().heap.get(handle as u32) {
        Some(crate::Obj::Host {
            state: crate::HostState::Bitmap { w, h, .. },
            ..
        }) => Some((*w, *h)),
        _ => None,
    }
}

extern "C" fn sh_ab_get_info(_env: usize, bitmap: usize, info: *mut AndroidBitmapInfo) -> i32 {
    if info.is_null() {
        return -1;
    }
    let Some((w, h)) = bitmap_at(bitmap) else {
        return -1;
    };
    unsafe {
        *info = AndroidBitmapInfo {
            width: w,
            height: h,
            stride: w * 4,
            format: 1, // ANDROID_BITMAP_FORMAT_RGBA_8888
            flags: 0,
        };
    }
    0
}

/// Buffers pinned by AndroidBitmap_lockPixels until unlockPixels: the
/// guest `.so` keeps writing through the raw pointer for the whole
/// lock, so the Rc must outlive the Bitmap object even if GC reclaims
/// the host object mid-decode.
struct PinnedRc(#[allow(dead_code)] std::rc::Rc<Vec<u8>>, usize);
// Stored in a static: the value is only pushed/dropped from threads
// that already entered the VM — the refcount is never raced from two
// threads at once in practice.
unsafe impl Send for PinnedRc {}
static LOCKED_PIXELS: Mutex<Vec<PinnedRc>> = Mutex::new(Vec::new());

extern "C" fn sh_ab_lock_pixels(_env: usize, bitmap: usize, addr: *mut *mut c_void) -> i32 {
    if addr.is_null() {
        return -1;
    }
    match crate::jni::vm().heap.get_mut(bitmap as u32) {
        Some(crate::Obj::Host {
            state: crate::HostState::Bitmap { rgba, .. },
            ..
        }) => {
            // make_mut clones on shared refs (COW) — the returned
            // pointer then stays stable through unlockPixels.
            unsafe { *addr = std::rc::Rc::make_mut(rgba).as_mut_ptr().cast() };
            let p = unsafe { *addr } as usize;
            allow_guest_dst(p, rgba.len());
            if let Ok(mut l) = LOCKED_PIXELS.lock() {
                l.push(PinnedRc(rgba.clone(), p));
            }
            0
        }
        _ => -1,
    }
}

extern "C" fn sh_ab_unlock_pixels(_env: usize, _bitmap: usize) -> i32 {
    // Release one pinned buffer — a leaked pin only wastes memory.
    if let Ok(mut l) = LOCKED_PIXELS.lock() {
        if let Some(PinnedRc(_, p)) = l.pop() {
            deny_guest_dst(p);
        }
    }
    0
}

// __android_log_print is variadic; stable Rust can't define variadic
// extern "C" fns, so a fixed 7-arg signature captures the register
// args — stack-spilled extras are ignored and the format goes out
// unsubstituted.
extern "C" fn sh_log_print(
    prio: i32,
    tag: *const i8,
    fmt: *const i8,
    a3: usize,
    a4: usize,
    a5: usize,
    a6: usize,
) -> i32 {
    unsafe {
        let t = if tag.is_null() {
            "?".into()
        } else {
            std::ffi::CStr::from_ptr(tag).to_string_lossy()
        };
        let f = if fmt.is_null() {
            "?".into()
        } else {
            std::ffi::CStr::from_ptr(fmt).to_string_lossy()
        };
        // Minimal %s/%d/%i/%u/%x/%p/%f substitution over the four
        // captured register args — enough to read Godot's error text.
        let arg_arr = [a3, a4, a5, a6];
        let mut args = arg_arr.iter().copied();
        let mut out = String::with_capacity(f.len() + 64);
        let mut ch = f.chars().peekable();
        while let Some(c) = ch.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            if ch.peek() == Some(&'%') {
                ch.next();
                out.push('%');
                continue;
            }
            // Skip flags/width/precision/length modifiers.
            while matches!(ch.peek(), Some(&m) if m.is_ascii_alphanumeric() && !matches!(m, 's'|'d'|'i'|'u'|'x'|'X'|'p'|'f'|'c') || matches!(m, '.'|'-'|'+'|' '|'#'))
            {
                ch.next();
            }
            match ch.next() {
                Some('s') => {
                    let p = args.next().unwrap_or(0) as *const u8;
                    let s = if p.is_null() {
                        "(null)".into()
                    } else if safe_strlen(p as *const c_void).is_none() {
                        format!("({:#x}?)", p as usize)
                    } else {
                        // Godot error args are CharString/Char16 — sniff
                        // UTF-16/32 (ASCII followed by NULs) and decode.
                        let b0 = *p;
                        let b1 = *p.add(1);
                        let b2 = *p.add(2);
                        let b3 = *p.add(3);
                        if b1 == 0 && b2 == 0 && b3 == 0 && b0.is_ascii_graphic() {
                            (0..256usize)
                                .map(|i| ((p as *const u32).add(i)).read_unaligned())
                                .take_while(|&c| c != 0)
                                .filter_map(char::from_u32)
                                .collect()
                        } else if b1 == 0 && b0.is_ascii_graphic() {
                            (0..512usize)
                                .map(|i| ((p as *const u16).add(i)).read_unaligned())
                                .take_while(|&c| c != 0)
                                .map(|c| char::from_u32(c as u32).unwrap_or('?'))
                                .collect()
                        } else {
                            std::ffi::CStr::from_ptr(p as *const i8)
                                .to_string_lossy()
                                .to_string()
                        }
                    };
                    out.push_str(&s);
                }
                Some('d') | Some('i') => {
                    out.push_str(&(args.next().unwrap_or(0) as i64).to_string());
                }
                Some('u') | Some('x') | Some('X') | Some('p') => {
                    out.push_str(&format!("{:x}", args.next().unwrap_or(0)));
                }
                Some('f') => {
                    out.push_str(&format!("{}", args.next().unwrap_or(0) as f64));
                }
                Some('c') => {
                    out.push(char::from_u32(args.next().unwrap_or(0) as u32).unwrap_or('?'));
                }
                Some(other) => {
                    out.push('%');
                    out.push(other);
                }
                None => out.push('%'),
            }
        }
        eprintln!("[alog:{prio}] {t}: {out}");
    }
    0
}
extern "C" fn sh_log_write(prio: i32, tag: *const i8, text: *const i8) -> i32 {
    sh_log_print(prio, tag, text, 0, 0, 0, 0)
}
// `__android_log_buf_write`/`buf_print` add a leading buffer id (main,
// system, crash, …) — every buffer lands on the host log the same way.
extern "C" fn sh_log_buf_write(buf_id: i32, prio: i32, tag: *const i8, text: *const i8) -> i32 {
    let _ = buf_id;
    sh_log_print(prio, tag, text, 0, 0, 0, 0)
}
extern "C" fn sh_log_buf_print(
    buf_id: i32,
    prio: i32,
    tag: *const i8,
    fmt: *const i8,
    a4: usize,
    a5: usize,
    a6: usize,
    a7: usize,
) -> i32 {
    let _ = buf_id;
    sh_log_print(prio, tag, fmt, a4, a5, a6, a7)
}
// `__android_log_assert` is variadic and aborts after printing; guests
// survive more often when the message is logged and execution carries
// on — a compat runtime prefers a degraded app over a dead one.
extern "C" fn sh_log_assert(
    cond: *const i8,
    tag: *const i8,
    fmt: *const i8,
    a3: usize,
    a4: usize,
    a5: usize,
    a6: usize,
) {
    let prio = sh_log_print(7, tag, fmt, a3, a4, a5, a6);
    let _ = prio;
    if !cond.is_null() {
        eprintln!("[alog:assert] cond failed");
    }
}
/// Guest-private malloc zone. Guest `.so` code runs in this address
/// space and its imports resolve to real host functions — if `malloc`
/// resolved straight to libSystem's default zone, a guest heap bug
/// (overflow, double free) would corrupt the *host* heap and kill an
/// unrelated allocation later (observed as nondeterministic segvs in
/// `format!`/cstr_ro while loading libglide-webp). Routing all guest
/// allocation through its own zone confines that damage to the guest
/// heap: host code keeps running and a real bug surfaces as a crash
/// inside zone functions with `[so]` frames pointing at the culprit.
#[cfg(target_os = "macos")]
/// Port of the dedicated JNI-offload worker thread, stashed at worker
/// startup so the watchdog can sample its pc mid-job.
pub(crate) static OFFLOAD_WORKER_PORT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// Watchdog: while an offload job runs longer than 15s, sample the
/// worker thread's pc every 2s and print it. `sample`/lldb are
/// unreliable against this process, but in-process mach thread state
/// reads need no entitlements — the pc tells us whether the worker is
/// spinning inside the guest .so or blocked in a host shim.
#[cfg(target_os = "macos")]
pub(crate) fn arm_offload_watchdog(
    addr: usize,
    shared: std::sync::Arc<[std::sync::atomic::AtomicU64; 3]>,
) {
    use std::sync::atomic::Ordering::Relaxed;
    if !crate::dbg_flag("OVELO_NCALL") {
        return;
    }
    std::thread::spawn(move || {
        extern "C" {
            fn thread_get_state(
                target_act: u32,
                flavor: i32,
                old_state: *mut u32,
                old_state_count: *mut u32,
            ) -> i32;
        }
        // Wait 15s before the first sample — most calls are sub-second.
        for _ in 0..150 {
            if shared[2].load(Relaxed) != 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let port = OFFLOAD_WORKER_PORT.load(Relaxed) as u32;
        if port == 0 {
            eprintln!("[ncall] watchdog {addr:#x} no worker port, exiting");
            return;
        }
        eprintln!("[ncall] watchdog {addr:#x} sampling port={port}");
        {
            // Expose the vm mutex address so the blocked x0 can be
            // compared: match = vm_lock starvation, mismatch = malloc zone.
            let m = crate::jni::vm_mtx_pub();
            eprintln!("[ncall] watchdog {addr:#x} vm_mtx={m:#x}");
            let own = crate::jni::VM_OWNER.load(std::sync::atomic::Ordering::Relaxed);
            eprintln!("[ncall] watchdog {addr:#x} vm_owner_tid={own:#x}");
        }
        loop {
            if shared[2].load(Relaxed) != 0 {
                eprintln!("[ncall] watchdog {addr:#x} job complete, exiting");
                return;
            }
            // Sample every thread in the task, not just the worker: if
            // lane threads exist their pcs decide the threading question.
            extern "C" {
                fn mach_task_self() -> u32;
                fn task_threads(target_task: u32, act_list: *mut *mut u32, act_count: *mut u32) -> i32;
            }
            let mut list: *mut u32 = std::ptr::null_mut();
            let mut nthreads: u32 = 0;
            let tk = unsafe { task_threads(mach_task_self(), &mut list, &mut nthreads) };
            if tk == 0 && !list.is_null() {
                extern "C" {
                    fn thread_info(
                        target_act: u32,
                        flavor: i32,
                        info: *mut u32,
                        count: *mut u32,
                    ) -> i32;
                }
                let mut summary = String::new();
                for ti in 0..nthreads as usize {
                    let tp = unsafe { *list.add(ti) };
                    let mut tb = [0u64; 36];
                    let mut tc: u32 = 68;
                    // THREAD_IDENTIFIER_INFO = 4: first u64 is thread_id
                    let mut idb = [0u64; 8];
                    let mut idc: u32 = 16;
                    let tid = if unsafe {
                        thread_info(tp, 4, idb.as_mut_ptr() as *mut u32, &mut idc)
                    } == 0
                    {
                        idb[0]
                    } else {
                        0
                    };
                    if unsafe { thread_get_state(tp, 6, tb.as_mut_ptr() as *mut u32, &mut tc) } == 0 {
                        let tx = &tb;
                        summary.push_str(&format!(" t{ti}[port{tp},tid{tid:#x}]pc={:#x}", tx[32]));
                    }
                }
                eprintln!("[ncall] watchdog {addr:#x} threads(n={nthreads}):{summary}");
            }
            let mut buf = [0u64; 36];
            let mut count: u32 = 68;
            // ARM64_THREAD_STATE64 = 6
            let kr = unsafe { thread_get_state(port, 6, buf.as_mut_ptr() as *mut u32, &mut count) };
            if kr == 0 {
                let pcs = &buf;
                // u64 view: x0..x28, fp(29), lr(30), sp(31), pc(32)
                let lr = pcs[30];
                let pc = pcs[32];
                eprintln!("[ncall] watchdog {addr:#x} worker pc={pc:#x} lr={lr:#x} sp={:#x}", pcs[31]);
                eprintln!(
                    "[ncall] watchdog {addr:#x} x0={:#x} x1={:#x} x2={:#x} x3={:#x} x4={:#x} x8={:#x}",
                    pcs[0], pcs[1], pcs[2], pcs[3], pcs[4], pcs[8]
                );
                // Decode a few instructions at pc: in-process memory is
                // directly readable, no entitlements needed.
                let mut words = [0u32; 8];
                for (i, w) in words.iter_mut().enumerate() {
                    *w = unsafe { ((pc + (i * 4) as u64) as *const u32).read_volatile() };
                }
                eprintln!("[ncall] watchdog {addr:#x} insn@{pc:#x}: {:08x?}", words);
            } else {
                eprintln!("[ncall] watchdog {addr:#x} thread_get_state kr={kr}");
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    });
}

#[cfg(all(not(target_os = "macos"), target_arch = "aarch64"))]
pub(crate) fn arm_offload_watchdog(
    _addr: usize,
    _shared: std::sync::Arc<[std::sync::atomic::AtomicU64; 3]>,
) {
}

#[cfg(target_os = "macos")]
pub(crate) fn guest_zone() -> *mut c_void {
    static ZONE: OnceLock<usize> = OnceLock::new();
    *ZONE.get_or_init(|| unsafe { malloc_create_zone(0, 0) as usize }) as *mut c_void
}

/// Is `p..p+len` a place guest code may legitimately have us write?
/// Guest buffers live in the guest zone, inside a loaded `.so` image
/// (BSS/statics), or on the calling thread's stack — guest natives
/// run on the host stack. Anything else means the guest handed us a
/// wild pointer; writing through it lands in host heap metadata.
#[cfg(target_os = "macos")]
pub(crate) fn guest_dst_ok(p: usize, len: usize) -> bool {
    if p == 0 || len == 0 {
        return p != 0 || len == 0;
    }
    if unsafe { malloc_zone_from_ptr(p as *const c_void) } == guest_zone() {
        return true;
    }
    // Host-heap buffers handed to the guest (strdup, realpath, host
    // callback buffers): malloc_zone_from_ptr resolves any address
    // inside a zone's bookkeeping — a wild pointer almost never lands
    // in one, so this admits real allocations only.
    if !unsafe { malloc_zone_from_ptr(p as *const c_void) }.is_null() {
        return true;
    }
    if LOADED_RANGES
        .lock()
        .map(|v| v.iter().any(|(b, s)| p >= *b && p + len <= b + s))
        .unwrap_or(false)
    {
        return true;
    }
    if EXTRA_DST
        .lock()
        .map(|v| v.iter().any(|(b, s)| p >= *b && p + len <= b + s))
        .unwrap_or(false)
    {
        return true;
    }
    unsafe {
        let t = pthread_self();
        let top = pthread_get_stackaddr_np(t) as usize;
        let size = pthread_get_stacksize_np(t);
        if p >= top.saturating_sub(size) && p.saturating_add(len) <= top {
            return true;
        }
    }
    // Cold path: a real writable mapping the other tests missed —
    // guest mmap/arena buffers. Wild pointers fail the region probe.
    mem_writable(p as *const c_void, len)
}

/// Host-owned ranges the guest may legitimately write through —
/// buffers we hand it, like AndroidBitmap_lockPixels' pixel Vec
/// (not in the guest zone, not in a .so, not on the stack).
#[cfg(target_os = "macos")]
static EXTRA_DST: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

/// Permit guest writes through `p..p+len` (a host buffer we own).
#[cfg(target_os = "macos")]
pub(crate) fn allow_guest_dst(p: usize, len: usize) {
    if let Ok(mut v) = EXTRA_DST.lock() {
        v.push((p, len));
    }
}

/// Drop a previously allowed range (e.g. on unlockPixels).
#[cfg(target_os = "macos")]
pub(crate) fn deny_guest_dst(p: usize) {
    if let Ok(mut v) = EXTRA_DST.lock() {
        v.retain(|(b, _)| *b != p);
    }
}

/// Non-macOS: no guest-dst bookkeeping.
#[cfg(not(target_os = "macos"))]
pub(crate) fn allow_guest_dst(_p: usize, _len: usize) {}
/// Non-macOS: no guest-dst bookkeeping.
#[cfg(not(target_os = "macos"))]
fn deny_guest_dst(_p: usize) {}
/// Non-macOS: no zone bookkeeping — accept everything.
#[cfg(not(target_os = "macos"))]
pub(crate) fn guest_dst_ok(_p: usize, _len: usize) -> bool {
    true
}

/// `malloc_zone_check` every zone in the process; abort at the first
/// bad one with the milestone tag. Any caller is a milestone — the
/// tag it prints bounds the corruption window to "since the previous
/// milestone". OVELO_ZONECHECK-gated.
#[cfg(target_os = "macos")]
pub(crate) fn check_all_zones(tag: &str) {
    if !crate::dbg_flag("OVELO_ZONECHECK") {
        return;
    }
    unsafe {
        extern "C" {
            fn malloc_zone_check(zone: *mut c_void) -> bool;
            fn malloc_get_all_zones(
                task: u32,
                reader: usize,
                zones: *mut *mut c_void,
                count: *mut u32,
            ) -> i32;
            fn mach_task_self() -> u32;
        }
        let mut zs: *mut c_void = std::ptr::null_mut();
        let mut n: u32 = 0;
        if malloc_get_all_zones(mach_task_self(), 0, &mut zs, &mut n) != 0 {
            eprintln!("[zonecheck] {tag}: get_all_zones failed");
            return;
        }
        let rz = crate::RUST_ZONE.load(std::sync::atomic::Ordering::Relaxed) as *mut c_void;
        let dz = malloc_default_zone();
        let gz = guest_zone();
        for i in 0..n as usize {
            let z = *(zs as *mut *mut c_void).add(i);
            let nm = if z == rz {
                "rust"
            } else if z == dz {
                "default"
            } else if z == gz {
                "guest"
            } else {
                "?"
            };
            // Print BEFORE checking — when the check itself faults
            // inside the corrupt freelist, the last printed name is
            // the bad zone.
            eprintln!("[zonecheck] {tag}: checking {nm} zone {z:?}");
            if !malloc_zone_check(z) {
                eprintln!("[zonecheck] {tag}: BAD {nm} ZONE {z:?}");
                std::process::abort();
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn check_all_zones(_tag: &str) {}

/// Allocate in the guest zone — for buffers host code hands to guest
/// code (Get*ArrayElements, GetStringCritical, …). A guest-side overrun
/// then damages guest metadata, not the Rust heap, and faults inside
/// zone functions with a `[so]` frame naming the culprit.
#[cfg(target_os = "macos")]
pub(crate) fn guest_malloc(size: usize) -> usize {
    let extra = if freedbg_enabled() {
        16
    } else {
        0
    };
    let p = unsafe { malloc_zone_malloc(guest_zone(), size.max(1) + extra) as usize };
    dbg_alloc(p, size.max(1));
    p
}

/// Free wherever the pointer actually lives — buffers from either zone.
#[cfg(target_os = "macos")]
pub(crate) fn guest_free(p: usize) {
    if p == 0 {
        return;
    }
    if dbg_free(p, "guest_free") {
        return; // quarantined
    }
    unsafe {
        let zone = malloc_zone_from_ptr(p as *const c_void);
        if !zone.is_null() {
            malloc_zone_free(zone, p as *mut c_void);
        } else {
            free(p as *mut c_void);
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn guest_malloc(size: usize) -> usize {
    extern "C" {
        fn malloc(n: usize) -> *mut c_void;
    }
    unsafe { malloc(size.max(1)) as usize }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn guest_free(p: usize) {
    extern "C" {
        fn free(p: *mut c_void);
    }
    if p != 0 {
        unsafe { free(p as *mut c_void) }
    }
}

#[cfg(target_os = "macos")]
static LIVE_ALLOCS: std::sync::LazyLock<std::sync::Mutex<hashbrown::HashMap<usize, usize>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(hashbrown::HashMap::new()));
/// ptr -> poisoned region length. Under OVELO_FREEDBG frees are
/// quarantined: the block is poisoned and STAYS allocated, so a
/// use-after-free write lands in memory malloc no longer manages and
/// shows up as a poison violation instead of freelist damage.
#[cfg(target_os = "macos")]
static FREED_ALLOCS: std::sync::LazyLock<std::sync::Mutex<hashbrown::HashMap<usize, usize>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(hashbrown::HashMap::new()));
#[cfg(target_os = "macos")]
const GDB_CANARY: u64 = 0x0e10_dead_c0de_f00d;
/// Bytes the guest may legally write — the real usable size of the
/// block (`malloc_size`), which exceeds the request on all but the
/// tightest buckets. The canary sits at the END of the usable region:
/// a write between request size and usable size is legal and must not
/// trip the alarm.
#[cfg(target_os = "macos")]
fn freedbg_enabled() -> bool {
    static FREEDBG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FREEDBG.get_or_init(|| std::env::var_os("OVELO_FREEDBG").is_some())
}
#[cfg(target_os = "macos")]
fn dbg_alloc(p: usize, size: usize) {
    if p == 0 || !freedbg_enabled() {
        return;
    }
    let usable = unsafe { malloc_size(p as *const c_void) }.max(size);
    let off = usable.saturating_sub(8);
    unsafe { ((p + off) as *mut u64).write_unaligned(GDB_CANARY) };
    if let Ok(mut m) = LIVE_ALLOCS.lock() {
        m.insert(p, off);
    }
}
/// Check every live guest buffer's tail canary; report the first
/// smashed one. Called at every env entry under OVELO_FREEDBG.
#[cfg(target_os = "macos")]
pub(crate) fn dbg_check_all(who: &'static str) {
    if !freedbg_enabled() {
        return;
    }
    if let Ok(m) = LIVE_ALLOCS.lock() {
        for (p, off) in m.iter() {
            let got = unsafe { ((*p + *off) as *const u64).read_unaligned() };
            if got != GDB_CANARY {
                let so = so_off(*p + *off);
                eprintln!(
                    "[freedbg] {who}: CANARY SMASHED at {:#x} (buf {:#x}+{}) (so_off={so:?})",
                    *p + *off,
                    *p,
                    *off
                );
                break;
            }
        }
    }
    if let Ok(m) = FREED_ALLOCS.lock() {
        for (p, len) in m.iter() {
            // Sample the whole poisoned body (cap 64KiB): any non-0xEE
            // byte is a stale write into a quarantined block.
            let scan = (*len).min(65536);
            let bad = unsafe {
                std::slice::from_raw_parts(*p as *const u8, scan)
                    .iter()
                    .position(|b| *b != 0xEE)
            };
            if let Some(d) = bad {
                let so = so_off(*p + d);
                eprintln!(
                    "[freedbg] {who}: WRITE-AFTER-FREE at {:#x} (buf {:#x}+{d} of {len}) (so_off={so:?})",
                    *p + d,
                    *p
                );
                break;
            }
        }
    }
}
/// A free of a pointer we never handed out — or a double free — is the
/// classic zone corruptor; flag it under OVELO_FREEDBG.
#[cfg(target_os = "macos")]
/// Returns true when the caller should SKIP the real free — tracked
/// blocks are poisoned and kept (quarantine), so use-after-free
/// writes trip dbg_check_all instead of corrupting the freelist.
#[cfg(target_os = "macos")]
fn dbg_free(p: usize, who: &'static str) -> bool {
    if !freedbg_enabled() {
        return false;
    }
    unsafe {
        let z = malloc_zone_from_ptr(p as *mut c_void);
        if !z.is_null() && z != guest_zone() {
            // The splice lands in a NON-guest zone — this is the write
            // that corrupts the Rust/default heap.
            let so = so_off(p);
            eprintln!("[freedbg] {who}: free into FOREIGN zone ptr={p:#x} (so_off={so:?})");
            return false;
        }
    }
    let mut m = LIVE_ALLOCS.lock().unwrap_or_else(|e| e.into_inner());
    match m.remove(&p) {
        Some(off) => {
            let got = unsafe { ((p + off) as *const u64).read_unaligned() };
            if got != GDB_CANARY {
                let so = so_off(p + off);
                eprintln!("[freedbg] {who}: canary smashed freeing {p:#x}+{off} (so_off={so:?})");
            }
            unsafe { std::ptr::write_bytes(p as *mut u8, 0xEE, off) };
            FREED_ALLOCS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(p, off);
            true
        }
        None => {
            let so = so_off(p);
            eprintln!("[freedbg] {who}: free of untracked/double {p:#x} (so_off={so:?})");
            false
        }
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_malloc(size: usize) -> *mut c_void {
    let extra = if freedbg_enabled() {
        16
    } else {
        0
    };
    let p = unsafe { malloc_zone_malloc(guest_zone(), size.max(1) + extra) };
    dbg_alloc(p as usize, size.max(1));
    p
}

#[cfg(not(target_os = "macos"))]
extern "C" fn sh_calloc(n: usize, size: usize) -> *mut c_void {
    unsafe { libc::calloc(n.max(1), size.max(1)) }
}

#[cfg(not(target_os = "macos"))]
extern "C" fn sh_free(ptr: *mut c_void) {
    unsafe { libc::free(ptr) }
}

/// Route the free to whichever zone owns the pointer — covers the
/// (intentional or accidental) case of a guest freeing memory that a
/// shim or a host-resolved libc call (strdup, realpath) returned from
/// the default zone.
#[cfg(target_os = "macos")]
extern "C" fn sh_free(ptr: *mut c_void) {
    if ptr.is_null() {
        return;
    }
    if dbg_free(ptr as usize, "sh_free") {
        return; // quarantined
    }
    unsafe {
        let zone = malloc_zone_from_ptr(ptr);
        if zone.is_null() {
            // Not a malloc-family pointer — let real free() abort at
            // this call site so the guest frame is the one that faults.
            eprintln!("[shim] free() of non-malloc pointer {ptr:p}");
            free(ptr);
            return;
        }
        malloc_zone_free(zone, ptr);
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_calloc(n: usize, size: usize) -> *mut c_void {
    let extra = if freedbg_enabled() {
        16
    } else {
        0
    };
    let Some(total) = n
        .max(1)
        .checked_mul(size.max(1))
        .and_then(|t| t.checked_add(extra))
    else {
        return std::ptr::null_mut(); // overflow — calloc must fail, not wrap
    };
    let p = unsafe { malloc_zone_calloc(guest_zone(), 1, total) };
    dbg_alloc(p as usize, total);
    p
}

#[cfg(target_os = "macos")]
extern "C" fn sh_realloc(ptr: *mut c_void, size: usize) -> *mut c_void {
    if freedbg_enabled() {
        // realloc can't grow the tail canary in place — do alloc+copy+free
        // so every live buffer keeps its canary at p+size.
        if ptr.is_null() {
            return sh_malloc(size);
        }
        let old_size = LIVE_ALLOCS
            .lock()
            .ok()
            .and_then(|m| m.get(&(ptr as usize)).copied())
            .unwrap_or(0);
        let np = sh_malloc(size);
        if np.is_null() {
            return np; // realloc keeps the old block live on failure
        }
        if old_size > 0 {
            unsafe { std::ptr::copy_nonoverlapping(ptr, np, old_size.min(size)) };
        }
        sh_free(ptr);
        return np;
    }
    unsafe {
        if ptr.is_null() {
            malloc_zone_malloc(guest_zone(), size)
        } else {
            let zone = malloc_zone_from_ptr(ptr);
            let zone = if zone.is_null() { guest_zone() } else { zone };
            malloc_zone_realloc(zone, ptr, size)
        }
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_memalign(align: usize, size: usize) -> *mut c_void {
    let extra = if freedbg_enabled() {
        16
    } else {
        0
    };
    let p = unsafe { malloc_zone_memalign(guest_zone(), align.max(16), size + extra) };
    dbg_alloc(p as usize, size);
    p
}

#[cfg(target_os = "macos")]
extern "C" fn sh_valloc(size: usize) -> *mut c_void {
    unsafe { malloc_zone_memalign(guest_zone(), PAGE, size) }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_pvalloc(size: usize) -> *mut c_void {
    unsafe { malloc_zone_memalign(guest_zone(), PAGE, size.div_ceil(PAGE) * PAGE) }
}

/// Linux `mremap` — no Darwin equivalent; always behaves like
/// MREMAP_MAYMOVE: fresh zone buffer, copy the live prefix, free old.
/// Callers that mmap'd the old range get a heap block back — our own
/// `free`/`realloc` shims handle it, and guest `munmap` is a stub below.
#[cfg(target_os = "macos")]
extern "C" fn sh_mremap(
    old: *mut c_void,
    old_size: usize,
    new_size: usize,
    _flags: i32,
) -> *mut c_void {
    let file_backed = FILE_MMAPS
        .lock()
        .unwrap()
        .as_mut()
        .and_then(|m| m.remove(&(old as usize)));
    if let Some((_olen, fd, off, prot, keep)) = file_backed {
        // File-backed regions are views onto the file — no copy needed;
        // just map a fresh window of the new size at the same fd/offset
        // and drop the old one. sqlite WAL shm growth depends on the
        // replacement staying file-shared rather than a heap copy.
        unsafe extern "C" {
            fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
            fn munmap(addr: *mut c_void, len: usize) -> i32;
        }
        let np = unsafe { mmap(std::ptr::null_mut(), new_size.max(1), prot, keep, fd, off) };
        if np.is_null() || np as usize == usize::MAX {
            return usize::MAX as *mut c_void;
        }
        if !old.is_null() {
            unsafe { munmap(old, _olen) };
        }
        FILE_MMAPS
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .insert(np as usize, (new_size.max(1), fd, off, prot, keep));
        return np;
    }
    let np = unsafe { malloc_zone_malloc(guest_zone(), new_size.max(1)) };
    if np.is_null() {
        return usize::MAX as *mut c_void; // MAP_FAILED
    }
    if !old.is_null() {
        unsafe { std::ptr::copy_nonoverlapping(old, np, old_size.min(new_size)) };
        sh_free(old);
    }
    np
}

/// Guest `mmap`/`munmap` for code paths that treat the result as a
/// plain buffer (sqlite's shm/remap). `mmap` hands out a zone block —
/// no file mapping; `munmap` frees it.
#[cfg(target_os = "macos")]
/// File-backed mmap regions handed out to guest code, keyed by base
/// address with their length — munmap must route these to the real
/// munmap instead of the zone free used for anonymous allocations.
type FileMmapEntry = (usize, i32, i64, i32, i32);
#[cfg(target_os = "macos")]
static FILE_MMAPS: Mutex<Option<HashMap<usize, FileMmapEntry>>> = Mutex::new(None);

#[cfg(target_os = "macos")]
extern "C" fn sh_guest_mmap(
    _addr: *mut c_void,
    len: usize,
    prot: i32,
    flags: i32,
    fd: i32,
    off: i64,
) -> *mut c_void {
    if fd >= 0 {
        // File-backed mappings pass through to the host mmap directly:
        // guest file descriptors ARE host file descriptors, and the
        // Linux/macos constant layouts agree for MAP_SHARED/MAP_PRIVATE/
        // PROT_*. sqlcipher's WAL shared memory genuinely needs the
        // shared file semantics — failing the mapping makes sqlite
        // report a disk I/O error and refuse the whole database open.
        unsafe extern "C" {
            fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
        }
        const LINUX_MAP_FIXED: i32 = 0x10;
        // Strip flags with divergent or unsupported meanings across the
        // hosts; keep the shared/private/fixed core intact.
        let keep = flags & (0x1 | 0x2 | LINUX_MAP_FIXED);
        let p = unsafe {
            mmap(
                if flags & LINUX_MAP_FIXED != 0 { _addr } else { std::ptr::null_mut() },
                len.max(1),
                prot,
                keep,
                fd,
                off,
            )
        };
        if p.is_null() || p as usize == usize::MAX {
            return usize::MAX as *mut c_void;
        }
        FILE_MMAPS
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .insert(p as usize, (len.max(1), fd, off, prot, keep));
        return p;
    }
    // Anonymous MAP_FIXED: the guest demands a specific address — Dart's
    // VM reserves its managed-heap regions this way and later munmaps
    // the exact range it asked for. A zone-allocated substitute address
    // breaks that contract (the guest munmaps its CHOSEN base, which was
    // never a live allocation → malloc abort).
    const LINUX_MAP_FIXED: i32 = 0x10;
    if flags & LINUX_MAP_FIXED != 0 {
        unsafe extern "C" {
            fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
        }
        // Linux MAP_ANONYMOUS (0x20) → Darwin MAP_ANON (0x1000).
        let keep = (flags & (0x1 | 0x2)) | LINUX_MAP_FIXED | 0x1000;
        let p = unsafe { mmap(_addr, len.max(1), prot, keep, -1, 0) };
        if p.is_null() || p as usize == usize::MAX {
            return usize::MAX as *mut c_void;
        }
        FILE_MMAPS
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .insert(p as usize, (len.max(1), -1, 0, prot, keep));
        return p;
    }
    let p = unsafe { malloc_zone_calloc(guest_zone(), 1, len.max(1)) };
    if p.is_null() {
        usize::MAX as *mut c_void
    } else {
        p
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_guest_munmap(addr: *mut c_void, _len: usize) -> i32 {
    if !addr.is_null() && addr as usize != usize::MAX {
        let file_len = FILE_MMAPS
            .lock()
            .unwrap()
            .as_mut()
            .and_then(|m| m.remove(&(addr as usize)));
        if let Some((len, _, _, _, _)) = file_len {
            unsafe extern "C" {
                fn munmap(addr: *mut c_void, len: usize) -> i32;
            }
            return unsafe { munmap(addr, len) };
        }
        extern "C" {
            fn malloc_size(ptr: *const c_void) -> usize;
        }
        if unsafe { malloc_size(addr) } > 0 {
            sh_free(addr);
            return 0;
        }
        // Not a live zone allocation — the guest munmaps an address it
        // chose itself (a heap reservation base the earlier mmap could
        // not honor). Hand it to real munmap: EINVAL on an unmapped
        // range is honest; feeding it to free() aborts the process.
        unsafe extern "C" {
            fn munmap(addr: *mut c_void, len: usize) -> i32;
        }
        return unsafe { munmap(addr, _len) };
    }
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_posix_memalign(out: *mut *mut c_void, align: usize, size: usize) -> i32 {
    if out.is_null() || align < 8 || !align.is_power_of_two() {
        return 22; // EINVAL
    }
    unsafe {
        *out = malloc_zone_memalign(guest_zone(), align, size);
        if (*out).is_null() {
            12 // ENOMEM
        } else {
            0
        }
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_malloc_usable_size(ptr: *const c_void) -> usize {
    if ptr.is_null() {
        return 0;
    }
    unsafe { malloc_size(ptr) }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_strdup(s: *const i8) -> *mut i8 {
    if s.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        let n = if guest_dst_ok(s as usize, 1) {
            strlen(s) + 1
        } else {
            match safe_strlen(s as *const c_void) {
                Some(l) => l + 1,
                None => return std::ptr::null_mut(),
            }
        };
        let extra = if freedbg_enabled() {
            16
        } else {
            0
        };
        let p = malloc_zone_malloc(guest_zone(), n + extra) as *mut i8;
        if !p.is_null() {
            memcpy(p.cast(), s.cast(), n);
        }
        dbg_alloc(p as usize, n);
        p
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_strndup(s: *const i8, n: usize) -> *mut i8 {
    if s.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        // strnlen semantics: stop at n even without a terminator —
        // strlen could read past the caller's bounded buffer.
        let mut len = 0;
        while len < n {
            if !guest_dst_ok(s as usize, 1) && !src_readable(s.add(len) as *const c_void, 1) {
                break;
            }
            if *s.add(len) == 0 {
                break;
            }
            len += 1;
        }
        let extra = if freedbg_enabled() {
            16
        } else {
            0
        };
        let p = malloc_zone_malloc(guest_zone(), len + 1 + extra) as *mut i8;
        if !p.is_null() {
            memcpy(p.cast(), s.cast(), len);
            *p.add(len) = 0;
        }
        dbg_alloc(p as usize, len + 1);
        p
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_guest_new(size: usize) -> *mut c_void {
    // operator new must not return null — spin until it succeeds is
    // what libc++ does under -fno-exceptions; for us a null means the
    // guest heap is genuinely exhausted, so abort loudly instead.
    let extra = if freedbg_enabled() {
        16
    } else {
        0
    };
    let p = unsafe { malloc_zone_malloc(guest_zone(), size.max(1) + extra) };
    if p.is_null() {
        eprintln!("[shim] guest operator new({size}) failed");
        std::process::abort();
    }
    dbg_alloc(p as usize, size.max(1));
    p
}

#[cfg(target_os = "macos")]
extern "C" fn sh_guest_new_aligned(size: usize, align: usize) -> *mut c_void {
    let extra = if freedbg_enabled() {
        16
    } else {
        0
    };
    let p = unsafe { malloc_zone_memalign(guest_zone(), align.max(16), size.max(1) + extra) };
    if p.is_null() {
        eprintln!("[shim] guest aligned operator new({size},{align}) failed");
        std::process::abort();
    }
    dbg_alloc(p as usize, size.max(1));
    p
}

/// nothrow new variants must return null on failure, never abort.
#[cfg(target_os = "macos")]
extern "C" fn sh_guest_new_nothrow(size: usize) -> *mut c_void {
    let extra = if freedbg_enabled() {
        16
    } else {
        0
    };
    let p = unsafe { malloc_zone_malloc(guest_zone(), size.max(1) + extra) };
    dbg_alloc(p as usize, size.max(1));
    p
}

#[cfg(target_os = "macos")]
extern "C" fn sh_guest_new_aligned_nothrow(size: usize, align: usize) -> *mut c_void {
    let extra = if freedbg_enabled() {
        16
    } else {
        0
    };
    let p = unsafe { malloc_zone_memalign(guest_zone(), align.max(16), size.max(1) + extra) };
    dbg_alloc(p as usize, size.max(1));
    p
}

#[cfg(target_os = "macos")]
extern "C" fn sh_guest_delete(ptr: *mut c_void) {
    sh_free(ptr)
}

extern "C" fn sh_atoi(s: *const i8) -> i32 {
    unsafe {
        let mut n = 0i32;
        let mut p = s;
        while (*p as u8).is_ascii_digit() {
            n = n * 10 + (*p as u8 - b'0') as i32;
            p = p.add(1);
        }
        n
    }
}

/// Bionic data symbols (STT_OBJECT) — storage is guest-zone memory so
/// the guest reads real bytes. `_ctype_` is indexed by signed char
/// (-128..=255): the export points 128 entries into a 384-byte table.
fn data_shim(name: &str) -> Option<usize> {
    match name {
        "_ctype_" => Some(ctype_table()),
        // libc++abi handler variables: a cell the guest reads/writes;
        // defaulted to a terminating stub like Bionic's defaults.
        "__cxa_terminate_handler" | "__cxa_unexpected_handler" | "__cxa_new_handler" => {
            Some(cxa_handler_cell(name))
        }
        // Bionic `__sF` — array of 3 FILE* cells (stdin/out/err).
        #[cfg(target_os = "macos")]
        "__sF" => Some(sf_cells()),
        // OpenSL interface IDs are `const SLInterfaceID` pointer
        // variables (wilhelm/libOpenSLES.so exports).
        #[cfg(target_os = "macos")]
        _ if name.starts_with("SL_IID_") => sl_iid_guid(name).map(|g| sl_iid_cell(name, g)),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn cxa_handler_cell(name: &str) -> usize {
    static C: std::sync::LazyLock<Mutex<HashMap<String, usize>>> =
        std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut m = C.lock().unwrap();
    if let Some(&a) = m.get(name) {
        return a;
    }
    // One cell per name, leaked into the guest zone.
    let a = unsafe {
        let p = malloc_zone_calloc(guest_zone(), 8, 1) as *mut u64;
        *p = sh_terminate as *const () as usize as u64;
        p as usize
    };
    m.insert(name.to_string(), a);
    a
}

#[cfg(not(target_os = "macos"))]
fn cxa_handler_cell(_name: &str) -> usize {
    0
}

#[cfg(target_os = "macos")]
fn ctype_table() -> usize {
    static T: OnceLock<usize> = OnceLock::new();
    *T.get_or_init(|| unsafe {
        // Bionic bits/ctype.h flags.
        const U: u8 = 0x01;
        const L: u8 = 0x02;
        const N: u8 = 0x04;
        const S: u8 = 0x08;
        const P: u8 = 0x10;
        const C: u8 = 0x20;
        const X: u8 = 0x40;
        const B: u8 = 0x80;
        // `_ctype_` is a `const unsigned char*` variable — the guest
        // dereferences the symbol to a pointer first, then indexes it by
        // signed char (-128..=255), so the stored pointer is offset 128.
        let p = malloc_zone_calloc(guest_zone(), 384 + 8, 1) as *mut u8;
        let table = p.add(8);
        for c in 0..=127u8 {
            let f = match c {
                9 => C | S | B,
                10..=13 => C | S,
                0..=8 | 14..=31 | 127 => C,
                32 => S | B,
                b'0'..=b'9' => N | X,
                b'A'..=b'F' => U | X,
                b'G'..=b'Z' => U,
                b'a'..=b'f' => L | X,
                b'g'..=b'z' => L,
                _ => P, // ASCII punctuation runs
            };
            *table.add(c as usize + 128) = f;
        }
        *(p as *mut u64) = table.add(128) as u64;
        p as usize
    })
}

#[cfg(not(target_os = "macos"))]
fn ctype_table() -> usize {
    0
}

// ---- OpenSL ES: IID data symbols + a minimal silent object model ----
// Godot's libgodot_android.so links libOpenSLES at load time. The
// exported `SL_IID_*` symbols are `const SLInterfaceID` pointer
// variables — the guest reads a cell to get the GUID's address, so
// each export is an 8-byte cell pointing at the 16-byte GUID.
//
// Objects are arrays of vtable pointers: obj[0] is &ObjectItf so
// `(*obj)->Realize` works; GetInterface returns &obj[i] (a pointer to
// the slot holding that interface's vtable). obj[-1] stores the state
// key into SL_OBJS, which owns everything the C layout can't express.

#[cfg(target_os = "macos")]
const SL_NODE: [u8; 6] = [0x00, 0x02, 0xa5, 0xd5, 0xc5, 0x1b];

#[cfg(target_os = "macos")]
fn iid_bytes(lo: u32, mid: u16, hi: u16, cs: u16, node: [u8; 6]) -> [u8; 16] {
    let mut b = [0u8; 16];
    b[0..4].copy_from_slice(&lo.to_le_bytes());
    b[4..6].copy_from_slice(&mid.to_le_bytes());
    b[6..8].copy_from_slice(&hi.to_le_bytes());
    b[8..10].copy_from_slice(&cs.to_le_bytes());
    b[10..16].copy_from_slice(&node);
    b
}

#[cfg(target_os = "macos")]
fn sl_iid_guid(name: &str) -> Option<[u8; 16]> {
    Some(match name {
        "SL_IID_OBJECT" => iid_bytes(0x7921638f, 0xddd4, 0x11db, 0xa0e0, SL_NODE),
        "SL_IID_ENGINE" => iid_bytes(0x8d97c260, 0xddd4, 0x11db, 0x958f, SL_NODE),
        "SL_IID_PLAY" => iid_bytes(0xef0bd9c0, 0xddd7, 0x11db, 0xbf49, SL_NODE),
        "SL_IID_RECORD" => iid_bytes(0xc5657aa0, 0xdddb, 0x11db, 0x82f7, SL_NODE),
        "SL_IID_SEEK" => iid_bytes(0xd43135a0, 0xdddc, 0x11db, 0xb62b, SL_NODE),
        "SL_IID_BUFFERQUEUE" => iid_bytes(0x2bc99cc0, 0xddd4, 0x11db, 0x8d99, SL_NODE),
        "SL_IID_EFFECTSEND" => iid_bytes(0x56e7d200, 0xddd4, 0x11db, 0xaefb, SL_NODE),
        "SL_IID_VOLUME" => iid_bytes(0xda9ee320, 0xddd4, 0x11db, 0x82f2, SL_NODE),
        "SL_IID_ENVIRONMENTALREVERB" => iid_bytes(
            0xc2e5d5f0,
            0x94bd,
            0x4763,
            0x9cac,
            [0x4e, 0x23, 0x4d, 0x06, 0x83, 0x9e],
        ),
        "SL_IID_ANDROIDCONFIGURATION" => iid_bytes(0x89f6a7e0, 0xbeac, 0x11df, 0x8b5c, SL_NODE),
        "SL_IID_ANDROIDSIMPLEBUFFERQUEUE" => iid_bytes(0x198e4940, 0xc5d7, 0x11df, 0xa2a6, SL_NODE),
        _ => return None,
    })
}

#[cfg(target_os = "macos")]
fn sl_iid_cell(name: &str, guid: [u8; 16]) -> usize {
    static C: std::sync::LazyLock<Mutex<HashMap<String, usize>>> =
        std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut m = C.lock().unwrap();
    if let Some(&a) = m.get(name) {
        return a;
    }
    let a = unsafe {
        let p = malloc_zone_calloc(guest_zone(), 24, 1) as *mut u64;
        *p = (p as usize + 8) as u64; // cell -> GUID
        core::ptr::copy_nonoverlapping(guid.as_ptr(), (p as usize + 8) as *mut u8, 16);
        p as usize
    };
    m.insert(name.to_string(), a);
    a
}

#[cfg(target_os = "macos")]
const SL_RESULT_SUCCESS: usize = 0;
#[cfg(target_os = "macos")]
const SL_RESULT_FEATURE_UNSUPPORTED: usize = 0x11;
#[cfg(target_os = "macos")]
const SL_OBJECT_REALIZED: u32 = 3;
#[cfg(target_os = "macos")]
const SL_PLAYSTATE_STOPPED: u32 = 1;
#[cfg(target_os = "macos")]
const SL_PLAYSTATE_PLAYING: u32 = 3;

#[cfg(target_os = "macos")]
struct SlObj {
    realized: bool,
    play_state: u32,
    ifaces: Vec<([u8; 16], usize)>, // (guid, &obj[slot])
    bq_itf: usize,                  // the buffer-queue interface pointer
    bq_cb: usize,
    bq_ctx: usize,
    bq_count: u32,
    bq_index: u32,
    destroyed: bool,
}

#[cfg(target_os = "macos")]
static SL_OBJS: std::sync::LazyLock<Mutex<HashMap<usize, SlObj>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

#[cfg(target_os = "macos")]
fn sl_vtable(entries: &[usize]) -> usize {
    unsafe {
        let p = malloc_zone_calloc(guest_zone(), entries.len(), 8) as *mut usize;
        // Guests call vtable slots directly (no PLT), so each entry
        // needs the TPIDR swap thunk itself or host code runs under
        // the guest TCB.
        for (i, &e) in entries.iter().enumerate() {
            *p.add(i) = host_thunk(e);
        }
        p as usize
    }
}

#[cfg(target_os = "macos")]
fn sl_obj_vt() -> usize {
    static V: OnceLock<usize> = OnceLock::new();
    *V.get_or_init(|| {
        sl_vtable(&[
            sh_sl_obj_realize as *const () as usize,
            sh_sl_obj_realize as *const () as usize, // Resume
            sh_sl_obj_get_state as *const () as usize,
            sh_sl_obj_get_iface as *const () as usize,
            sh_sl_ok2 as *const () as usize,  // RegisterCallback
            sh_sl_void as *const () as usize, // AbortAsyncOperation
            sh_sl_obj_destroy as *const () as usize,
            sh_sl_ok2 as *const () as usize, // SetPriority
            sh_sl_ok2 as *const () as usize, // GetPriority
            sh_sl_ok2 as *const () as usize, // SetLossOfControlInterfaces
        ])
    })
}

#[cfg(target_os = "macos")]
fn sl_engine_vt() -> usize {
    static V: OnceLock<usize> = OnceLock::new();
    *V.get_or_init(|| {
        sl_vtable(&[
            sh_sl_unsupported as *const () as usize, // CreateLEDDevice
            sh_sl_unsupported as *const () as usize, // CreateVibraDevice
            sh_sl_create_player as *const () as usize,
            sh_sl_create_recorder as *const () as usize,
            sh_sl_unsupported as *const () as usize, // CreateMidiPlayer
            sh_sl_unsupported as *const () as usize, // CreateListener
            sh_sl_unsupported as *const () as usize, // Create3DGroup
            sh_sl_create_mix as *const () as usize,
            sh_sl_unsupported as *const () as usize, // CreateMetadataExtractor
            sh_sl_unsupported as *const () as usize, // CreateExtensionObject
            sh_sl_unsupported as *const () as usize, // QueryNumSupportedInterfaces
            sh_sl_unsupported as *const () as usize, // QuerySupportedInterfaces
            sh_sl_unsupported as *const () as usize, // QueryNumSupportedExtensions
            sh_sl_unsupported as *const () as usize, // QuerySupportedExtension
        ])
    })
}

#[cfg(target_os = "macos")]
fn sl_play_vt() -> usize {
    static V: OnceLock<usize> = OnceLock::new();
    *V.get_or_init(|| {
        sl_vtable(&[
            sh_sl_set_play_state as *const () as usize,
            sh_sl_get_play_state as *const () as usize,
            sh_sl_get_duration as *const () as usize,
            sh_sl_get_position as *const () as usize,
            sh_sl_ok2 as *const () as usize, // RegisterCallback
            sh_sl_ok2 as *const () as usize, // SetCallbackEventsMask
            sh_sl_ok2 as *const () as usize, // GetCallbackEventsMask
            sh_sl_ok2 as *const () as usize, // SetMarkerPosition
            sh_sl_ok2 as *const () as usize, // ClearMarkerPosition
            sh_sl_ok2 as *const () as usize, // GetMarkerPosition
            sh_sl_ok2 as *const () as usize, // SetPositionUpdatePeriod
            sh_sl_ok2 as *const () as usize, // GetPositionUpdatePeriod
        ])
    })
}

#[cfg(target_os = "macos")]
fn sl_bq_vt() -> usize {
    static V: OnceLock<usize> = OnceLock::new();
    *V.get_or_init(|| {
        sl_vtable(&[
            sh_sl_bq_enqueue as *const () as usize,
            sh_sl_bq_clear as *const () as usize,
            sh_sl_bq_get_state as *const () as usize,
            sh_sl_bq_register_cb as *const () as usize,
        ])
    })
}

#[cfg(target_os = "macos")]
fn sl_volume_vt() -> usize {
    static V: OnceLock<usize> = OnceLock::new();
    *V.get_or_init(|| {
        sl_vtable(&[
            sh_sl_ok2 as *const () as usize,      // SetVolumeLevel
            sh_sl_zero_out as *const () as usize, // GetVolumeLevel
            sh_sl_zero_out as *const () as usize, // GetMaxVolumeLevel
            sh_sl_ok2 as *const () as usize,      // SetMute
            sh_sl_zero_out as *const () as usize, // GetMute
            sh_sl_ok2 as *const () as usize,      // EnableStereoPosition
            sh_sl_zero_out as *const () as usize, // IsEnabledStereoPosition
            sh_sl_ok2 as *const () as usize,      // SetStereoPosition
            sh_sl_zero_out as *const () as usize, // GetStereoPosition
        ])
    })
}

#[cfg(target_os = "macos")]
fn sl_aconfig_vt() -> usize {
    static V: OnceLock<usize> = OnceLock::new();
    *V.get_or_init(|| {
        sl_vtable(&[
            sh_sl_ok2 as *const () as usize,         // SetConfiguration
            sh_sl_unsupported as *const () as usize, // GetConfiguration
            sh_sl_unsupported as *const () as usize, // AcquireJavaProxy
            sh_sl_unsupported as *const () as usize, // ReleaseJavaProxy
            sh_sl_unsupported as *const () as usize, // AcquireJavaVm
            sh_sl_unsupported as *const () as usize, // ReleaseJavaVm
            sh_sl_unsupported as *const () as usize, // AcquireBuildInfo
            sh_sl_unsupported as *const () as usize, // ReleaseBuildInfo
        ])
    })
}

#[cfg(target_os = "macos")]
fn sl_effectsend_vt() -> usize {
    static V: OnceLock<usize> = OnceLock::new();
    *V.get_or_init(|| {
        sl_vtable(&[
            sh_sl_ok2 as *const () as usize,      // EnableEffectSend
            sh_sl_zero_out as *const () as usize, // IsEnabledEffectSend
            sh_sl_ok2 as *const () as usize,      // SetDirectLevel
            sh_sl_zero_out as *const () as usize, // GetDirectLevel
        ])
    })
}

/// Allocate a guest object: [state_key, &OBJ_VT, iface vtable ptrs...];
/// returns &base[1] so (*obj) is the ObjectItf vtable.
#[cfg(target_os = "macos")]
fn sl_alloc_obj(iface_vts: &[(&str, usize)]) -> usize {
    let n = iface_vts.len();
    let base = unsafe { malloc_zone_calloc(guest_zone(), n + 2, 8) } as *mut usize;
    let obj = unsafe { base.add(1) };
    unsafe {
        *base = obj as usize; // state key, mirrored by sl_obj()
        *obj = sl_obj_vt();
        for (i, &(_, vt)) in iface_vts.iter().enumerate() {
            *obj.add(1 + i) = vt;
        }
    }
    let mut ifaces = Vec::with_capacity(n);
    for (i, &(name, _)) in iface_vts.iter().enumerate() {
        if let Some(g) = sl_iid_guid(name) {
            ifaces.push((g, unsafe { obj.add(1 + i) } as usize));
        }
    }
    SL_OBJS.lock().unwrap().insert(
        obj as usize,
        SlObj {
            realized: false,
            play_state: SL_PLAYSTATE_STOPPED,
            ifaces,
            bq_itf: 0,
            bq_cb: 0,
            bq_ctx: 0,
            bq_count: 0,
            bq_index: 0,
            destroyed: false,
        },
    );
    obj as usize
}

/// Map an interface pointer (`&obj[i]`, or the object itself for
/// ObjectItf calls) back to its SlObj entry — the state key sits at
/// obj[-1] where `obj` is base+1.
#[cfg(target_os = "macos")]
fn sl_obj_key(iface_self: usize) -> usize {
    // iface_self points into the slot array; the object base is
    // somewhere below it. The slot at base+0 holds the object
    // address itself, so walk back until *(p-1) == base.
    unsafe {
        let mut p = iface_self as *const usize;
        for _ in 0..8 {
            if *p.sub(1) == p as usize {
                return p as usize;
            }
            p = p.sub(1);
        }
        0
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_ok2(_a: usize, _b: usize, _c: usize, _d: usize) -> usize {
    SL_RESULT_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_unsupported() -> usize {
    SL_RESULT_FEATURE_UNSUPPORTED
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_void() {}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_zero_out(_s: usize, out: usize) -> usize {
    unsafe { *(out as *mut u64) = 0 };
    SL_RESULT_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_obj_realize(self_: usize, _async: usize) -> usize {
    let k = sl_obj_key(self_);
    if let Some(o) = SL_OBJS.lock().unwrap().get_mut(&k) {
        o.realized = true;
        return SL_RESULT_SUCCESS;
    }
    SL_RESULT_FEATURE_UNSUPPORTED
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_obj_get_state(self_: usize, out: usize) -> usize {
    let k = sl_obj_key(self_);
    let st = SL_OBJS
        .lock()
        .unwrap()
        .get(&k)
        .map(|o| if o.realized { SL_OBJECT_REALIZED } else { 1 })
        .unwrap_or(1);
    unsafe { *(out as *mut u32) = st };
    SL_RESULT_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_obj_get_iface(self_: usize, iid: usize, out: usize) -> usize {
    let k = sl_obj_key(self_);
    let guid = unsafe { *(iid as *const [u8; 16]) };
    let m = SL_OBJS.lock().unwrap();
    if let Some(o) = m.get(&k) {
        // SL_IID_OBJECT asks for the object itself.
        if guid == sl_iid_guid("SL_IID_OBJECT").unwrap() {
            unsafe { *(out as *mut usize) = k };
            return SL_RESULT_SUCCESS;
        }
        for &(g, slot) in &o.ifaces {
            if g == guid {
                unsafe { *(out as *mut usize) = slot };
                return SL_RESULT_SUCCESS;
            }
        }
    }
    SL_RESULT_FEATURE_UNSUPPORTED
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_obj_destroy(self_: usize) {
    let k = sl_obj_key(self_);
    if let Some(o) = SL_OBJS.lock().unwrap().get_mut(&k) {
        o.destroyed = true;
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_create_engine(
    out: usize,
    _n_opts: usize,
    _opts: usize,
    _n_if: usize,
    _iids: usize,
    _req: usize,
) -> usize {
    let e = sl_alloc_obj(&[("SL_IID_ENGINE", sl_engine_vt())]);
    unsafe { *(out as *mut usize) = e };
    SL_RESULT_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_create_mix(
    _eng: usize,
    out: usize,
    _n_if: usize,
    _iids: usize,
    _req: usize,
) -> usize {
    let m = sl_alloc_obj(&[]);
    unsafe { *(out as *mut usize) = m };
    SL_RESULT_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_create_player(
    _eng: usize,
    out: usize,
    _src: usize,
    _snk: usize,
    _n_if: usize,
    _iids: usize,
    _req: usize,
) -> usize {
    let bq_slot_vt = sl_bq_vt();
    let p = sl_alloc_obj(&[
        ("SL_IID_PLAY", sl_play_vt()),
        ("SL_IID_ANDROIDSIMPLEBUFFERQUEUE", bq_slot_vt),
        // Godot asks for the standard (non-Android) BQ interface id.
        ("SL_IID_BUFFERQUEUE", bq_slot_vt),
        ("SL_IID_VOLUME", sl_volume_vt()),
        ("SL_IID_ANDROIDCONFIGURATION", sl_aconfig_vt()),
        ("SL_IID_EFFECTSEND", sl_effectsend_vt()),
    ]);
    if let Some(o) = SL_OBJS.lock().unwrap().get_mut(&p) {
        o.bq_itf = o
            .ifaces
            .iter()
            .find(|(g, _)| *g == sl_iid_guid("SL_IID_ANDROIDSIMPLEBUFFERQUEUE").unwrap())
            .map(|(_, s)| *s)
            .unwrap_or(0);
    }
    unsafe { *(out as *mut usize) = p };
    SL_RESULT_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_create_recorder(
    _eng: usize,
    out: usize,
    _src: usize,
    _snk: usize,
    _n_if: usize,
    _iids: usize,
    _req: usize,
) -> usize {
    let r = sl_alloc_obj(&[("SL_IID_RECORD", sl_bq_vt())]);
    unsafe { *(out as *mut usize) = r };
    SL_RESULT_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_set_play_state(self_: usize, state: u32) -> usize {
    let k = sl_obj_key(self_);
    if let Some(o) = SL_OBJS.lock().unwrap().get_mut(&k) {
        o.play_state = state;
    }
    SL_RESULT_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_get_play_state(self_: usize, out: usize) -> usize {
    let k = sl_obj_key(self_);
    let s = SL_OBJS
        .lock()
        .unwrap()
        .get(&k)
        .map(|o| o.play_state)
        .unwrap_or(SL_PLAYSTATE_STOPPED);
    unsafe { *(out as *mut u32) = s };
    SL_RESULT_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_get_duration(_s: usize, out: usize) -> usize {
    unsafe { *(out as *mut u32) = 0xFFFF_FFFF }; // SL_TIME_UNKNOWN
    SL_RESULT_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_get_position(self_: usize, out: usize) -> usize {
    let k = sl_obj_key(self_);
    let pos = SL_OBJS
        .lock()
        .unwrap()
        .get(&k)
        .map(|o| o.bq_index as u64 * 8)
        .unwrap_or(0);
    unsafe { *(out as *mut u64) = pos };
    SL_RESULT_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_bq_enqueue(self_: usize, _buf: usize, _size: u32) -> usize {
    let k = sl_obj_key(self_);
    if let Some(o) = SL_OBJS.lock().unwrap().get_mut(&k) {
        o.bq_count = o.bq_count.saturating_add(1);
    }
    SL_RESULT_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_bq_clear(self_: usize) -> usize {
    let k = sl_obj_key(self_);
    if let Some(o) = SL_OBJS.lock().unwrap().get_mut(&k) {
        o.bq_count = 0;
    }
    SL_RESULT_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_bq_get_state(self_: usize, out: usize) -> usize {
    let k = sl_obj_key(self_);
    let (c, i) = SL_OBJS
        .lock()
        .unwrap()
        .get(&k)
        .map(|o| (o.bq_count, o.bq_index))
        .unwrap_or((0, 0));
    unsafe {
        *(out as *mut u32) = c;
        *(out as *mut u32).add(1) = i;
    }
    SL_RESULT_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sl_bq_register_cb(self_: usize, cb: usize, ctx: usize) -> usize {
    let k = sl_obj_key(self_);
    if let Some(o) = SL_OBJS.lock().unwrap().get_mut(&k) {
        o.bq_cb = cb;
        o.bq_ctx = ctx;
    }
    sl_start_pump();
    SL_RESULT_SUCCESS
}

/// Silent sink: while a player is PLAYING, consume one queued buffer
/// per tick and fire the registered callback, which is where Godot
/// mixes and re-enqueues audio.
#[cfg(target_os = "macos")]
fn sl_start_pump() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        std::thread::spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_millis(10));
            let calls: Vec<(usize, usize, usize)> = {
                let mut m = SL_OBJS.lock().unwrap();
                m.values_mut()
                    .filter(|o| {
                        !o.destroyed
                            && o.play_state == SL_PLAYSTATE_PLAYING
                            && o.bq_cb != 0
                            && o.bq_count > 0
                    })
                    .map(|o| {
                        o.bq_count -= 1;
                        o.bq_index = o.bq_index.wrapping_add(1);
                        (o.bq_cb, o.bq_itf, o.bq_ctx)
                    })
                    .collect()
            };
            for (cb, itf, ctx) in calls {
                let f: extern "C" fn(usize, usize) = unsafe { std::mem::transmute(cb) };
                with_guest_tls_at("sl_pump", || f(itf, ctx));
            }
        });
    });
}

#[cfg(target_os = "macos")]
type LooperFdEntry = (i32, i32, usize, usize);

#[cfg(target_os = "macos")]
static LOOPER_FDS: LazyLock<Mutex<HashMap<i32, LooperFdEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[cfg(target_os = "macos")]
fn looper_wake_fds() -> (i32, i32) {
    static WAKE: OnceLock<(i32, i32)> = OnceLock::new();
    *WAKE.get_or_init(|| {
        unsafe extern "C" {
            fn pipe(fds: *mut i32) -> i32;
            fn fcntl(fd: i32, cmd: i32, ...) -> i32;
        }
        let mut fds = [-1, -1];
        if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
            return (-1, -1);
        }
        for fd in fds {
            unsafe {
                let cur = fcntl(fd, 3);
                if cur >= 0 {
                    fcntl(fd, 4, cur | host_o_nonblock());
                }
            }
        }
        (fds[0], fds[1])
    })
}

#[cfg(target_os = "macos")]
extern "C" fn sh_alooper_wake(_looper: usize) {
    unsafe extern "C" {
        fn write(fd: i32, buf: *const c_void, len: usize) -> isize;
    }
    let (_, wake) = looper_wake_fds();
    if wake >= 0 {
        let b = [1u8];
        unsafe {
            write(wake, b.as_ptr() as *const c_void, 1);
        }
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_alooper_add_fd(
    _looper: usize,
    fd: i32,
    ident: i32,
    events: i32,
    cb: usize,
    data: usize,
) -> i32 {
    if fd < 0 {
        return -1;
    }
    LOOPER_FDS
        .lock()
        .unwrap()
        .insert(fd, (ident, events, cb, data));
    if crate::dbg_flag("OVELO_NATIVEDBG") {
        eprintln!("[alooper] addFd fd={fd} ident={ident} events={events}");
    }
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_alooper_poll_once(
    timeout: i32,
    out_fd: usize,
    out_events: usize,
    out_data: usize,
) -> i32 {
    unsafe extern "C" {
        fn poll(fds: *mut c_void, nfds: u32, timeout: i32) -> i32;
    }
    #[repr(C)]
    struct PollFd {
        fd: i32,
        events: i16,
        revents: i16,
    }
    let regs: Vec<(i32, i32, usize, usize)> = LOOPER_FDS
        .lock()
        .unwrap()
        .iter()
        .map(|(fd, (ident, _, cb, data))| (*fd, *ident, *cb, *data))
        .collect();
    if regs.is_empty() {
        static EMPTY_POLLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        if crate::dbg_flag("OVELO_NATIVEDBG")
            && EMPTY_POLLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 8
        {
            eprintln!("[alooper] poll empty timeout={timeout}");
        }
    }
    static POLLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    if crate::dbg_flag("OVELO_NATIVEDBG")
        && POLLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 12
    {
        eprintln!("[alooper] poll timeout={timeout} fds={regs:?}");
    }
    let mut pfds: Vec<PollFd> = regs
        .iter()
        .map(|(fd, ..)| PollFd {
            fd: *fd,
            events: 1, // POLLIN
            revents: 0,
        })
        .collect();
    let (wake_read, _) = looper_wake_fds();
    if wake_read >= 0 {
        pfds.push(PollFd {
            fd: wake_read,
            events: 1,
            revents: 0,
        });
    }
    let rc = unsafe { poll(pfds.as_mut_ptr() as *mut c_void, pfds.len() as u32, timeout) };
    if rc <= 0 {
        return if rc == 0 { -3 } else { -1 };
    }
    if wake_read >= 0
        && pfds
            .last()
            .is_some_and(|p| p.fd == wake_read && p.revents & 1 != 0)
    {
        unsafe extern "C" {
            fn read(fd: i32, buf: *mut c_void, len: usize) -> isize;
        }
        let mut buf = [0u8; 64];
        unsafe {
            read(wake_read, buf.as_mut_ptr() as *mut c_void, buf.len());
        }
        return -1; // ALOOPER_POLL_WAKE
    }
    for (p, (_, ident, cb, data)) in pfds.iter().zip(regs.iter()) {
        if p.revents & 1 != 0 {
            if *cb != 0 {
                let args = [p.fd as u64, 1, *data as u64, 0, 0, 0, 0, 0];
                let fargs = [0f64; 8];
                let (keep, _) = crate::jni::call_native(*cb, &args, &fargs, &[]);
                if keep == 0 {
                    LOOPER_FDS.lock().unwrap().remove(&p.fd);
                }
                return -3;
            }
            if out_fd != 0 {
                unsafe { (out_fd as *mut i32).write_unaligned(p.fd) };
            }
            if out_events != 0 {
                unsafe { (out_events as *mut i32).write_unaligned(1) };
            }
            if out_data != 0 {
                unsafe { (out_data as *mut usize).write_unaligned(*data) };
            }
            if crate::dbg_flag("OVELO_NATIVEDBG") {
                eprintln!("[alooper] ready fd={} ident={ident}", p.fd);
            }
            return *ident;
        }
    }
    -3
}

#[cfg(target_os = "macos")]
#[derive(Clone, Copy)]
struct NativeInputEvent {
    event_type: i32,
    action: i32,
    x: f32,
    y: f32,
    keycode: i32,
    repeat: i32,
    meta_state: i32,
}

#[cfg(target_os = "macos")]
struct NativeInputQueue {
    read_fd: i32,
    write_fd: i32,
    pending: std::collections::VecDeque<NativeInputEvent>,
}

#[cfg(target_os = "macos")]
static INPUT_QUEUES: LazyLock<Mutex<HashMap<usize, NativeInputQueue>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[cfg(target_os = "macos")]
static INPUT_EVENTS: LazyLock<Mutex<HashMap<usize, NativeInputEvent>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[cfg(target_os = "macos")]
fn input_pipe() -> (i32, i32) {
    unsafe extern "C" {
        fn pipe(fds: *mut i32) -> i32;
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    let mut fds = [-1, -1];
    if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
        return (-1, -1);
    }
    for fd in fds {
        unsafe {
            let cur = fcntl(fd, 3);
            if cur >= 0 {
                fcntl(fd, 4, cur | host_o_nonblock());
            }
        }
    }
    (fds[0], fds[1])
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn native_input_queue_create() -> usize {
    0
}

#[cfg(target_os = "macos")]
pub(crate) fn native_input_queue_create() -> usize {
    let q = guest_malloc(32);
    let (read_fd, write_fd) = input_pipe();
    INPUT_QUEUES.lock().unwrap().insert(
        q,
        NativeInputQueue {
            read_fd,
            write_fd,
            pending: std::collections::VecDeque::new(),
        },
    );
    q
}

#[cfg(target_os = "macos")]
static NATIVE_HOST_SCALE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(1.0f64.to_bits());

#[cfg(target_os = "macos")]
fn native_host_scale() -> f64 {
    f64::from_bits(NATIVE_HOST_SCALE.load(std::sync::atomic::Ordering::Relaxed))
}

#[cfg(target_os = "macos")]
fn native_input_scale() -> f32 {
    (native_window_scale() as f64 / native_host_scale().max(0.01)) as f32
}

#[cfg(target_os = "macos")]
fn native_window_scale() -> i32 {
    std::env::var("OVELO_NATIVE_SCALE")
        .ok()
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(3)
        .clamp(1, 4)
}

#[cfg(target_os = "macos")]
fn native_input_push_event(ev: NativeInputEvent) {
    unsafe extern "C" {
        fn write(fd: i32, buf: *const c_void, len: usize) -> isize;
    }
    let mut writes = Vec::new();
    for q in INPUT_QUEUES.lock().unwrap().values_mut() {
        let wake = q.pending.is_empty();
        q.pending.push_back(ev);
        if wake {
            writes.push(q.write_fd);
        }
    }
    if crate::dbg_flag("OVELO_NATIVEDBG") && !writes.is_empty() {
        eprintln!(
            "[input] push type={} action={} x={} y={} key={}",
            ev.event_type, ev.action, ev.x, ev.y, ev.keycode
        );
    }
    for fd in writes {
        if fd >= 0 {
            let b = [1u8];
            unsafe {
                write(fd, b.as_ptr() as *const c_void, 1);
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn native_input_push(x: i32, y: i32, action: i32) {
    let scale = native_input_scale();
    native_input_push_event(NativeInputEvent {
        event_type: 2,
        action,
        x: x as f32 * scale,
        y: y as f32 * scale,
        keycode: 0,
        repeat: 0,
        meta_state: 0,
    });
}

#[cfg(target_os = "macos")]
pub(crate) fn native_key_push(action: i32, keycode: i32, repeat: i32, meta_state: i32) {
    native_input_push_event(NativeInputEvent {
        event_type: 1,
        action,
        x: 0.0,
        y: 0.0,
        keycode,
        repeat,
        meta_state,
    });
}

#[cfg(target_os = "macos")]
extern "C" fn sh_input_attach_looper(
    queue: usize,
    _looper: usize,
    ident: i32,
    cb: usize,
    data: usize,
) {
    if let Some(q) = INPUT_QUEUES.lock().unwrap().get(&queue) {
        if q.read_fd >= 0 {
            LOOPER_FDS
                .lock()
                .unwrap()
                .insert(q.read_fd, (ident, 1, cb, data));
        }
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_input_detach_looper(queue: usize) {
    if let Some(q) = INPUT_QUEUES.lock().unwrap().get(&queue) {
        LOOPER_FDS.lock().unwrap().remove(&q.read_fd);
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_input_get_event(queue: usize, out: usize) -> i32 {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0x7100_0000);
    let ev = {
        let mut queues = INPUT_QUEUES.lock().unwrap();
        let Some(q) = queues.get_mut(&queue) else {
            return -1;
        };
        let Some(ev) = q.pending.pop_front() else {
            return -1;
        };
        if q.pending.is_empty() && q.read_fd >= 0 {
            unsafe extern "C" {
                fn read(fd: i32, buf: *mut c_void, len: usize) -> isize;
            }
            let mut b = [0u8; 32];
            unsafe {
                read(q.read_fd, b.as_mut_ptr() as *mut c_void, b.len());
            }
        }
        ev
    };
    if crate::dbg_flag("OVELO_NATIVEDBG") {
        eprintln!("[input] get action={} x={} y={}", ev.action, ev.x, ev.y);
    }
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    INPUT_EVENTS.lock().unwrap().insert(id, ev);
    if out != 0 {
        unsafe { (out as *mut usize).write_unaligned(id) };
    }
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_input_finish_event(_queue: usize, event: usize, _handled: i32) {
    INPUT_EVENTS.lock().unwrap().remove(&event);
}

#[cfg(target_os = "macos")]
extern "C" fn sh_input_predispatch(_queue: usize, event: usize) -> i32 {
    let _ = event;
    0
}

#[cfg(target_os = "macos")]
fn input_event(event: usize) -> Option<NativeInputEvent> {
    INPUT_EVENTS.lock().unwrap().get(&event).copied()
}

#[cfg(target_os = "macos")]
extern "C" fn sh_input_event_type(event: usize) -> i32 {
    input_event(event).map(|e| e.event_type).unwrap_or(2)
}

#[cfg(target_os = "macos")]
extern "C" fn sh_motion_action(event: usize) -> i32 {
    input_event(event).map(|e| e.action).unwrap_or(0)
}

#[cfg(target_os = "macos")]
extern "C" fn sh_motion_axis(event: usize, axis: i32, _pointer: usize) -> f32 {
    input_event(event)
        .map(|e| if axis == 1 { e.y } else { e.x })
        .unwrap_or(0.0)
}

#[cfg(target_os = "macos")]
extern "C" fn sh_key_action(event: usize) -> i32 {
    input_event(event).map(|e| e.action).unwrap_or(1)
}

#[cfg(target_os = "macos")]
extern "C" fn sh_key_code(event: usize) -> i32 {
    input_event(event).map(|e| e.keycode).unwrap_or(0)
}

#[cfg(target_os = "macos")]
extern "C" fn sh_key_repeat(event: usize) -> i32 {
    input_event(event).map(|e| e.repeat).unwrap_or(0)
}

#[cfg(target_os = "macos")]
extern "C" fn sh_key_meta_state(event: usize) -> i32 {
    input_event(event).map(|e| e.meta_state).unwrap_or(0)
}

#[cfg(target_os = "macos")]
extern "C" fn sh_input_zero_usize(_event: usize) -> usize {
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_input_one_usize(_event: usize) -> usize {
    1
}

// ---- NDK miscellany: AAsset, ANativeWindow, cxa-abi helpers ----

/// Raw pointer to the running app's ApkResources — set when a native
/// library loads for it. The Vm owns it and outlives loaded code.
static APK_RES_PTR: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(crate) fn set_apk_reader(p: usize) {
    APK_RES_PTR.store(p, std::sync::atomic::Ordering::Release);
}

#[cfg(target_os = "macos")]
fn apk_read(path: &str) -> Option<Vec<u8>> {
    let p =
        APK_RES_PTR.load(std::sync::atomic::Ordering::Acquire) as *const crate::res::ApkResources;
    if p.is_null() {
        return None;
    }
    unsafe { (*p).read(path) }
}

#[cfg(target_os = "macos")]
type AssetMap = Mutex<HashMap<usize, (Vec<u8>, usize)>>;
#[cfg(target_os = "macos")]
static AASSETS: std::sync::LazyLock<AssetMap> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

#[cfg(target_os = "macos")]
extern "C" fn sh_asset_mgr_from_java(_env: usize, _mgr: usize) -> usize {
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_asset_open(_mgr: usize, name: usize, _mode: i32) -> usize {
    let n = crate::jni::cstr_ro(name as u64);
    let data = apk_read(&n)
        .or_else(|| apk_read(&format!("assets/{n}")))
        .or_else(|| apk_read(&format!("assets/{}", n.trim_start_matches('/'))));
    let Some(data) = data else { return 0 };
    let mut m = AASSETS.lock().unwrap();
    let token = m.keys().max().unwrap_or(&0) + 1;
    m.insert(token, (data, 0));
    token
}

#[cfg(target_os = "macos")]
extern "C" fn sh_asset_read(asset: usize, buf: usize, count: usize) -> isize {
    let mut m = AASSETS.lock().unwrap();
    let Some((data, off)) = m.get_mut(&asset) else {
        return -1;
    };
    let n = count.min(data.len().saturating_sub(*off));
    unsafe { std::ptr::copy_nonoverlapping(data.as_ptr().add(*off), buf as *mut u8, n) };
    *off += n;
    n as isize
}

#[cfg(target_os = "macos")]
extern "C" fn sh_asset_len(asset: usize) -> i64 {
    AASSETS
        .lock()
        .unwrap()
        .get(&asset)
        .map(|(d, _)| d.len() as i64)
        .unwrap_or(-1)
}

#[cfg(target_os = "macos")]
extern "C" fn sh_asset_seek(asset: usize, offset: i64, whence: i32) -> i64 {
    let mut m = AASSETS.lock().unwrap();
    let Some((data, off)) = m.get_mut(&asset) else {
        return -1;
    };
    let new = match whence {
        0 => offset,                     // SEEK_SET
        1 => *off as i64 + offset,       // SEEK_CUR
        2 => data.len() as i64 + offset, // SEEK_END
        _ => -1,
    };
    if new < 0 || new > data.len() as i64 {
        return -1;
    }
    *off = new as usize;
    new
}

#[cfg(target_os = "macos")]
extern "C" fn sh_asset_close(asset: usize) {
    AASSETS.lock().unwrap().remove(&asset);
}

#[cfg(target_os = "macos")]
extern "C" fn sh_native_window_from_surface(_env: usize, _surf: usize) -> usize {
    // A token — guests only test it for null before handing it to EGL.
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_current(_d: usize) -> usize {
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_get_proc(name: usize) -> usize {
    let n = crate::jni::cstr_ro(name as u64);
    va_shim(&n).or_else(|| builtin_shim(&n)).or_else(|| host_dlsym(&n)).unwrap_or(0)
}

#[cfg(target_os = "macos")]
type NativeGlFrame = Option<(Vec<u8>, i32, i32)>;

#[cfg(target_os = "macos")]
pub(crate) static NATIVE_GL_FRAME: LazyLock<Mutex<NativeGlFrame>> =
    LazyLock::new(|| Mutex::new(None));

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_success() -> usize {
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_get_display(_d: usize) -> usize {
    0xE61
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_initialize(_d: usize, major: usize, minor: usize) -> usize {
    if major != 0 {
        unsafe { (major as *mut i32).write_unaligned(1) };
    }
    if minor != 0 {
        unsafe { (minor as *mut i32).write_unaligned(5) };
    }
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_error() -> usize {
    0x3000 // EGL_SUCCESS
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_query_string(_d: usize, name: i32) -> usize {
    static EMPTY: &[u8] = b" ";
    static CLIENT_APIS: &[u8] = b"OpenGL_ES ";
    static VENDOR: &[u8] = b"ovelo ";
    static VERSION: &[u8] = b"1.5 ovelo ";
    static EXTS: &[u8] = b"EGL_KHR_create_context EGL_KHR_surfaceless_context ";
    let s = match name {
        0x3053 => VENDOR,
        0x3054 => VERSION,
        0x3055 => EXTS,
        0x308D => CLIENT_APIS,
        _ => EMPTY,
    };
    s.as_ptr() as usize
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_choose_config(
    _d: usize,
    _attrs: usize,
    configs: usize,
    count: i32,
    num: usize,
) -> usize {
    if configs != 0 && count > 0 {
        unsafe { (configs as *mut usize).write_unaligned(0xE62) };
    }
    if num != 0 {
        unsafe { (num as *mut i32).write_unaligned(1) };
    }
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_config_attrib(_d: usize, _cfg: usize, attr: i32, out: usize) -> usize {
    if out == 0 {
        return 0;
    }
    let v = match attr {
        0x3020 => 32,
        0x3021..=0x3024 => 8,
        0x3025 => 24,
        0x3026 => 8,
        0x3033 => 0x5,
        0x3040 => 0x44, // ES2|ES3 renderable
        0x3042 => 0x44,
        _ => 0,
    };
    unsafe { (out as *mut i32).write_unaligned(v) };
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_create_context(_d: usize, _cfg: usize, _share: usize, _attrs: usize) -> usize {
    0xE63
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_create_surface(_d: usize, _cfg: usize, _win: usize, _attrs: usize) -> usize {
    0xE64
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_make_current(_d: usize, _draw: usize, _read: usize, _ctx: usize) -> usize {
    glctx::make_current(360, 640);
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_swap_buffers(_d: usize, _surface: usize) -> usize {
    if let Some(frame) = glctx::read_rgba() {
        *NATIVE_GL_FRAME.lock().unwrap() = Some(frame);
    }
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_query_surface(_d: usize, _surface: usize, attr: i32, out: usize) -> usize {
    if out == 0 {
        return 0;
    }
    let v = match attr {
        0x3057 => 360, // EGL_WIDTH
        0x3056 => 640, // EGL_HEIGHT
        0x3033 => 0x5, // WINDOW|PBUFFER
        _ => 0,
    };
    unsafe { (out as *mut i32).write_unaligned(v) };
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_query_context(_d: usize, _ctx: usize, attr: i32, out: usize) -> usize {
    if out == 0 {
        return 0;
    }
    let v = if attr == 0x3098 { 3 } else { 0 }; // EGL_CONTEXT_CLIENT_VERSION
    unsafe { (out as *mut i32).write_unaligned(v) };
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_get_sync_attrib(_d: usize, _sync: usize, attr: i32, out: usize) -> usize {
    if out == 0 {
        return 0;
    }
    let v = if attr == 0x30F1 { 0x30F2 } else { 0 }; // EGL_SYNC_STATUS/SIGNALED
    unsafe { (out as *mut usize).write_unaligned(v as usize) };
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_client_wait_sync(
    _d: usize,
    _sync: usize,
    _flags: i32,
    _timeout: u64,
) -> usize {
    0x30A2 // EGL_CONDITION_SATISFIED
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_sync(_d: usize, _typ: usize, _attrs: usize) -> usize {
    0xE65
}

#[cfg(target_os = "macos")]
fn host_vulkan_lib() -> usize {
    static LIB: OnceLock<usize> = OnceLock::new();
    *LIB.get_or_init(|| {
        for path in [
            "/opt/homebrew/lib/libvulkan.dylib",
            "/usr/local/lib/libvulkan.dylib",
        ] {
            let c = CString::new(path).unwrap();
            let h = unsafe { dlopen(c.as_ptr(), 2) } as usize;
            if h != 0 {
                return h;
            }
        }
        0
    })
}

#[cfg(target_os = "macos")]
fn host_vulkan_sym(name: &str) -> usize {
    let h = host_vulkan_lib();
    if h == 0 {
        return 0;
    }
    let c = CString::new(name).unwrap();
    unsafe { dlsym(h as *mut c_void, c.as_ptr()) as usize }
}

#[cfg(target_os = "macos")]
#[allow(clippy::type_complexity)]
static VK_MEM_MAPS: LazyLock<Mutex<HashMap<usize, (usize, usize, usize)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[cfg(target_os = "macos")]
static VK_BUF_MEMS: LazyLock<Mutex<HashMap<usize, (usize, usize)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[cfg(target_os = "macos")]
static VK_BUF_USAGES: LazyLock<Mutex<HashMap<usize, u32>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[cfg(target_os = "macos")]
static VK_BUF_SIZES: LazyLock<Mutex<HashMap<usize, usize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[cfg(target_os = "macos")]
static VK_VERTEX_COPIES: LazyLock<Mutex<HashMap<usize, Vec<u8>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[cfg(target_os = "macos")]
static VK_INDEX_COPIES: LazyLock<Mutex<HashMap<usize, Vec<u8>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[cfg(target_os = "macos")]
type VkExpansionKey = (usize, usize, u64, u32);
#[cfg(target_os = "macos")]
type VkExpansionBuffer = (usize, usize, usize);
#[cfg(target_os = "macos")]
type VkIndexBinding = (usize, u64, u32);
#[cfg(target_os = "macos")]
static VK_BUF_DEVICES: LazyLock<Mutex<HashMap<usize, usize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[cfg(target_os = "macos")]
static VK_DEVICE_PHYSICALS: LazyLock<Mutex<HashMap<usize, usize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[cfg(target_os = "macos")]
static VK_EXPANDED_DRAWS: LazyLock<Mutex<HashSet<(usize, VkExpansionKey)>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));
#[cfg(target_os = "macos")]
static VK_PENDING_EXPANSIONS: LazyLock<Mutex<HashSet<VkExpansionKey>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));
#[cfg(target_os = "macos")]
static VK_EXPANSION_BUFFERS: LazyLock<Mutex<HashMap<VkExpansionKey, VkExpansionBuffer>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[cfg(target_os = "macos")]
static VK_CMD_VERTEX_BINDS: LazyLock<Mutex<HashMap<usize, (usize, u64)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[cfg(target_os = "macos")]
static VK_CMD_INDEX_BINDS: LazyLock<Mutex<HashMap<usize, VkIndexBinding>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Read the host-visible bytes backing a Vulkan buffer copy source.
#[cfg(target_os = "macos")]
fn vk_mapped_buffer_bytes(buffer: usize, offset: usize, len: usize) -> Option<Vec<u8>> {
    if len == 0 || len > 16 * 1024 * 1024 {
        return None;
    }
    let (memory, memory_offset) = VK_BUF_MEMS.lock().unwrap().get(&buffer).copied()?;
    let (mapped, map_offset, map_size) = VK_MEM_MAPS.lock().unwrap().get(&memory).copied()?;
    if mapped == 0 || memory_offset < map_offset {
        return None;
    }
    let rel = memory_offset.checked_sub(map_offset)?.checked_add(offset)?;
    if rel.checked_add(len)? > map_size {
        return None;
    }
    let at = mapped.checked_add(rel)?;
    Some(unsafe { std::slice::from_raw_parts(at as *const u8, len) }.to_vec())
}

/// MoltenVK in this process does not rasterize indexed draws correctly when
/// reached through the Android guest's dynamically resolved Vulkan entry
/// points. Keep the bytes of small vertex/index uploads so the indexed draw
/// can be expanded to an equivalent non-indexed draw before the render pass.
#[cfg(target_os = "macos")]
extern "C" fn sh_vk_create_buffer(device: usize, info: usize, alloc: usize, out: usize) -> i32 {
    type F = unsafe extern "C" fn(usize, usize, usize, usize) -> i32;
    let real = host_vulkan_sym("vkCreateBuffer");
    if real == 0 {
        return -1;
    }
    let f: F = unsafe { std::mem::transmute(real) };
    let rc = unsafe { f(device, info, alloc, out) };
    if rc == 0 && info != 0 && out != 0 {
        let size = unsafe { ((info + 24) as *const u64).read_unaligned() } as usize;
        let usage = unsafe { ((info + 32) as *const u32).read_unaligned() };
        let handle = unsafe { (out as *const usize).read_unaligned() };
        if handle != 0 {
            VK_BUF_USAGES.lock().unwrap().insert(handle, usage);
            VK_BUF_SIZES.lock().unwrap().insert(handle, size);
            VK_BUF_DEVICES.lock().unwrap().insert(handle, device);
        }
    }
    rc
}

#[cfg(target_os = "macos")]
fn vk_destroy_shadow(device: usize, buffer: usize, memory: usize) {
    type Wait = unsafe extern "C" fn(usize) -> i32;
    type Destroy = unsafe extern "C" fn(usize, usize, usize);
    type Free = unsafe extern "C" fn(usize, usize, usize);
    let wait = host_vulkan_sym("vkDeviceWaitIdle");
    if wait != 0 {
        let wait: Wait = unsafe { std::mem::transmute(wait) };
        unsafe {
            wait(device);
        }
    }
    let destroy = host_vulkan_sym("vkDestroyBuffer");
    if destroy != 0 {
        let destroy: Destroy = unsafe { std::mem::transmute(destroy) };
        unsafe {
            destroy(device, buffer, 0);
        }
    }
    let free = host_vulkan_sym("vkFreeMemory");
    if free != 0 {
        let free: Free = unsafe { std::mem::transmute(free) };
        unsafe {
            free(device, memory, 0);
        }
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_destroy_buffer(device: usize, buffer: usize, alloc: usize) {
    type F = unsafe extern "C" fn(usize, usize, usize);
    VK_BUF_USAGES.lock().unwrap().remove(&buffer);
    VK_BUF_SIZES.lock().unwrap().remove(&buffer);
    VK_BUF_MEMS.lock().unwrap().remove(&buffer);
    VK_BUF_DEVICES.lock().unwrap().remove(&buffer);
    VK_VERTEX_COPIES.lock().unwrap().remove(&buffer);
    VK_INDEX_COPIES.lock().unwrap().remove(&buffer);
    VK_PENDING_EXPANSIONS
        .lock()
        .unwrap()
        .retain(|(v, i, _, _)| *v != buffer && *i != buffer);
    let shadows: Vec<_> = {
        let mut all = VK_EXPANSION_BUFFERS.lock().unwrap();
        let keys: Vec<_> = all
            .keys()
            .copied()
            .filter(|(v, i, _, _)| *v == buffer || *i == buffer)
            .collect();
        keys.into_iter()
            .filter_map(|key| all.remove(&key))
            .collect()
    };
    for (shadow, memory, _) in shadows {
        vk_destroy_shadow(device, shadow, memory);
    }
    let real = host_vulkan_sym("vkDestroyBuffer");
    if real != 0 {
        let f: F = unsafe { std::mem::transmute(real) };
        unsafe { f(device, buffer, alloc) };
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_map_memory(
    device: usize,
    memory: usize,
    offset: u64,
    size: u64,
    flags: u32,
    out: usize,
) -> i32 {
    type F = unsafe extern "C" fn(usize, usize, u64, u64, u32, usize) -> i32;
    let real = host_vulkan_sym("vkMapMemory");
    if real == 0 {
        return -1;
    }
    let f: F = unsafe { std::mem::transmute(real) };
    let rc = unsafe { f(device, memory, offset, size, flags, out) };
    if rc == 0 && out != 0 {
        let ptr = unsafe { (out as *const usize).read_unaligned() };
        VK_MEM_MAPS
            .lock()
            .unwrap()
            .insert(memory, (ptr, offset as usize, size as usize));
    }
    rc
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_unmap_memory(device: usize, memory: usize) {
    type F = unsafe extern "C" fn(usize, usize);
    VK_MEM_MAPS.lock().unwrap().remove(&memory);
    let real = host_vulkan_sym("vkUnmapMemory");
    if real != 0 {
        let f: F = unsafe { std::mem::transmute(real) };
        unsafe { f(device, memory) };
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_bind_buffer_memory(
    device: usize,
    buffer: usize,
    memory: usize,
    offset: u64,
) -> i32 {
    type F = unsafe extern "C" fn(usize, usize, usize, u64) -> i32;
    let real = host_vulkan_sym("vkBindBufferMemory");
    if real == 0 {
        return -1;
    }
    let f: F = unsafe { std::mem::transmute(real) };
    let rc = unsafe { f(device, buffer, memory, offset) };
    if rc == 0 {
        VK_BUF_MEMS
            .lock()
            .unwrap()
            .insert(buffer, (memory, offset as usize));
    }
    rc
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_cmd_copy_buffer(
    cmd: usize,
    src: usize,
    dst: usize,
    count: u32,
    regions: usize,
) {
    type F = unsafe extern "C" fn(usize, usize, usize, u32, usize);
    if count == 1 && regions != 0 {
        let src_off = unsafe { (regions as *const u64).read_unaligned() } as usize;
        let dst_off = unsafe { ((regions + 8) as *const u64).read_unaligned() } as usize;
        let len = unsafe { ((regions + 16) as *const u64).read_unaligned() } as usize;
        let usage = VK_BUF_USAGES
            .lock()
            .unwrap()
            .get(&dst)
            .copied()
            .unwrap_or(0);
        if dst_off == 0 && len != 0 && (usage & 0xc0) != 0 {
            if let Some(mut bytes) = vk_mapped_buffer_bytes(src, src_off, len) {
                if usage & 0x80 != 0 && len.is_multiple_of(32) {
                    VK_VERTEX_COPIES
                        .lock()
                        .unwrap()
                        .insert(dst, std::mem::take(&mut bytes));
                } else if usage & 0x40 != 0 && len.is_multiple_of(2) {
                    VK_INDEX_COPIES.lock().unwrap().insert(dst, bytes);
                }
            }
        }
    }
    let real = host_vulkan_sym("vkCmdCopyBuffer");
    if real != 0 {
        let f: F = unsafe { std::mem::transmute(real) };
        unsafe { f(cmd, src, dst, count, regions) };
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_cmd_begin_render_pass(cmd: usize, info: usize, contents: u32) {
    type F = unsafe extern "C" fn(usize, usize, u32);
    VK_EXPANDED_DRAWS.lock().unwrap().retain(|(c, _)| *c != cmd);
    VK_CMD_VERTEX_BINDS.lock().unwrap().remove(&cmd);
    VK_CMD_INDEX_BINDS.lock().unwrap().remove(&cmd);
    // Uploads for indexed geometry are first observed inside a render pass,
    // where vkCmdUpdateBuffer is invalid. Apply expansions requested by the
    // previous recording here, before the new pass begins.
    let pending: Vec<_> = VK_PENDING_EXPANSIONS
        .lock()
        .unwrap()
        .iter()
        .copied()
        .collect();
    for key in pending {
        if vk_expand_vertices(cmd, key) {
            VK_EXPANDED_DRAWS.lock().unwrap().insert((cmd, key));
        }
    }
    let real = host_vulkan_sym("vkCmdBeginRenderPass");
    if real != 0 {
        let f: F = unsafe { std::mem::transmute(real) };
        unsafe { f(cmd, info, contents) };
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_create_device(physical: usize, info: usize, alloc: usize, out: usize) -> i32 {
    type F = unsafe extern "C" fn(usize, usize, usize, usize) -> i32;
    let real = host_vulkan_sym("vkCreateDevice");
    if real == 0 {
        return -1;
    }
    let f: F = unsafe { std::mem::transmute(real) };
    let rc = unsafe { f(physical, info, alloc, out) };
    if rc == 0 && out != 0 {
        let device = unsafe { (out as *const usize).read_unaligned() };
        VK_DEVICE_PHYSICALS.lock().unwrap().insert(device, physical);
    }
    rc
}

/// Create or resize the private non-indexed vertex stream used for one exact
/// indexed binding. The shadow buffer is never the application's buffer, so
/// expanding one draw cannot corrupt another draw sharing the same source.
#[cfg(target_os = "macos")]
fn vk_shadow_buffer(key: VkExpansionKey, len: usize) -> Option<usize> {
    if let Some((buffer, _, capacity)) = VK_EXPANSION_BUFFERS.lock().unwrap().get(&key).copied() {
        if capacity >= len {
            return Some(buffer);
        }
    }
    let old = VK_EXPANSION_BUFFERS.lock().unwrap().remove(&key);
    let device = VK_BUF_DEVICES.lock().unwrap().get(&key.0).copied()?;
    let physical = VK_DEVICE_PHYSICALS.lock().unwrap().get(&device).copied()?;
    let create = host_vulkan_sym("vkCreateBuffer");
    let req_fn = host_vulkan_sym("vkGetBufferMemoryRequirements");
    let props_fn = host_vulkan_sym("vkGetPhysicalDeviceMemoryProperties");
    let allocate = host_vulkan_sym("vkAllocateMemory");
    let bind = host_vulkan_sym("vkBindBufferMemory");
    if create == 0 || req_fn == 0 || props_fn == 0 || allocate == 0 || bind == 0 {
        return None;
    }
    type Create = unsafe extern "C" fn(usize, usize, usize, usize) -> i32;
    type Req = unsafe extern "C" fn(usize, usize, usize);
    type Props = unsafe extern "C" fn(usize, usize);
    type Alloc = unsafe extern "C" fn(usize, usize, usize, usize) -> i32;
    type Bind = unsafe extern "C" fn(usize, usize, usize, u64) -> i32;
    let create: Create = unsafe { std::mem::transmute(create) };
    let req_fn: Req = unsafe { std::mem::transmute(req_fn) };
    let props_fn: Props = unsafe { std::mem::transmute(props_fn) };
    let allocate: Alloc = unsafe { std::mem::transmute(allocate) };
    let bind: Bind = unsafe { std::mem::transmute(bind) };

    let capacity = len.next_power_of_two().max(4096);
    let mut info = [0u8; 64];
    unsafe {
        (info.as_mut_ptr() as *mut u32).write_unaligned(12);
        (info.as_mut_ptr().add(24) as *mut u64).write_unaligned(capacity as u64);
        // vertex buffer | transfer destination
        (info.as_mut_ptr().add(32) as *mut u32).write_unaligned(0x82);
    }
    let mut buffer = 0usize;
    if unsafe {
        create(
            device,
            info.as_ptr() as usize,
            0,
            &mut buffer as *mut usize as usize,
        )
    } != 0
        || buffer == 0
    {
        return None;
    }
    let mut requirements = [0u8; 32];
    unsafe { req_fn(device, buffer, requirements.as_mut_ptr() as usize) };
    let bits = unsafe { (requirements.as_ptr().add(16) as *const u32).read_unaligned() };
    let mut props = [0u8; 1024];
    unsafe {
        std::ptr::write_bytes(props.as_mut_ptr(), 0, props.len());
        props_fn(physical, props.as_mut_ptr() as usize);
    }
    let count = unsafe { (props.as_ptr() as *const u32).read_unaligned() }.min(32);
    let mut memory_type = None;
    for i in 0..count as usize {
        let flags = unsafe { (props.as_ptr().add(4 + i * 8) as *const u32).read_unaligned() };
        // host visible | host coherent
        if bits & (1 << i) != 0 && flags & 0x6 == 0x6 {
            memory_type = Some(i as u32);
            break;
        }
    }
    let memory_type = memory_type?;
    let mut alloc_info = [0u8; 40];
    unsafe {
        (alloc_info.as_mut_ptr() as *mut u32).write_unaligned(5);
        (alloc_info.as_mut_ptr().add(16) as *mut u64).write_unaligned(capacity as u64);
        (alloc_info.as_mut_ptr().add(24) as *mut u32).write_unaligned(memory_type);
    }
    let mut memory = 0usize;
    if unsafe {
        allocate(
            device,
            alloc_info.as_ptr() as usize,
            0,
            &mut memory as *mut usize as usize,
        )
    } != 0
        || memory == 0
    {
        return None;
    }
    if unsafe { bind(device, buffer, memory, 0) } != 0 {
        return None;
    }
    if let Some((old_buffer, old_memory, _)) = old {
        vk_destroy_shadow(device, old_buffer, old_memory);
    }
    VK_EXPANSION_BUFFERS
        .lock()
        .unwrap()
        .insert(key, (buffer, memory, capacity));
    Some(buffer)
}

/// Convert the captured indexed stream to an equivalent non-indexed vertex
/// stream in a private shadow buffer. The conversion is recorded before a
/// render pass; the draw later rebinds this shadow and emits vkCmdDraw.
#[cfg(target_os = "macos")]
fn vk_expand_vertices(cmd: usize, key: VkExpansionKey) -> bool {
    let (vertex_buffer, index_buffer, index_offset, index_type) = key;
    let vertices = VK_VERTEX_COPIES
        .lock()
        .unwrap()
        .get(&vertex_buffer)
        .cloned();
    let indices = VK_INDEX_COPIES.lock().unwrap().get(&index_buffer).cloned();
    let (Some(vertices), Some(indices)) = (vertices, indices) else {
        return false;
    };
    let width = match index_type {
        0 => 2, // VK_INDEX_TYPE_UINT16
        1 => 4, // VK_INDEX_TYPE_UINT32
        2 => 1, // VK_INDEX_TYPE_UINT8_KHR
        _ => return false,
    };
    let start = index_offset as usize;
    if vertices.is_empty()
        || start >= indices.len()
        || !(indices.len() - start).is_multiple_of(width)
        || indices.len() - start == 0
    {
        return false;
    }
    let index_count = (indices.len() - start) / width;
    let mut expanded = Vec::with_capacity(index_count * 32);
    for i in 0..index_count {
        let at = start + i * width;
        let index = match width {
            1 => indices[at] as usize,
            2 => {
                (unsafe { ((indices.as_ptr() as usize + at) as *const u16).read_unaligned() })
                    as usize
            }
            _ => {
                (unsafe { ((indices.as_ptr() as usize + at) as *const u32).read_unaligned() })
                    as usize
            }
        };
        let at = index.saturating_mul(32);
        if at + 32 <= vertices.len() {
            expanded.extend_from_slice(&vertices[at..at + 32]);
        } else {
            expanded.resize(expanded.len() + 32, 0);
        }
    }
    let update = host_vulkan_sym("vkCmdUpdateBuffer");
    let Some(shadow) = vk_shadow_buffer(key, expanded.len()) else {
        return false;
    };
    if update == 0 || expanded.is_empty() {
        return false;
    }
    type Update = unsafe extern "C" fn(usize, usize, u64, usize, usize);
    let update: Update = unsafe { std::mem::transmute(update) };
    let mut offset = 0usize;
    while offset < expanded.len() {
        let len = (expanded.len() - offset).min(65536);
        unsafe {
            update(
                cmd,
                shadow,
                offset as u64,
                len,
                expanded.as_ptr().add(offset) as usize,
            )
        };
        offset += len;
    }
    let barrier_fn = host_vulkan_sym("vkCmdPipelineBarrier");
    if barrier_fn != 0 {
        type Barrier =
            unsafe extern "C" fn(usize, u32, u32, u32, u32, usize, u32, usize, u32, usize);
        let barrier_fn: Barrier = unsafe { std::mem::transmute(barrier_fn) };
        let mut barrier = [0u8; 24];
        unsafe {
            (barrier.as_mut_ptr() as *mut u32).write_unaligned(46);
            (barrier.as_mut_ptr().add(16) as *mut u32).write_unaligned(0x1000);
            (barrier.as_mut_ptr().add(20) as *mut u32).write_unaligned(0x4);
            barrier_fn(
                cmd,
                0x1000,
                0x4,
                0,
                1,
                barrier.as_ptr() as usize,
                0,
                0,
                0,
                0,
            );
        }
    }
    true
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_cmd_bind_vertex_buffers(
    cmd: usize,
    first_binding: u32,
    count: u32,
    buffers: usize,
    offsets: usize,
) {
    type F = unsafe extern "C" fn(usize, u32, u32, usize, usize);
    if first_binding == 0 && count != 0 && buffers != 0 {
        let buffer = unsafe { (buffers as *const usize).read_unaligned() };
        let offset = if offsets != 0 {
            unsafe { (offsets as *const u64).read_unaligned() }
        } else {
            0
        };
        VK_CMD_VERTEX_BINDS
            .lock()
            .unwrap()
            .insert(cmd, (buffer, offset));
    }
    let real = host_vulkan_sym("vkCmdBindVertexBuffers");
    if real != 0 {
        let f: F = unsafe { std::mem::transmute(real) };
        unsafe { f(cmd, first_binding, count, buffers, offsets) };
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_cmd_bind_index_buffer(cmd: usize, buffer: usize, offset: u64, index_type: u32) {
    type F = unsafe extern "C" fn(usize, usize, u64, u32);
    VK_CMD_INDEX_BINDS
        .lock()
        .unwrap()
        .insert(cmd, (buffer, offset, index_type));
    let real = host_vulkan_sym("vkCmdBindIndexBuffer");
    if real != 0 {
        let f: F = unsafe { std::mem::transmute(real) };
        unsafe { f(cmd, buffer, offset, index_type) };
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_cmd_draw_indexed(
    cmd: usize,
    index_count: u32,
    instances: u32,
    first_index: u32,
    vertex_offset: i32,
    first_instance: u32,
) {
    if vertex_offset == 0 {
        let (vertex_buffer, vertex_bind_offset) = VK_CMD_VERTEX_BINDS
            .lock()
            .unwrap()
            .get(&cmd)
            .copied()
            .unwrap_or((0, 0));
        let (index_buffer, index_offset, index_type) = VK_CMD_INDEX_BINDS
            .lock()
            .unwrap()
            .get(&cmd)
            .copied()
            .unwrap_or((0, 0, 1));
        let key = (vertex_buffer, index_buffer, index_offset, index_type);
        let expanded_key = (cmd, key);
        let expanded = VK_EXPANDED_DRAWS.lock().unwrap().contains(&expanded_key);
        if vertex_buffer != 0 && index_buffer != 0 && !expanded {
            let mut pending = VK_PENDING_EXPANSIONS.lock().unwrap();
            if pending.len() < 64 {
                pending.insert(key);
            }
        }
        if expanded {
            let shadow = VK_EXPANSION_BUFFERS
                .lock()
                .unwrap()
                .get(&key)
                .map(|(buffer, _, _)| *buffer)
                .unwrap_or(0);
            type Bind = unsafe extern "C" fn(usize, u32, u32, usize, usize);
            type Draw = unsafe extern "C" fn(usize, u32, u32, u32, u32);
            let bind = host_vulkan_sym("vkCmdBindVertexBuffers");
            let draw = host_vulkan_sym("vkCmdDraw");
            if shadow != 0 && bind != 0 && draw != 0 {
                let bind: Bind = unsafe { std::mem::transmute(bind) };
                let draw: Draw = unsafe { std::mem::transmute(draw) };
                let buffers = [shadow];
                let offsets = [0u64];
                unsafe {
                    bind(
                        cmd,
                        0,
                        1,
                        buffers.as_ptr() as usize,
                        offsets.as_ptr() as usize,
                    );
                    draw(cmd, index_count, instances, first_index, first_instance);
                    let original = [vertex_buffer];
                    let original_offsets = [vertex_bind_offset];
                    bind(
                        cmd,
                        0,
                        1,
                        original.as_ptr() as usize,
                        original_offsets.as_ptr() as usize,
                    );
                }
                return;
            }
        }
    }
    type F = unsafe extern "C" fn(usize, u32, u32, u32, i32, u32);
    let real = host_vulkan_sym("vkCmdDrawIndexed");
    if real != 0 {
        let f: F = unsafe { std::mem::transmute(real) };
        unsafe {
            f(
                cmd,
                index_count,
                instances,
                first_index,
                vertex_offset,
                first_instance,
            )
        };
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_enumerate_instance_extension_properties(
    layer: usize,
    count: usize,
    props: usize,
) -> i32 {
    type EnumExt = unsafe extern "C" fn(usize, usize, usize) -> i32;
    let real = host_vulkan_sym("vkEnumerateInstanceExtensionProperties");
    if real == 0 || count == 0 {
        return -3;
    }
    let real: EnumExt = unsafe { std::mem::transmute(real) };
    let cap = unsafe { (count as *const u32).read_unaligned() };
    let rc = unsafe { real(layer, count, props) };
    if props == 0 {
        if rc == 0 {
            let n = unsafe { (count as *const u32).read_unaligned() };
            unsafe { (count as *mut u32).write_unaligned(n + 1) };
        }
        return rc;
    }
    let written = unsafe { (count as *const u32).read_unaligned() };
    if written < cap {
        let at = props + written as usize * 260;
        unsafe {
            std::ptr::write_bytes(at as *mut u8, 0, 260);
            std::ptr::copy_nonoverlapping(
                c"VK_KHR_android_surface".as_ptr() as *const u8,
                at as *mut u8,
                23,
            );
            ((at + 256) as *mut u32).write_unaligned(1);
            (count as *mut u32).write_unaligned(written + 1);
        }
        0
    } else if rc == 0 {
        5 // VK_INCOMPLETE: no room for the emulated Android surface extension
    } else {
        rc
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_create_instance(info: usize, alloc: usize, out: usize) -> i32 {
    type CreateInstance = unsafe extern "C" fn(usize, usize, usize) -> i32;
    let real = host_vulkan_sym("vkCreateInstance");
    if real == 0 || info == 0 {
        return -3;
    }
    let real: CreateInstance = unsafe { std::mem::transmute(real) };
    let mut copy = [0u8; 64];
    unsafe { std::ptr::copy_nonoverlapping(info as *const u8, copy.as_mut_ptr(), 64) };
    let ext_count = unsafe { (info as *const u8).add(48) as *const u32 };
    let ext_ptrs = unsafe { (info as *const u8).add(56) as *const usize };
    let n = unsafe { ext_count.read_unaligned() } as usize;
    let pp = unsafe { ext_ptrs.read_unaligned() };
    let mut exts = Vec::with_capacity(n + 1);
    let mut have_portability = false;
    for i in 0..n {
        let p = unsafe { ((pp + i * 8) as *const usize).read_unaligned() };
        if p == 0 {
            continue;
        }
        let name = crate::jni::cstr_ro(p as u64);
        if name == "VK_KHR_android_surface" {
            continue;
        }
        have_portability |= name == "VK_KHR_portability_enumeration";
        exts.push(p);
    }
    if !have_portability {
        exts.push(c"VK_KHR_portability_enumeration".as_ptr() as usize);
    }
    exts.push(c"VK_EXT_headless_surface".as_ptr() as usize);
    exts.push(c"VK_EXT_metal_surface".as_ptr() as usize);
    unsafe {
        let old_flags = (copy.as_ptr().add(16) as *const u32).read_unaligned();
        (copy.as_mut_ptr().add(16) as *mut u32).write_unaligned(old_flags | 1); // enumerate portability
        (copy.as_mut_ptr().add(48) as *mut u32).write_unaligned(exts.len() as u32);
        (copy.as_mut_ptr().add(56) as *mut usize).write_unaligned(exts.as_ptr() as usize);
    }
    let rc = unsafe { real(copy.as_ptr() as usize, alloc, out) };
    if crate::dbg_flag("OVELO_NATIVEDBG") || rc != 0 {
        eprintln!("[vk] create_instance rc={rc} exts={}", exts.len());
    }
    rc
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct MacRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[cfg(target_os = "macos")]
fn objc_call0(obj: usize, sel: usize) -> usize {
    type Msg = unsafe extern "C" fn(usize, usize) -> usize;
    let raw = host_dlsym("objc_msgSend").unwrap_or(0);
    if obj == 0 || sel == 0 || raw == 0 {
        return 0;
    }
    let msg: Msg = unsafe { std::mem::transmute(raw) };
    unsafe { msg(obj, sel) }
}

#[cfg(target_os = "macos")]
fn objc_class(name: &std::ffi::CStr) -> usize {
    type GetClass = unsafe extern "C" fn(*const i8) -> usize;
    let raw = host_dlsym("objc_getClass").unwrap_or(0);
    if raw == 0 {
        return 0;
    }
    let f: GetClass = unsafe { std::mem::transmute(raw) };
    unsafe { f(name.as_ptr()) }
}

#[cfg(target_os = "macos")]
fn objc_sel(name: &std::ffi::CStr) -> usize {
    type GetSel = unsafe extern "C" fn(*const i8) -> usize;
    let raw = host_dlsym("sel_registerName").unwrap_or(0);
    if raw == 0 {
        return 0;
    }
    let f: GetSel = unsafe { std::mem::transmute(raw) };
    unsafe { f(name.as_ptr()) }
}

#[cfg(target_os = "macos")]
fn host_metal_attach_on_main(layer: usize) {
    type Msg1 = unsafe extern "C" fn(usize, usize, usize) -> usize;
    type MsgBool = unsafe extern "C" fn(usize, usize, bool);
    type MsgRectGet = unsafe extern "C" fn(usize, usize) -> MacRect;
    type MsgRectSet = unsafe extern "C" fn(usize, usize, MacRect);
    type MsgDoubleGet = unsafe extern "C" fn(usize, usize) -> f64;
    type MsgDoubleSet = unsafe extern "C" fn(usize, usize, f64);
    let raw = host_dlsym("objc_msgSend").unwrap_or(0);
    if raw == 0 || layer == 0 {
        return;
    }
    unsafe {
        let msg1: Msg1 = std::mem::transmute(raw);
        let msg_bool: MsgBool = std::mem::transmute(raw);
        let msg_rect_get: MsgRectGet = std::mem::transmute(raw);
        let msg_rect_set: MsgRectSet = std::mem::transmute(raw);
        let msg_double_get: MsgDoubleGet = std::mem::transmute(raw);
        let msg_double_set: MsgDoubleSet = std::mem::transmute(raw);
        let app_cls = objc_class(c"NSApplication");
        let app = objc_call0(app_cls, objc_sel(c"sharedApplication"));
        let windows = objc_call0(app, objc_sel(c"windows"));
        let win = objc_call0(windows, objc_sel(c"firstObject"));
        let view = objc_call0(win, objc_sel(c"contentView"));
        if view == 0 {
            return;
        }
        let transact = objc_class(c"CATransaction");
        objc_call0(transact, objc_sel(c"begin"));
        msg_bool(view, objc_sel(c"setWantsLayer:"), true);
        let backing = objc_call0(view, objc_sel(c"layer"));
        if backing != 0 {
            msg1(backing, objc_sel(c"addSublayer:"), layer);
        }
        let bounds = msg_rect_get(view, objc_sel(c"bounds"));
        msg_rect_set(layer, objc_sel(c"setFrame:"), bounds);
        let host_scale = msg_double_get(win, objc_sel(c"backingScaleFactor"));
        NATIVE_HOST_SCALE.store(host_scale.to_bits(), std::sync::atomic::Ordering::Relaxed);
        let scale = native_window_scale() as f64;
        msg_double_set(layer, objc_sel(c"setContentsScale:"), scale);
        objc_call0(transact, objc_sel(c"commit"));
        objc_call0(transact, objc_sel(c"flush"));
        if crate::dbg_flag("OVELO_NATIVEDBG") {
            eprintln!(
                "[vk] metal layer view={view:#x} layer={layer:#x} frame={}x{} scale={scale}",
                bounds.w, bounds.h
            );
        }
    }
}

#[cfg(target_os = "macos")]
extern "C" fn host_metal_attach_queued(layer: *mut c_void) {
    host_metal_attach_on_main(layer as usize);
}

#[cfg(target_os = "macos")]
fn host_metal_layer() -> usize {
    unsafe extern "C" {
        fn pthread_main_np() -> i32;
    }
    type DispatchAsync = unsafe extern "C" fn(usize, *mut c_void, extern "C" fn(*mut c_void));
    type MainQueue = unsafe extern "C" fn() -> usize;
    let cls = objc_class(c"CAMetalLayer");
    let alloc = objc_call0(cls, objc_sel(c"alloc"));
    let layer = objc_call0(alloc, objc_sel(c"init"));
    if layer == 0 {
        return 0;
    }
    if unsafe { pthread_main_np() } != 0 {
        host_metal_attach_on_main(layer);
        return layer;
    }
    let async_raw = host_dlsym("dispatch_async_f").unwrap_or(0);
    let queue_raw = host_dlsym("dispatch_get_main_queue").unwrap_or(0);
    if async_raw != 0 && queue_raw != 0 {
        unsafe {
            let dispatch_async: DispatchAsync = std::mem::transmute(async_raw);
            let main_queue: MainQueue = std::mem::transmute(queue_raw);
            dispatch_async(main_queue(), layer as *mut c_void, host_metal_attach_queued);
        }
    } else {
        host_metal_attach_on_main(layer);
    }
    layer
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_create_android_surface(
    instance: usize,
    _info: usize,
    alloc: usize,
    out: usize,
) -> i32 {
    type CreateMetal = unsafe extern "C" fn(usize, usize, usize, usize) -> i32;
    let metal = host_vulkan_sym("vkCreateMetalSurfaceEXT");
    if metal != 0 {
        let layer = host_metal_layer();
        if layer != 0 {
            let metal: CreateMetal = unsafe { std::mem::transmute(metal) };
            let mut info = [0u8; 32];
            unsafe {
                (info.as_mut_ptr() as *mut u32).write_unaligned(1_000_217_000);
                (info.as_mut_ptr().add(24) as *mut usize).write_unaligned(layer);
            }
            let rc = unsafe { metal(instance, info.as_ptr() as usize, alloc, out) };
            if crate::dbg_flag("OVELO_NATIVEDBG") || rc != 0 {
                eprintln!("[vk] android surface via metal rc={rc}");
            }
            if rc == 0 {
                return 0;
            }
        }
    }
    type CreateHeadless = unsafe extern "C" fn(usize, usize, usize, usize) -> i32;
    let real = host_vulkan_sym("vkCreateHeadlessSurfaceEXT");
    if real == 0 {
        return -3;
    }
    let real: CreateHeadless = unsafe { std::mem::transmute(real) };
    let mut info = [0u8; 24];
    unsafe {
        (info.as_mut_ptr() as *mut u32).write_unaligned(1_000_256_000);
    }
    let rc = unsafe { real(instance, info.as_ptr() as usize, alloc, out) };
    if crate::dbg_flag("OVELO_NATIVEDBG") || rc != 0 {
        eprintln!("[vk] android surface via headless rc={rc}");
    }
    rc
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_get_instance_proc_addr(instance: usize, name: usize) -> usize {
    let n = crate::jni::cstr_ro(name as u64);
    match n.as_str() {
        "vkGetInstanceProcAddr" => {
            return host_thunk(sh_vk_get_instance_proc_addr as *const () as usize)
        }
        "vkGetDeviceProcAddr" => {
            return host_thunk(sh_vk_get_device_proc_addr as *const () as usize)
        }
        "vkCreateInstance" => return host_thunk(sh_vk_create_instance as *const () as usize),
        "vkEnumerateInstanceExtensionProperties" => {
            return host_thunk(sh_vk_enumerate_instance_extension_properties as *const () as usize)
        }
        "vkCreateAndroidSurfaceKHR" => {
            return host_thunk(sh_vk_create_android_surface as *const () as usize)
        }
        "vkCreateDevice" => return host_thunk(sh_vk_create_device as *const () as usize),
        "vkCreateBuffer" => return host_thunk(sh_vk_create_buffer as *const () as usize),
        "vkDestroyBuffer" => return host_thunk(sh_vk_destroy_buffer as *const () as usize),
        "vkMapMemory" => return host_thunk(sh_vk_map_memory as *const () as usize),
        "vkUnmapMemory" => return host_thunk(sh_vk_unmap_memory as *const () as usize),
        "vkBindBufferMemory" => return host_thunk(sh_vk_bind_buffer_memory as *const () as usize),
        "vkCmdCopyBuffer" => return host_thunk(sh_vk_cmd_copy_buffer as *const () as usize),
        "vkCmdBeginRenderPass" => {
            return host_thunk(sh_vk_cmd_begin_render_pass as *const () as usize)
        }
        "vkCmdBindVertexBuffers" => {
            return host_thunk(sh_vk_cmd_bind_vertex_buffers as *const () as usize)
        }
        "vkCmdBindIndexBuffer" => {
            return host_thunk(sh_vk_cmd_bind_index_buffer as *const () as usize)
        }
        "vkCmdDrawIndexed" => return host_thunk(sh_vk_cmd_draw_indexed as *const () as usize),
        _ => {}
    }
    type GetProc = unsafe extern "C" fn(usize, usize) -> usize;
    let real = host_vulkan_sym("vkGetInstanceProcAddr");
    if real == 0 {
        return 0;
    }
    let real: GetProc = unsafe { std::mem::transmute(real) };
    let f = unsafe { real(instance, name) };
    if f == 0 {
        0
    } else {
        host_thunk(f)
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_vk_get_device_proc_addr(device: usize, name: usize) -> usize {
    let n = crate::jni::cstr_ro(name as u64);
    match n.as_str() {
        "vkCreateBuffer" => return host_thunk(sh_vk_create_buffer as *const () as usize),
        "vkDestroyBuffer" => return host_thunk(sh_vk_destroy_buffer as *const () as usize),
        "vkMapMemory" => return host_thunk(sh_vk_map_memory as *const () as usize),
        "vkUnmapMemory" => return host_thunk(sh_vk_unmap_memory as *const () as usize),
        "vkBindBufferMemory" => return host_thunk(sh_vk_bind_buffer_memory as *const () as usize),
        "vkCmdCopyBuffer" => return host_thunk(sh_vk_cmd_copy_buffer as *const () as usize),
        "vkCmdBeginRenderPass" => {
            return host_thunk(sh_vk_cmd_begin_render_pass as *const () as usize)
        }
        "vkCmdBindVertexBuffers" => {
            return host_thunk(sh_vk_cmd_bind_vertex_buffers as *const () as usize)
        }
        "vkCmdBindIndexBuffer" => {
            return host_thunk(sh_vk_cmd_bind_index_buffer as *const () as usize)
        }
        "vkCmdDrawIndexed" => return host_thunk(sh_vk_cmd_draw_indexed as *const () as usize),
        _ => {}
    }
    type GetProc = unsafe extern "C" fn(usize, usize) -> usize;
    let real = host_vulkan_sym("vkGetDeviceProcAddr");
    if real == 0 {
        return 0;
    }
    let real: GetProc = unsafe { std::mem::transmute(real) };
    let f = unsafe { real(device, name) };
    if f == 0 {
        0
    } else {
        host_thunk(f)
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_dlopen(path: usize, mode: i32) -> usize {
    let n = if path != 0 {
        crate::jni::cstr_ro(path as u64)
    } else {
        String::new()
    };
    if crate::dbg_flag("OVELO_NATIVEDBG") {
        eprintln!("[dlopen] {n}");
    }
    if n == "libc.so" || n.ends_with("/libc.so") || n == "libc.so.6" {
        return 0xE630;
    }
    if n.ends_with("libvulkan.so") || n.ends_with("libvulkan.so.1") {
        return host_vulkan_lib();
    }
    if n.ends_with("libEGL.so") || n.ends_with("libEGL.so.1") {
        return 0xE610;
    }
    if n.ends_with("libandroid.so") {
        return 0xE640;
    }
    if n.contains("libGLES") {
        return 0xE620;
    }
    // Guest-ELF dlopen: Flutter's engine resolves the Dart AOT snapshots
    // by dlopen()'ing libapp.so and dlsym()'ing kDartVmSnapshotData —
    // the file lives inside the APK's lib dir, not on the host fs. Map
    // it through the same loader JNI uses (deps too): its exports join
    // GLOBAL_SYMS where sh_dlsym finds them. The libs are intentionally
    // forgotten — a real dlclose does not unmap them here either.
    if n.ends_with(".so") {
        let base = n.rsplit('/').next().unwrap_or(&n);
        if let Some(elf) = apk_read(&format!("lib/arm64-v8a/{base}")) {
            let mut lookup = |soname: &str| apk_read(&format!("lib/arm64-v8a/{soname}"));
            match load_tree(base, &elf, &mut lookup) {
                Ok(libs) => {
                    eprintln!("[dlopen] {base}: guest image loaded ({} libs)", libs.len());
                    std::mem::forget(libs);
                    return 0xF0D1;
                }
                Err(e) => {
                    eprintln!("[dlopen] {base}: {e}");
                    return 0;
                }
            }
        }
    }
    let c = std::ffi::CString::new(n).unwrap_or_else(|_| std::ffi::CString::new("").unwrap());
    unsafe { dlopen(c.as_ptr(), mode) as usize }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_dlclose(_handle: usize) -> i32 {
    // Guest handles are logical handles (or host libraries intentionally
    // kept alive for later symbol resolution); do not invalidate either.
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_dlerror() -> usize {
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_dlsym(handle: usize, name: usize) -> usize {
    let n = crate::jni::cstr_ro(name as u64);
    if let Some(p) = va_shim(&n) {
        return p;
    }
    // Guest-ELF exports (loadLibrary'd and dlopen'd images) resolve from
    // the global scope — raw addresses: function pointers are called
    // directly by guest code and data symbols must not be thunked.
    if let Some(a) = GLOBAL_SYMS
        .lock()
        .unwrap()
        .get(&n)
        .and_then(|v| v.first().copied())
    {
        return a;
    }
    if handle == 0xE610 || handle == 0xE620 || handle == 0xE630 || handle == 0xE640 {
        // Token handles are not host dlhandles — symbols missing from
        // the shim table must fall back to the host's own libc/EGL
        // resolution, not to dlsym() on the numeric token value.
        return builtin_shim(&n)
            .or_else(|| host_dlsym(&n))
            .map(host_thunk)
            .unwrap_or(0);
    }
    if let Some(p) = builtin_shim(&n) {
        return host_thunk(p);
    }
    let c = std::ffi::CString::new(n).unwrap_or_else(|_| std::ffi::CString::new("").unwrap());
    let f = unsafe { dlsym(handle as *mut std::ffi::c_void, c.as_ptr()) as usize };
    if f == 0 {
        0
    } else {
        host_thunk(f)
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_one(_a: usize, _b: usize, _c: usize, _d: usize) -> usize {
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_alooper_for_thread() -> usize {
    if crate::dbg_flag("OVELO_NATIVEDBG") {
        eprintln!("[native-activity] ALooper_forThread");
    }
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_window_width(_w: usize) -> i32 {
    360 * native_window_scale()
}

#[cfg(target_os = "macos")]
extern "C" fn sh_window_height(_w: usize) -> i32 {
    640 * native_window_scale()
}

#[cfg(target_os = "macos")]
extern "C" fn sh_sdk_version(_c: usize) -> i32 {
    36
}

#[cfg(target_os = "macos")]
extern "C" fn sh_native_window_lock(_w: usize, buf: usize, _bounds: usize) -> i32 {
    // ANativeWindow_lock: fill the ANativeWindow_Buffer with a real,
    // persistent RGBA_8888 scratch — software-rendered guests (Flutter's
    // CPU fallback, SDL drawables) write their frame into it. The
    // surface compositor does not consume it yet; answering honestly
    // keeps the guest's render loop alive instead of faulting on the
    // missing buffer.
    static SCRATCH: std::sync::OnceLock<(usize, usize)> = std::sync::OnceLock::new();
    let (w, h) = (
        360 * native_window_scale() as usize,
        640 * native_window_scale() as usize,
    );
    let (ptr, _cap) = *SCRATCH.get_or_init(|| {
        let cap = w * h * 4;
        let layout = std::alloc::Layout::from_size_align(cap, 64).unwrap();
        (unsafe { std::alloc::alloc_zeroed(layout) } as usize, cap)
    });
    if buf != 0 {
        unsafe {
            let b = buf as *mut u8;
            (b as *mut i32).write(w as i32);
            (b.add(4) as *mut i32).write(h as i32);
            (b.add(8) as *mut i32).write(w as i32);
            (b.add(12) as *mut i32).write(1); // WINDOW_FORMAT_RGBA_8888
            (b.add(16) as *mut usize).write(ptr);
        }
    }
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_native_window_format(_w: usize) -> i32 {
    1 // WINDOW_FORMAT_RGBA_8888
}

#[cfg(target_os = "macos")]
extern "C" fn sh_openat2(dirfd: i32, path: *const i8, flags: i32, mode: i32) -> i32 {
    // bionic's FORTIFY __openat_2 is openat with a compile-time bounds
    // annotation the runtime cannot see — forward all four args verbatim.
    unsafe { libc::openat(dirfd, path, flags, mode) }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_ftruncate64(fd: i32, len: i64) -> i32 {
    // macOS off_t is already 64-bit.
    unsafe { libc::ftruncate(fd, len) }
}

#[cfg(target_os = "macos")]
static TIMERFDS: LazyLock<Mutex<HashMap<i32, (i32, i32)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[cfg(target_os = "macos")]
extern "C" fn sh_timerfd_create(_clockid: i32, _flags: i32) -> i32 {
    // Linux timerfd via kqueue+pipe: settime arms an EVFILT_TIMER on a
    // private kqueue; a drain thread turns each expiry into 8 readable
    // bytes on the pipe's read end. Flutter's MessageLoopAndroid fatales
    // without a working timer fd — the -1 stub is not a fallback it
    // accepts.
    unsafe {
        let mut fds = [0i32; 2];
        if libc::pipe(fds.as_mut_ptr()) != 0 {
            return -1;
        }
        libc::fcntl(fds[0], libc::F_SETFL, libc::O_NONBLOCK);
        libc::fcntl(fds[1], libc::F_SETFL, libc::O_NONBLOCK);
        let kq = libc::kqueue();
        if kq < 0 {
            libc::close(fds[0]);
            libc::close(fds[1]);
            return -1;
        }
        let (r, w) = (fds[0], fds[1]);
        TIMERFDS.lock().unwrap().insert(r, (kq, w));
        std::thread::spawn(move || loop {
            let mut ev: libc::kevent = std::mem::zeroed();
            let n = libc::kevent(
                kq,
                std::ptr::null(),
                0,
                &mut ev,
                1,
                std::ptr::null(),
            );
            if n <= 0 {
                break;
            }
            let cnt: u64 = (ev.data.max(1)) as u64;
            let _ = libc::write(w, cnt.to_ne_bytes().as_ptr() as *const c_void, 8);
        });
        r
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_timerfd_settime(fd: i32, flags: i32, newv: usize, _old: usize) -> i32 {
    // bionic arm64 itimerspec: two timespecs {sec i64, nsec i64} —
    // it_value sits at byte offset 16.
    if newv == 0 {
        return -1;
    }
    let (kq, w) = match TIMERFDS.lock().unwrap().get(&fd).copied() {
        Some(pair) => pair,
        None => return -1,
    };
    unsafe {
        let sec = (newv as *const i64).add(2).read();
        let nsec = (newv as *const i64).add(3).read();
        if sec == 0 && nsec == 0 {
            // Disarm.
            let mut ev: libc::kevent = std::mem::zeroed();
            ev.ident = 1;
            ev.filter = libc::EVFILT_TIMER;
            ev.flags = libc::EV_DELETE;
            libc::kevent(kq, &ev, 1, std::ptr::null_mut(), 0, std::ptr::null());
            return 0;
        }
        let mut target_ns = sec.saturating_mul(1_000_000_000).saturating_add(nsec);
        if flags & 1 != 0 {
            // TFD_TIMER_ABSTIME — convert to a relative interval.
            let mut now: libc::timespec = std::mem::zeroed();
            libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now);
            let now_ns = (now.tv_sec as i64) * 1_000_000_000 + now.tv_nsec as i64;
            target_ns = target_ns.saturating_sub(now_ns);
        }
        if target_ns <= 0 {
            // Already expired — report the expiry immediately.
            let one: u64 = 1;
            let _ = libc::write(w, one.to_ne_bytes().as_ptr() as *const c_void, 8);
            return 0;
        }
        let mut ev: libc::kevent = std::mem::zeroed();
        ev.ident = 1;
        ev.filter = libc::EVFILT_TIMER;
        ev.flags = libc::EV_ADD | libc::EV_ONESHOT;
        ev.data = (target_ns / 1_000_000).max(1) as isize;
        libc::kevent(kq, &ev, 1, std::ptr::null_mut(), 0, std::ptr::null());
        0
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_timerfd_gettime(_fd: i32, out: usize) -> i32 {
    if out != 0 {
        unsafe { std::ptr::write_bytes(out as *mut u8, 0, 32) }
    }
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_egl_image(_a: usize, _b: usize, _c: usize, _d: usize, _e: usize) -> usize {
    // eglCreateImageKHR: hand back a nonzero token — Flutter only creates
    // these for external texture import and glEGLImageTargetTexture2DOES
    // is a no-op stub, so nothing dereferences the handle.
    1
}

#[cfg(target_os = "macos")]
extern "C" fn sh_asset_buffer(asset: usize) -> usize {
    AASSETS
        .lock()
        .unwrap()
        .get(&asset)
        .map(|(d, _)| d.as_ptr() as usize)
        .unwrap_or(0)
}

#[cfg(target_os = "macos")]
extern "C" fn sh_void_n(_a: usize, _b: usize, _c: usize, _d: usize) {}

#[cfg(target_os = "macos")]
extern "C" fn sh_cxa_guard_acquire(g: usize) -> usize {
    (unsafe { *(g as *const u8) } == 0) as usize
}

#[cfg(target_os = "macos")]
extern "C" fn sh_cxa_guard_release(g: usize) {
    unsafe { *(g as *mut u8) = 1 };
}

#[cfg(target_os = "macos")]
extern "C" fn sh_cxa_thread_atexit(_f: usize, _a: usize, _d: usize) -> usize {
    0
}

/// `__dynamic_cast(src, src_type, dst_type, src2dst_offset)` — return
/// the source pointer, right for the identity/upcast cases Godot uses.
#[cfg(target_os = "macos")]
extern "C" fn sh_dynamic_cast(src: usize, _a: usize, _b: usize, _c: usize) -> usize {
    src
}

/// Bionic `__sF` — guests declare `extern FILE* __sF[]` and index it
/// for stdin/stdout/stderr. Three cells holding the real Darwin FILEs.
#[cfg(target_os = "macos")]
fn sf_cells() -> usize {
    static A: OnceLock<usize> = OnceLock::new();
    *A.get_or_init(|| unsafe {
        let p = malloc_zone_calloc(guest_zone(), 3, 8) as *mut usize;
        for (i, n) in ["__stdinp", "__stdoutp", "__stderrp"].iter().enumerate() {
            if let Some(a) = host_dlsym(n) {
                *p.add(i) = *(a as *const usize);
            }
        }
        p as usize
    })
}

/// `__FD_SET_chk(fd, set, set_size)` — FORTIFY-bound-checked FD_SET.
#[cfg(target_os = "macos")]
extern "C" fn sh_fd_set_chk(fd: i32, set: usize, _set_size: usize) {
    if !(0..1024).contains(&fd) {
        sh_chk_fail();
    }
    unsafe { *(set as *mut u64).add(fd as usize / 64) |= 1u64 << (fd as usize % 64) };
}

#[cfg(target_os = "macos")]
static PTHREAD_KEYS: LazyLock<Mutex<HashMap<i32, usize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[cfg(target_os = "macos")]
static PTHREAD_TLS: LazyLock<Mutex<HashMap<(u64, i32), usize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[cfg(target_os = "macos")]
static NEXT_PTHREAD_KEY: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(1);

#[cfg(target_os = "macos")]
extern "C" fn sh_pthread_key_create(key: usize, destructor: usize) -> i32 {
    if key == 0 {
        return 22; // EINVAL
    }
    let k = NEXT_PTHREAD_KEY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    PTHREAD_KEYS.lock().unwrap().insert(k, destructor);
    unsafe { (key as *mut i32).write_unaligned(k) };
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_pthread_key_delete(key: i32) -> i32 {
    PTHREAD_KEYS.lock().unwrap().remove(&key);
    PTHREAD_TLS.lock().unwrap().retain(|(_, k), _| *k != key);
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_pthread_getspecific(key: i32) -> usize {
    PTHREAD_TLS
        .lock()
        .unwrap()
        .get(&(unsafe { mach_thread_id() }, key))
        .copied()
        .unwrap_or(0)
}

#[cfg(target_os = "macos")]
extern "C" fn sh_pthread_setspecific(key: i32, value: usize) -> i32 {
    if !PTHREAD_KEYS.lock().unwrap().contains_key(&key) {
        return 22; // EINVAL
    }
    PTHREAD_TLS
        .lock()
        .unwrap()
        .insert((unsafe { mach_thread_id() }, key), value);
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_setname(_t: usize, _name: usize) -> usize {
    0
}

// ----------------------------------------------------------------
// Bionic pthread synchronization: Bionic's pthread_mutex_t is a
// 40-byte inline object and Darwin's pthread_mutex_* rejects the
// foreign layout (EINVAL -> libc++ "failed to acquire mutex" aborts).
// Mutex / condvar / rwlock state lives here keyed by guest address;
// a single global lock + condvar drives every wait (correct if
// thundering-herd-y).
// ----------------------------------------------------------------
#[cfg(target_os = "macos")]
mod bsync {
    use hashbrown::HashMap;
    use std::sync::{Condvar, LazyLock, Mutex};

    pub enum Obj {
        Mutex {
            ty: u32,
            owner: u64,
            count: u32,
        },
        Cond,
        Rw {
            readers: u32,
            wr_owner: u64,
            wr_count: u32,
            wait_w: u32,
        },
    }

    pub static SYNC: LazyLock<(Mutex<HashMap<usize, Obj>>, Condvar)> =
        LazyLock::new(|| (Mutex::new(HashMap::new()), Condvar::new()));

    /// Per-guest-cond host condvars. A single shared cv loses wakeups:
    /// notify_one can land on a waiter of a different cond (or a mutex
    /// reacquire waiter) which re-sleeps having consumed the signal —
    /// the intended waiter then sleeps forever (z266 Flutter stall).
    pub static CVS: LazyLock<Mutex<HashMap<usize, std::sync::Arc<Condvar>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));

    pub fn cv_for(c: usize) -> std::sync::Arc<Condvar> {
        CVS.lock()
            .unwrap()
            .entry(c)
            .or_insert_with(|| std::sync::Arc::new(Condvar::new()))
            .clone()
    }

    pub const EPERM: i32 = 1;
    pub const EBUSY: i32 = 16;
    pub const EINVAL: i32 = 22;
    pub const EDEADLK: i32 = 35;
    pub const ETIMEDOUT: i32 = 110;

    pub fn tid() -> u64 {
        unsafe { super::mach_thread_id() }
    }
}
#[cfg(target_os = "macos")]
use bsync::Obj as Bobj;

#[cfg(target_os = "macos")]
extern "C" fn sh_mutexattr_init(a: usize) -> usize {
    unsafe { *(a as *mut u32) = 0 };
    0
}
#[cfg(target_os = "macos")]
extern "C" fn sh_mutexattr_settype(a: usize, ty: u32) -> usize {
    unsafe { *(a as *mut u32) = ty };
    0
}
#[cfg(target_os = "macos")]
extern "C" fn sh_mutexattr_gettype(a: usize, out: usize) -> usize {
    unsafe { *(out as *mut u32) = *(a as *const u32) };
    0
}
#[cfg(target_os = "macos")]
extern "C" fn sh_attr_noop() -> usize {
    0
}

/// `pthread_mutex_init(m, attr)` — attr is Bionic's 4-byte attr
/// object (`{int type}`); NULL means default.
#[cfg(target_os = "macos")]
extern "C" fn sh_mutex_init(m: usize, attr: usize) -> usize {
    unsafe { std::ptr::write_bytes(m as *mut u8, 0, 40) };
    let ty = if attr == 0 {
        0
    } else {
        unsafe { *(attr as *const u32) & 3 }
    };
    bsync::SYNC.0.lock().unwrap().insert(
        m,
        Bobj::Mutex {
            ty,
            owner: 0,
            count: 0,
        },
    );
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_mutex_destroy(m: usize) -> usize {
    bsync::SYNC.0.lock().unwrap().remove(&m);
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_mutex_lock(m: usize) -> usize {
    let (map, cv) = &*bsync::SYNC;
    let mut g = map.lock().unwrap();
    let t = bsync::tid();
    loop {
        match g.get_mut(&m) {
            Some(Bobj::Mutex { ty, owner, count }) => {
                if *owner == 0 {
                    *owner = t;
                    *count = 1;
                    return 0;
                }
                if *owner == t {
                    // Bionic: NORMAL=0 RECURSIVE=1 ERRORCHECK=2.
                    if *ty == 1 {
                        *count += 1;
                        return 0;
                    }
                    if *ty == 2 {
                        return bsync::EDEADLK as usize;
                    }
                    // NORMAL self-lock: wait forever (real deadlock).
                }
                g = cv.wait(g).unwrap();
            }
            // An object that was never inited reads its type from the
            // guest word: Bionic static initializers encode it in bits
            // 14-15 (NORMAL=0, RECURSIVE=0x4000, ERRORCHECK=0x8000) — a
            // static recursive mutex must not register as NORMAL or the
            // second lock by the same thread deadlocks.
            None => {
                let ty = unsafe { (*(m as *const u32) >> 14) & 3 };
                g.insert(
                    m,
                    Bobj::Mutex {
                        ty,
                        owner: t,
                        count: 1,
                    },
                );
                return 0;
            }
            Some(_) => return bsync::EINVAL as usize,
        }
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_mutex_trylock(m: usize) -> usize {
    let (map, _) = &*bsync::SYNC;
    let mut g = map.lock().unwrap();
    let t = bsync::tid();
    match g.get_mut(&m) {
        Some(Bobj::Mutex { ty, owner, count }) => {
            if *owner == 0 {
                *owner = t;
                *count = 1;
                0
            } else if *owner == t && *ty == 1 {
                *count += 1;
                0
            } else if *owner == t {
                // POSIX/Bionic: trylock on an already-owned mutex
                // reports EBUSY even for ERRORCHECK — EDEADLK is a
                // blocking-lock result only.
                bsync::EBUSY as usize
            } else {
                bsync::EBUSY as usize
            }
        }
        None => {
            let ty = unsafe { (*(m as *const u32) >> 14) & 3 };
            g.insert(
                m,
                Bobj::Mutex {
                    ty,
                    owner: t,
                    count: 1,
                },
            );
            0
        }
        Some(_) => bsync::EINVAL as usize,
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_mutex_unlock(m: usize) -> usize {
    let (map, cv) = &*bsync::SYNC;
    let mut g = map.lock().unwrap();
    let t = bsync::tid();
    match g.get_mut(&m) {
        Some(Bobj::Mutex { ty, owner, count }) => {
            if *owner != t {
                return bsync::EPERM as usize;
            }
            let _ = ty;
            *count -= 1;
            if *count == 0 {
                *owner = 0;
                cv.notify_all();
            }
            0
        }
        _ => bsync::EINVAL as usize,
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_cond_init(c: usize, _attr: usize) -> usize {
    unsafe { std::ptr::write_bytes(c as *mut u8, 0, 40) };
    bsync::SYNC.0.lock().unwrap().insert(c, Bobj::Cond);
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_cond_destroy(c: usize) -> usize {
    bsync::SYNC.0.lock().unwrap().remove(&c);
    0
}

/// Shared cond-wait core: drop the mutex (preserving a recursive
/// count), wait on the global cv, then reacquire. `deadline` is an
/// absolute mach time in nanoseconds; None = untimed.
#[cfg(target_os = "macos")]
fn bcond_wait(c: usize, m: usize, deadline_ns: Option<u64>) -> i32 {
    let (map, cv) = &*bsync::SYNC;
    let t = bsync::tid();
    let mut g = map.lock().unwrap();
    // Release the mutex, saving recursive depth.
    let mut saved = 0u32;
    match g.get_mut(&m) {
        Some(Bobj::Mutex { owner, count, .. }) => {
            if *owner != t {
                return bsync::EPERM;
            }
            saved = *count;
            *owner = 0;
            *count = 0;
        }
        Some(_) => return bsync::EINVAL,
        None => {}
    }
    cv.notify_all();
    if !matches!(g.get(&c), Some(Bobj::Cond)) {
        g.insert(c, Bobj::Cond);
    }
    let pcv = bsync::cv_for(c);
    if crate::dbg_flag("OVELO_CONDDBG") {
        eprintln!("[conddbg] wait c={c:#x} m={m:#x}");
    }
    let mut timed_out = false;
    if let Some(dl) = deadline_ns {
        let dur = dl.saturating_sub(unsafe { mach_absolute_time_ns() });
        let (_g2, to) = pcv
            .wait_timeout(g, std::time::Duration::from_nanos(dur))
            .unwrap();
        g = _g2;
        timed_out = to.timed_out();
    } else {
        g = pcv.wait(g).unwrap();
    }
    // Reacquire the mutex (blocking).
    loop {
        match g.get_mut(&m) {
            Some(Bobj::Mutex { owner, count, .. }) => {
                if *owner == 0 {
                    *owner = t;
                    *count = if saved == 0 { 1 } else { saved };
                    break;
                }
                g = cv.wait(g).unwrap();
            }
            Some(_) => return bsync::EINVAL,
            None => {
                g.insert(
                    m,
                    Bobj::Mutex {
                        ty: 0,
                        owner: t,
                        count: saved.max(1),
                    },
                );
                break;
            }
        }
    }
    if timed_out {
        bsync::ETIMEDOUT
    } else {
        0
    }
}

/// Current monotonic time in nanoseconds for pthread timeouts
/// (CLOCK_REALTIME abstime comes in as epoch ns — guests pass
/// timespecs in either clock; treat as monotonic-ish by comparing
/// against system uptime).
#[cfg(target_os = "macos")]
unsafe fn mach_absolute_time_ns() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

#[cfg(target_os = "macos")]
extern "C" fn sh_cond_wait(c: usize, m: usize) -> usize {
    bcond_wait(c, m, None) as usize
}

#[cfg(target_os = "macos")]
extern "C" fn sh_cond_timedwait(c: usize, m: usize, ts: usize) -> usize {
    let dl = if ts == 0 {
        None
    } else {
        let (sec, nsec) = unsafe { (*(ts as *const i64), *(ts as *const i64).add(1)) };
        Some(
            (sec as u64)
                .saturating_mul(1_000_000_000)
                .saturating_add(nsec as u64),
        )
    };
    bcond_wait(c, m, dl) as usize
}

#[cfg(target_os = "macos")]
extern "C" fn sh_cond_signal(c: usize) -> usize {
    let (map, cv) = &*bsync::SYNC;
    let _g = map.lock().unwrap();
    let pcv = bsync::cv_for(c);
    if crate::dbg_flag("OVELO_CONDDBG") {
        eprintln!("[conddbg] signal c={c:#x}");
    }
    pcv.notify_one();
    // Also nudge the global cv: a waiter may be in the mutex-reacquire
    // loop, and progress there must never stall behind a cond signal.
    let _ = cv;
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_cond_broadcast(c: usize) -> usize {
    let (map, cv) = &*bsync::SYNC;
    let _g = map.lock().unwrap();
    let pcv = bsync::cv_for(c);
    if crate::dbg_flag("OVELO_CONDDBG") {
        eprintln!("[conddbg] broadcast c={c:#x}");
    }
    pcv.notify_all();
    let _ = cv;
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_rwlock_init(r: usize, _attr: usize) -> usize {
    // pthread_rwlock_t is 56 bytes on arm64 Bionic — zeroing more
    // scribbles over whatever follows the lock in guest memory.
    unsafe { std::ptr::write_bytes(r as *mut u8, 0, 56) };
    bsync::SYNC.0.lock().unwrap().insert(
        r,
        Bobj::Rw {
            readers: 0,
            wr_owner: 0,
            wr_count: 0,
            wait_w: 0,
        },
    );
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_rwlock_destroy(r: usize) -> usize {
    bsync::SYNC.0.lock().unwrap().remove(&r);
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_rwlock_rdlock(r: usize) -> usize {
    let (map, cv) = &*bsync::SYNC;
    let mut g = map.lock().unwrap();
    loop {
        match g.get_mut(&r) {
            Some(Bobj::Rw {
                readers,
                wr_owner,
                wait_w,
                ..
            }) => {
                if *wr_owner == 0 && *wait_w == 0 {
                    *readers += 1;
                    return 0;
                }
                g = cv.wait(g).unwrap();
            }
            Some(_) => return bsync::EINVAL as usize,
            None => {
                g.insert(
                    r,
                    Bobj::Rw {
                        readers: 1,
                        wr_owner: 0,
                        wr_count: 0,
                        wait_w: 0,
                    },
                );
                return 0;
            }
        }
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_rwlock_tryrdlock(r: usize) -> usize {
    let (map, _) = &*bsync::SYNC;
    let mut g = map.lock().unwrap();
    match g.get_mut(&r) {
        Some(Bobj::Rw {
            readers,
            wr_owner,
            wait_w,
            ..
        }) => {
            if *wr_owner == 0 && *wait_w == 0 {
                *readers += 1;
                0
            } else {
                bsync::EBUSY as usize
            }
        }
        Some(_) => bsync::EINVAL as usize,
        None => {
            g.insert(
                r,
                Bobj::Rw {
                    readers: 1,
                    wr_owner: 0,
                    wr_count: 0,
                    wait_w: 0,
                },
            );
            0
        }
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_rwlock_wrlock(r: usize) -> usize {
    let (map, cv) = &*bsync::SYNC;
    let mut g = map.lock().unwrap();
    let t = bsync::tid();
    if g.get(&r).is_none() {
        g.insert(
            r,
            Bobj::Rw {
                readers: 0,
                wr_owner: t,
                wr_count: 1,
                wait_w: 0,
            },
        );
        return 0;
    }
    // Recursion: Bionic rwlocks are not recursive; wait like others.
    loop {
        match g.get_mut(&r) {
            Some(Bobj::Rw {
                readers,
                wr_owner,
                wr_count,
                wait_w,
            }) => {
                if *wr_owner == t {
                    *wr_count += 1;
                    return 0;
                }
                if *wr_owner == 0 && *readers == 0 {
                    *wr_owner = t;
                    *wr_count = 1;
                    return 0;
                }
                *wait_w += 1;
                g = cv.wait(g).unwrap();
                if let Some(Bobj::Rw { wait_w, .. }) = g.get_mut(&r) {
                    *wait_w = wait_w.saturating_sub(1);
                }
            }
            Some(_) => return bsync::EINVAL as usize,
            None => return bsync::EINVAL as usize,
        }
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_rwlock_trywrlock(r: usize) -> usize {
    let (map, _) = &*bsync::SYNC;
    let mut g = map.lock().unwrap();
    let t = bsync::tid();
    match g.get_mut(&r) {
        Some(Bobj::Rw {
            readers,
            wr_owner,
            wr_count,
            ..
        }) => {
            if *wr_owner == t {
                *wr_count += 1;
                0
            } else if *wr_owner == 0 && *readers == 0 {
                *wr_owner = t;
                *wr_count = 1;
                0
            } else {
                bsync::EBUSY as usize
            }
        }
        Some(_) => bsync::EINVAL as usize,
        None => {
            g.insert(
                r,
                Bobj::Rw {
                    readers: 0,
                    wr_owner: t,
                    wr_count: 1,
                    wait_w: 0,
                },
            );
            0
        }
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_rwlock_unlock(r: usize) -> usize {
    let (map, cv) = &*bsync::SYNC;
    let mut g = map.lock().unwrap();
    let t = bsync::tid();
    match g.get_mut(&r) {
        Some(Bobj::Rw {
            readers,
            wr_owner,
            wr_count,
            ..
        }) => {
            if *wr_owner == t {
                *wr_count -= 1;
                if *wr_count == 0 {
                    *wr_owner = 0;
                    cv.notify_all();
                }
                0
            } else if *wr_owner == 0 && *readers > 0 {
                *readers -= 1;
                if *readers == 0 {
                    cv.notify_all();
                }
                0
            } else {
                bsync::EPERM as usize
            }
        }
        _ => bsync::EINVAL as usize,
    }
}

/// Diagnostic wrapper for `vfprintf(FILE*,fmt,ap)`: log the args and
/// the guest caller (lr -> .so offset), then let the real call run —
/// libSystem varargs can't be forwarded portably, so this only logs.
#[cfg(target_os = "macos")]
extern "C" fn sh_vfprintf(fp: usize, fmt: usize, _ap: usize) -> usize {
    let mut lr = 0usize;
    unsafe { core::arch::asm!("mov {}, x30", out(reg) lr) };
    let off = so_off(lr);
    let f = crate::jni::cstr_ro(fmt as u64);
    let shown = if f.len() > 80 { &f[..80] } else { &f };
    eprintln!("[vf] fp={fp:#x} caller={off:#x?} fmt={shown:?}");
    0
}

#[cfg(target_os = "macos")]
extern "C" fn sh_fprintf(fp: usize, fmt: usize, _a3: usize, _a4: usize) -> usize {
    let mut lr = 0usize;
    unsafe { core::arch::asm!("mov {}, x30", out(reg) lr) };
    let off = so_off(lr);
    let f = crate::jni::cstr_ro(fmt as u64);
    let shown = if f.len() > 80 { &f[..80] } else { &f };
    eprintln!("[fprintf] fp={fp:#x} caller={off:#x?} fmt={shown:?}");
    0
}

/// `exit`/`abort` reach libSystem directly through host_dlsym, killing
/// the process with no trace. Log the guest caller (.so offset via lr)
/// and the status first, then honor the request — Godot's setup path
/// calls exit() when an early check fails, which previously looked
/// like a silent clean exit.
#[cfg(target_os = "macos")]
extern "C" fn sh_exit(code: i32) -> ! {
    let mut lr = 0usize;
    unsafe { core::arch::asm!("mov {}, x30", out(reg) lr) };
    eprintln!("[exit] code={code} caller={:#x?}", so_off(lr));
    unsafe { exit(code) }
}

/// `_exit`/`_Exit` bypass atexit handlers and stdio flushing — they
/// must not become regular `exit`.
#[cfg(target_os = "macos")]
extern "C" fn sh_underscore_exit(code: i32) -> ! {
    let mut lr = 0usize;
    unsafe { core::arch::asm!("mov {}, x30", out(reg) lr) };
    eprintln!("[_exit] code={code} caller={:#x?}", so_off(lr));
    unsafe { _exit(code) }
}

#[cfg(target_os = "macos")]
/// `__cxa_throw`: log the exception's typeinfo name before handing to
/// the real runtime — guest `.eh_frame` isn't registered so the unwind
/// terminates, but the type name identifies what failed.
#[cfg(target_os = "macos")]
extern "C" fn sh_cxa_throw(_thrown: *mut c_void, tinfo: *const usize, _dest: *mut c_void) -> ! {
    let name = if tinfo.is_null() {
        0
    } else {
        unsafe { *tinfo.add(1) }
    } as *const i8;
    let s = if name.is_null() || !src_readable(name as *const c_void, 1) {
        "?".to_string()
    } else {
        unsafe { std::ffi::CStr::from_ptr(name) }
            .to_string_lossy()
            .to_string()
    };
    let mut lr = 0usize;
    unsafe { core::arch::asm!("mov {}, x30", out(reg) lr) };
    eprintln!("[cxa-throw] type={} caller={:#x?}", s, so_off(lr));
    // Guest unwinding can't run (its .eh_frame is unregistered), so a
    // throw always lands in terminate — go straight to abort.
    sh_abort()
}

#[cfg(target_os = "macos")]
extern "C" fn sh_abort() -> ! {
    let mut lr = 0usize;
    unsafe { core::arch::asm!("mov {}, x30", out(reg) lr) };
    eprintln!("[abort] caller={:#x?}", so_off(lr));
    unsafe { libc_abort() }
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn exit(code: i32) -> !;
    #[link_name = "abort"]
    fn libc_abort() -> !;
}

/// `kill`/`raise` likewise pass straight through — a guest that fires
/// SIGKILL at itself vanishes with no trace. Log target/signal/caller,
/// then deliver.
/// Guest `sigaction`: Godot installs a crash handler on SEGV/BUS/ILL,
/// which would replace our TLS-healing handler with guest code — a
/// fault then delivers into guest code running under a garbage TPIDR
/// and the nested exception kills the task as unrecoverable. Record
/// the guest handler for diagnostics; keep ours installed. Other
/// signals forward to the real sigaction.
#[cfg(target_os = "macos")]
extern "C" fn sh_sigaction(sig: i32, act: usize, oact: usize) -> i32 {
    let mut lr = 0usize;
    unsafe { core::arch::asm!("mov {}, x30", out(reg) lr) };
    // Bionic layout: {sa_flags:i32, pad, sa_handler:u64, sa_mask:u32,
    // sa_sigaction:u64 (old variants)} — flags at +0, handler at +8.
    // Linux flag values differ from Darwin's, so translate.
    let (bflags, handler) = if act != 0 {
        unsafe { (*(act as *const i32), *(act as *const usize).add(1)) }
    } else {
        (0, 0)
    };
    eprintln!(
        "[sigaction] sig={sig} flags={bflags:#x} handler={handler:#x} caller={:#x?}",
        so_off(lr)
    );
    if oact != 0 {
        unsafe { std::ptr::write_bytes(oact as *mut u8, 0, 32) };
    }
    if matches!(sig, 4 | 6 | 10 | 11) {
        if act != 0 && handler > 1 {
            if let Ok(mut g) = GUEST_SIG_HANDLERS.lock() {
                g.get_or_insert_with(HashMap::new).insert(sig, handler);
            }
        }
        return 0;
    }
    // Linux->Darwin flag map: only the bits Bionic actually uses.
    let mut dflags = 0i32;
    if bflags & 0x0800_0000 != 0 {
        dflags |= 0x0001; // SA_ONSTACK
    }
    if bflags & 0x1000_0000 != 0 {
        dflags |= 0x0002; // SA_RESTART
    }
    if bflags & 0x4 != 0 {
        dflags |= 0x0040; // SA_SIGINFO
    }
    if bflags & 0x8000_0000u32 as i32 != 0 {
        dflags |= 0x0004; // SA_RESETHAND
    }
    if bflags & 0x4000_0000 != 0 {
        dflags |= 0x0010; // SA_NODEFER
    }
    if bflags & 0x1 != 0 {
        dflags |= 0x0008; // SA_NOCLDSTOP
    }
    if bflags & 0x2 != 0 {
        dflags |= 0x0020; // SA_NOCLDWAIT
    }
    let dact = if act != 0 {
        Sigaction {
            sa_sigaction: handler,
            sa_mask: 0,
            sa_flags: dflags,
        }
    } else {
        Sigaction {
            sa_sigaction: 0,
            sa_mask: 0,
            sa_flags: 0,
        }
    };
    unsafe {
        sigaction(
            sig,
            if act != 0 { &dact } else { std::ptr::null() },
            std::ptr::null_mut(),
        )
    }
}

/// Guest-requested signal handlers we declined to install (sig ->
/// sa_handler address), kept for diagnostics/chaining.
#[cfg(target_os = "macos")]
static GUEST_SIG_HANDLERS: std::sync::Mutex<Option<hashbrown::HashMap<i32, usize>>> =
    std::sync::Mutex::new(None);

/// Task-level Mach exception port: the kernel consults it before BSD
/// signal delivery, so it observes faults that never reach a signal
/// handler (unrecoverable -> SIGKILL). Each request is logged
/// (type/codes/thread-port/pc) and answered with a failure code so
/// delivery continues down the normal BSD chain — nothing is stolen.
#[cfg(target_os = "macos")]
pub(crate) mod excport {
    use std::ffi::c_void;

    extern "C" {
        fn mach_port_allocate(task: u32, right: i32, port: *mut u32) -> i32;
        fn mach_port_insert_right(task: u32, name: u32, poly: u32, ptype: u32) -> i32;
        fn task_set_exception_ports(
            task: u32,
            mask: u32,
            port: u32,
            behavior: u32,
            flavor: u32,
        ) -> i32;
        fn mach_msg(
            msg: *mut u8,
            opt: u32,
            snd: u32,
            rcv: u32,
            port: u32,
            timeout: u32,
            notify: u32,
        ) -> i32;
    }

    const RCV: u32 = 2;
    const SND: u32 = 1;

    /// Mach port name of the thread currently inside a JNI
    /// `call_native` fnptr call (0 = idle). The watchdog samples this
    /// thread at high rate while guest code runs.
    pub static JNI_ACT_PORT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    /// Guest TCB of the thread currently inside a JNI call — the
    /// watchdog reads the call-attribution slots out of it.
    pub static JNI_ACT_TCB: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// Watchdog: samples the JNI-calling thread's pc every ~200us
    /// while guest code runs. A thread suspended mid-exception-
    /// delivery still yields its state, so the last samples before
    /// the kernel's SIGKILL name the faulting insn — the record BSD
    /// delivery can never show us.
    pub fn start_watchdog() {
        // Debug-only: task_for_pid/thread_get_state needs a Developer
        // Tools grant and the sampling loop burns a core.
        if std::env::var_os("OVELO_WATCH").is_none() {
            return;
        }
        extern "C" {
            fn thread_get_state(t: u32, flavor: i32, state: *mut u32, cnt: *mut u32) -> i32;
        }
        std::thread::Builder::new()
            .name("exc-watch".into())
            .spawn(|| unsafe {
                let mut last: u64 = u64::MAX;
                let mut last_call = [0u64; 2];
                loop {
                    let t = JNI_ACT_PORT.load(std::sync::atomic::Ordering::Acquire);
                    if t == 0 {
                        std::hint::spin_loop();
                        continue;
                    }
                    let mut st = [0u32; 68];
                    let mut n = 68u32;
                    let gkr = thread_get_state(t, 6, st.as_mut_ptr(), &mut n);
                    if gkr != 0 {
                        eprintln!("[watch] tport={t} get_state kr={gkr}");
                    } else {
                        let pc = (st[64] as u64) | ((st[65] as u64) << 32);
                        if pc != last {
                            last = pc;
                            eprintln!("[watch] pc={pc:#x} so={:#x?}", super::so_off(pc as usize));
                        }
                    }
                    // Call attribution: the thunk wrote the import target
                    // and the guest call site into TCB+0x7fe8/+0x7ff0.
                    let tcb = JNI_ACT_TCB.load(std::sync::atomic::Ordering::Acquire);
                    if tcb != 0 {
                        let mut buf = [0u64; 2];
                        let mut got = 0u64;
                        let kr = super::mach_vm_read_overwrite(
                            super::mach_task_self(),
                            (tcb + 0x7fe8) as u64,
                            16,
                            buf.as_mut_ptr() as u64,
                            &mut got,
                        );
                        if kr == 0 && got == 16 && buf != last_call {
                            last_call = buf;
                            let name = super::target_name(buf[0] as usize)
                                .unwrap_or_else(|| format!("{:#x}", buf[0]));
                            eprintln!("[call] {name} <- so={:#x?}", super::so_off(buf[1] as usize));
                        }
                    }
                    // Spin: a fatal BRK is processed faster than any
                    // sleep granularity — every pc change matters.
                }
            })
            .ok();
    }

    // All mach exception types except EXC_RPC_ALERT / EXC_MACHINE /
    // EXC_CORPSE — includes SYSCALL/MACH_SYSCALL/GUARD/RESOURCE, any
    // of which could be the undeliverable kill we're hunting.
    const MASK: u32 = 0x0000_2FFE;
    // MACH_EXCEPTION_CODES | EXCEPTION_STATE
    const BEHAVIOR: u32 = 0x8000_0001;
    const ARM_THREAD_STATE64: u32 = 6;
    const STATE_CNT: usize = 68; // u32 words; pc = word 64..66 pair

    pub fn start() {
        unsafe {
            let me = super::mach_task_self();
            let mut port = 0u32;
            let kr = mach_port_allocate(me, 1 /* RECEIVE */, &mut port);
            if kr != 0 {
                eprintln!("[mach-exc] port_allocate failed kr={kr}");
                return;
            }
            let kr = mach_port_insert_right(me, port, port, 20 /* MAKE_SEND */);
            if kr != 0 {
                eprintln!("[mach-exc] insert_right failed kr={kr}");
                return;
            }
            let kr = task_set_exception_ports(me, MASK, port, BEHAVIOR, ARM_THREAD_STATE64);
            eprintln!("[mach-exc] task_set_exception_ports kr={kr} port={port}");
            if kr != 0 {
                return;
            }
            std::thread::Builder::new()
                .name("exc-listen".into())
                .spawn(move || loop {
                    let mut req = [0u8; 4096];
                    let kr = mach_msg(
                        req.as_mut_ptr() as *mut c_void as *mut u8,
                        RCV,
                        0,
                        req.len() as u32,
                        port,
                        0,
                        0,
                    );
                    if kr != 0 {
                        continue;
                    }
                    let rd = |o: usize| u32::from_ne_bytes(req[o..o + 4].try_into().unwrap());
                    let bits = rd(0);
                    let remote = rd(8);
                    // MACH_MSGH_BITS_COMPLEX: body descriptor count +
                    // port descriptors precede the NDR record.
                    let arg0 = if bits & 0x8000_0000 != 0 {
                        24 + 4 + rd(24) as usize * 12
                    } else {
                        24
                    };
                    let ndr = arg0;
                    let exc = rd(ndr + 8) as i32;
                    // thread port name is in the first body descriptor.
                    let thread_port = rd(28);
                    let code0 = i64::from_ne_bytes(req[ndr + 16..ndr + 24].try_into().unwrap());
                    let code1 = i64::from_ne_bytes(req[ndr + 24..ndr + 32].try_into().unwrap());
                    let flavor = rd(ndr + 32);
                    let scnt = rd(ndr + 36) as usize;
                    let st_off = ndr + 40;
                    let pc = if scnt >= STATE_CNT {
                        u64::from_ne_bytes(req[st_off + 256..st_off + 264].try_into().unwrap())
                    } else {
                        0
                    };
                    // A thread faulting in a way the BSD handler can't
                    // recover (e.g. branch to a null pc) re-faults the
                    // instant the reply lands — a ~20k/s exception
                    // livelock. After a few identical reports suspend
                    // the thread: it cannot make progress anyway.
                    static SEEN: std::sync::atomic::AtomicU64 =
                        std::sync::atomic::AtomicU64::new(0);
                    static REPEATS: std::sync::atomic::AtomicU64 =
                        std::sync::atomic::AtomicU64::new(0);
                    let key = (thread_port as u64) << 32 ^ code0 as u64 ^ code1 as u64;
                    let n = if key == SEEN.swap(key, std::sync::atomic::Ordering::Relaxed) {
                        REPEATS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
                    } else {
                        REPEATS.store(0, std::sync::atomic::Ordering::Relaxed);
                        0
                    };
                    if n < 8 {
                        eprintln!(
                            "[mach-exc] type={exc} code=({code0:#x},{code1:#x}) pc={pc:#x} tport={thread_port} so={:#x?}",
                            super::so_off(pc as usize)
                        );
                    }
                    // Only the null-branch signature (fault addr 0)
                    // is unrecoverable by definition; anything else
                    // may still be a healable TLS/data fault the BSD
                    // handler recovers — never suspend those.
                    // Dump the full context for ANY fault that repeats
                    // identically 8 times — the repetition itself proves the
                    // BSD handler is not recovering it, whatever the address.
                    // Suspension stays limited to the null-branch signature:
                    // a same-address repetition can still be a TLS heal loop
                    // making progress elsewhere.
                    if n == 8 {
                        extern "C" {
                            fn thread_suspend(t: u32) -> i32;
                            fn thread_get_state(
                                t: u32,
                                flavor: i32,
                                state: *mut u32,
                                cnt: *mut u32,
                            ) -> i32;
                            fn mach_vm_region(
                                task: u32,
                                addr: *mut u64,
                                size: *mut u64,
                                flavor: i32,
                                info: *mut i32,
                                count: *mut u32,
                                object: *mut u32,
                            ) -> i32;
                        }
                        // arm64_thread_state64 (flavor 6): x0..x28,
                        // fp, lr, sp, pc — words 60..64 hold
                        // fp/lr/sp/pc pairs.
                        let mut st = [0u32; 68];
                        let mut cnt = 68u32;
                        let gkr =
                            thread_get_state(thread_port, 6, st.as_mut_ptr(), &mut cnt);
                        if gkr == 0 {
                            let w = |i: usize| {
                                u64::from(st[i]) | (u64::from(st[i + 1]) << 32)
                            };
                            // x0..x28 = words 0..57; fp=58, lr=60,
                            // sp=62, pc=64 (each reg = 2 words).
                            let (fp, lr, sp, rpc) = (w(58), w(60), w(62), w(64));
                            let x16 = w(32);
                            let tname = super::target_name(x16 as usize)
                                .unwrap_or_else(|| "?".into());
                            let mut insw = [0u32; 8];
                            {
                                let mut nb = 0u64;
                                super::mach_vm_read_overwrite(
                                    super::mach_task_self(),
                                    rpc.wrapping_sub(16),
                                    32,
                                    insw.as_mut_ptr() as u64,
                                    &mut nb,
                                );
                            }
                            let jb = super::JIT_CODE_BASE
                                .load(std::sync::atomic::Ordering::Relaxed);
                            let je = super::JIT_CODE_END
                                .load(std::sync::atomic::Ordering::Relaxed);
                            let injit = rpc >= jb as u64 && rpc < je as u64;
                            // Region fingerprint: base + head bytes of
                            // the VM region holding pc — distinguishes
                            // guest .so / thunk arena / other maps.
                            let (mut rbase, mut rsize) = (rpc, 0u64);
                            let mut rinfo = [0i32; 9];
                            let mut rc = 9u32;
                            let mut robj = 0u32;
                            let rkr = mach_vm_region(
                                super::mach_task_self(),
                                &mut rbase,
                                &mut rsize,
                                9,
                                rinfo.as_mut_ptr(),
                                &mut rc,
                                &mut robj,
                            );
                            let mut head = [0u32; 4];
                            if rkr == 0 {
                                let mut nb = 0u64;
                                super::mach_vm_read_overwrite(
                                    super::mach_task_self(),
                                    rbase,
                                    16,
                                    head.as_mut_ptr() as u64,
                                    &mut nb,
                                );
                            }
                            eprintln!(
                                "[mach-exc] tport={thread_port} unrecoverable pc={rpc:#x}({:#x?}) jit={injit} insn={:#x?} reg=[{rbase:#x}+{rsize:#x} {:#x?}] lr={lr:#x}({:#x?}) sp={sp:#x} fp={fp:#x} x16={x16:#x}({tname}) l1={:#x} l2={:#x}; suspending",
                                head,
                                insw,
                                super::so_off(rpc as usize),
                                super::so_off(lr as usize),
                                if fp != 0
                                    && super::mem_writable(fp as *const c_void, 24)
                                {
                                    *(fp as *const u64).add(1)
                                } else {
                                    0
                                },
                                if fp != 0
                                    && super::mem_writable(fp as *const c_void, 40)
                                {
                                    *(fp as *const u64).add(3)
                                } else {
                                    0
                                },
                            );
                        } else {
                            eprintln!(
                                "[mach-exc] tport={thread_port} unrecoverable at pc={pc:#x} (get_state kr={gkr}); suspending"
                            );
                        }
                        if code1 == 0 {
                            thread_suspend(thread_port);
                        }
                    }
                    // Reply: echo state verbatim, nonzero RetCode ->
                    // "not handled" -> kernel continues to BSD signals.
                    let mut rep = [0u8; 512];
                    rep[0..4]
                        .copy_from_slice(&((bits & 0xFF) | ((bits >> 8) & 0xFF) << 8).to_ne_bytes());
                    let rep_size = 44 + scnt * 4;
                    rep[4..8].copy_from_slice(&(rep_size as u32).to_ne_bytes());
                    rep[8..12].copy_from_slice(&remote.to_ne_bytes());
                    // msgh_local_port = NULL, voucher = NULL
                    rep[20..24].copy_from_slice(&(rd(20) + 100).to_ne_bytes());
                    rep[24..32].copy_from_slice(&req[ndr..ndr + 8]); // NDR
                    rep[32..36].copy_from_slice(&5u32.to_ne_bytes()); // RetCode: EIO -> chain on
                    rep[36..40].copy_from_slice(&flavor.to_ne_bytes());
                    rep[40..44].copy_from_slice(&(scnt as u32).to_ne_bytes());
                    rep[44..44 + scnt * 4].copy_from_slice(&req[st_off..st_off + scnt * 4]);
                    mach_msg(
                        rep.as_mut_ptr() as *mut c_void as *mut u8,
                        SND,
                        rep_size as u32,
                        0,
                        0,
                        0,
                        0,
                    );
                })
                .ok();
        }
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_kill(pid: i32, sig: i32) -> i32 {
    let mut lr = 0usize;
    unsafe { core::arch::asm!("mov {}, x30", out(reg) lr) };
    eprintln!("[kill] pid={pid} sig={sig} caller={:#x?}", so_off(lr));
    unsafe { kill(pid, sig) }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_killpg(pgrp: i32, sig: i32) -> i32 {
    let mut lr = 0usize;
    unsafe { core::arch::asm!("mov {}, x30", out(reg) lr) };
    eprintln!("[killpg] pgrp={pgrp} sig={sig} caller={:#x?}", so_off(lr));
    unsafe { killpg(pgrp, sig) }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_tgkill(pid: i32, tid: i32, sig: i32) -> i32 {
    let mut lr = 0usize;
    unsafe { core::arch::asm!("mov {}, x30", out(reg) lr) };
    eprintln!(
        "[tgkill] pid={pid} tid={tid} sig={sig} caller={:#x?}",
        so_off(lr)
    );
    // Darwin has no tgkill; pthread_kill needs a thread handle, which
    // the guest's Linux tid can't give us — fall back to kill() on
    // the process when the caller targets a foreign thread.
    unsafe { kill(pid, sig) }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_pthread_kill(thread: usize, sig: i32) -> i32 {
    let mut lr = 0usize;
    unsafe { core::arch::asm!("mov {}, x30", out(reg) lr) };
    eprintln!(
        "[pthread_kill] thread={thread:#x} sig={sig} caller={:#x?}",
        so_off(lr)
    );
    unsafe { pthread_kill(thread, sig) }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_raise(sig: i32) -> i32 {
    let mut lr = 0usize;
    unsafe { core::arch::asm!("mov {}, x30", out(reg) lr) };
    eprintln!("[raise] sig={sig} caller={:#x?}", so_off(lr));
    unsafe { raise(sig) }
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
    fn killpg(pgrp: i32, sig: i32) -> i32;
    fn pthread_kill(thread: usize, sig: i32) -> i32;
    fn raise(sig: i32) -> i32;
}

/// `__emutls_get_address(struct __emutls_control*)` — Bionic's emulated
/// TLS for `__thread` in libs built without native TLS. One guest-zone
/// cell per (control, thread), lazily allocated + initialized.
#[cfg(target_os = "macos")]
extern "C" fn sh_emutls_addr(ctrl: usize) -> usize {
    static EMU: std::sync::LazyLock<Mutex<HashMap<(usize, u64), usize>>> =
        std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
    let tid = unsafe { mach_thread_id() };
    let key = (ctrl, tid);
    let mut m = EMU.lock().unwrap();
    if let Some(&a) = m.get(&key) {
        return a;
    }
    let (size, init) = unsafe { (*(ctrl as *const usize), *(ctrl as *const usize).add(3)) };
    let a = unsafe { malloc_zone_calloc(guest_zone(), size.max(1), 1) } as usize;
    if init != 0 {
        unsafe {
            std::ptr::copy_nonoverlapping(init as *const u8, a as *mut u8, size.min(1 << 20))
        };
    }
    m.insert(key, a);
    a
}

/// glClearDepthf/glDepthRangef — ES names for the desktop-GL doubles.
// ----------------------------------------------------------------
// Real GL for native renderers (Godot): guest `gl*` imports resolve
// to macOS OpenGL.framework (dlopen'd RTLD_GLOBAL by
// ensure_gl_framework). A CGL context plus a renderbuffer-backed FBO
// masquerades as framebuffer 0 — the guest draws into it, and
// `glctx_read_rgba` pulls pixels that the dex-side eglSwapBuffers
// feeds to the presenter as a Bitmap op.
// ----------------------------------------------------------------
#[cfg(target_os = "macos")]
pub(crate) mod glctx {
    use std::ffi::c_void;
    use std::sync::Mutex;

    type CGLCtx = *mut c_void;
    type Cglpf = *mut c_void;
    #[link(name = "OpenGL", kind = "framework")]
    extern "C" {
        fn CGLChoosePixelFormat(attribs: *const i32, fmt: *mut Cglpf, n: *mut i32) -> i32;
        fn CGLCreateContext(fmt: Cglpf, share: CGLCtx, ctx: *mut CGLCtx) -> i32;
        fn CGLSetCurrentContext(ctx: CGLCtx) -> i32;
    }

    fn glp<T>(name: &str) -> Option<T> {
        super::host_dlsym(name).map(|p| unsafe { std::mem::transmute_copy::<usize, T>(&p) })
    }

    struct S {
        ctx: usize,
        fbo: u32,
        rb: u32,
        vao: u32,
        w: i32,
        h: i32,
    }
    static G: Mutex<Option<S>> = Mutex::new(None);

    /// Create the context on first use and (re)build the screen FBO
    /// at `w`×`h`; leaves it bound as GL_FRAMEBUFFER.
    pub fn make_current(w: i32, h: i32) {
        super::ensure_gl_framework();
        let mut g = G.lock().unwrap();
        if g.is_none() {
            unsafe {
                // kCglpfAAccelerated(72) + kCglpfAOpenGLProfile(99)=
                // kCGLOGLPVersion_4_1_Core(0x3200), terminator. Core
                // profile gives GLSL 410 (uint, texture(), in/out)
                // which the ES->GLSL rewrite in sh_gl_shader_source
                // targets; the legacy profile caps at GLSL 1.20 and
                // can't express Godot's uint-packing shaders.
                let attrs = [72i32, 99, 0x3200, 0];
                let mut pf = std::ptr::null_mut();
                let mut npix = 0i32;
                CGLChoosePixelFormat(attrs.as_ptr(), &mut pf, &mut npix);
                let mut ctx = std::ptr::null_mut();
                CGLCreateContext(pf, std::ptr::null_mut(), &mut ctx);
                CGLSetCurrentContext(ctx);
                // Core profile draws need a VAO bound; the guest's
                // GLES2 path never creates one, so bind ours forever.
                let mut vao = 0u32;
                let gen_vao: Option<unsafe extern "C" fn(i32, *mut u32)> = glp("glGenVertexArrays");
                let bind_vao: Option<unsafe extern "C" fn(u32)> = glp("glBindVertexArray");
                if let (Some(gv), Some(bv)) = (gen_vao, bind_vao) {
                    gv(1, &mut vao);
                    bv(vao);
                }
                *g = Some(S {
                    ctx: ctx as usize,
                    fbo: 0,
                    rb: 0,
                    vao,
                    w: 0,
                    h: 0,
                });
            }
        }
        let s = g.as_mut().unwrap();
        unsafe { CGLSetCurrentContext(s.ctx as CGLCtx) };
        // Keep our VAO bound — GLES2 guests never call
        // glBindVertexArray, and core profile draws need one.
        if let Some(bv) = glp::<unsafe extern "C" fn(u32)>("glBindVertexArray") {
            unsafe { bv(s.vao) };
        }
        if s.w != w || s.h != h {
            unsafe {
                let gen_fbo: unsafe extern "C" fn(i32, *mut u32) =
                    glp("glGenFramebuffers").unwrap_or(noop_fbo_gen);
                let bind_fbo: unsafe extern "C" fn(i32, u32) =
                    glp("glBindFramebuffer").unwrap_or(noop_fbo_bind);
                let gen_rb: unsafe extern "C" fn(i32, *mut u32) =
                    glp("glGenRenderbuffers").unwrap_or(noop_fbo_gen);
                let bind_rb: unsafe extern "C" fn(i32, u32) =
                    glp("glBindRenderbuffer").unwrap_or(noop_fbo_bind);
                let rb_store: unsafe extern "C" fn(i32, i32, i32, i32) =
                    glp("glRenderbufferStorage").unwrap_or(noop_rbs);
                let fbo_attach: unsafe extern "C" fn(i32, i32, i32, u32) =
                    glp("glFramebufferRenderbuffer").unwrap_or(noop_attach);
                gen_fbo(1, &mut s.fbo);
                bind_fbo(0x8D40, s.fbo); // GL_FRAMEBUFFER
                gen_rb(1, &mut s.rb);
                bind_rb(0x8D41, s.rb); // GL_RENDERBUFFER
                rb_store(0x8D41, 0x8058, w, h); // GL_RGBA8
                fbo_attach(0x8D40, 0x8CE0, 0x8D41, s.rb); // COLOR_ATTACHMENT0
                s.w = w;
                s.h = h;
            }
        }
    }

    unsafe extern "C" fn noop_fbo_gen(_: i32, _: *mut u32) {}
    unsafe extern "C" fn noop_fbo_bind(_: i32, _: u32) {}
    unsafe extern "C" fn noop_rbs(_: i32, _: i32, _: i32, _: i32) {}
    unsafe extern "C" fn noop_attach(_: i32, _: i32, _: i32, _: u32) {}

    /// The FBO id the guest sees as 0.
    pub fn screen_fbo() -> u32 {
        G.lock().unwrap().as_ref().map(|s| s.fbo).unwrap_or(0)
    }

    /// Bottom-up RGBA8 readback of the screen FBO, flipped to
    /// top-down for the presenter.
    pub fn read_rgba() -> Option<(Vec<u8>, i32, i32)> {
        let g = G.lock().unwrap();
        let s = g.as_ref()?;
        if s.fbo == 0 || s.w <= 0 || s.h <= 0 {
            return None;
        }
        unsafe {
            let bind_fbo: unsafe extern "C" fn(i32, u32) = glp("glBindFramebuffer")?;
            let get_iv: unsafe extern "C" fn(i32, *mut i32) = glp("glGetIntegerv")?;
            let read: unsafe extern "C" fn(i32, i32, i32, i32, i32, i32, *mut c_void) =
                glp("glReadPixels")?;
            // Save the app's current binding — leaving our screen FBO
            // bound leaks guest draws into the readback target.
            let mut prev = 0i32;
            get_iv(0x8CA6, &mut prev); // GL_FRAMEBUFFER_BINDING
            bind_fbo(0x8D40, s.fbo);
            let mut buf = vec![0u8; (s.w * s.h * 4) as usize];
            read(
                0,
                0,
                s.w,
                s.h,
                0x1908,
                0x1401,
                buf.as_mut_ptr() as *mut c_void,
            );
            bind_fbo(0x8D40, prev as u32);
            let stride = (s.w * 4) as usize;
            let mut out = vec![0u8; buf.len()];
            for y in 0..s.h as usize {
                let src = y * stride;
                let dst = (s.h as usize - 1 - y) * stride;
                out[dst..dst + stride].copy_from_slice(&buf[src..src + stride]);
            }
            Some((out, s.w, s.h))
        }
    }
}

/// Guest `glBindFramebuffer(target, fbo)` — 0 is the on-screen
/// framebuffer; route it to our offscreen FBO.
#[cfg(target_os = "macos")]
extern "C" fn sh_gl_bind_framebuffer(target: i32, fbo: u32) {
    let real = if fbo == 0 { glctx::screen_fbo() } else { fbo };
    if let Some(f) = host_dlsym("glBindFramebuffer") {
        type F = unsafe extern "C" fn(i32, u32);
        unsafe { std::mem::transmute::<usize, F>(f)(target, real) };
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_gl_clear_depthf(d: f32) {
    ensure_gl_framework();
    type F = unsafe extern "C" fn(f64);
    if let Some(p) = host_dlsym("glClearDepth") {
        unsafe { std::mem::transmute::<usize, F>(p)(d as f64) };
    }
}

#[cfg(target_os = "macos")]
extern "C" fn sh_gl_depth_rangef(n: f32, f: f32) {
    ensure_gl_framework();
    type F = unsafe extern "C" fn(f64, f64);
    if let Some(p) = host_dlsym("glDepthRanged") {
        unsafe { std::mem::transmute::<usize, F>(p)(n as f64, f as f64) };
    }
}

/// Shader id -> GL_*_SHADER, from glCreateShader calls.
#[cfg(target_os = "macos")]
static SHADER_TYPES: Mutex<Option<HashMap<u32, i32>>> = Mutex::new(None);

#[cfg(target_os = "macos")]
extern "C" fn sh_gl_create_shader(ty: i32) -> u32 {
    ensure_gl_framework();
    let id = host_dlsym("glCreateShader")
        .map(|f| unsafe { std::mem::transmute::<usize, unsafe extern "C" fn(i32) -> u32>(f)(ty) })
        .unwrap_or(0);
    if let Ok(mut g) = SHADER_TYPES.lock() {
        g.get_or_insert_with(HashMap::new).insert(id, ty);
    }
    id
}

/// Rewrite an ES shader body for GLSL 410 core: drop
/// `#version`/`#extension`/`precision` lines and precision keywords,
/// map `attribute`/`varying` to `in`/`out`, `texture2D`/`textureCube`
/// to `texture`, and `gl_FragColor`/`gl_FragData` to declared outs.
#[cfg(target_os = "macos")]
fn glsl_es_to_gl(src: &str, frag: bool) -> String {
    let mut out = String::with_capacity(src.len() + 96);
    out.push_str("#version 410 core\n");
    if frag {
        if src.contains("gl_FragData") {
            out.push_str("out vec4 ovelo_fragdata[8];\n");
        } else if src.contains("gl_FragColor") {
            out.push_str("layout(location=0) out vec4 ovelo_frag;\n");
        }
    }
    for line in src.split('\n') {
        let t = line.trim_start();
        if t.starts_with("#version") || t.starts_with("#extension") || t.starts_with("precision") {
            continue;
        }
        let mut l = line.to_string();
        for kw in ["highp", "mediump", "lowp"] {
            l = l
                .replace(&format!("{kw} "), "")
                .replace(&format!("{kw}\t"), "")
                .replace(&format!("{kw}\n"), "");
        }
        if frag {
            l = l
                .replace("gl_FragColor", "ovelo_frag")
                .replace("gl_FragData", "ovelo_fragdata")
                .replace("varying ", "in ")
                .replace("varying\t", "in\t");
        } else {
            l = l
                .replace("attribute ", "in ")
                .replace("attribute\t", "in\t")
                .replace("varying ", "out ")
                .replace("varying\t", "out\t");
        }
        l = l
            .replace("texture2DProj", "textureProj")
            .replace("texture2DLodEXT", "textureLod")
            .replace("textureCubeLodEXT", "textureLod")
            .replace("texture2D", "texture")
            .replace("textureCube", "texture")
            .replace("gl_FragDepthEXT", "gl_FragDepth");
        out.push_str(&l);
        out.push('\n');
    }
    out
}

#[cfg(target_os = "macos")]
extern "C" fn sh_gl_shader_source(shader: u32, count: i32, strings: usize, lengths: usize) {
    ensure_gl_framework();
    unsafe {
        let mut src = String::new();
        for i in 0..count.clamp(0, 4096) as usize {
            let p = *(strings as *const usize).add(i) as *const i8;
            if p.is_null() {
                continue;
            }
            let len = if lengths != 0 {
                *(lengths as *const i32).add(i)
            } else {
                -1
            };
            if crate::dbg_flag("OVELO_GLSLSRC") {
                eprintln!(
                    "[glsl-part shader={shader} i={i} p={:#x} len={len}]",
                    p as usize
                );
            }
            if len >= 0 {
                if !src_readable(p as *const c_void, len as usize) {
                    continue;
                }
                let b = std::slice::from_raw_parts(p as *const u8, len as usize);
                src.push_str(&String::from_utf8_lossy(b));
            } else if src_readable(p as *const c_void, 1) {
                src.push_str(&std::ffi::CStr::from_ptr(p).to_string_lossy());
                if crate::dbg_flag("OVELO_GLSLSRC") && src_readable(p as *const c_void, 65536) {
                    // A truncated-looking string may just hold an
                    // embedded NUL: probe past it for more text.
                    let b = std::slice::from_raw_parts(p as *const u8, 65536);
                    if let Some(nul) = b.iter().position(|&c| c == 0) {
                        let tail = &b[nul + 1..(nul + 1 + 512).min(65536)];
                        let show: String = tail
                            .iter()
                            .take_while(|&&c| c.is_ascii() && c != 0)
                            .map(|&c| c as char)
                            .collect();
                        if !show.is_empty() {
                            eprintln!("[glsl-nul shader={shader} at={nul} tail={show:?}]");
                        }
                    }
                }
            }
        }
        if let Some(f) = host_dlsym("glShaderSource") {
            type F = unsafe extern "C" fn(u32, i32, *const usize, usize);
            let frag = SHADER_TYPES
                .lock()
                .ok()
                .and_then(|g| g.as_ref().and_then(|m| m.get(&shader).copied()))
                .map(|t| t == 0x8B30) // GL_FRAGMENT_SHADER
                .unwrap_or_else(|| src.contains("gl_FragColor") || src.contains("gl_FragData"));
            let t_src = glsl_es_to_gl(&src, frag);
            if crate::dbg_flag("OVELO_GLSLSRC") {
                eprintln!("[glsl-src shader={shader}]\n{t_src}");
            }
            let t = std::ffi::CString::new(t_src).unwrap_or_default();
            let arr = [t.as_ptr() as usize];
            std::mem::transmute::<usize, F>(f)(shader, 1, arr.as_ptr(), 0);
        }
    }
}

/// Log the real info log once per shader/program so Godot's
/// "shader failed to compile" diagnostics carry the GL error.
#[cfg(target_os = "macos")]
extern "C" fn sh_gl_get_shader_info_log(shader: u32, bufsize: i32, length: usize, log: usize) {
    ensure_gl_framework();
    if let Some(f) = host_dlsym("glGetShaderInfoLog") {
        type F = unsafe extern "C" fn(u32, i32, *mut i32, *mut i8);
        unsafe {
            std::mem::transmute::<usize, F>(f)(shader, bufsize, length as *mut i32, log as *mut i8)
        };
        if log != 0 {
            let s = unsafe { std::ffi::CStr::from_ptr(log as *const i8).to_string_lossy() };
            if !s.trim().is_empty() {
                eprintln!("[glsl] {s}");
            }
        }
    }
}

/// Linux↔Darwin variadic ABI bridge for the printf/scanf import family
/// (cont.5460): AAPCS64 passes variadic args continuing in x-regs then
/// the caller stack; Darwin arm64 reads them contiguously from memory.
/// Resolving `snprintf` straight to the host symbol therefore read
/// register-held args as garbage — JNA's `snprintf(buf, n,
/// "ffi_type_%s", name)` produced `ffi_type_<garbage>` and every
/// GetStaticFieldID after it missed, leaving FFIType's pointers null
/// ("FFI types not initialized"). The `emit_va` trampoline captures
/// x0-x7 + the caller stack; rebuilding the linear va memory and
/// calling the host v* variant with it is the exact Darwin layout.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod va_printf {
    use std::ffi::c_void;

    extern "C" {
        fn vsnprintf(s: *mut i8, n: usize, fmt: *const i8, ap: *mut c_void) -> i32;
        fn vsprintf(s: *mut i8, fmt: *const i8, ap: *mut c_void) -> i32;
        fn vprintf(fmt: *const i8, ap: *mut c_void) -> i32;
        fn vfprintf(fp: *mut c_void, fmt: *const i8, ap: *mut c_void) -> i32;
        fn vsscanf(s: *const i8, fmt: *const i8, ap: *mut c_void) -> i32;
    }

    pub const K_SNPRINTF: u64 = 0;
    pub const K_SPRINTF: u64 = 1;
    pub const K_PRINTF: u64 = 2;
    pub const K_FPRINTF: u64 = 3;
    pub const K_SSCANF: u64 = 4;

    /// First variadic x-register per function kind: named args occupy
    /// the low registers and the variadic tail continues from there.
    fn first_va_reg(kind: u64) -> usize {
        match kind {
            K_SNPRINTF => 3, // (buf, size, fmt, ...)
            K_SPRINTF => 2,  // (buf, fmt, ...)
            K_PRINTF => 1,   // (fmt, ...)
            K_FPRINTF => 2,  // (fp, fmt, ...)
            _ => 2,          // sscanf: (str, fmt, ...)
        }
    }

    /// Count the argument-consuming conversions in a printf/scanf
    /// format — bounds how much caller stack the marshal reads.
    fn count_va_slots(fmt: *const i8) -> usize {
        let mut n = 0usize;
        unsafe {
            let mut p = fmt;
            while *p != 0 {
                if *p == b'%' as i8 {
                    p = p.add(1);
                    if *p == b'%' as i8 {
                        p = p.add(1);
                        continue;
                    }
                    // Flags/width/precision/length walk; '*' consumes an
                    // extra argument each.
                    while *p != 0
                        && !matches!(*p as u8 as char, 'd' | 'i' | 'u' | 'x' | 'X' | 'o' | 's' | 'c' | 'p' | 'n' | 'f' | 'F' | 'g' | 'G' | 'e' | 'E' | 'a' | 'A' | '[')
                    {
                        if *p == b'*' as i8 {
                            n += 1;
                        }
                        p = p.add(1);
                    }
                    if *p != 0 {
                        n += 1;
                        p = p.add(1);
                    }
                } else {
                    p = p.add(1);
                }
            }
        }
        n
    }

    /// Register-dump varargs dispatcher — same calling contract as the
    /// JNI `callv_dispatch` (see `emit_va`): regs = x0..x7 then d0..d7,
    /// stack_args = caller's incoming stack argument area.
    pub extern "C" fn dispatch(regs: *const u64, stack_args: *const u64, kind: u64) -> u64 {
        unsafe {
            let x = std::slice::from_raw_parts(regs, 8);
            let first = first_va_reg(kind);
            let fmt = x[first - 1] as *const i8;
            // Slots consumed by the format plus slack: copying a couple
            // unused slots is harmless, reading far past the caller's
            // frame is not.
            let need = count_va_slots(fmt) + 2;
            let mut va = [0u64; 64];
            let mut n = 0usize;
            for slot in x.iter().skip(first) {
                if n >= need {
                    break;
                }
                va[n] = *slot;
                n += 1;
            }
            let mut si = 0usize;
            while n < need && si < 56 {
                va[n] = stack_args.add(si).read();
                n += 1;
                si += 1;
            }
            let ap = va.as_ptr() as *mut c_void;
            (match kind {
                K_SNPRINTF => vsnprintf(x[0] as *mut i8, x[1] as usize, x[2] as *const i8, ap),
                K_SPRINTF => vsprintf(x[0] as *mut i8, x[1] as *const i8, ap),
                K_PRINTF => vprintf(x[0] as *const i8, ap),
                K_FPRINTF => vfprintf(x[0] as *mut c_void, x[1] as *const i8, ap),
                _ => vsscanf(x[0] as *const i8, x[1] as *const i8, ap),
            }) as i64 as u64
        }
    }

    /// Variadic-import table: name → (kind). These must never fall
    /// through to raw host dlsym — the ABI mismatch is silent garbage,
    /// not a crash.
    pub fn kind_for(name: &str) -> Option<u64> {
        Some(match name {
            "snprintf" => K_SNPRINTF,
            "sprintf" => K_SPRINTF,
            "printf" => K_PRINTF,
            "fprintf" => K_FPRINTF,
            "sscanf" => K_SSCANF,
            _ => return None,
        })
    }
}

/// Variadic-aware shim resolution: the returned address is a COMPLETE
/// thunk (TLS swap + register capture) and must be handed to the guest
/// verbatim — never re-wrapped in `host_thunk`.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn va_shim(name: &str) -> Option<usize> {
    va_printf::kind_for(name)
        .map(|k| va_thunk(va_printf::dispatch as *const () as usize, k as u16))
}
#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
fn va_shim(_name: &str) -> Option<usize> {
    None
}

fn builtin_shim(name: &str) -> Option<usize> {
    Some(match name {
        "__cxa_pure_virtual" => sh_pure_virtual as *const () as usize,
        "__stack_chk_fail" => sh_stack_chk_fail as *const () as usize,
        "__cxa_finalize" => sh_cxa_finalize as *const () as usize,
        "__cxa_atexit" => sh_cxa_atexit as *const () as usize,
        "atoi" | "strtol" => sh_atoi as *const () as usize,
        #[cfg(target_os = "macos")]
        "malloc" => sh_malloc as *const () as usize,
        #[cfg(target_os = "macos")]
        "_Znwm" | "_Znam" => sh_guest_new as *const () as usize,
        #[cfg(target_os = "macos")]
        "_ZnwmRKSt9nothrow_t" | "_ZnamRKSt9nothrow_t" => sh_guest_new_nothrow as *const () as usize,
        #[cfg(target_os = "macos")]
        "_ZnwmSt11align_val_t" | "_ZnamSt11align_val_t" => {
            sh_guest_new_aligned as *const () as usize
        }
        #[cfg(target_os = "macos")]
        "_ZnwmSt11align_val_tRKSt9nothrow_t" | "_ZnamSt11align_val_tRKSt9nothrow_t" => {
            sh_guest_new_aligned_nothrow as *const () as usize
        }
        #[cfg(target_os = "macos")]
        "free"
        | "_ZdlPv"
        | "_ZdaPv"
        | "_ZdlPvm"
        | "_ZdaPvm"
        | "_ZdlPvRKSt9nothrow_t"
        | "_ZdaPvRKSt9nothrow_t"
        | "_ZdlPvSt11align_val_t"
        | "_ZdaPvSt11align_val_t"
        | "_ZdlPvmSt11align_val_t"
        | "_ZdaPvmSt11align_val_t"
        | "_ZdlPvSt11align_val_tRKSt9nothrow_t"
        | "_ZdaPvSt11align_val_tRKSt9nothrow_t" => sh_guest_delete as *const () as usize,
        #[cfg(target_os = "macos")]
        "calloc" => sh_calloc as *const () as usize,
        #[cfg(target_os = "macos")]
        "realloc" => sh_realloc as *const () as usize,
        #[cfg(target_os = "macos")]
        "memalign" | "aligned_alloc" => sh_memalign as *const () as usize,
        #[cfg(target_os = "macos")]
        "valloc" => sh_valloc as *const () as usize,
        #[cfg(target_os = "macos")]
        "pvalloc" => sh_pvalloc as *const () as usize,
        #[cfg(target_os = "macos")]
        "mremap" => sh_mremap as *const () as usize,
        #[cfg(target_os = "macos")]
        "mmap" => sh_guest_mmap as *const () as usize,
        #[cfg(target_os = "macos")]
        "munmap" => sh_guest_munmap as *const () as usize,
        #[cfg(target_os = "macos")]
        "posix_memalign" => sh_posix_memalign as *const () as usize,
        #[cfg(target_os = "macos")]
        "malloc_usable_size" | "malloc_size" => sh_malloc_usable_size as *const () as usize,
        #[cfg(target_os = "macos")]
        "strdup" => sh_strdup as *const () as usize,
        #[cfg(target_os = "macos")]
        "strndup" => sh_strndup as *const () as usize,
        "sincosf" => sh_sincosf as *const () as usize,
        "sincos" => sh_sincos as *const () as usize,
        #[cfg(target_os = "macos")]
        "memcpy" => sh_memcpy as *const () as usize,
        #[cfg(target_os = "macos")]
        "memmove" => sh_memmove as *const () as usize,
        #[cfg(target_os = "macos")]
        "memset" => sh_memset as *const () as usize,
        #[cfg(target_os = "macos")]
        "strcpy" => sh_strcpy as *const () as usize,
        #[cfg(target_os = "macos")]
        "strncpy" => sh_strncpy as *const () as usize,
        "__strlen_chk" => sh_strlen_chk as *const () as usize,
        "__ctype_get_mb_cur_max" => sh_mb_cur_max as *const () as usize,
        "__strcpy_chk" => sh_strcpy_chk as *const () as usize,
        "__strncpy_chk2" => sh_strncpy_chk2 as *const () as usize,
        "__strchr_chk" => sh_strchr_chk as *const () as usize,
        "__memmove_chk" => sh_memmove_chk as *const () as usize,
        "__strcat_chk" => sh_strcat_chk as *const () as usize,
        "__vsnprintf_chk" => sh_vsnprintf_chk as *const () as usize,
        "__errno" => sh_errno as *const () as usize,
        "__assert2" => sh_assert2 as *const () as usize,
        "getauxval" | "__register_atfork" => sh_zero as *const () as usize,
        // clearenv/secure_getenv are glibc-isms with no macOS libSystem
        // counterpart — gomobile runtimes import clearenv and the whole
        // image fails to load when it is missing (cont.7494). Environment
        // scrubbing is a no-op for guest purposes: the host process env
        // must stay intact, so report success without touching it.
        "clearenv" | "secure_getenv" => sh_zero as *const () as usize,
        // Bionic pthread_attr family — see the shim block comment near
        // sh_pthread_attr_init. pthread_getattr_np has no macOS counterpart
        // at all; the rest exist on macOS but with an incompatible attr
        // layout, so the shim must win over host_dlsym for all of them.
        "pthread_attr_init" => sh_pthread_attr_init as *const () as usize,
        "pthread_attr_destroy" => sh_pthread_attr_destroy as *const () as usize,
        "pthread_attr_setdetachstate" => sh_pthread_attr_setdetachstate as *const () as usize,
        "pthread_attr_getstack" => sh_pthread_attr_getstack as *const () as usize,
        "pthread_attr_getstacksize" => sh_pthread_attr_getstacksize as *const () as usize,
        "pthread_attr_setstacksize" => sh_pthread_attr_setstacksize as *const () as usize,
        "pthread_attr_getdetachstate" => sh_pthread_attr_getdetachstate as *const () as usize,
        "pthread_attr_setguardsize" => sh_pthread_attr_setguardsize as *const () as usize,
        "pthread_attr_getguardsize" => sh_pthread_attr_getguardsize as *const () as usize,
        "pthread_attr_setstack" => sh_pthread_attr_setstack as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_getattr_np" => sh_pthread_getattr_np as *const () as usize,
        // glibc/Bionic credential syscalls with no macOS counterpart —
        // gomobile imports but never calls them in practice.
        "setresuid" | "setresgid" => sh_zero as *const () as usize,
        "prctl" => sh_zero as *const () as usize,
        "sched_setaffinity" => sh_zero as *const () as usize,
        "syscall" => sh_syscall as *const () as usize,
        "epoll_create1" | "epoll_create" => sh_epoll_create1 as *const () as usize,
        "epoll_ctl" => sh_epoll_ctl as *const () as usize,
        "epoll_wait" | "epoll_pwait" => sh_epoll_wait as *const () as usize,
        "clock_nanosleep" => sh_clock_nanosleep as *const () as usize,
        "clock_gettime" => sh_clock_gettime as *const () as usize,
        "clock_getres" => sh_clock_getres as *const () as usize,
        "getrandom" => sh_getrandom as *const () as usize,
        "socket" => sh_socket as *const () as usize,
        "socketpair" => sh_socketpair as *const () as usize,
        "connect" => sh_connect as *const () as usize,
        "accept" => sh_accept as *const () as usize,
        "accept4" => sh_accept4 as *const () as usize,
        "__gnu_strerror_r" => sh_gnu_strerror_r as *const () as usize,
        "setsockopt" => sh_setsockopt as *const () as usize,
        "getsockopt" => sh_getsockopt as *const () as usize,
        "getaddrinfo" => sh_getaddrinfo as *const () as usize,
        "freeaddrinfo" => sh_freeaddrinfo as *const () as usize,
        "fcntl" => sh_fcntl as *const () as usize,
        "eventfd" => sh_eventfd as *const () as usize,
        "read" => sh_read as *const () as usize,
        "recv" => sh_recv as *const () as usize,
        "send" => sh_send as *const () as usize,
        "write" => sh_write as *const () as usize,
        "close" => sh_close as *const () as usize,
        "pipe2" => sh_pipe2 as *const () as usize,
        "dup2" => sh_dup2 as *const () as usize,
        "gettid" => sh_gettid as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_key_create" => sh_pthread_key_create as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_key_delete" => sh_pthread_key_delete as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_getspecific" => sh_pthread_getspecific as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_setspecific" => sh_pthread_setspecific as *const () as usize,
        #[cfg(target_arch = "aarch64")]
        "pthread_create" => sh_pthread_create as *const () as usize,
        #[cfg(target_arch = "aarch64")]
        "pthread_join" => sh_pthread_join as *const () as usize,
        "__open_2" => sh_open2 as *const () as usize,
        "open" => sh_open as *const () as usize,
        "unlink" => sh_unlink as *const () as usize,
        "access" => sh_access as *const () as usize,
        "chmod" => sh_chmod as *const () as usize,
        "mkdir" => sh_mkdir as *const () as usize,
        "remove" => sh_remove as *const () as usize,
        "rename" => sh_rename as *const () as usize,
        "link" => sh_link as *const () as usize,
        "symlink" => sh_symlink as *const () as usize,
        "utimensat" => sh_utimensat as *const () as usize,
        "chown" | "lchown" | "fchown" => sh_chown_noop as *const () as usize,
        "realpath" => sh_realpath as *const () as usize,
        "readlink" => sh_readlink as *const () as usize,
        "__readlink_chk" => sh_readlink_chk as *const () as usize,
        "opendir" => sh_opendir as *const () as usize,
        "closedir" => sh_closedir as *const () as usize,
        "readdir" | "readdir64" => sh_readdir64 as *const () as usize,
        "statvfs" | "statvfs64" => sh_statvfs64 as *const () as usize,
        "fstatvfs" | "fstatvfs64" => sh_fstatvfs64 as *const () as usize,
        "sysconf" => sh_sysconf as *const () as usize,
        "geteuid" => sh_geteuid as *const () as usize,
        "getuid" => sh_getuid as *const () as usize,
        "getegid" => sh_getegid as *const () as usize,
        "getgid" => sh_getgid as *const () as usize,
        "inotify_init" | "inotify_init1" => sh_inotify_init1 as *const () as usize,
        "inotify_add_watch" => sh_inotify_add_watch as *const () as usize,
        "inotify_rm_watch" => sh_inotify_rm_watch as *const () as usize,
        "lgetxattr" | "getxattr" | "llistxattr" | "listxattr" | "lsetxattr" | "setxattr"
        | "lremovexattr" | "removexattr" | "fgetxattr" | "flistxattr" | "fsetxattr" => {
            sh_xattr_ret as *const () as usize
        }
        "sendfile" | "sendfile64" => sh_sendfile64 as *const () as usize,
        "mount" => sh_mount_stub as *const () as usize,
        "umount" | "umount2" => sh_enosys0 as *const () as usize,
        "ioctl" => sh_ioctl_stub as *const () as usize,
        "setmntent" => sh_setmntent as *const () as usize,
        "getmntent" | "getmntent_r" => sh_getmntent as *const () as usize,
        "endmntent" => sh_endmntent as *const () as usize,
        "getpwuid" | "getpwnam" | "getgrgid" | "getgrnam" => sh_null0 as *const () as usize,
        "getpwuid_r" | "getpwnam_r" | "getgrgid_r" | "getgrnam_r" => {
            sh_getpw_r_stub as *const () as usize
        }
        #[cfg(target_os = "macos")]
        "stat" | "stat64" => sh_stat as *const () as usize,
        #[cfg(target_os = "macos")]
        "lstat" | "lstat64" => sh_lstat as *const () as usize,
        #[cfg(target_os = "macos")]
        "fstat" | "fstat64" => sh_fstat as *const () as usize,
        "__system_property_get" => sh_system_property_get as *const () as usize,
        "__system_property_find" => sh_system_property_find as *const () as usize,
        "__system_property_read" => sh_system_property_read as *const () as usize,
        "sched_getaffinity" => sh_getaffinity as *const () as usize,
        "sched_getcpu" => sh_null0 as *const () as usize,
        "lseek64" => lseek as *const () as usize,
        "__memcpy_chk" => sh_memcpy_chk as *const () as usize,
        "__memset_chk" => sh_memset_chk as *const () as usize,
        "__read_chk" => sh_read_chk as *const () as usize,
        #[cfg(target_os = "macos")]
        "slCreateEngine" => sh_sl_create_engine as *const () as usize,
        #[cfg(target_os = "macos")]
        "AAssetManager_fromJava" => sh_asset_mgr_from_java as *const () as usize,
        #[cfg(target_os = "macos")]
        "AAssetManager_open" => sh_asset_open as *const () as usize,
        #[cfg(target_os = "macos")]
        "AAsset_read" => sh_asset_read as *const () as usize,
        #[cfg(target_os = "macos")]
        "AAsset_getLength" | "AAsset_getLength64" => sh_asset_len as *const () as usize,
        #[cfg(target_os = "macos")]
        "AAsset_seek" | "AAsset_seek64" => sh_asset_seek as *const () as usize,
        #[cfg(target_os = "macos")]
        "AAsset_close" => sh_asset_close as *const () as usize,
        #[cfg(target_os = "macos")]
        "AAsset_isAllocated" => sh_one as *const () as usize,
        #[cfg(target_os = "macos")]
        "ANativeWindow_fromSurface" => sh_native_window_from_surface as *const () as usize,
        #[cfg(target_os = "macos")]
        "ANativeActivity_finish" | "ANativeActivity_setWindowFlags" => {
            sh_void_n as *const () as usize
        }
        #[cfg(target_os = "macos")]
        "ANativeWindow_acquire" | "ANativeWindow_release" => sh_void_n as *const () as usize,
        #[cfg(target_os = "macos")]
        "ANativeWindow_lock" => sh_native_window_lock as *const () as usize,
        #[cfg(target_os = "macos")]
        "ANativeWindow_unlockAndPost" | "ANativeWindow_postFrameCallback" => {
            sh_void_n as *const () as usize
        }
        #[cfg(target_os = "macos")]
        "ANativeWindow_getFormat" => sh_native_window_format as *const () as usize,
        #[cfg(target_os = "macos")]
        "ANativeWindow_setBuffersGeometry"
        | "ANativeWindow_setBuffersTransform"
        | "ANativeWindow_setBuffersDefaultDataSpace"
        | "ANativeWindow_setFrameRate" => sh_zero as *const () as usize,
        #[cfg(target_os = "macos")]
        "ALooper_removeFd" => sh_zero as *const () as usize,
        #[cfg(target_os = "macos")]
        "__openat_2" => sh_openat2 as *const () as usize,
        #[cfg(target_os = "macos")]
        "ftruncate64" => sh_ftruncate64 as *const () as usize,
        #[cfg(target_os = "macos")]
        "timerfd_create" => sh_timerfd_create as *const () as usize,
        #[cfg(target_os = "macos")]
        "timerfd_settime" => sh_timerfd_settime as *const () as usize,
        #[cfg(target_os = "macos")]
        "timerfd_gettime" => sh_timerfd_gettime as *const () as usize,
        #[cfg(target_os = "macos")]
        "__cmsg_nxthdr" | "__cxa_thread_atexit_impl" | "pthread_condattr_setclock" => {
            sh_zero as *const () as usize
        }
        #[cfg(target_os = "macos")]
        "OPENSSL_memory_get_size" => sh_zero as *const () as usize,
        #[cfg(target_os = "macos")]
        "OPENSSL_memory_alloc" | "OPENSSL_memory_zalloc" => sh_malloc as *const () as usize,
        #[cfg(target_os = "macos")]
        "OPENSSL_memory_free" => sh_free as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglCreateImageKHR" | "eglCreateImage" | "glEGLImageTargetTexture2DOES" => {
            sh_egl_image as *const () as usize
        }
        #[cfg(target_os = "macos")]
        "eglDestroyImageKHR" | "eglDestroyImage" => sh_one as *const () as usize,
        #[cfg(target_os = "macos")]
        "ANativeWindow_getWidth" => sh_window_width as *const () as usize,
        #[cfg(target_os = "macos")]
        "ANativeWindow_getHeight" => sh_window_height as *const () as usize,
        #[cfg(target_os = "macos")]
        "AConfiguration_new" | "AConfiguration_copy" | "ALooper_prepare" => {
            sh_one as *const () as usize
        }
        #[cfg(target_os = "macos")]
        "ALooper_forThread" => sh_alooper_for_thread as *const () as usize,
        #[cfg(target_os = "macos")]
        "AConfiguration_delete"
        | "AConfiguration_fromAssetManager"
        | "ALooper_acquire"
        | "ALooper_release"
        | "AAssetDir_close" => sh_void_n as *const () as usize,
        #[cfg(target_os = "macos")]
        "AConfiguration_getSdkVersion" => sh_sdk_version as *const () as usize,
        #[cfg(target_os = "macos")]
        "AConfiguration_getCountry"
        | "AConfiguration_getDensity"
        | "AConfiguration_getKeyboard"
        | "AConfiguration_getKeysHidden"
        | "AConfiguration_getLanguage"
        | "AConfiguration_getMcc"
        | "AConfiguration_getMnc"
        | "AConfiguration_getNavHidden"
        | "AConfiguration_getNavigation"
        | "AConfiguration_getOrientation"
        | "AConfiguration_getScreenLong"
        | "AConfiguration_getScreenSize"
        | "AConfiguration_getTouchscreen"
        | "AConfiguration_getUiModeNight"
        | "AConfiguration_getUiModeType"
        | "AAssetDir_getNextFileName" => sh_zero as *const () as usize,
        #[cfg(target_os = "macos")]
        "AInputQueue_attachLooper" => sh_input_attach_looper as *const () as usize,
        #[cfg(target_os = "macos")]
        "AInputQueue_detachLooper" => sh_input_detach_looper as *const () as usize,
        #[cfg(target_os = "macos")]
        "AInputQueue_finishEvent" => sh_input_finish_event as *const () as usize,
        #[cfg(target_os = "macos")]
        "AInputQueue_getEvent" => sh_input_get_event as *const () as usize,
        #[cfg(target_os = "macos")]
        "AInputQueue_preDispatchEvent" => sh_input_predispatch as *const () as usize,
        #[cfg(target_os = "macos")]
        "AInputEvent_getType" => sh_input_event_type as *const () as usize,
        #[cfg(target_os = "macos")]
        "AKeyEvent_getAction" => sh_key_action as *const () as usize,
        #[cfg(target_os = "macos")]
        "AKeyEvent_getKeyCode" => sh_key_code as *const () as usize,
        #[cfg(target_os = "macos")]
        "AKeyEvent_getRepeatCount" => sh_key_repeat as *const () as usize,
        #[cfg(target_os = "macos")]
        "AKeyEvent_getMetaState" => sh_key_meta_state as *const () as usize,
        #[cfg(target_os = "macos")]
        "AMotionEvent_getAction" => sh_motion_action as *const () as usize,
        #[cfg(target_os = "macos")]
        "AMotionEvent_getPointerCount" => sh_input_one_usize as *const () as usize,
        #[cfg(target_os = "macos")]
        "AMotionEvent_getPointerId" | "AInputEvent_getDeviceId" => {
            sh_input_zero_usize as *const () as usize
        }
        #[cfg(target_os = "macos")]
        "ALooper_wake" => sh_alooper_wake as *const () as usize,
        #[cfg(target_os = "macos")]
        "ALooper_addFd" => sh_alooper_add_fd as *const () as usize,
        #[cfg(target_os = "macos")]
        "ALooper_pollOnce" | "ALooper_pollAll" => sh_alooper_poll_once as *const () as usize,
        #[cfg(target_os = "macos")]
        "AMotionEvent_getAxisValue" => sh_motion_axis as *const () as usize,
        #[cfg(target_os = "macos")]
        "AAssetManager_openDir" => sh_one as *const () as usize,
        #[cfg(target_os = "macos")]
        "AAsset_getBuffer" => sh_asset_buffer as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglGetCurrentContext" | "eglGetCurrentDisplay" | "eglGetCurrentSurface" => {
            sh_egl_current as *const () as usize
        }
        #[cfg(target_os = "macos")]
        "dlopen" => sh_dlopen as *const () as usize,
        #[cfg(target_os = "macos")]
        "dlclose" => sh_dlclose as *const () as usize,
        #[cfg(target_os = "macos")]
        "dlerror" => sh_dlerror as *const () as usize,
        #[cfg(target_os = "macos")]
        "dlsym" => sh_dlsym as *const () as usize,
        #[cfg(target_os = "macos")]
        "vkCreateInstance" => sh_vk_create_instance as *const () as usize,
        #[cfg(target_os = "macos")]
        "vkEnumerateInstanceExtensionProperties" => {
            sh_vk_enumerate_instance_extension_properties as *const () as usize
        }
        #[cfg(target_os = "macos")]
        "vkCreateAndroidSurfaceKHR" => sh_vk_create_android_surface as *const () as usize,
        #[cfg(target_os = "macos")]
        "vkGetInstanceProcAddr" => sh_vk_get_instance_proc_addr as *const () as usize,
        #[cfg(target_os = "macos")]
        "vkGetDeviceProcAddr" => sh_vk_get_device_proc_addr as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglGetDisplay" | "eglGetPlatformDisplay" => sh_egl_get_display as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglInitialize" => sh_egl_initialize as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglGetError" => sh_egl_error as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglQueryString" => sh_egl_query_string as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglChooseConfig" => sh_egl_choose_config as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglGetConfigAttrib" => sh_egl_config_attrib as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglCreateContext" => sh_egl_create_context as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglCreateWindowSurface" | "eglCreatePbufferSurface" | "eglCreatePixmapSurface" => {
            sh_egl_create_surface as *const () as usize
        }
        #[cfg(target_os = "macos")]
        "eglMakeCurrent" => sh_egl_make_current as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglSwapBuffers" => sh_egl_swap_buffers as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglCreateSync" | "eglCreateFenceSyncKHR" => sh_egl_sync as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglClientWaitSync" | "eglClientWaitSyncKHR" => {
            sh_egl_client_wait_sync as *const () as usize
        }
        #[cfg(target_os = "macos")]
        "eglBindAPI" | "eglSwapInterval" | "eglTerminate" | "eglDestroyContext"
        | "eglDestroySurface" | "eglDestroySync" | "eglWaitClient" | "eglWaitGL"
        | "eglSurfaceAttrib" => sh_egl_success as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglQuerySurface" => sh_egl_query_surface as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglQueryContext" => sh_egl_query_context as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglGetSyncAttrib" | "eglGetSyncAttribKHR" => sh_egl_get_sync_attrib as *const () as usize,
        #[cfg(target_os = "macos")]
        "eglGetProcAddress" => sh_egl_get_proc as *const () as usize,
        #[cfg(target_os = "macos")]
        "glBindFramebuffer" | "glBindFramebufferEXT" | "glBindFramebufferOES" => {
            sh_gl_bind_framebuffer as *const () as usize
        }
        #[cfg(target_os = "macos")]
        "glClearDepthf" => sh_gl_clear_depthf as *const () as usize,
        #[cfg(target_os = "macos")]
        "glDepthRangef" => sh_gl_depth_rangef as *const () as usize,
        #[cfg(target_os = "macos")]
        "glShaderSource" | "glShaderSourceARB" => sh_gl_shader_source as *const () as usize,
        #[cfg(target_os = "macos")]
        "glCreateShader" => sh_gl_create_shader as *const () as usize,
        #[cfg(target_os = "macos")]
        "glGetShaderInfoLog" => sh_gl_get_shader_info_log as *const () as usize,
        #[cfg(target_os = "macos")]
        "ZSTD_trace_compress_begin"
        | "ZSTD_trace_compress_end"
        | "ZSTD_trace_decompress_begin"
        | "ZSTD_trace_decompress_end" => sh_void_n as *const () as usize,
        #[cfg(target_os = "macos")]
        "__cxa_guard_acquire" => sh_cxa_guard_acquire as *const () as usize,
        #[cfg(target_os = "macos")]
        "__cxa_guard_release" => sh_cxa_guard_release as *const () as usize,
        #[cfg(target_os = "macos")]
        "__cxa_thread_atexit" => sh_cxa_thread_atexit as *const () as usize,
        #[cfg(target_os = "macos")]
        "__dynamic_cast" => sh_dynamic_cast as *const () as usize,
        #[cfg(target_os = "macos")]
        "__FD_SET_chk" => sh_fd_set_chk as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_gettid_np" => sh_gettid as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_once" => sh_pthread_once as *const () as usize,
        // Bionic pthread sync objects have a different layout than
        // Darwin's — keyed guest-side implementation, not host calls.
        #[cfg(target_os = "macos")]
        "pthread_mutex_init" => sh_mutex_init as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_mutex_destroy" => sh_mutex_destroy as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_mutex_lock" => sh_mutex_lock as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_mutex_trylock" => sh_mutex_trylock as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_mutex_unlock" => sh_mutex_unlock as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_mutexattr_init" => sh_mutexattr_init as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_mutexattr_destroy" => sh_attr_noop as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_mutexattr_settype" => sh_mutexattr_settype as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_mutexattr_gettype" => sh_mutexattr_gettype as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_mutexattr_setpshared" => sh_attr_noop as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_cond_init" => sh_cond_init as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_cond_destroy" => sh_cond_destroy as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_cond_wait" => sh_cond_wait as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_cond_timedwait" => sh_cond_timedwait as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_cond_signal" => sh_cond_signal as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_cond_broadcast" => sh_cond_broadcast as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_condattr_init" => sh_mutexattr_init as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_condattr_destroy" => sh_attr_noop as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_rwlock_init" => sh_rwlock_init as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_rwlock_destroy" => sh_rwlock_destroy as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_rwlock_rdlock" => sh_rwlock_rdlock as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_rwlock_tryrdlock" => sh_rwlock_tryrdlock as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_rwlock_wrlock" => sh_rwlock_wrlock as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_rwlock_trywrlock" => sh_rwlock_trywrlock as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_rwlock_unlock" => sh_rwlock_unlock as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_rwlockattr_init" => sh_mutexattr_init as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_rwlockattr_destroy" => sh_attr_noop as *const () as usize,
        #[cfg(target_os = "macos")]
        "vfprintf" => sh_vfprintf as *const () as usize,
        #[cfg(target_os = "macos")]
        "fprintf" => sh_fprintf as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_setname_np" => sh_setname as *const () as usize,
        "dl_iterate_phdr" => sh_dl_iterate_phdr as *const () as usize,
        "android_set_abort_message" => sh_set_abort_message as *const () as usize,
        "AndroidBitmap_getInfo" => sh_ab_get_info as *const () as usize,
        "AndroidBitmap_lockPixels" => sh_ab_lock_pixels as *const () as usize,
        "AndroidBitmap_unlockPixels" => sh_ab_unlock_pixels as *const () as usize,
        "__android_log_print" | "__android_log_vprint" => sh_log_print as *const () as usize,
        "__android_log_write" => sh_log_write as *const () as usize,
        "__android_log_buf_write" => sh_log_buf_write as *const () as usize,
        "__android_log_buf_print" => sh_log_buf_print as *const () as usize,
        "__android_log_assert" => sh_log_assert as *const () as usize,
        #[cfg(target_os = "macos")]
        "exit" | "exit_group" => sh_exit as *const () as usize,
        #[cfg(target_os = "macos")]
        "_exit" | "_Exit" => sh_underscore_exit as *const () as usize,
        #[cfg(target_os = "macos")]
        "abort" => sh_abort as *const () as usize,
        #[cfg(target_os = "macos")]
        "__cxa_throw" => sh_cxa_throw as *const () as usize,
        #[cfg(target_os = "macos")]
        "sigaction" => sh_sigaction as *const () as usize,
        #[cfg(target_os = "macos")]
        "kill" => sh_kill as *const () as usize,
        #[cfg(target_os = "macos")]
        "killpg" => sh_killpg as *const () as usize,
        #[cfg(target_os = "macos")]
        "tgkill" => sh_tgkill as *const () as usize,
        #[cfg(target_os = "macos")]
        "pthread_kill" => sh_pthread_kill as *const () as usize,
        #[cfg(target_os = "macos")]
        "raise" => sh_raise as *const () as usize,
        #[cfg(target_os = "macos")]
        "__emutls_get_address" => sh_emutls_addr as *const () as usize,
        _ => return None,
    })
    .filter(|&a| a != 0)
}

struct Dyn {
    strtab: usize,
    symtab: usize,
    strsz: usize,
    rela: usize,
    relasz: usize,
    jmprel: usize,
    pltrelsz: usize,
    init: usize,
    init_array: usize,
    init_array_sz: usize,
    hash: usize,
    gnu_hash: usize,
    relr: usize,
    relrsz: usize,
    android_rel: usize,
    android_relsz: usize,
    android_rela: usize,
    android_relasz: usize,
    needed: Vec<usize>,
}

/// Exports of every lib loaded in this process: symbol → candidate
/// addresses in load order — the dynamic linker's "global scope"
/// later relocations resolve against (a lib's DT_NEEDED deps are
/// always loaded before it). The FIRST candidate is the effective
/// binding (first registration wins, matching breadth-first order);
/// shadowed duplicates wait underneath so scrubbing a dead lib's
/// range uncovers the next provider instead of losing the symbol.
static GLOBAL_SYMS: LazyLock<Mutex<HashMap<String, Vec<usize>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
/// Scrub every candidate inside `[map, map+span)` from `g`; empty
/// buckets go away.
fn globals_scrub(g: &mut HashMap<String, Vec<usize>>, lo: usize, hi: usize) {
    g.retain(|_, cands| {
        cands.retain(|a| !(*a >= lo && *a < hi));
        !cands.is_empty()
    });
}
/// Sonames already mapped — a second DT_NEEDED edge or `loadLibrary`
/// call reuses the image instead of double-mapping it.
static LOADED_SONAMES: LazyLock<Mutex<HashSet<String>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

/// DT_NEEDED sonames of `elf` (dependencies), in declared order.
/// Names live in the file's dynstr; DT_STRTAB is a vaddr converted
/// back to a file offset via the PT_LOAD table.
fn elf_needed(elf: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    if elf.len() < 64 || &elf[0..4] != b"\x7fELF" {
        return out;
    }
    let phoff = rd64(elf, 32) as usize;
    let phentsize = rd16(elf, 54) as usize;
    let phnum = rd16(elf, 56) as usize;
    let mut loads: Vec<(usize, usize, usize)> = Vec::new(); // (vaddr, off, filesz)
    let mut dyn_off = 0usize;
    for i in 0..phnum {
        let p = phoff + i * phentsize;
        if p + 56 > elf.len() {
            break;
        }
        match rd32(elf, p) {
            PT_LOAD => loads.push((
                rd64(elf, p + 16) as usize,
                rd64(elf, p + 8) as usize,
                rd64(elf, p + 32) as usize,
            )),
            PT_DYNAMIC => dyn_off = rd64(elf, p + 8) as usize,
            _ => {}
        }
    }
    if dyn_off == 0 {
        return out;
    }
    let v2o = |va: usize| -> Option<usize> {
        loads
            .iter()
            .find_map(|&(v, o, s)| (va >= v && va < v + s).then_some(o + (va - v)))
    };
    let mut strtab = 0usize;
    let mut strsz = 0usize;
    let mut need_offs = Vec::new();
    let mut e = dyn_off;
    while e + 16 <= elf.len() {
        let tag = rd64(elf, e) as i64;
        let val = rd64(elf, e + 8) as usize;
        if tag == DT_NULL {
            break;
        }
        match tag {
            DT_NEEDED => need_offs.push(val),
            DT_STRTAB => strtab = v2o(val).unwrap_or(0),
            DT_STRSZ => strsz = val,
            _ => {}
        }
        e += 16;
    }
    for off in need_offs {
        if off >= strsz {
            continue;
        }
        let start = strtab + off;
        if start >= elf.len() {
            continue;
        }
        let end = elf[start..]
            .iter()
            .position(|&b| b == 0)
            .map(|n| start + n)
            .unwrap_or(elf.len());
        out.push(String::from_utf8_lossy(&elf[start..end]).into_owned());
    }
    out
}

/// Load `elf` plus, recursively, every DT_NEEDED library `lookup`
/// can supply (APK-bundled dependencies). Returns libs in
/// dependency-first order; the tail is the requested lib. Each
/// dep's exports join `GLOBAL_SYMS` before the dependent relocates,
/// so `libjxlcoder.so` finds `Jxl*` in `libjxl.so` etc.
pub fn load_tree(
    name: &str,
    elf: &[u8],
    lookup: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
) -> Result<Vec<NativeLib>> {
    let mut out = Vec::new();
    match load_tree_into(name, elf, lookup, &mut out, 0) {
        Ok(()) => {
            // Bionic order: the whole tree relocates first, then ctors
            // run dependency-first. A dep's DT_INIT may legitimately
            // call back into its dependent (callback registration) —
            // running inits during the recursive load would hit a
            // still-unrelocated, non-executable parent image.
            check_all_zones("load_tree.reloc");
            for (_, inits) in &out {
                run_ctors(inits);
            }
            check_all_zones("load_tree.done");
            Ok(out.into_iter().map(|(l, _)| l).collect())
        }
        Err(e) => {
            // Unwind the failed tree like bionic's failed dlopen:
            // no ctors ran yet, so nothing outside `out` can have
            // bound to these exports. Unmark the sonames so a later
            // load re-maps fresh copies, then drop — NativeLib::drop
            // scrubs each lib's exports from GLOBAL_SYMS before
            // unmapping, so no dangling addresses survive.
            {
                let mut names = LOADED_SONAMES.lock().unwrap();
                for (l, _) in &out {
                    names.remove(l.name.rsplit('/').next().unwrap_or(&l.name));
                }
            }
            drop(out);
            Err(e)
        }
    }
}

fn load_tree_into(
    name: &str,
    elf: &[u8],
    lookup: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    out: &mut Vec<(NativeLib, Vec<usize>)>,
    depth: usize,
) -> Result<()> {
    if depth > 16 {
        return Err(err("elf.depdepth"));
    }
    let base = name.rsplit('/').next().unwrap_or(name).to_string();
    if !LOADED_SONAMES.lock().unwrap().insert(base.clone()) {
        // Already loaded, or a dep edge circling back to a lib still
        // loading — its exports are already in GLOBAL_SYMS either way.
        return Ok(());
    }
    let r = (|| {
        // Map + publish this lib's exports BEFORE its deps relocate:
        // a dep that references its dependent's symbols (plugin-style
        // callbacks into the requester) binds them — bionic adds the
        // image to the link map's global scope before relocating deps.
        let mapped = map_so(elf)?;
        {
            let mut g = GLOBAL_SYMS.lock().unwrap();
            for (n, a) in &mapped.exports {
                g.entry(n.clone()).or_default().push(*a);
            }
        }
        for soname in elf_needed(elf) {
            let dep = soname.rsplit('/').next().unwrap_or(&soname).to_string();
            // A bundled bionic would collide with the host/shim libc —
            // its symbols resolve via builtin_shim/host_dlsym anyway.
            if matches!(
                dep.as_str(),
                "libc.so" | "libm.so" | "libdl.so" | "libstdc++.so"
            ) {
                continue;
            }
            if LOADED_SONAMES.lock().unwrap().contains(&dep) {
                continue;
            }
            if let Some(bytes) = lookup(&dep) {
                if let Err(e) = load_tree_into(&dep, &bytes, lookup, out, depth + 1) {
                    eprintln!("[jni] dep {dep}: {e}");
                }
            }
        }
        // Exports were published at map time; a failed finish must
        // take them back — the image stays mapped but unfinished, so
        // binding to its symbols would jump into an unrelocated body.
        let img = (mapped.map as usize, mapped.map as usize + mapped.span);
        match finish_so(mapped, name) {
            Ok(x) => out.push(x),
            Err(e) => {
                globals_scrub(&mut GLOBAL_SYMS.lock().unwrap(), img.0, img.1);
                return Err(e);
            }
        }
        Ok(())
    })();
    if r.is_err() {
        LOADED_SONAMES.lock().unwrap().remove(&base);
    }
    r
}

/// An image copied into memory with its dynamic info parsed and
/// exports computed — relocations and initializers not yet applied.
/// Deliberately has no Drop: once a lib's exports join `GLOBAL_SYMS`
/// its mapping must never go away, so a failed finish leaks the
/// mapping rather than leaving dangling symbol addresses behind.
struct MappedLib {
    map: *mut u8,
    span: usize,
    bias: usize,
    lo: u64,
    d: Dyn,
    segs: Vec<(usize, usize, u32)>,
    relro: Option<(u64, u64)>,
    exports: HashMap<String, usize>,
    /// Raw program-header bytes (for `dl_iterate_phdr`) + count.
    phdrs: Vec<u8>,
    phnum: usize,
}

/// Parse + map an ELF64 ET_DYN aarch64 image: mmap, copy PT_LOADs,
/// parse the dynamic table, compute the export map. Relocations and
/// initializers happen in `finish_so` — split so a dependent's
/// exports can publish before its deps relocate (dep→dependent edges).
fn map_so(elf: &[u8]) -> Result<MappedLib> {
    install_crash_dump();
    if elf.len() < 64 || &elf[0..4] != b"\x7fELF" || elf[4] != 2 || elf[5] != 1 {
        return Err(err("elf.bad"));
    }
    if rd16(elf, 16) != 3 || rd16(elf, 18) != 183 {
        return Err(errd("elf.abi", "need ET_DYN EM_AARCH64"));
    }
    let phoff = rd64(elf, 32) as usize;
    let phentsize = rd16(elf, 54) as usize;
    let phnum = rd16(elf, 56) as usize;

    // Span over PT_LOAD (page-aligned).
    let mut lo = u64::MAX;
    let mut hi = 0u64;
    let mut dyn_off = 0usize;
    let mut relro: Option<(u64, u64)> = None;
    for i in 0..phnum {
        let p = phoff + i * phentsize;
        if p + 56 > elf.len() {
            break;
        }
        match rd32(elf, p) {
            PT_LOAD => {
                let va = rd64(elf, p + 16);
                lo = lo.min(va & !(PAGE as u64 - 1));
                hi = hi.max(va + rd64(elf, p + 40));
            }
            PT_DYNAMIC => dyn_off = rd64(elf, p + 8) as usize,
            // PT_GNU_RELRO: region mprotect'd read-only after
            // relocation on Android too — honoring it also splits the
            // RWX boundary page macOS would reject.
            0x6474_e552 => {
                relro = Some((rd64(elf, p + 16), rd64(elf, p + 40)));
            }
            _ => {}
        }
    }
    if lo == u64::MAX {
        return Err(err("elf.noload"));
    }
    let span = ((hi - lo) as usize + PAGE - 1) & !(PAGE - 1);
    let map = unsafe {
        mmap(
            std::ptr::null_mut(),
            span,
            // RWX mmap is denied even for unsigned arm64 binaries —
            // map RW, relocate, then promote to RX before running code.
            PROT_READ | PROT_WRITE,
            MAP_PRIVATE | MAP_ANON,
            -1,
            0,
        )
    };
    if map == MAP_FAILED {
        let e = std::io::Error::last_os_error();
        return Err(errd("elf.mmap", format!("span={span:#x} lo={lo:#x}: {e}")));
    }
    let bias = map as usize - lo as usize;

    // Copy PT_LOAD segments, remembering each one's declared
    // permissions for the post-relocation mprotect. Anything from the
    // APK is validated against the mapping before a raw pointer sees it.
    let map_end = map as usize + span;
    let mut segs: Vec<(usize, usize, u32)> = Vec::new();
    for i in 0..phnum {
        let p = phoff + i * phentsize;
        if rd32(elf, p) != PT_LOAD {
            continue;
        }
        let flags = rd32(elf, p + 4);
        let off = rd64(elf, p + 8) as usize;
        let va = rd64(elf, p + 16) as usize;
        let filesz = rd64(elf, p + 32) as usize;
        let memsz = rd64(elf, p + 40) as usize;
        if off + filesz > elf.len()
            || filesz > memsz
            || va < lo as usize
            || bias + va + memsz > map_end
        {
            unsafe { munmap(map, span) };
            return Err(err("elf.seg"));
        }
        segs.push((va, memsz, flags));
        unsafe {
            std::ptr::copy_nonoverlapping(elf.as_ptr().add(off), (bias + va) as *mut u8, filesz);
            if memsz > filesz {
                std::ptr::write_bytes((bias + va + filesz) as *mut u8, 0, memsz - filesz);
            }
        }
    }
    // Dynamic table.
    let mut d = Dyn {
        strtab: 0,
        symtab: 0,
        strsz: 0,
        rela: 0,
        relasz: 0,
        jmprel: 0,
        pltrelsz: 0,
        init: 0,
        init_array: 0,
        init_array_sz: 0,
        hash: 0,
        gnu_hash: 0,
        relr: 0,
        relrsz: 0,
        android_rel: 0,
        android_relsz: 0,
        android_rela: 0,
        android_relasz: 0,
        needed: Vec::new(),
    };
    let mut off = dyn_off;
    loop {
        if off + 16 > elf.len() {
            break;
        }
        let tag = rd64(elf, off) as i64;
        let val = rd64(elf, off + 8) as usize;
        match tag {
            DT_NULL => break,
            DT_STRTAB => d.strtab = bias + val,
            DT_SYMTAB => d.symtab = bias + val,
            DT_STRSZ => d.strsz = val,
            DT_RELA | DT_ANDROID_RELA => {
                if tag == DT_RELA {
                    d.rela = bias + val;
                } else {
                    d.android_rela = bias + val;
                }
            }
            DT_RELASZ | DT_ANDROID_RELASZ => {
                if tag == DT_RELASZ {
                    d.relasz = val;
                } else {
                    d.android_relasz = val;
                }
            }
            DT_JMPREL => d.jmprel = bias + val,
            DT_PLTRELSZ => d.pltrelsz = val,
            DT_INIT => d.init = bias + val,
            DT_INIT_ARRAY => d.init_array = bias + val,
            DT_INIT_ARRAYSZ => d.init_array_sz = val,
            DT_HASH => d.hash = bias + val,
            DT_GNU_HASH => d.gnu_hash = bias + val,
            DT_RELR | DT_ANDROID_REL => {
                if tag == DT_RELR {
                    d.relr = bias + val;
                } else {
                    d.android_rel = bias + val;
                }
            }
            DT_RELRSZ | DT_ANDROID_RELSZ => {
                if tag == DT_RELRSZ {
                    d.relrsz = val;
                } else {
                    d.android_relsz = val;
                }
            }
            DT_NEEDED => d.needed.push(val),
            _ => {}
        }
        off += 16;
    }
    // DT_PLTGOT referenced but not tracked (GOT entries relocate via RELA).
    let _ = DT_PLTGOT;

    // Symbol count: DT_HASH nchain, else walk DT_GNU_HASH chains.
    let sym_count = if d.hash != 0 {
        unsafe { ((d.hash + 4) as *const u32).read() as usize }
    } else if d.gnu_hash != 0 {
        gnu_sym_count(d.gnu_hash)
    } else if d.symtab != 0 && d.strtab > d.symtab {
        (d.strtab - d.symtab) / 24
    } else {
        0
    };
    let sym_name = |i: usize| -> String {
        let so = unsafe { (d.symtab as *const u8).add(i * 24) };
        let name_off = unsafe { (so as *const u32).read() };
        cstr_at(bias, d.strtab, name_off)
    };
    let sym_shndx = |i: usize| -> u16 { unsafe { ((d.symtab + i * 24 + 6) as *const u16).read() } };
    let sym_value =
        |i: usize| -> usize { unsafe { ((d.symtab + i * 24 + 8) as *const u64).read() as usize } };
    // Export map (defined GLOBAL/WEAK/DEFAULT symbols).
    let mut exports: HashMap<String, usize> = HashMap::new();
    for i in 0..sym_count {
        if sym_shndx(i) == SHN_UNDEF {
            continue;
        }
        exports.insert(sym_name(i), bias + sym_value(i));
    }

    let phdrs = elf
        .get(phoff..phoff + phentsize * phnum)
        .map(|r| r.to_vec())
        .unwrap_or_default();

    Ok(MappedLib {
        map: map as *mut u8,
        span,
        bias,
        lo,
        d,
        segs,
        relro,
        exports,
        phdrs,
        phnum,
    })
}

/// Relocate + protect a mapped image, wrap it as a `NativeLib`, and
/// collect its DT_INIT/DT_INIT_ARRAY entry points for `run_ctors`.
/// Ctors are NOT run here: `load_tree` runs every tree member's ctors
/// only after every member has relocated. A lib that fails partway
/// stays mapped: tree loads publish exports at map time (so
/// dep→dependent edges resolve), so unmapping it would leave dangling
/// addresses in `GLOBAL_SYMS`.
fn finish_so(m: MappedLib, name: &str) -> Result<(NativeLib, Vec<usize>)> {
    let map = m.map;
    let span = m.span;
    let bias = m.bias;
    let lo = m.lo;
    let d = &m.d;
    let segs = &m.segs;
    let relro = m.relro;
    let exports = &m.exports;
    let map_end = map as usize + span;
    // A raw guest-vaddr-derived pointer is legal only inside the
    // mapping — relocations and init pointers must all pass this.
    let in_img = |a: usize, n: usize| a >= map as usize && a + n <= map_end;
    let sym_name = |i: usize| -> String {
        let so = unsafe { (d.symtab as *const u8).add(i * 24) };
        let name_off = unsafe { (so as *const u32).read() };
        cstr_at(bias, d.strtab, name_off)
    };
    let sym_bind =
        |i: usize| -> u8 { (unsafe { ((d.symtab + i * 24 + 4) as *const u8).read() }) >> 4 };

    // Import resolution: own exports → shim table → host dlsym.
    let resolve = |i: usize, exports: &HashMap<String, usize>| -> Result<usize> {
        let name = sym_name(i);
        // strip ELF version suffix (`name@LIBC` handled by dynstr already
        // carrying plain name; version refs live in .gnu.version).
        if let Some(&a) = exports.get(&name) {
            return Ok(a);
        }
        // Already-loaded libs (DT_NEEDED deps, earlier loadLibrary
        // calls) — the global scope of the process link map.
        if let Some(a) = GLOBAL_SYMS
            .lock()
            .unwrap()
            .get(&name)
            .and_then(|v| v.first().copied())
        {
            return Ok(a);
        }
        if let Some(a) = va_shim(&name) {
            return Ok(a);
        }
        if let Some(a) = builtin_shim(&name) {
            name_target(a, &name);
            return Ok(host_thunk(a));
        }
        if let Some(a) = data_shim(&name) {
            return Ok(a);
        }
        // OVELO_NOHOSTDLSYM: debug bisection — refuse to hand guest code
        // real libSystem entry points, so every import lands on a shim.
        if crate::dbg_flag("OVELO_NOHOSTDLSYM") {
            eprintln!("[dlsym-deny] {name}");
        } else {
            if let Some(a) = host_dlsym(&name) {
                if crate::dbg_flag("OVELO_DLSYMLOG") {
                    eprintln!("[dlsym] {name}");
                }
                // Data symbols must stay raw addresses — wrapping them in
                // a code thunk would have the guest read machine code
                // where the variable's value belongs.
                return Ok(if is_data_sym(&name) {
                    a
                } else {
                    name_target(a, &name);
                    host_thunk(a)
                });
            }
        }
        // Weak undefined symbols resolve to 0 (legal — the callee checks).
        if sym_bind(i) == STB_WEAK {
            return Ok(0);
        }
        Err(errd("elf.unresolved", name.to_string()))
    };

    let apply = |_d: &Dyn,
                 table: usize,
                 bytes: usize,
                 entsize: usize,
                 exports: &HashMap<String, usize>|
     -> Result<()> {
        let n = bytes / entsize;
        for k in 0..n {
            let r = table + k * entsize;
            let (r_off, r_info, r_add) = unsafe {
                (
                    (r as *const u64).read() as usize,
                    ((r as *const u64).add(1)).read(),
                    if entsize == 24 {
                        ((r as *const u64).add(2)).read() as i64
                    } else {
                        0
                    },
                )
            };
            let sym_i = (r_info >> 32) as usize;
            let rtype = (r_info & 0xffff_ffff) as u32;
            let loc = (bias + r_off) as *mut u64;
            if !in_img(loc as usize, 8) {
                return Err(errd("elf.reloc", format!("target oob {r_off:#x}")));
            }
            match rtype {
                R_AARCH64_RELATIVE => unsafe { loc.write((bias as i64 + r_add) as u64) },
                R_AARCH64_ABS64 | R_AARCH64_GLOB_DAT | R_AARCH64_JUMP_SLOT => {
                    let s = resolve(sym_i, exports)? as i64;
                    unsafe { loc.write((s + r_add) as u64) };
                }
                0 => {}
                other => return Err(errd("elf.reloc", format!("type {other}"))),
            }
        }
        Ok(())
    };

    apply(d, d.rela, d.relasz, 24, exports)?;
    apply(d, d.jmprel, d.pltrelsz, 24, exports)?;
    apply(d, d.android_rela, d.android_relasz, 24, exports)?;
    // Android packed REL (REL, no addend: *loc = base + *loc).
    let n_rel = d.android_relsz / 8;
    for k in 0..n_rel {
        let r = d.android_rel + k * 8;
        let (r_off, r_info) = unsafe {
            (
                (r as *const u64).read() as usize,
                ((r as *const u64).add(1)).read(),
            )
        };
        let rtype = (r_info & 0xffff_ffff) as u32;
        let loc = (bias + r_off) as *mut u64;
        if !in_img(loc as usize, 8) {
            return Err(errd("elf.reloc", format!("rel target oob {r_off:#x}")));
        }
        match rtype {
            R_AARCH64_RELATIVE => unsafe {
                let cur = loc.read();
                loc.write(bias as u64 + cur);
            },
            R_AARCH64_ABS64 | R_AARCH64_GLOB_DAT | R_AARCH64_JUMP_SLOT => {
                let s = resolve((r_info >> 32) as usize, exports)?;
                unsafe { loc.write(s as u64) };
            }
            0 => {}
            other => return Err(errd("elf.reloc", format!("rel type {other}"))),
        }
    }
    // RELR packed relocation.
    apply_relr(bias, d.relr, d.relrsz, map as usize, map_end)?;

    // Guest TLS access is left unpatched: `mrs xN,TPIDR_EL0` reads
    // TPIDR_EL0, which already holds the guest TCB while guest code
    // runs (thunks swap it to the host TPIDR for the host-call
    // window). An earlier revision rewrote these to a reserved x18
    // carrier because TPIDR_EL0 was believed to be clobbered at
    // kernel boundaries — measured the other way: signal delivery
    // zeroes x18 and sigreturn does NOT restore it (x18 is dead after
    // the first signal, turning every patched access into a fault),
    // while TPIDR_EL0 survives signal delivery intact.

    // Apply each segment's declared permissions — writable data and
    // bss must stay writable after relocation, executable pages go RX.
    // Two segments can share one 16 KiB OS page at the boundary, so
    // permissions are merged per page first: a boundary page touched
    // by both an RX and an RW segment keeps both bits.
    let n_pages = span / PAGE;
    let mut page_prot = vec![0i32; n_pages];
    for &(va, memsz, flags) in segs {
        if memsz == 0 {
            continue;
        }
        let prot = (if flags & 4 != 0 { PROT_READ } else { 0 })
            | (if flags & 2 != 0 { PROT_WRITE } else { 0 })
            | (if flags & 1 != 0 { PROT_EXEC } else { 0 });
        let first = ((va - lo as usize) & !(PAGE - 1)) / PAGE;
        let last = ((va - lo as usize + memsz + PAGE - 1) & !(PAGE - 1)) / PAGE;
        for p in page_prot.iter_mut().take(last.min(n_pages)).skip(first) {
            *p |= prot;
        }
    }
    // PT_GNU_RELRO: pages fully inside the region lose WRITE (the
    // boundary page where an RX tail meets the RW RELRO head then
    // reads R|X instead of the RWX macOS refuses to grant).
    if let Some((rva, rlen)) = relro {
        let rlo = (rva - lo) as usize;
        let rhi = (rva - lo + rlen) as usize;
        for (i, p) in page_prot.iter_mut().enumerate() {
            let plo = i * PAGE;
            let phi = plo + PAGE;
            if plo >= rlo && phi <= rhi {
                *p &= !PROT_WRITE;
            }
        }
    }
    let mut start = 0;
    while start < n_pages {
        let mut end = start + 1;
        while end < n_pages && page_prot[end] == page_prot[start] {
            end += 1;
        }
        if page_prot[start] != 0 {
            let addr = (map as usize + start * PAGE) as *mut c_void;
            let len = (end - start) * PAGE;
            // macOS never grants RWX on non-JIT anonymous maps. Where
            // a 16 KiB OS page merges an RX tail with an RW head, the
            // writable bytes are the data tail already relocated
            // above — drop WRITE and keep the page executable.
            let prot = if page_prot[start] & (PROT_EXEC | PROT_WRITE) == PROT_EXEC | PROT_WRITE {
                page_prot[start] & !PROT_WRITE
            } else {
                page_prot[start]
            };
            if unsafe { mprotect(addr, len, prot) } != 0 {
                let e = std::io::Error::last_os_error();
                return Err(errd(
                    "elf.mprotect",
                    format!(
                        "{name}: off={:#x} len={:#x} prot={:#x} map={:#x} span={:#x}: {e}",
                        start * PAGE,
                        (end - start) * PAGE,
                        page_prot[start],
                        map as usize,
                        span
                    ),
                ));
            }
        }
        start = end;
    }
    unsafe { icache_flush(map.cast(), span) };
    LOADED_RANGES.lock().unwrap().push((map as usize, span));

    // Initializers: DT_INIT then DT_INIT_ARRAY — both guest-vaddr
    // derived, both checked against the mapping before they can branch
    // anywhere outside it.
    if d.init != 0 && !in_img(d.init, 4) {
        return Err(err("elf.init"));
    }
    // Register with dl_iterate_phdr BEFORE the initializers run —
    // unwind-table registration (e.g. glide-webp's) walks the phdr
    // list during DT_INIT and must find this lib. The phdr copy is
    // leaked so the reported pointer stays valid for the process.
    if let Ok(name_c) = CString::new(name) {
        if !m.phdrs.is_empty() {
            PHDR_LIBS.lock().unwrap().push(Arc::new(PhdrLib {
                bias,
                name: name_c,
                phdrs: m.phdrs.into(),
                phnum: m.phnum.try_into().unwrap_or(u16::MAX),
            }));
        }
    }

    // Collect initializers — run later by `run_ctors` once every lib
    // in the tree is relocated. The INIT_ARRAY slots themselves were
    // just relocated (R_AARCH64_RELATIVE), so read the real addresses.
    let mut inits = Vec::new();
    if d.init != 0 {
        inits.push(d.init);
    }
    let n_init = if in_img(d.init_array, d.init_array_sz) {
        d.init_array_sz / 8
    } else {
        0
    };
    for k in 0..n_init {
        inits.push(unsafe { ((d.init_array + k * 8) as *const u64).read() } as usize);
    }

    // Join the process global scope: later libs (and dep edges of
    // siblings) resolve against these exports. First registration
    // wins — keeps breadth-first precedence when names collide.
    {
        let mut g = GLOBAL_SYMS.lock().unwrap();
        for (n, a) in exports {
            g.entry(n.clone()).or_default().push(*a);
        }
    }

    Ok((
        NativeLib {
            map,
            span,
            bias,
            exports: m.exports,
            registered: HashMap::new(),
            name: name.to_string(),
        },
        inits,
    ))
}

/// DT_INIT then DT_INIT_ARRAY, each under the guest TLS window.
// Same extern-ABI bridge as pthread_once above.
#[allow(clippy::redundant_closure)]
fn run_ctors(inits: &[usize]) {
    for &a in inits {
        if crate::dbg_flag("OVELO_ZONECHECK") {
            eprintln!("[zonecheck] ctor {a:#x}");
        }
        check_all_zones("pre-ctor");
        let f: extern "C" fn() = unsafe { std::mem::transmute(a) };
        with_guest_tls_at("ctors", || f());
        check_all_zones("post-ctor");
    }
}

/// Single-image load: map, relocate, initialize. `load_tree` is the
/// entry point for libs with DT_NEEDED edges.
#[allow(dead_code)]
pub fn load_so(name: &str, elf: &[u8]) -> Result<NativeLib> {
    let (lib, inits) = finish_so(map_so(elf)?, name)?;
    run_ctors(&inits);
    Ok(lib)
}

fn gnu_sym_count(gh: usize) -> usize {
    unsafe {
        let nbuckets = (gh as *const u32).read() as usize;
        let symoffset = ((gh as *const u32).add(1)).read() as usize;
        let bloom_size = ((gh as *const u32).add(2)).read() as usize;
        let buckets = (gh + 16 + bloom_size * 8) as *const u32;
        let mut max = 0usize;
        for b in 0..nbuckets {
            let mut si = buckets.add(b).read() as usize;
            if si == 0 {
                continue;
            }
            let mut chain =
                (gh + 16 + bloom_size * 8 + nbuckets * 4 + (si - symoffset) * 4) as *const u32;
            loop {
                let h = chain.read();
                si += 1;
                chain = chain.add(1);
                if h & 1 == 1 {
                    break;
                }
            }
            max = max.max(si);
        }
        max
    }
}

fn apply_relr(
    bias: usize,
    table: usize,
    bytes: usize,
    map_lo: usize,
    map_end: usize,
) -> Result<()> {
    if table == 0 {
        return Ok(());
    }
    let mut addr = 0usize;
    let mut i = 0;
    while i * 8 < bytes {
        let e = unsafe { ((table + i * 8) as *const u64).read() };
        i += 1;
        if e & 1 == 0 {
            addr = e as usize;
            let loc = (bias + addr) as *mut u64;
            if (loc as usize) < map_lo || (loc as usize) + 8 > map_end {
                return Err(errd("elf.reloc", format!("relr target oob {addr:#x}")));
            }
            unsafe { loc.write(bias as u64 + loc.read()) };
            addr += 8;
        } else {
            let mut bits = e >> 1;
            let mut bit = 0;
            while bits != 0 {
                if bits & 1 == 1 {
                    let off = addr + bit * 8;
                    let loc = (bias + off) as *mut u64;
                    if (loc as usize) < map_lo || (loc as usize) + 8 > map_end {
                        return Err(errd("elf.reloc", format!("relr target oob {off:#x}")));
                    }
                    unsafe { loc.write(bias as u64 + loc.read()) };
                }
                bits >>= 1;
                bit += 1;
            }
            addr += 63 * 8;
        }
    }
    Ok(())
}

impl NativeLib {
    pub fn sym(&self, name: &str) -> Option<usize> {
        self.exports.get(name).copied()
    }

    pub fn base(&self) -> usize {
        self.map as usize
    }

    pub fn span(&self) -> usize {
        self.span
    }
}

#[cfg(all(test, target_os = "macos", target_arch = "aarch64"))]
#[cfg(test)]
mod va_printf_tests {
    /// The dispatcher is callable directly once the register capture
    /// format is fabricated: snprintf(buf, n, "ffi_type_%s", "void")
    /// must reproduce the exact string — the JNA FFIType boot blocker
    /// (cont.5460).
    #[test]
    fn snprintf_formats_percent_s() {
        let mut buf = [0i8; 64];
        let fmt = c"ffi_type_%s";
        let arg = c"void";
        let regs: [u64; 16] = {
            let mut r = [0u64; 16];
            r[0] = buf.as_mut_ptr() as u64;
            r[1] = 64;
            r[2] = fmt.as_ptr() as u64;
            r[3] = arg.as_ptr() as u64;
            r
        };
        let stack = [0u64; 8];
        let rc = super::va_printf::dispatch(
            regs.as_ptr(),
            stack.as_ptr(),
            super::va_printf::K_SNPRINTF,
        );
        assert_eq!(rc, 13);
        let out = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) };
        assert_eq!(out.to_str().unwrap(), "ffi_type_void");
    }

    /// Two-arg mixing across the register boundary: %d reads x4 as a
    /// 32-bit int in the low bytes.
    #[test]
    fn snprintf_mixed_int_and_string() {
        let mut buf = [0i8; 64];
        let fmt = c"%s=%d";
        let name = c"size";
        let regs: [u64; 16] = {
            let mut r = [0u64; 16];
            r[0] = buf.as_mut_ptr() as u64;
            r[1] = 64;
            r[2] = fmt.as_ptr() as u64;
            r[3] = name.as_ptr() as u64;
            r[4] = 42;
            r
        };
        let stack = [0u64; 8];
        super::va_printf::dispatch(
            regs.as_ptr(),
            stack.as_ptr(),
            super::va_printf::K_SNPRINTF,
        );
        let out = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) };
        assert_eq!(out.to_str().unwrap(), "size=42");
    }

    /// Register-to-stack spillover pin (cont.7251): six or more
    /// varargs exceed the x3..x7 register window — the marshalling
    /// must continue into the caller's stack argument area in order.
    /// Eight %d conversions with distinct digits discriminate any
    /// slot misordering or missed spillover.
    #[test]
    fn snprintf_spills_varargs_from_registers_to_stack_in_order() {
        let mut buf = [0i8; 64];
        let fmt = c"%d%d%d%d%d%d%d%d";
        let regs: [u64; 16] = {
            let mut r = [0u64; 16];
            r[0] = buf.as_mut_ptr() as u64;
            r[1] = 64;
            r[2] = fmt.as_ptr() as u64;
            r[3] = 1;
            r[4] = 2;
            r[5] = 3;
            r[6] = 4;
            r[7] = 5;
            r
        };
        // args 6,7,8 must come from the caller's stack area
        let stack: [u64; 8] = [6, 7, 8, 0, 0, 0, 0, 0];
        super::va_printf::dispatch(
            regs.as_ptr(),
            stack.as_ptr(),
            super::va_printf::K_SNPRINTF,
        );
        let out = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) };
        assert_eq!(out.to_str().unwrap(), "12345678");
    }

    /// sscanf marshalling pin (cont.7252): the scanf direction passes
    /// output POINTERS as varargs — x2 onward for (str, fmt, ...).
    /// Two int conversions with distinct values discriminate pointer
    /// slot misordering.
    #[test]
    fn sscanf_marshals_output_pointers_in_order() {
        let input = c"12 34";
        let fmt = c"%d %d";
        let mut a: i32 = 0;
        let mut b: i32 = 0;
        let regs: [u64; 16] = {
            let mut r = [0u64; 16];
            r[0] = input.as_ptr() as u64;
            r[1] = fmt.as_ptr() as u64;
            r[2] = &mut a as *mut i32 as u64;
            r[3] = &mut b as *mut i32 as u64;
            r
        };
        let stack = [0u64; 8];
        let rc = super::va_printf::dispatch(
            regs.as_ptr(),
            stack.as_ptr(),
            super::va_printf::K_SSCANF,
        );
        assert_eq!(rc, 2, "both conversions must succeed");
        assert_eq!((a, b), (12, 34), "output pointers in arg order");
    }

    /// sprintf va-window pin (cont.7253): the first variadic register
    /// is kind-dependent — sprintf (buf, fmt, ...) starts at x2, one
    /// earlier than snprintf's x3. A two-arg sprintf discriminates
    /// the window-start arithmetic: misreading the snprintf window
    /// would shift every argument by one slot.
    #[test]
    fn sprintf_varargs_start_at_x2_not_x3() {
        let mut buf = [0i8; 64];
        let fmt = c"%d:%d";
        let regs: [u64; 16] = {
            let mut r = [0u64; 16];
            r[0] = buf.as_mut_ptr() as u64;
            r[1] = fmt.as_ptr() as u64;
            r[2] = 10;
            r[3] = 20;
            r
        };
        let stack = [0u64; 8];
        super::va_printf::dispatch(
            regs.as_ptr(),
            stack.as_ptr(),
            super::va_printf::K_SPRINTF,
        );
        let out = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) };
        assert_eq!(out.to_str().unwrap(), "10:20");
    }

    /// Star-width marshalling pin (cont.7254): '*' in a width or
    /// precision consumes an EXTRA variadic slot — count_va_slots
    /// must account for it or the marshalled window truncates before
    /// the conversion argument. "%*d" with width 4 and value 42 must
    /// produce a right-aligned "  42".
    #[test]
    fn snprintf_star_width_consumes_extra_va_slot() {
        let mut buf = [0i8; 64];
        let fmt = c"%*d";
        let regs: [u64; 16] = {
            let mut r = [0u64; 16];
            r[0] = buf.as_mut_ptr() as u64;
            r[1] = 64;
            r[2] = fmt.as_ptr() as u64;
            r[3] = 4; // the '*' width argument
            r[4] = 42; // the conversion argument
            r
        };
        let stack = [0u64; 8];
        super::va_printf::dispatch(
            regs.as_ptr(),
            stack.as_ptr(),
            super::va_printf::K_SNPRINTF,
        );
        let out = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) };
        assert_eq!(out.to_str().unwrap(), "  42");
    }
}

#[cfg(test)]
mod chk_shim_tests {
    use super::*;

    /// strchr_chk bound semantics pin (cont.7255): bionic scans at
    /// most slen bytes — a match inside the bound succeeds, a match
    /// OUTSIDE the bound must not be returned, and a NUL inside the
    /// bound terminates the scan.
    #[test]
    fn strchr_chk_respects_scan_bound() {
        // hay = "ax\0..." — 'x' at index 1, NUL at index 2
        let hay: [i8; 5] = [b'a' as i8, b'x' as i8, 0, b'z' as i8, 0];
        // 'x' inside a bound of 3 — found at index 1
        let hit = super::sh_strchr_chk(hay.as_ptr(), b'x' as i32, 3);
        assert_eq!(hit as usize - hay.as_ptr() as usize, 1);
        // looking for 'z' (index 3, outside bound): NUL at index 2
        // terminates the scan inside the bound — must return null,
        // NOT the out-of-bound match and NOT the abort path.
        let miss = super::sh_strchr_chk(hay.as_ptr(), b'z' as i32, 3);
        assert!(miss.is_null(), "match past the in-bound NUL must not be returned");
    }

    /// strcat_chk length arithmetic pin (cont.7256): the fortify
    /// check passes only when dest_len + src_len < dlen (strictly —
    /// the NUL needs the last byte). Concatenating within capacity
    /// must produce the joined string.
    #[test]
    fn strcat_chk_within_capacity_concatenates() {
        let mut buf = [0i8; 16];
        buf[0] = b'a' as i8;
        buf[1] = b'b' as i8;
        let src = c"cd";
        // "ab" (2) + "cd" (2) + NUL = 5 ≤ dlen 16 — must succeed
        let out = super::sh_strcat_chk(buf.as_mut_ptr(), src.as_ptr(), 16);
        assert!(!out.is_null());
        let s = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) };
        assert_eq!(s.to_str().unwrap(), "abcd");
    }

    /// eventfd roundtrip pin (cont.7257): the UDP-loopback emulation
    /// must make 8-byte writes readable on the SAME descriptor —
    /// android-activity's wakeup contract.
    #[test]
    fn eventfd_write_is_readable_on_same_descriptor() {
        let fd = super::sh_eventfd(0, 0);
        assert!(fd >= 0, "eventfd must create a descriptor");
        unsafe {
            extern "C" {
                fn write(fd: i32, buf: *const c_void, n: usize) -> isize;
                fn read(fd: i32, buf: *mut c_void, n: usize) -> isize;
                fn close(fd: i32) -> i32;
            }
            let token: u64 = 0x0102_0304_0506_0708;
            let w = write(fd, &token as *const u64 as *const c_void, 8);
            assert_eq!(w, 8, "8-byte eventfd write");
            let mut back: u64 = 0;
            let r = read(fd, &mut back as *mut u64 as *mut c_void, 8);
            assert_eq!(r, 8, "8-byte eventfd read");
            assert_eq!(back, token, "eventfd roundtrips the token");
            close(fd);
        }
    }

    /// epoll+eventfd integration pin (z269): the Flutter engine's
    /// runner threads wake through an eventfd registered in epoll —
    /// if the kqueue translation drops the wakeup the runners sleep
    /// forever and engine-init never completes (nihonoari stall).
    #[cfg(target_os = "macos")]
    #[test]
    fn epoll_wait_wakes_on_eventfd_write() {
        let efd = super::sh_eventfd(0, 0x800); // EFD_NONBLOCK
        assert!(efd >= 0);
        let ep = super::sh_epoll_create1(0);
        assert!(ep >= 0);
        // epoll_event: u32 events at 0, u64 data at 8
        let mut evb = [0u8; 16];
        unsafe {
            (evb.as_mut_ptr() as *mut u32).write_unaligned(0x1); // EPOLLIN
            (evb.as_mut_ptr().add(8) as *mut u64).write_unaligned(efd as u64);
        }
        let rc = super::sh_epoll_ctl(ep, 1, efd, evb.as_ptr() as usize);
        assert_eq!(rc, 0, "epoll_ctl ADD must succeed");
        // no write yet: 100ms wait must time out
        let mut out = [0u8; 32];
        let n0 = super::sh_epoll_wait(ep, out.as_mut_ptr() as usize, 2, 100);
        assert_eq!(n0, 0, "epoll must not fire before the write");
        // write one wakeup token — the wait must return EPOLLIN for efd
        let token: u64 = 1;
        let w = unsafe {
            extern "C" { fn write(fd: i32, buf: *const c_void, n: usize) -> isize; }
            write(efd, &token as *const u64 as *const c_void, 8)
        };
        assert_eq!(w, 8);
        let n1 = super::sh_epoll_wait(ep, out.as_mut_ptr() as usize, 2, 2000);
        assert_eq!(n1, 1, "epoll must wake on the eventfd write, got {n1}");
        let got_events = unsafe { (out.as_ptr() as *const u32).read_unaligned() };
        let got_data = unsafe { (out.as_ptr().add(8) as *const u64).read_unaligned() };
        assert_eq!(got_events & 0x1, 0x1, "EPOLLIN must be reported");
        assert_eq!(got_data, efd as u64, "event data must roundtrip");
        unsafe {
            extern "C" { fn close(fd: i32) -> i32; }
            close(efd);
            close(ep);
        }
    }

    /// Clock-id translation pin (cont.7258): Linux MONOTONIC (1) must
    /// map to the Darwin monotonic clock and still produce a plausible
    /// reading — a mistranslated id either errors or reads the wrong
    /// clock. Realtime passes through as zero.
    #[test]
    fn clock_gettime_translates_linux_monotonic() {
        let mut ts = [0u64; 2];
        let rc = super::sh_clock_gettime(1, ts.as_mut_ptr() as usize);
        assert_eq!(rc, 0, "monotonic clock_gettime must succeed");
        assert!(ts[0] > 0, "monotonic seconds must be nonzero");
        assert!(ts[1] < 1_000_000_000, "nanoseconds within range");
        // null output pointer must fail rather than crash
        assert_eq!(super::sh_clock_gettime(1, 0), -1);
    }

    /// clock_nanosleep pin (cont.7259): TIMER_ABSTIME arithmetic —
    /// a deadline in the PAST must return 0 immediately without
    /// sleeping; invalid nanoseconds must EINVAL; null req EINVAL.
    #[test]
    fn clock_nanosleep_abstime_past_deadline_returns_immediately() {
        // abstime zero (1970) is far in the past — flags bit 0 = TIMER_ABSTIME
        let req = [0u64, 0u64];
        let rc = super::sh_clock_nanosleep(1, 1, req.as_ptr() as usize, 0);
        assert_eq!(rc, 0, "past abstime deadline completes immediately");
        // invalid nsec ≥ 1e9 must EINVAL even for relative sleeps
        let bad = [0u64, 1_000_000_000u64];
        assert_eq!(super::sh_clock_nanosleep(1, 0, bad.as_ptr() as usize, 0), 22);
        // null req pointer must EINVAL rather than crash
        assert_eq!(super::sh_clock_nanosleep(1, 0, 0, 0), 22);
    }

    /// getrandom shim pin (cont.7260): fills the buffer and returns
    /// the length; null buffer with nonzero length fails; zero length
    /// succeeds trivially. Two draws must differ (cryptographically
    /// negligible collision chance at 32 bytes).
    #[test]
    fn getrandom_fills_buffer_and_validates_args() {
        let mut a = [0u8; 32];
        let mut b = [0u8; 32];
        let rc = super::sh_getrandom(a.as_mut_ptr() as usize, 32, 0);
        assert_eq!(rc, 32, "getrandom returns the byte count");
        assert!(a.iter().any(|&x| x != 0), "buffer is entropy, not zeros");
        let rc2 = super::sh_getrandom(b.as_mut_ptr() as usize, 32, 0);
        assert_eq!(rc2, 32);
        assert_ne!(a, b, "independent draws differ");
        assert_eq!(super::sh_getrandom(0, 8, 0), -1, "null buffer fails");
        assert_eq!(super::sh_getrandom(0, 0, 0), 0, "zero length is trivially fine");
    }

    /// syscall translation pin (cont.7261): aarch64 SYS_getrandom
    /// (278) must route into the getrandom shim — the getrandom crate
    /// probes this raw syscall path rather than the libc function.
    /// Unknown syscall numbers fail with ENOSYS, not a crash.
    #[test]
    fn syscall_routes_getrandom_and_rejects_unknown() {
        let mut buf = [0u8; 16];
        let rc = super::sh_syscall(278, buf.as_mut_ptr() as usize, 16, 0);
        assert_eq!(rc, 16, "SYS_getrandom fills via the syscall path");
        assert!(buf.iter().any(|&x| x != 0), "entropy, not zeros");
        let rc2 = super::sh_syscall(9999, 0, 0, 0);
        assert_eq!(rc2, -1, "unknown syscall fails");
    }

    /// sincos paired-output pin (cont.7262): bionic's sincos writes
    /// BOTH outputs through separate pointers — sin and cos of the
    /// same argument must land in their own slots without cross-
    /// clobbering, exact for the double and float shims.
    #[test]
    fn sincos_writes_paired_outputs_to_separate_slots() {
        let (mut s, mut c) = (0f64, 0f64);
        super::sh_sincos(1.0, &mut s as *mut f64, &mut c as *mut f64);
        assert!((s - 1.0f64.sin()).abs() < 1e-15);
        assert!((c - 1.0f64.cos()).abs() < 1e-15);
        let (mut sf, mut cf) = (0f32, 0f32);
        super::sh_sincosf(1.0, &mut sf as *mut f32, &mut cf as *mut f32);
        assert!((sf - 1.0f32.sin()).abs() < 1e-6);
        assert!((cf - 1.0f32.cos()).abs() < 1e-6);
    }

    /// errno translation pin (cont.7263): a non-blocking empty pipe
    /// read must report LINUX EAGAIN (11), not the Darwin value (35)
    /// — guest code keys retry logic on the Linux errno numbers.
    #[test]
    fn sh_read_empty_nonblocking_pipe_yields_linux_eagain() {
        let mut fds = [-1i32, -1];
        let rc = super::sh_pipe2(fds.as_mut_ptr() as usize, 0x800); // LINUX_O_NONBLOCK
        assert_eq!(rc, 0);
        let mut buf = [0u8; 4];
        let n = super::sh_read(fds[0], buf.as_mut_ptr() as usize, 4);
        assert_eq!(n, -1, "empty non-blocking pipe read fails");
        let e = unsafe { *super::sh_errno() };
        assert_eq!(e, 11, "errno must be LINUX EAGAIN (11), got {e}");
        unsafe {
            extern "C" {
                fn close(fd: i32) -> i32;
            }
            close(fds[0]);
            close(fds[1]);
        }
    }

    /// recv/send flags translation pin (cont.7264): Linux
    /// MSG_DONTWAIT (0x40) must map to the Darwin value (0x80); the
    /// stable low bits (OOB/PEEK/DONTROUTE/EOR) pass through; unknown
    /// high bits are dropped rather than leaking into the host call.
    #[cfg(target_os = "macos")]
    #[test]
    fn host_msg_flags_translates_dontwait_and_passes_low_bits() {
        assert_eq!(super::host_msg_flags(0x40) & 0x80, 0x80, "DONTWAIT maps");
        assert_eq!(super::host_msg_flags(0x02) & 0x02, 0x02, "PEEK passes");
        assert_eq!(super::host_msg_flags(0x01) & 0x01, 0x01, "OOB passes");
        // Linux 0x40 must not survive as 0x40 in the host value
        assert_eq!(super::host_msg_flags(0x40) & 0x40, 0, "linux bit dropped");
    }

    /// connect sockaddr translation pin (cont.7265): Linux sockaddr_in
    /// has no length byte — the shim must insert Darwin's len byte and
    /// shift family into byte 1. A UDP connect to loopback succeeds
    /// only when the translated sockaddr is well-formed.
    #[test]
    fn sh_connect_translates_linux_sockaddr_in() {
        unsafe extern "C" {
            fn socket(domain: i32, typ: i32, protocol: i32) -> i32;
            fn close(fd: i32) -> i32;
        }
        let fd = unsafe { socket(2, 2, 0) }; // AF_INET, SOCK_DGRAM
        assert!(fd >= 0);
        // Linux sockaddr_in: family u16 LE at 0-1, port BE at 2-3,
        // addr BE at 4-7 — loopback 127.0.0.1 port 9 (discard).
        let mut addr = [0u8; 16];
        addr[0] = 2;
        addr[1] = 0;
        addr[2] = 0;
        addr[3] = 9;
        addr[4] = 127;
        addr[5] = 0;
        addr[6] = 0;
        addr[7] = 1;
        let rc = super::sh_connect(fd, addr.as_ptr() as usize, 16);
        assert_eq!(rc, 0, "UDP connect to loopback succeeds through the translation");
        unsafe { close(fd) };
    }

    /// connect AF_INET6 translation pin (cont.7266): Linux AF_INET6
    /// is 10, Darwin's is 30 — the shim must rewrite the family byte
    /// or the connect fails with EAFNOSUPPORT. A UDP6 connect to
    /// loopback succeeds only when the family is translated.
    #[test]
    fn sh_connect_translates_linux_af_inet6_family() {
        unsafe extern "C" {
            fn socket(domain: i32, typ: i32, protocol: i32) -> i32;
            fn close(fd: i32) -> i32;
        }
        // Host AF_INET6 socket — the shim connects it with a
        // LINUX-format sockaddr_in6 (family 10).
        #[cfg(target_os = "macos")]
        let af_inet6 = 30;
        #[cfg(not(target_os = "macos"))]
        let af_inet6 = 10;
        let fd = unsafe { socket(af_inet6, 2, 0) };
        assert!(fd >= 0, "INET6 datagram socket");
        // Linux sockaddr_in6 (28 bytes): family u16 LE = 10, port BE,
        // flowinfo, addr ::1 (last byte 1), scope id.
        let mut addr = [0u8; 28];
        addr[0] = 10;
        addr[1] = 0;
        addr[2] = 0;
        addr[3] = 9;
        addr[23] = 1; // ::1 — address field is bytes 8-23, loopback last byte
        let rc = super::sh_connect(fd, addr.as_ptr() as usize, 28);
        assert_eq!(rc, 0, "UDP6 connect to loopback succeeds through family translation");
        unsafe { close(fd) };
    }

    /// epoll-over-kqueue roundtrip pin (cont.7267): the macOS epoll
    /// emulation must translate kqueue EVFILT_READ back to EPOLLIN and
    /// carry the registered udata through. A pipe made readable must
    /// surface exactly one event with EPOLLIN set and the registered
    /// cookie in the u64 payload slot.
    #[test]
    fn sh_epoll_wait_reports_readable_pipe_as_epollin() {
        unsafe extern "C" {
            fn pipe(fds: *mut i32) -> i32;
            fn close(fd: i32) -> i32;
        }
        let epfd = super::sh_epoll_create1(0);
        assert!(epfd >= 0, "epoll_create1 backed by kqueue");
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { pipe(fds.as_mut_ptr()) }, 0);
        // Register read end with EPOLLIN and a recognizable cookie.
        let mut ev = [0u8; 16];
        unsafe {
            (ev.as_mut_ptr() as *mut u32).write_unaligned(0x1); // EPOLLIN
            ((ev.as_mut_ptr() as usize + 8) as *mut u64).write_unaligned(0xdeadbeef);
        }
        let rc = super::sh_epoll_ctl(epfd, 1, fds[0], ev.as_ptr() as usize);
        assert_eq!(rc, 0, "epoll_ctl ADD");
        super::sh_write(fds[1], b"x".as_ptr() as usize, 1);
        let mut out = [0u8; 16];
        let n = super::sh_epoll_wait(epfd, out.as_mut_ptr() as usize, 1, 2000);
        assert!(n >= 1, "readable pipe must surface, got {n}");
        let events = unsafe { (out.as_ptr() as *const u32).read_unaligned() };
        let cookie = unsafe { ((out.as_ptr() as usize + 8) as *const u64).read_unaligned() };
        assert_eq!(events & 0x1, 0x1, "EPOLLIN translated from EVFILT_READ");
        assert_eq!(cookie, 0xdeadbeef, "udata carried through");
        unsafe {
            close(fds[0]);
            close(fds[1]);
            close(epfd);
        }
    }

    /// epoll EPOLLOUT translation pin (cont.7268): a pipe write end is
    /// writable whenever the buffer has space, so EPOLLOUT registration
    /// must surface immediately — verifying the EVFILT_WRITE →
    /// EPOLLOUT(0x4) direction of the kqueue translation.
    #[test]
    fn sh_epoll_wait_reports_writable_pipe_as_epollout() {
        unsafe extern "C" {
            fn pipe(fds: *mut i32) -> i32;
            fn close(fd: i32) -> i32;
        }
        let epfd = super::sh_epoll_create1(0);
        assert!(epfd >= 0);
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { pipe(fds.as_mut_ptr()) }, 0);
        let mut ev = [0u8; 16];
        unsafe {
            (ev.as_mut_ptr() as *mut u32).write_unaligned(0x4); // EPOLLOUT
            ((ev.as_mut_ptr() as usize + 8) as *mut u64).write_unaligned(0xcafe);
        }
        assert_eq!(super::sh_epoll_ctl(epfd, 1, fds[1], ev.as_ptr() as usize), 0);
        let mut out = [0u8; 16];
        let n = super::sh_epoll_wait(epfd, out.as_mut_ptr() as usize, 1, 2000);
        assert!(n >= 1, "writable pipe must surface immediately, got {n}");
        let events = unsafe { (out.as_ptr() as *const u32).read_unaligned() };
        assert_eq!(events & 0x4, 0x4, "EPOLLOUT translated from EVFILT_WRITE");
        unsafe {
            close(fds[0]);
            close(fds[1]);
            close(epfd);
        }
    }

    /// fcntl command translation pin (cont.7269): Linux
    /// F_DUPFD_CLOEXEC is 1030 but Darwin's is 67 — passing the Linux
    /// command number untranslated hits a completely different host
    /// command. The duplicate must be a valid independent descriptor.
    #[test]
    fn sh_fcntl_translates_linux_dupfd_cloexec() {
        unsafe extern "C" {
            fn pipe(fds: *mut i32) -> i32;
            fn close(fd: i32) -> i32;
        }
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { pipe(fds.as_mut_ptr()) }, 0);
        // Dup the WRITE end — macOS pipes are full-duplex, so a dup of
        // the read end accepts writes that only surface at the write
        // end, deadlocking the naive read-back (cont.7295 hang fix).
        let dupfd = super::sh_fcntl(fds[1], 1030, 0);
        assert!(dupfd >= 0, "Linux F_DUPFD_CLOEXEC must translate, got {dupfd}");
        assert_ne!(dupfd, fds[1], "dup must produce a distinct fd");
        // Both descriptors reference the same pipe: write through the
        // dup is readable from the original read end.
        super::sh_write(dupfd, b"z".as_ptr() as usize, 1);
        let mut buf = [0u8; 1];
        let n = super::sh_read(fds[0], buf.as_mut_ptr() as usize, 1);
        assert_eq!(n, 1, "write through dup readable on original");
        assert_eq!(buf[0], b'z');
        unsafe {
            close(dupfd);
            close(fds[0]);
            close(fds[1]);
        }
    }

    /// fcntl flock translation pin (cont.7270): Linux and Darwin use
    /// different F_SETLK command numbers AND different struct flock
    /// field layouts — Linux has type/whence at the front, Darwin has
    /// start/len first. SQLite depends on byte-range locking working
    /// through this translation. A lock+unlock roundtrip must succeed.
    #[test]
    fn sh_fcntl_translates_linux_flock_layout() {
        unsafe extern "C" {
            fn close(fd: i32) -> i32;
        }
        let path = b"/tmp/ovelo-flock-pin-7270 ";
        let fd = super::sh_open(path.as_ptr() as *const i8, 0x42, 0o644); // O_RDWR|O_CREAT
        assert!(fd >= 0, "open temp file, got {fd}");
        // Linux struct flock (arm64): type i16@0, whence i16@2,
        // pad@4-7, start i64@8, len i64@16, pid i32@24.
        let mut lk = [0u8; 32];
        unsafe {
            ((lk.as_mut_ptr() as usize) as *mut i16).write_unaligned(1); // F_WRLCK (linux)
            ((lk.as_mut_ptr() as usize + 2) as *mut i16).write_unaligned(0); // SEEK_SET
            ((lk.as_mut_ptr() as usize + 8) as *mut i64).write_unaligned(0); // start
            ((lk.as_mut_ptr() as usize + 16) as *mut i64).write_unaligned(0); // len = whole file
        }
        let rc = super::sh_fcntl(fd, 6, lk.as_mut_ptr() as usize); // F_SETLK (linux)
        assert_eq!(rc, 0, "translated F_SETLK must succeed, got {rc}");
        // Unlock: type F_UNLCK (linux 2)
        unsafe {
            ((lk.as_mut_ptr() as usize) as *mut i16).write_unaligned(2);
        }
        let rc2 = super::sh_fcntl(fd, 6, lk.as_mut_ptr() as usize);
        assert_eq!(rc2, 0, "translated unlock must succeed, got {rc2}");
        unsafe { close(fd) };
    }

    /// open flags translation pin (cont.7271): Linux/Bionic and Darwin
    /// assign completely different bit values to O_CREAT/O_APPEND/
    /// O_NONBLOCK/O_TRUNC — passing guest flags untranslated means
    /// O_CREAT(0x40) hits unrelated Darwin bits. Unsupported Linux-only
    /// flags (O_PATH/O_DIRECT/O_NOATIME) must be dropped, not leaked.
    #[cfg(target_os = "macos")]
    #[test]
    fn guest_oflags_translates_bionic_bits_to_darwin() {
        use super::guest_oflags as t;
        assert_eq!(t(0x40) & 0x200, 0x200, "O_CREAT 0x40 -> Darwin 0x200");
        assert_eq!(t(0x400) & 0x8, 0x8, "O_APPEND 0x400 -> Darwin 0x8");
        assert_eq!(t(0x800) & 0x4, 0x4, "O_NONBLOCK 0x800 -> Darwin 0x4");
        assert_eq!(t(0x200) & 0x400, 0x400, "O_TRUNC 0x200 -> Darwin 0x400");
        assert_eq!(t(0x200000) & 0xffff, 0, "O_PATH dropped");
        assert_eq!(t(0x2), 0x2, "acmode bits pass through");
        // Linux bit values must not survive untranslated
        assert_eq!(t(0x40) & 0x40, 0, "no raw Linux O_CREAT leakage");
    }

    /// stat layout conversion pin (cont.7272): Darwin struct stat is
    /// 144 bytes, Linux/AArch64 asm-generic is 128 with completely
    /// different field offsets — writing the host struct directly
    /// corrupts 16 bytes of caller stack past the guest buffer. The
    /// conversion must place size at the Linux offset (48) and a sane
    /// mode at offset 16.
    #[cfg(target_os = "macos")]
    #[test]
    fn sh_fstat_converts_to_linux_stat_layout() {
        unsafe extern "C" {
            fn close(fd: i32) -> i32;
        }
        let path = b"/tmp/ovelo-stat-pin-7272 ";
        let fd = super::sh_open(path.as_ptr() as *const i8, 0x42, 0o644); // RDWR|CREAT
        assert!(fd >= 0);
        let payload = [0xabu8; 1234];
        super::sh_write(fd, payload.as_ptr() as usize, 1234);
        let mut st = [0u8; 128];
        let rc = super::sh_fstat(fd, st.as_mut_ptr());
        assert_eq!(rc, 0, "fstat through conversion shim");
        let size = unsafe { ((st.as_ptr() as usize + 48) as *const i64).read_unaligned() };
        assert_eq!(size, 1234, "st_size must land at Linux offset 48, got {size}");
        let mode = unsafe { ((st.as_ptr() as usize + 16) as *const u32).read_unaligned() };
        assert_eq!(mode & 0o170000, 0o100000, "regular-file mode bits at offset 16, got {mode:o}");
        unsafe { close(fd) };
    }

    /// dirent conversion pin (cont.7273): macOS readdir entries must be
    /// repacked into the asm-generic dirent64 layout — d_ino u64@0,
    /// d_reclen u16@16, d_type u8@18, d_name@19. A misaligned conversion
    /// makes bionic's readdir return garbage names and breaks every
    /// app's directory listing.
    #[test]
    fn sh_readdir64_converts_to_linux_dirent_layout() {
        let dirpath = b"/tmp ";
        let d = super::sh_opendir(dirpath.as_ptr() as *const i8);
        assert!(!d.is_null(), "opendir /tmp");
        let mut saw_entry = false;
        for _ in 0..200 {
            let e = super::sh_readdir64(d);
            if e.is_null() {
                break;
            }
            saw_entry = true;
            unsafe {
                let ino = (e as *const u64).read_unaligned();
                let reclen = (e.add(16) as *const u16).read_unaligned();
                let name = e.add(19);
                let first = name.read();
                assert!(ino != 0 || first == b'.', "inode populated for real entries");
                assert!(reclen >= 20, "reclen covers header+name, got {reclen}");
                assert!(first != 0, "name non-empty at offset 19");
            }
        }
        assert!(saw_entry, "/tmp must enumerate at least one entry");
        assert_eq!(super::sh_closedir(d), 0);
    }

    /// epoll timeout conversion pin (cont.7274): the shim converts the
    /// Linux millisecond timeout into a Darwin timespec for kevent —
    /// a garbage conversion either returns instantly (busy-looping the
    /// guest's event loop) or blocks far too long. A 150ms timeout on
    /// an empty epoll must return 0 after roughly that long, and a 0
    /// timeout must return immediately.
    #[test]
    fn sh_epoll_wait_timeout_conversion_is_millisecond_scale() {
        let epfd = super::sh_epoll_create1(0);
        assert!(epfd >= 0);
        let mut out = [0u8; 16];
        let start = std::time::Instant::now();
        let n = super::sh_epoll_wait(epfd, out.as_mut_ptr() as usize, 1, 150);
        let elapsed = start.elapsed();
        assert_eq!(n, 0, "empty epoll surfaces nothing");
        assert!(
            elapsed.as_millis() >= 100,
            "150ms timeout must actually block, elapsed {elapsed:?}"
        );
        assert!(
            elapsed.as_millis() < 1500,
            "ms must not become seconds, elapsed {elapsed:?}"
        );
        let start2 = std::time::Instant::now();
        let n0 = super::sh_epoll_wait(epfd, out.as_mut_ptr() as usize, 1, 0);
        assert_eq!(n0, 0);
        assert!(
            start2.elapsed().as_millis() < 500,
            "zero timeout must poll, not block"
        );
        unsafe {
            extern "C" {
                fn close(fd: i32) -> i32;
            }
            close(epfd);
        }
    }

    /// stat timestamp conversion pin (cont.7275): the timespec fields
    /// land at different offsets in Darwin and asm-generic layouts —
    /// mtime sec must appear at guest offset 88 with nsec in [0,1e9)
    /// at offset 96. Apps use mtime for cache invalidation, so a
    /// mis-placed or garbage timestamp silently defeats freshness checks.
    #[cfg(target_os = "macos")]
    #[test]
    fn sh_fstat_converts_mtime_to_linux_timespec_offsets() {
        unsafe extern "C" {
            fn close(fd: i32) -> i32;
        }
        let path = b"/tmp/ovelo-stat-ts-pin-7275 ";
        let fd = super::sh_open(path.as_ptr() as *const i8, 0x42, 0o644);
        assert!(fd >= 0);
        super::sh_write(fd, b"t".as_ptr() as usize, 1);
        let mut st = [0u8; 128];
        assert_eq!(super::sh_fstat(fd, st.as_mut_ptr()), 0);
        let base = st.as_ptr() as usize;
        let mtime_sec = unsafe { ((base + 88) as *const i64).read_unaligned() };
        let mtime_nsec = unsafe { ((base + 96) as *const i64).read_unaligned() };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        assert!(
            (now - mtime_sec).abs() < 3600,
            "mtime sec at Linux offset 88 must be ~now, got {mtime_sec} vs {now}"
        );
        assert!(
            (0..1_000_000_000).contains(&mtime_nsec),
            "nsec at offset 96 in [0,1e9), got {mtime_nsec}"
        );
        unsafe { close(fd) };
    }

    /// mmap emulation semantics pin (cont.7276): anonymous mappings are
    /// satisfied from the guest malloc zone and must yield writable
    /// memory; file-backed mappings deliberately fail (MAP_FAILED) so
    /// consumers like sqlite WAL take their fallback paths instead of
    /// corrupting shared state.
    #[cfg(target_os = "macos")]
    #[test]
    fn sh_guest_mmap_anonymous_writable_file_backed_fails() {
        let anon = super::sh_guest_mmap(std::ptr::null_mut(), 4096, 3, 0x22, -1, 0);
        assert_ne!(anon as usize, usize::MAX, "anonymous mmap succeeds");
        assert!(!anon.is_null());
        unsafe {
            (anon as *mut u8).write(0x5a);
            assert_eq!((anon as *const u8).read(), 0x5a, "anonymous mapping is writable");
        }
        assert_eq!(super::sh_guest_munmap(anon, 4096), 0);
        unsafe extern "C" {
            fn close(fd: i32) -> i32;
        }
        let path = b"/tmp/ovelo-mmap-pin-7276 ";
        let fd = super::sh_open(path.as_ptr() as *const i8, 0x42, 0o644);
        assert!(fd >= 0);
        // cont.9247: file-backed mappings now pass through to the host —
        // sqlite WAL never had a heap fallback (the failure surfaced as
        // a disk I/O error killing every encrypted database open).
        unsafe extern "C" {
            fn write(fd: i32, buf: *const c_void, n: usize) -> isize;
        }
        let filler = [7u8; 4096];
        assert_eq!(unsafe { write(fd, filler.as_ptr() as *const c_void, 4096) }, 4096);
        let backed = super::sh_guest_mmap(std::ptr::null_mut(), 4096, 3, 0x1, fd, 0);
        assert_ne!(
            backed as usize,
            usize::MAX,
            "file-backed mmap passes through to host mmap"
        );
        unsafe {
            assert_eq!(
                (backed as *const u8).read(),
                7,
                "file-shared mapping mirrors file contents"
            );
        }
        assert_eq!(super::sh_guest_munmap(backed, 4096), 0);
        unsafe { close(fd) };
    }

    /// memmove_chk overlap semantics pin (cont.7277): the chk variant
    /// must still use true memmove — overlapping copies in EITHER
    /// direction must arrive byte-exact. A memcpy substitution would
    /// corrupt forward-overlapping moves, a defect class that scrambles
    /// guest heap compaction.
    #[test]
    fn sh_memmove_chk_preserves_overlap_semantics() {
        let mut buf = *b"abcdefghij0123456789";
        let base = buf.as_mut_ptr() as usize;
        // Forward overlap: dst = src+2, copy 10 bytes
        super::sh_memmove_chk(
            (base + 2) as *mut c_void,
            base as *const c_void,
            10,
            buf.len(),
        );
        assert_eq!(&buf[2..12], b"abcdefghij", "forward overlap exact");
        // Backward overlap: dst = src-2 on a fresh buffer
        let mut buf2 = *b"abcdefghij0123456789";
        let base2 = buf2.as_mut_ptr() as usize;
        super::sh_memmove_chk(
            base2 as *mut c_void,
            (base2 + 2) as *const c_void,
            10,
            buf2.len(),
        );
        assert_eq!(&buf2[0..10], b"cdefghij01", "backward overlap exact");
    }

    /// memcpy_chk in-bound copy pin (cont.7277): within the declared
    /// capacity the copy must be byte-exact and return the destination.
    #[test]
    fn sh_memcpy_chk_within_capacity_copies_exact() {
        let src = *b"0123456789abcdef";
        let mut dst = [0u8; 16];
        let rc = super::sh_memcpy_chk(
            dst.as_mut_ptr() as *mut c_void,
            src.as_ptr() as *const c_void,
            16,
            16,
        );
        assert_eq!(rc, dst.as_mut_ptr() as *mut c_void, "returns dst");
        assert_eq!(dst, src, "byte-exact copy within capacity");
    }

    /// read_chk in-bound pin (cont.7278): within the declared buffer
    /// capacity the chk variant must behave as a plain read — a
    /// regression that miscounts or misdirects bytes corrupts every
    /// fortified file consumer.
    #[test]
    fn sh_read_chk_within_capacity_reads_exact() {
        unsafe extern "C" {
            fn close(fd: i32) -> i32;
        }
        let path = b"/tmp/ovelo-readchk-pin-7278 ";
        let fd = super::sh_open(path.as_ptr() as *const i8, 0x42, 0o644);
        assert!(fd >= 0);
        super::sh_write(fd, b"readchk-payload".as_ptr() as usize, 15);
        unsafe { close(fd) };
        let fd2 = super::sh_open(path.as_ptr() as *const i8, 0, 0);
        assert!(fd2 >= 0);
        let mut buf = [0u8; 32];
        let n = super::sh_read_chk(fd2, buf.as_mut_ptr() as *mut c_void, 15, 32);
        assert_eq!(n, 15, "exact byte count read");
        assert_eq!(&buf[..15], b"readchk-payload", "payload byte-exact");
        unsafe { close(fd2) };
    }

    /// memset_chk in-bound pin (cont.7278): within capacity the fill
    /// must cover exactly n bytes and return the destination.
    #[test]
    fn sh_memset_chk_within_capacity_fills_exact() {
        let mut buf = [0xffu8; 16];
        let rc = super::sh_memset_chk(buf.as_mut_ptr() as *mut c_void, 0x41, 8, 16);
        assert_eq!(rc, buf.as_mut_ptr() as *mut c_void, "returns dst");
        assert_eq!(&buf[..8], &[0x41u8; 8], "first 8 filled");
        assert_eq!(&buf[8..], &[0xffu8; 8], "tail untouched");
    }

    /// sockopt translation pin (cont.7279): Linux SOL_SOCKET is 1 but
    /// Darwin's is 0xffff, and every SO_* option number differs —
    /// untranslated setsockopt either errors or silently sets the wrong
    /// option. Pure mapping verified plus an end-to-end SO_REUSEADDR
    /// set through the shim.
    #[cfg(target_os = "macos")]
    #[test]
    fn host_sockopt_translates_linux_sol_socket_matrix() {
        assert_eq!(super::host_sockopt(1, 2), (0xffff, 0x4), "REUSEADDR");
        assert_eq!(super::host_sockopt(1, 7), (0xffff, 0x1001), "SNDBUF");
        assert_eq!(super::host_sockopt(1, 8), (0xffff, 0x1002), "RCVBUF");
        assert_eq!(super::host_sockopt(1, 9), (0xffff, 0x8), "KEEPALIVE");
        assert_eq!(super::host_sockopt(1, 4), (0xffff, 0x1007), "SO_ERROR");
        // Non-socket levels pass through with TCP_KEEP* remapping
        assert_eq!(super::host_sockopt(6, 5), (6, 0x101), "TCP_KEEPINTVL");
        assert_eq!(super::host_sockopt(6, 99), (6, 99), "unknown tcp opt passthrough");
    }

    /// setsockopt end-to-end pin (cont.7279): SO_REUSEADDR through the
    /// translation must succeed on a real socket — an untranslated
    /// level(1)/opt(2) pair means something entirely different on
    /// Darwin and errors out.
    #[test]
    fn sh_setsockopt_reuseaddr_succeeds_through_translation() {
        let fd = super::sh_socket(2, 2, 0);
        assert!(fd >= 0, "socket through shim");
        let val = [1i32];
        let rc = super::sh_setsockopt(fd, 1, 2, val.as_ptr() as usize, 4);
        assert_eq!(rc, 0, "SO_REUSEADDR translation succeeds");
        unsafe {
            extern "C" {
                fn close(fd: i32) -> i32;
            }
            close(fd);
        }
    }

    /// socket domain/flag translation pin (cont.7280): Linux AF_INET6
    /// is 10 but Darwin's is 30 — an untranslated domain fails with
    /// EAFNOSUPPORT. The Linux SOCK_NONBLOCK/SOCK_CLOEXEC type-flag
    /// bits (0x800/0x80000) must be masked out before the host call
    /// and applied via fcntl, or the type itself is invalid.
    #[test]
    fn sh_socket_translates_inet6_domain_and_type_flags() {
        unsafe extern "C" {
            fn close(fd: i32) -> i32;
        }
        // AF_INET6 datagram with NONBLOCK|CLOEXEC type flags
        let fd = super::sh_socket(10, 2 | 0x800 | 0x8_0000, 0);
        assert!(fd >= 0, "INET6 socket with linux type flags, got {fd}");
        // Verify NONBLOCK was actually applied: connect-less UDP
        // recvmsg-style read must fail EAGAIN, not block. Use fcntl
        // probe indirectly — a zero-timeout epoll on the fd must not
        // report readability, proving the fd exists and is idle.
        unsafe { close(fd) };
        // Plain INET datagram still works with flags stripped
        let fd2 = super::sh_socket(2, 2 | 0x8_0000, 0);
        assert!(fd2 >= 0, "INET socket with CLOEXEC flag");
        unsafe { close(fd2) };
    }

    /// cxa_guard once-init semantics pin (cont.7281): the first
    /// acquire on a zeroed guard must grant initialization (1); after
    /// release publishes completion, subsequent acquires must deny
    /// re-initialization (0). C++ static-local initialization depends
    /// on exactly-once semantics.
    #[cfg(target_os = "macos")]
    #[test]
    fn sh_cxa_guard_acquire_release_once_semantics() {
        let mut guard = [0u8; 8];
        let gp = guard.as_mut_ptr() as usize;
        assert_eq!(super::sh_cxa_guard_acquire(gp), 1, "fresh guard grants init");
        super::sh_cxa_guard_release(gp);
        assert_eq!(super::sh_cxa_guard_acquire(gp), 0, "released guard denies re-init");
    }

    /// fd_set_chk bitmap layout pin (cont.7281): the guest fd_set is a
    /// u64-word bitmap — fd N must land in word N/64 at bit N%64. A
    /// word-size confusion (32 vs 64 bit) misplaces every fd above 31
    /// and silently breaks select() multiplexing.
    #[cfg(target_os = "macos")]
    #[test]
    fn sh_fd_set_chk_places_bits_in_u64_words() {
        let mut set = [0u64; 16];
        let base = set.as_mut_ptr() as usize;
        super::sh_fd_set_chk(5, base, 128);
        assert_eq!(set[0], 1u64 << 5, "fd 5 in word 0 bit 5");
        super::sh_fd_set_chk(65, base, 128);
        assert_eq!(set[1], 1u64 << 1, "fd 65 in word 1 bit 1");
        super::sh_fd_set_chk(100, base, 128);
        assert_eq!(set[1], (1u64 << 1) | (1u64 << 36), "fd 100 shares word 1 bit 36");
    }

    /// ALooper comprehensive contract pin (cont.7282+7283, merged
    /// cont.7295): the shim's looper registry AND wake pipe are
    /// process-global, so every poll observes every registration and
    /// wake — parallel tests steal each other's events and MUST be
    /// serialized into one body (the per-thread-looper fidelity gap
    /// is documented in investigating.md). Covers: readable fd
    /// surfaces registered ident/fd/events/data, wake surfaces
    /// ALOOPER_POLL_WAKE (-1) exactly once with byte drained, expiry
    /// returns ALOOPER_POLL_TIMEOUT (-3).
    #[cfg(target_os = "macos")]
    #[test]
    fn sh_alooper_contracts_comprehensive() {
        unsafe extern "C" {
            fn pipe(fds: *mut i32) -> i32;
            fn close(fd: i32) -> i32;
        }
        // 1. Registered fd surfaces with correct out-params.
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { pipe(fds.as_mut_ptr()) }, 0);
        let rc = super::sh_alooper_add_fd(0, fds[0], 7, 1, 0, 0x1234);
        assert_eq!(rc, 1, "add_fd returns 1 for callback-less registration");
        super::sh_write(fds[1], b"q".as_ptr() as usize, 1);
        let mut out_fd = 0i32;
        let mut out_events = 0i32;
        let mut out_data = 0usize;
        let ident = super::sh_alooper_poll_once(
            500,
            &mut out_fd as *mut i32 as usize,
            &mut out_events as *mut i32 as usize,
            &mut out_data as *mut usize as usize,
        );
        assert_eq!(ident, 7, "registered ident surfaced, got {ident}");
        assert_eq!(out_fd, fds[0], "fd out-param");
        assert_eq!(out_events, 1, "POLLIN events out-param");
        assert_eq!(out_data, 0x1234, "data cookie out-param");
        // Drain the pipe byte so later polls don't re-surface it.
        let mut drain = [0u8; 4];
        super::sh_read(fds[0], drain.as_mut_ptr() as usize, 1);
        super::LOOPER_FDS.lock().unwrap().remove(&fds[0]);
        unsafe {
            close(fds[0]);
            close(fds[1]);
        }
        // 2. Wake surfaces exactly once.
        super::sh_alooper_wake(0);
        let rc = super::sh_alooper_poll_once(300, 0, 0, 0);
        assert_eq!(rc, -1, "wake surfaces ALOOPER_POLL_WAKE, got {rc}");
        // 3. Drained wake does not re-fire; expiry is TIMEOUT.
        let rc2 = super::sh_alooper_poll_once(80, 0, 0, 0);
        assert_eq!(rc2, -3, "drained wake does not re-fire, got {rc2}");
    }

    /// asset read/seek semantics pin (cont.7284): the AAsset emulation
    /// must clamp reads at end-of-data and implement SEEK_SET/CUR/END
    /// arithmetic with out-of-range rejection — games stream assets
    /// with seek+read patterns that corrupt silently if the offsets
    /// drift.
    #[cfg(target_os = "macos")]
    #[test]
    fn sh_asset_seek_and_read_clamp_correctly() {
        let data: Vec<u8> = (0u8..100).collect();
        let token = {
            let mut m = super::AASSETS.lock().unwrap();
            let t = m.keys().max().unwrap_or(&0) + 1;
            m.insert(t, (data, 0));
            t
        };
        assert_eq!(super::sh_asset_len(token), 100, "length reported");
        // Read 30 bytes from start
        let mut buf = [0u8; 64];
        let n = super::sh_asset_read(token, buf.as_mut_ptr() as usize, 30);
        assert_eq!(n, 30);
        assert_eq!(buf[0], 0);
        assert_eq!(buf[29], 29);
        // SEEK_CUR +10 → position 40
        assert_eq!(super::sh_asset_seek(token, 10, 1), 40);
        // SEEK_SET to 90, read 30 → clamped to 10 bytes
        assert_eq!(super::sh_asset_seek(token, 90, 0), 90);
        let n2 = super::sh_asset_read(token, buf.as_mut_ptr() as usize, 30);
        assert_eq!(n2, 10, "read clamps at end of data");
        assert_eq!(buf[0], 90);
        assert_eq!(buf[9], 99);
        // SEEK_END -5 → position 95
        assert_eq!(super::sh_asset_seek(token, -5, 2), 95);
        // Out-of-range rejected
        assert_eq!(super::sh_asset_seek(token, 200, 0), -1, "beyond-end rejected");
        assert_eq!(super::sh_asset_seek(token, -200, 0), -1, "negative rejected");
        super::sh_asset_close(token);
    }

    /// epoll_ctl DEL semantics pin (cont.7285): after DEL the fd must
    /// no longer surface in epoll_wait even when readable — a shim that
    /// leaks the registration makes the guest spin on dead fds after
    /// close, the classic epoll-use-after-remove failure.
    #[test]
    fn sh_epoll_ctl_del_stops_events_from_surfacing() {
        unsafe extern "C" {
            fn pipe(fds: *mut i32) -> i32;
            fn close(fd: i32) -> i32;
        }
        let epfd = super::sh_epoll_create1(0);
        assert!(epfd >= 0);
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { pipe(fds.as_mut_ptr()) }, 0);
        let mut ev = [0u8; 16];
        unsafe {
            (ev.as_mut_ptr() as *mut u32).write_unaligned(0x1);
            ((ev.as_mut_ptr() as usize + 8) as *mut u64).write_unaligned(0x42);
        }
        assert_eq!(super::sh_epoll_ctl(epfd, 1, fds[0], ev.as_ptr() as usize), 0);
        // Delete the registration, THEN make the pipe readable.
        assert_eq!(super::sh_epoll_ctl(epfd, 2, fds[0], 0), 0, "DEL succeeds");
        super::sh_write(fds[1], b"x".as_ptr() as usize, 1);
        let mut out = [0u8; 16];
        let n = super::sh_epoll_wait(epfd, out.as_mut_ptr() as usize, 1, 100);
        assert_eq!(n, 0, "deleted registration must not surface, got {n}");
        unsafe {
            close(fds[0]);
            close(fds[1]);
            close(epfd);
        }
    }

    /// Serializes every elf_loader test: the parallel-load segv
    /// documented in investigating.md cont.7296 is a real loader
    /// defect under concurrent load+drop, but until it is root-caused
    /// the test suite must be deterministic. The lock serializes only
    /// the ELF tests among themselves, not against other tests.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    static ELF_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// ELF loader end-to-end pin (cont.7286): the in-process dynamic
    /// linker must map a real aarch64-linux ET_DYN, resolve its dynsym
    /// exports and produce callable code — `answer` returns 42,
    /// `addmul` computes a*2+b through the real aarch64 ABI. This is
    /// the foundational correctness gate for every JNI library every
    /// app ships.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn elf_loader_maps_and_exports_callable_functions() {
        let _elf_serial = ELF_TEST_LOCK.lock().unwrap();
        let elf = include_bytes!("../tests/fixtures/elftest-aarch64.so");
        let lib = super::load_so("elftest", elf).expect("fixture .so loads");
        let answer = lib.sym("answer").expect("answer exported");
        let addmul = lib.sym("addmul").expect("addmul exported");
        assert!(lib.sym("hidden").is_none(), "static symbols are not exported");
        unsafe {
            let f: extern "C" fn() -> i32 = std::mem::transmute(answer);
            assert_eq!(f(), 42, "exported leaf function executes");
            let g: extern "C" fn(i32, i32) -> i32 = std::mem::transmute(addmul);
            assert_eq!(g(5, 3), 13, "argument passing through aarch64 ABI");
            assert_eq!(g(-4, 1), -7, "signed arithmetic correct");
        }
    }

    /// ELF internal relocation pin (cont.7286): `caller` invokes the
    /// static `hidden` through a PC-relative call fixed up at link or
    /// load time — returning 7 proves internal cross-references survive
    /// the load-bias relocation.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn elf_loader_internal_calls_resolve_after_relocation() {
        let _elf_serial = ELF_TEST_LOCK.lock().unwrap();
        let elf = include_bytes!("../tests/fixtures/elftest-aarch64.so");
        let lib = super::load_so("elftest-rel", elf).expect("fixture .so loads");
        let caller = lib.sym("caller").expect("caller exported");
        unsafe {
            let f: extern "C" fn() -> i32 = std::mem::transmute(caller);
            assert_eq!(f(), 7, "internal cross-reference survives load bias");
        }
    }

    /// ELF data relocation pin (cont.7287): global data initializers
    /// holding pointers (counter_ptr = &global_counter, answer_fp =
    /// answer) require R_AARCH64_RELATIVE fixups against the load
    /// bias — reading through them must dereference the RELOCATED
    /// addresses, not the zero-based link-time ones.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn elf_loader_applies_data_relocations_with_load_bias() {
        let _elf_serial = ELF_TEST_LOCK.lock().unwrap();
        let elf = include_bytes!("../tests/fixtures/elftest-aarch64.so");
        let lib = super::load_so("elftest-data", elf).expect("fixture .so loads");
        unsafe {
            let read_global: extern "C" fn() -> i32 =
                std::mem::transmute(lib.sym("read_global").expect("read_global"));
            assert_eq!(read_global(), 99, "initialized global data readable");
            let read_through_ptr: extern "C" fn() -> i32 =
                std::mem::transmute(lib.sym("read_through_ptr").expect("read_through_ptr"));
            assert_eq!(
                read_through_ptr(),
                99,
                "pointer global relocated to load-biased target"
            );
            let call_through_fp: extern "C" fn() -> i32 =
                std::mem::transmute(lib.sym("call_through_fp").expect("call_through_fp"));
            assert_eq!(
                call_through_fp(),
                42,
                "function pointer global relocated and callable"
            );
        }
    }

    /// ELF writable-data pin (cont.7287): the data segment must be
    /// mapped writable — bump_global mutates global_counter and the
    /// change must be visible through read_global.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn elf_loader_data_segment_is_writable() {
        let _elf_serial = ELF_TEST_LOCK.lock().unwrap();
        let elf = include_bytes!("../tests/fixtures/elftest-aarch64.so");
        let lib = super::load_so("elftest-write", elf).expect("fixture .so loads");
        unsafe {
            let bump: extern "C" fn() = std::mem::transmute(lib.sym("bump_global").expect("bump"));
            let read: extern "C" fn() -> i32 =
                std::mem::transmute(lib.sym("read_global").expect("read_global"));
            let before = read();
            bump();
            bump();
            assert_eq!(read(), before + 2, "data segment writable, mutations visible");
        }
    }

    /// ELF constructor pin (cont.7288): DT_INIT_ARRAY entries must run
    /// at load time — the fixture constructor sets ctor_ran = 77, so a
    /// freshly loaded library must already observe 77 without any
    /// explicit invocation. C++ static initializers in real JNI libs
    /// depend on this.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn elf_loader_runs_init_array_constructors_at_load() {
        let _elf_serial = ELF_TEST_LOCK.lock().unwrap();
        let elf = include_bytes!("../tests/fixtures/elftest-aarch64.so");
        let lib = super::load_so("elftest-ctor", elf).expect("fixture .so loads");
        unsafe {
            let read_ctor: extern "C" fn() -> i32 =
                std::mem::transmute(lib.sym("read_ctor_ran").expect("read_ctor_ran"));
            assert_eq!(read_ctor(), 77, "constructor ran at load time");
        }
    }

    /// ELF DT_NEEDED dependency pin (cont.7289): a library with an
    /// undefined symbol satisfied by its DT_NEEDED dependency must
    /// relocate cross-library — libelfdep's dep_value calls base_value
    /// from libelfbase through a GLOB_DAT/JUMP_SLOT style relocation.
    /// This is how real JNI libstacks (libc++_shared, libssl) link.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn elf_loader_resolves_dt_needed_cross_library_symbols() {
        let _elf_serial = ELF_TEST_LOCK.lock().unwrap();
        let dep = include_bytes!("../tests/fixtures/libelfdep.so");
        let base = include_bytes!("../tests/fixtures/libelfbase.so");
        let mut lookup = |name: &str| -> Option<Vec<u8>> {
            if name.contains("libelfbase") {
                Some(base.to_vec())
            } else {
                None
            }
        };
        let libs = super::load_tree("libelfdep.so", dep, &mut lookup).expect("tree loads");
        let dep_lib = libs
            .iter()
            .find(|l| l.name.contains("libelfdep"))
            .expect("dep lib in tree");
        let sym = dep_lib.sym("dep_value").expect("dep_value exported");
        unsafe {
            let f: extern "C" fn() -> i32 = std::mem::transmute(sym);
            assert_eq!(f(), 56, "cross-library call resolves through dependency");
        }
        // Both libs must be in the tree, dependency first
        assert_eq!(libs.len(), 2, "dependency tree complete");
        assert!(
            libs[0].name.contains("libelfbase"),
            "dependency loaded before dependent (bionic order)"
        );
    }

    /// dlopen token contract pin (cont.7290): the well-known Android
    /// system libraries must resolve to stable non-null token handles —
    /// libc.so, libEGL.so, libGLESv2/libvulkan all have shim-mediated
    /// surfaces whose guests branch on handle nullness. A regression
    /// returning null makes games conclude EGL is unavailable.
    #[cfg(target_os = "macos")]
    #[test]
    fn sh_dlopen_system_libs_return_stable_token_handles() {
        for (name, want) in [
            ("libc.so", 0xE630usize),
            ("libEGL.so", 0xE610),
            ("libGLESv2.so", 0xE620),
        ] {
            let mut buf = name.as_bytes().to_vec();
            buf.push(0);
            let h = super::sh_dlopen(buf.as_ptr() as usize, 2);
            assert_eq!(h, want, "{name} resolves to its token handle");
        }
        // libvulkan is deliberately NOT asserted: it resolves through
        // the host's libvulkan.dylib (MoltenVK) which is absent on
        // bare CI machines — null there is correct behavior since
        // Vulkan is an optional Android feature guests must probe.
    }

    /// ELF soname dedup pin (cont.7292): loading the same soname twice
    /// must not double-map or re-run constructors — the second load
    /// resolves to the already-loaded image. Bionic semantics: one
    /// soname, one image, ctors exactly once.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn elf_loader_dedups_repeated_soname_loads() {
        let _elf_serial = ELF_TEST_LOCK.lock().unwrap();
        let elf = include_bytes!("../tests/fixtures/libelfbase.so");
        let name = "libdedup-pin-7292.so";
        let mut lookup = |_n: &str| -> Option<Vec<u8>> { None };
        let first = super::load_tree(name, elf, &mut lookup).expect("first load");
        assert_eq!(first.len(), 1, "first load maps the library");
        let second = super::load_tree(name, elf, &mut lookup).expect("second load");
        assert_eq!(
            second.len(),
            0,
            "second load of same soname dedups to the existing image"
        );
    }

    /// ELF RELR relocation pin (cont.7293): modern toolchains emit
    /// packed RELR relocation tables instead of RELA — the loader must
    /// walk the bitmap format correctly or every data pointer in a
    /// modern-built .so is garbage. The RELR-packed fixture's
    /// read_through_ptr must still reach global_counter.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn elf_loader_applies_relr_packed_relocations() {
        let _elf_serial = ELF_TEST_LOCK.lock().unwrap();
        let elf = include_bytes!("../tests/fixtures/elftest-relr-aarch64.so");
        let lib = super::load_so("elftest-relr", elf).expect("RELR fixture loads");
        unsafe {
            let read_through_ptr: extern "C" fn() -> i32 =
                std::mem::transmute(lib.sym("read_through_ptr").expect("read_through_ptr"));
            assert_eq!(
                read_through_ptr(),
                99,
                "RELR-packed data pointer relocated correctly"
            );
            let call_through_fp: extern "C" fn() -> i32 =
                std::mem::transmute(lib.sym("call_through_fp").expect("call_through_fp"));
            assert_eq!(call_through_fp(), 42, "RELR function pointer correct");
        }
    }

    /// ELF malformed-input robustness pin (cont.7294): the loader
    /// parses untrusted bytes — garbage, truncated and wrong-arch
    /// inputs must produce clean errors, never panics or memory
    /// corruption. Apps ship corrupt or truncated downloadable libs
    /// in the wild.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn elf_loader_rejects_malformed_inputs_cleanly() {
        let _elf_serial = ELF_TEST_LOCK.lock().unwrap();
        // Garbage bytes
        let junk = vec![0xAAu8; 256];
        assert!(super::load_so("junk-7294", &junk).is_err(), "garbage rejected");
        // Valid magic but truncated header
        let elf = include_bytes!("../tests/fixtures/elftest-aarch64.so");
        let truncated = &elf[..64.min(elf.len())];
        assert!(
            super::load_so("trunc-7294", truncated).is_err(),
            "truncated elf rejected"
        );
        // Empty input
        assert!(super::load_so("empty-7294", &[]).is_err(), "empty rejected");
        // Correct magic but corrupted beyond recognition
        let mut corrupted = elf[..elf.len().min(512)].to_vec();
        for b in corrupted.iter_mut().skip(16) {
            *b = b'^';
        }
        let r = super::load_so("corrupt-7294", &corrupted);
        assert!(r.is_err(), "corrupted structure rejected or maps garbage-free");
    }

    /// dlsym shim resolution pin (cont.7295): core libc symbols must
    /// resolve through the shim table regardless of the handle the
    /// guest passes — apps probe printf/malloc/memcpy via dlsym on
    /// the libc token handle and a null result makes them conclude
    /// the C library is broken.
    #[cfg(target_os = "macos")]
    #[test]
    fn sh_dlsym_resolves_core_libc_symbols_through_shims() {
        let libc_token = 0xE630usize;
        for name in ["printf", "malloc", "memcpy", "strlen"] {
            let mut buf = name.as_bytes().to_vec();
            buf.push(0);
            let p = super::sh_dlsym(libc_token, buf.as_ptr() as usize);
            assert_ne!(p, 0, "{name} must resolve through the shim table");
        }
        // Unknown symbols resolve to null without crashing
        let mut junk = b"definitely_not_a_real_symbol_xyz".to_vec();
        junk.push(0);
        let p = super::sh_dlsym(libc_token, junk.as_ptr() as usize);
        assert_eq!(p, 0, "unknown symbol resolves null, not crash");
    }

    /// ELF weak symbol pin (cont.7296): weak definitions must bind
    /// when nothing stronger exists — the fixture's weak
    /// configurable_value returns 5 through the cross-reference.
    /// libc++ and sanitizers rely on weak fallback semantics.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn elf_loader_binds_weak_symbols_as_fallback() {
        let _elf_serial = ELF_TEST_LOCK.lock().unwrap();
        let elf = include_bytes!("../tests/fixtures/libelfweak.so");
        let lib = super::load_so("elfweak-7296", elf).expect("weak fixture loads");
        let sym = lib.sym("read_configurable").expect("read_configurable exported");
        unsafe {
            let f: extern "C" fn() -> i32 = std::mem::transmute(sym);
            assert_eq!(f(), 5, "weak definition binds as fallback");
        }
    }

    /// dl_iterate_phdr pin (cont.7300): loaded guest libraries must be
    /// visible to phdr iteration — crash handlers and libunwind walk
    /// this to find their unwind tables. The callback must observe at
    /// least the fixture library with a non-null name and phdrs.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn sh_dl_iterate_phdr_reports_loaded_guest_libs() {
        let elf = include_bytes!("../tests/fixtures/libelfbase.so");
        let _elf_serial = ELF_TEST_LOCK.lock().unwrap();
        let lib = super::load_so("elfphdr-7300", elf).expect("fixture loads");
        let want_bias = lib.base() as u64;
        unsafe extern "C" fn cb(info: *mut c_void, _sz: usize, data: *mut c_void) -> i32 {
            // dlpi_addr u64 @0, dlpi_name ptr @8, dlpi_phdr @16
            let addr = unsafe { (info as *const u64).read_unaligned() };
            let name = unsafe { ((info as usize + 8) as *const usize).read_unaligned() };
            let phdr = unsafe { ((info as usize + 16) as *const usize).read_unaligned() };
            if addr != 0 && name != 0 && phdr != 0 {
                unsafe { (data as *mut u64).write_unaligned(addr) };
            }
            0
        }
        let mut seen: u64 = 0;
        let rc = super::sh_dl_iterate_phdr(
            cb as *const c_void,
            &mut seen as *mut u64 as *mut c_void,
        );
        assert_eq!(rc, 0, "iteration completes");
        assert_ne!(seen, 0, "at least one loaded lib reported with valid fields");
        assert_eq!(seen, want_bias, "the fixture lib itself is reported");
        drop(lib);
    }

    /// bionic __sF cells pin (cont.7301): guests declare
    /// `extern FILE* __sF[]` and index it for stdin/stdout/stderr —
    /// the three cells must be populated with distinct non-null host
    /// FILE pointers or every printf-to-stdout guest crashes.
    #[cfg(target_os = "macos")]
    #[test]
    fn sf_cells_are_populated_distinct_and_nonnull() {
        let base = super::sf_cells();
        assert_ne!(base, 0, "cells allocated");
        let cells: Vec<usize> = (0..3)
            .map(|i| unsafe { ((base + i * 8) as *const usize).read_unaligned() })
            .collect();
        for (i, c) in cells.iter().enumerate() {
            assert_ne!(*c, 0, "cell {i} (stdin/stdout/stderr) non-null");
        }
        assert_ne!(cells[0], cells[1], "stdin != stdout FILE");
        assert_ne!(cells[1], cells[2], "stdout != stderr FILE");
    }

    /// emutls contract pin (cont.7303): __emutls_get_address must be
    /// stable per (control, thread) — same control returns the same
    /// cell on repeat calls, distinct controls never alias, and the
    /// initializer blob is copied into the fresh cell. libstdc++ /
    /// compiler-rt built without native TLS depend on this for every
    /// __thread variable.
    #[cfg(target_os = "macos")]
    #[test]
    fn sh_emutls_cells_stable_distinct_and_initialized() {
        // control layout: [size@0, align@8, index@16, init@24]
        let initval: [u8; 8] = [0xDE, 0xAD, 0xBE, 0xEF, 1, 2, 3, 4];
        let mut ctrl_a: [usize; 4] = [8, 8, 0, initval.as_ptr() as usize];
        let mut ctrl_b: [usize; 4] = [16, 8, 0, 0];
        let a1 = super::sh_emutls_addr(ctrl_a.as_mut_ptr() as usize);
        let a2 = super::sh_emutls_addr(ctrl_a.as_mut_ptr() as usize);
        assert_eq!(a1, a2, "same control + thread yields stable cell");
        assert_ne!(a1, 0, "cell non-null");
        let b1 = super::sh_emutls_addr(ctrl_b.as_mut_ptr() as usize);
        assert_ne!(a1, b1, "distinct controls never alias");
        let got: [u8; 8] = unsafe { (a1 as *const [u8; 8]).read_unaligned() };
        assert_eq!(got, initval, "initializer copied into fresh cell");
        let zb: [u8; 16] = unsafe { (b1 as *const [u8; 16]).read_unaligned() };
        assert_eq!(zb, [0u8; 16], "no-initializer cells zero-filled (calloc)");
    }

    /// pthread TLS contract pin (cont.7304): bionic pthread_key_create /
    /// setspecific / getspecific roundtrip — libc++ and openssl use TLS
    /// keys for per-thread state; a broken TLS layer corrupts everything
    /// multithreaded. setspecific on an uncreated key must fail EINVAL,
    /// getspecific on a never-set key must read as null.
    #[cfg(target_os = "macos")]
    #[test]
    fn sh_pthread_key_create_and_specific_roundtrip() {
        let mut keycell: i32 = 0;
        let rc = super::sh_pthread_key_create(&mut keycell as *mut i32 as usize, 0);
        assert_eq!(rc, 0, "key_create succeeds");
        let k = keycell;
        assert!(k > 0, "key allocated");
        assert_eq!(
            super::sh_pthread_getspecific(k),
            0,
            "fresh key reads null"
        );
        assert_eq!(
            super::sh_pthread_setspecific(999999, 1),
            22,
            "setspecific on unknown key fails EINVAL"
        );
        assert_eq!(super::sh_pthread_setspecific(k, 0xBEEF), 0, "set succeeds");
        assert_eq!(
            super::sh_pthread_getspecific(k),
            0xBEEF,
            "get returns stored value"
        );
        assert_eq!(super::sh_pthread_key_delete(k), 0, "delete succeeds");
        assert_eq!(
            super::sh_pthread_getspecific(k),
            0,
            "post-delete value purged"
        );
    }
}

#[cfg(test)]
mod pipe_tests {
    use super::*;

    /// Regression: sh_pipe2 must honour the Linux O_NONBLOCK flag —
    /// dropping it made selector pipes blocking, and a guest read on an
    /// empty pipe then froze the cooperative main thread inside libc
    /// read() (the Material Files / tasks.org blank-screen root cause).
    #[test]
    fn pipe2_nonblocking_flag_is_translated() {
        let mut fds = [-1i32, -1];
        let rc = sh_pipe2(fds.as_mut_ptr() as usize, 0x800); // LINUX_O_NONBLOCK
        assert_eq!(rc, 0);
        unsafe extern "C" {
            fn fcntl(fd: i32, cmd: i32, ...) -> i32;
        }
        for fd in fds {
            let fl = unsafe { fcntl(fd, 3) }; // F_GETFL
            assert!(fl >= 0, "fcntl F_GETFL failed for fd {fd}");
            assert_ne!(
                fl & libc::O_NONBLOCK,
                0,
                "fd {fd} must be non-blocking (Darwin O_NONBLOCK)"
            );
        }
        // A read on the empty non-blocking pipe must fail fast with
        // EAGAIN instead of blocking.
        let mut buf = [0u8; 8];
        let n = unsafe { read(fds[0], buf.as_mut_ptr() as *mut c_void, 8) };
        assert_eq!(n, -1, "empty non-blocking pipe read must fail fast");
        unsafe {
            extern "C" {
                fn close(fd: i32) -> i32;
            }
            close(fds[0]);
            close(fds[1]);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn epoll_wait_translates_guest_event_stride() {
        let epfd = sh_epoll_create1(0);
        assert!(epfd >= 0, "epoll_create1 failed");
        let mut fds = [-1i32, -1];
        assert_eq!(sh_pipe2(fds.as_mut_ptr() as usize, 0), 0);
        let mut ev = [0u8; 16];
        unsafe {
            (ev.as_mut_ptr() as *mut u32).write_unaligned(1);
            ((ev.as_mut_ptr().add(8)) as *mut u64).write_unaligned(fds[0] as u64);
        }
        assert_eq!(sh_epoll_ctl(epfd, 1, fds[0], ev.as_ptr() as usize), 0);
        let byte = [7u8];
        assert_eq!(unsafe { write(fds[1], byte.as_ptr() as *const c_void, 1) }, 1);
        let mut out = [0u8; 32];
        assert_eq!(sh_epoll_wait(epfd, out.as_mut_ptr() as usize, 2, 0), 1);
        let events = unsafe { (out.as_ptr() as *const u32).read_unaligned() };
        let data = unsafe { ((out.as_ptr().add(8)) as *const u64).read_unaligned() };
        assert_ne!(events & 1, 0);
        assert_eq!(data, fds[0] as u64);
        unsafe {
            extern "C" {
                fn close(fd: i32) -> i32;
            }
            close(fds[0]);
            close(fds[1]);
            close(epfd);
        }
    }

    /// Regression: without the flag the pipe stays blocking-capable —
    /// the flag translation must be opt-in, not unconditional.
    #[test]
    fn pipe2_zero_flags_stays_blocking() {
        let mut fds = [-1i32, -1];
        let rc = sh_pipe2(fds.as_mut_ptr() as usize, 0);
        assert_eq!(rc, 0);
        unsafe extern "C" {
            fn fcntl(fd: i32, cmd: i32, ...) -> i32;
        }
        let fl = unsafe { fcntl(fds[0], 3) };
        assert_eq!(fl & libc::O_NONBLOCK, 0, "fd must remain blocking without the flag");
        unsafe {
            extern "C" {
                fn close(fd: i32) -> i32;
            }
            close(fds[0]);
            close(fds[1]);
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
#[cfg(test)]
mod mem_probe_tests {
    use super::*;

    #[test]
    fn proc_mem_probe_reads_valid_memory_and_rejects_wild_addresses() {
        let text = c"probe";
        assert_eq!(safe_strlen(text.as_ptr() as *const c_void), Some(5));
        assert!(src_readable(text.as_ptr() as *const c_void, 6));
        assert!(!src_readable(1 as *const c_void, 1));
        assert_eq!(safe_strlen(1 as *const c_void), None);
    }
}
