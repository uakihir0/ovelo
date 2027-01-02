//! ovelo CLI: `inspect` / `install` / `run` / `diagnose` (design doc §12).
//!
//! Exit codes: 0 ok, 1 runtime error (OveloError printed as
//! `CATEGORY [phase] cause`), 2 usage.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ovelo_apk::install::{AppId, InstallRecord, InstallStore};
use ovelo_apk::zip::{parse_central_directory, read_entry, ZipLimits};
use ovelo_apk::{inspect_apk, install_split_set, ApkInfo, DeviceProfile};
use ovelo_dex::DexFile;
use ovelo_error::{ErrorCategory, OveloError, Phase};

fn err(cause: &str) -> OveloError {
    OveloError::new(ErrorCategory::PkgInvalid, Phase::Install, cause)
}

/// Cached debug flag for the frame loop. These are diagnostic process
/// settings; avoiding an environment lookup/copy every tick keeps idle
/// frames cheap without changing opt-in behavior.
fn cli_dbg_flag(name: &'static str) -> bool {
    thread_local! {
        static CACHE: std::cell::RefCell<Vec<(usize, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let key = name.as_ptr() as usize;
    CACHE.with(|c| {
        if let Some((_, v)) = c.borrow().iter().find(|(k, _)| *k == key) {
            return *v;
        }
        let v = std::env::var_os(name).is_some();
        c.borrow_mut().push((key, v));
        v
    })
}

/// Frame-text semantic fallback for tapview: locate a rendered text run
/// containing the needle and return the center of the matched portion in
/// logical coordinates. Covers pure-compose UIs, whose content never
/// enters the android View pseudo-text tree but always rasterizes
/// through the frame canvas. Among containing runs prefer the shortest —
/// a button label is a tighter target than a paragraph embedding the
/// same words. Runs inside the surface win when `pw`/`ph` are nonzero:
/// overlapping capture paths can draw the same label twice in one frame
/// — a stale materialized copy at frozen pre-scroll positions beneath
/// the live one — and the shortest-run preference alone can latch onto
/// the stale entry forever (feeder's edit-feed OK stayed at its
/// un-scrolled (314,802) through 131 re-arms while the visible column
/// had scrolled, cont.7851). An in-surface run is always the better tap
/// target when one exists.
fn frame_text_center_in(needle: &str, pw: i32, ph: i32) -> Option<(i32, i32)> {
    let needle_lc = needle.to_ascii_lowercase();
    if needle_lc.is_empty() {
        return None;
    }
    let mut best: Option<(i32, i32, usize)> = None;
    let mut best_in: Option<(i32, i32, usize)> = None;
    for ft in ovelo_ui::frame_texts() {
        let hay = ft.text.to_ascii_lowercase();
        let Some(pos) = hay.find(&needle_lc) else {
            continue;
        };
        // Center of the matched substring within the run, assuming
        // roughly uniform per-char advance.
        let chars = ft.text.chars().count().max(1) as f32;
        let start_frac = ft.text[..pos].chars().count() as f32 / chars;
        let len_frac = needle.chars().count() as f32 / chars;
        let cx = ft.x + (ft.width * (start_frac + len_frac / 2.0)) as i32;
        let cy = ft.baseline - (ft.size * 0.35) as i32;
        let run_len = ft.text.len();
        if best.is_none_or(|(_, _, bl)| run_len < bl) {
            best = Some((cx, cy, run_len));
        }
        let inside = pw > 0 && cx >= 0 && cy >= 0 && cx < pw && cy < ph;
        if inside && best_in.is_none_or(|(_, _, bl)| run_len < bl) {
            best_in = Some((cx, cy, run_len));
        }
    }
    best_in.or(best).map(|(x, y, _)| (x, y))
}

/// The default install store root: `~/.ovelo/store`.
fn store_root() -> Result<PathBuf, OveloError> {
    let home = std::env::var_os("HOME").ok_or_else(|| err("cli.home.missing"))?;
    Ok(PathBuf::from(home).join(".ovelo").join("store"))
}

fn default_store() -> Result<InstallStore, OveloError> {
    InstallStore::open(store_root()?)
}

/// Copy the previous temp-backed external-storage tree into the persistent
/// store without overwriting files already created there. This is a migration
/// bridge for installs written before shared storage became persistent.
fn migrate_external_storage_tree(src: &std::path::Path, dst: &std::path::Path) -> bool {
    if src == dst {
        return true;
    }
    let rd = match std::fs::read_dir(src) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
        Err(_) => return false,
    };
    let mut complete = true;
    for entry in rd {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                complete = false;
                continue;
            }
        };
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let Ok(ft) = entry.file_type() else {
            complete = false;
            continue;
        };
        if ft.is_dir() {
            if std::fs::create_dir_all(&to).is_err() || !migrate_external_storage_tree(&from, &to) {
                complete = false;
            }
        } else if ft.is_file() && !to.exists() {
            if let Some(parent) = to.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            // Fixed short process-unique temporary names avoid both filename
            // length failures and collisions with real guest files.
            let mut tmp = None;
            for n in 0..1000u32 {
                let candidate = dst.join(format!(".ovelo-migrate-{}-{n}", std::process::id()));
                if !candidate.exists() {
                    tmp = Some(candidate);
                    break;
                }
            }
            let Some(tmp) = tmp else {
                complete = false;
                continue;
            };
            match std::fs::copy(&from, &tmp).and_then(|_| std::fs::rename(&tmp, &to)) {
                Ok(_) => {}
                Err(_) => {
                    let _ = std::fs::remove_file(&tmp);
                    complete = false;
                }
            }
        }
    }
    complete
}

/// Canonical signer fingerprint for `bytes`, or `""` when unsigned
/// (mirrors `install_apk`'s multi-signer join).
fn apk_signer(bytes: &[u8]) -> String {
    match ovelo_apk::verify_v2(bytes) {
        Ok(signers) => {
            let mut h: Vec<&str> = signers.iter().map(|s| s.cert_sha256.as_str()).collect();
            h.sort_unstable();
            h.join("+")
        }
        Err(_) => String::new(),
    }
}

/// Append a ledger row for `info` under the default store (§14).
fn ledger_record(
    info: &ApkInfo,
    signer: &str,
    backend: &str,
    scenario: &str,
    result: &str,
    detail: &str,
    announce: bool,
) {
    let rec = ledger::LedgerRecord {
        fixture_sha256: info.sha256.clone(),
        package: info.manifest.package.clone(),
        version_code: info.manifest.version_code,
        target_sdk: info.manifest.target_sdk,
        signer: signer.to_string(),
        os: ledger::host_os(),
        backend: backend.to_string(),
        scenario: scenario.to_string(),
        result: result.to_string(),
        detail: detail.to_string(),
        runtime_version: env!("CARGO_PKG_VERSION").to_string(),
    };
    match store_root().map(|r| ledger::Ledger::at(&r)).and_then(|l| {
        l.record(&rec).map_err(|e| {
            eprintln!("ovelo: ledger write failed: {e}");
            e
        })
    }) {
        Ok(p) if announce => println!("ledger    {}", p.display()),
        _ => {}
    }
}

mod gate;
mod ledger;
mod worker;

/// Private malloc zone for Rust allocations (macOS): guest `.so`
/// code can write wildly through bad pointers; when that damage
/// lands in the *default* zone's freelists the next `Vec`/`HashMap`
/// growth segfaults inside `malloc`. Parking Rust's heap in its own
/// zone both hardens the runtime and narrows diagnosis — if crashes
/// stop, the corruptor targets default-zone pages specifically.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod rustzone {
    use std::alloc::{GlobalAlloc, Layout};
    use std::ffi::c_void;
    use std::sync::OnceLock;

    unsafe extern "C" {
        fn malloc_create_zone(start_size: usize, flags: u32) -> *mut c_void;
        fn malloc_zone_malloc(zone: *mut c_void, size: usize) -> *mut c_void;
        fn malloc_zone_realloc(zone: *mut c_void, ptr: *mut c_void, size: usize) -> *mut c_void;
        fn malloc_zone_free(zone: *mut c_void, ptr: *mut c_void);
        fn malloc_zone_memalign(zone: *mut c_void, align: usize, size: usize) -> *mut c_void;
        fn malloc(size: usize) -> *mut c_void;
        fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
        fn free(ptr: *mut c_void);
        fn posix_memalign(memptr: *mut *mut c_void, align: usize, size: usize) -> i32;
    }

    /// Reentrancy-safe env flag read: OnceLock::get_or_init would
    /// deadlock — env::var_os allocates, and its temporaries' dealloc
    /// re-enters this flag check from inside the allocator. A tri-state
    /// atomic (0 unset, 1 probing, 2 on, 3 off) defaults to `false`
    /// while another thread probes.
    fn env_flag(name: &str, cell: &std::sync::atomic::AtomicU8) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        match cell.load(Relaxed) {
            2 => true,
            3 => false,
            _ => {
                if cell.compare_exchange(0, 1, Relaxed, Relaxed).is_ok() {
                    let v = std::env::var_os(name).is_some();
                    cell.store(if v { 2 } else { 3 }, Relaxed);
                    v
                } else {
                    false
                }
            }
        }
    }

    /// OVELO_NOZONE bypasses the private zone so GuardMalloc
    /// (`DYLD_INSERT_LIBRARIES=/usr/lib/libgmalloc.dylib`) can page-guard
    /// every Rust allocation and catch the corrupting write red-handed.
    fn nozone() -> bool {
        static S: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
        env_flag("OVELO_NOZONE", &S)
    }

    /// OVELO_LEAK: never return memory to the zone — freed chunks are
    /// where a stray write gets picked up as a "freelist node"; if the
    /// crash signature changes/disappears, the corruptor's damage lives
    /// in free-chunk metadata rather than live allocations.
    fn leak() -> bool {
        static S: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
        env_flag("OVELO_LEAK", &S)
    }

    /// Allocation census/backtrace sampling is heavy instrumentation:
    /// three atomic RMWs per alloc plus two per dealloc, and every
    /// 4093rd hot-bin allocation pays a force_capture + format cost of
    /// hundreds of microseconds (boot samples showed fmt/write,
    /// backtrace symbolication and current_dir dominating execution).
    /// It exists solely to feed the OVELO_MEMDBG frame census, so gate
    /// all of it behind that flag — default-off. The relaxed load is a
    /// single read-only atomic per operation (nanoseconds, no cache-line
    /// contention after initialization), vs the RMW storm before.
    fn memdbg() -> bool {
        static S: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
        env_flag("OVELO_MEMDBG", &S)
    }

    fn zone() -> *mut c_void {
        static Z: OnceLock<usize> = OnceLock::new();
        *Z.get_or_init(|| unsafe { malloc_create_zone(0, 0) as usize }) as *mut c_void
    }

    /// Publish the zone pointer for dexrt's OVELO_ZONECHECK tagging.
    pub fn publish() {
        ovelo_dexrt::RUST_ZONE.store(zone() as usize, std::sync::atomic::Ordering::Relaxed);
    }

    // Per-size-class live-allocation census for the host-leak hunt
    // (cont.493 design): ~28KB/frame retained with all VM tables flat —
    // these bins pin which size classes grow, then malloc_history on a
    // few survivors attributes the host-system caller. Printed by the
    // OVELO_MEMDBG frame census. Bins: <=16, <=32, <=64, <=128, <=256,
    // <=512, larger.
    pub static ALLOC_BINS: [std::sync::atomic::AtomicUsize; 7] =
        [const { std::sync::atomic::AtomicUsize::new(0) }; 7];
    pub static ALLOC_LIVE_BYTES: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);

    pub fn bin_of(size: usize) -> usize {
        match size {
            0..=16 => 0,
            17..=32 => 1,
            33..=64 => 2,
            65..=128 => 3,
            129..=256 => 4,
            257..=512 => 5,
            _ => 6,
        }
    }

    // Sample-pointer rings for content introspection of leaked blocks
    // (cont.500 pair-hunt): every 997th allocation in the hot bins keeps
    // its address in a fixed ring; the OVELO_MEMDBG census hex-dumps the
    // first bytes of the most recent samples — leaked blocks persist, so
    // their content (text, vtable-ish pointers, length prefixes) is the
    // attribution evidence malloc_history cannot provide here.
    pub static SAMPLE32: [std::sync::atomic::AtomicUsize; 8] =
        [const { std::sync::atomic::AtomicUsize::new(0) }; 8];
    pub static SAMPLE256: [std::sync::atomic::AtomicUsize; 8] =
        [const { std::sync::atomic::AtomicUsize::new(0) }; 8];
    static SAMPLE_TICK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    // Allocation-site backtrace ring (cont.502): every 4093rd allocation
    // in the leaking bins captures a backtrace so the census can print
    // WHERE the per-frame churn blocks are minted. try_lock + a
    // thread-local guard keep this reentrancy- and deadlock-safe: the
    // capture/format/push allocations themselves re-enter the allocator
    // but the guard is already set, so they skip sampling.
    pub static BT_RING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    static BT_TICK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    thread_local! {
        static IN_BT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    fn count_alloc_ptr(size: usize, p: *mut u8) {
        if !memdbg() {
            return;
        }
        ALLOC_BINS[bin_of(size)].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        ALLOC_LIVE_BYTES.fetch_add(size, std::sync::atomic::Ordering::Relaxed);
        let t = SAMPLE_TICK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if t.is_multiple_of(997) {
            let ring = match size {
                17..=32 => &SAMPLE32,
                129..=256 if size > 128 => &SAMPLE256,
                _ => return,
            };
            ring[(t / 997) % 8].store(p as usize, std::sync::atomic::Ordering::Relaxed);
        }
        if matches!(size, 17..=32) || matches!(size, 129..=256) {
            let bt = BT_TICK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if bt.is_multiple_of(4093) && !IN_BT.with(|c| c.replace(true)) {
                let trace = format!("{:?}", std::backtrace::Backtrace::force_capture());
                if let Ok(mut g) = BT_RING.try_lock() {
                    if g.len() >= 4 {
                        g.remove(0);
                    }
                    g.push(format!("size={size}
{trace}"));
                }
                IN_BT.with(|c| c.set(false));
            }
        }
    }

    fn count_dealloc(size: usize) {
        if !memdbg() {
            return;
        }
        ALLOC_BINS[bin_of(size)].fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        ALLOC_LIVE_BYTES.fetch_sub(size, std::sync::atomic::Ordering::Relaxed);
    }

    pub struct ZoneAlloc;
    impl ZoneAlloc {
        unsafe fn alloc_inner(&self, l: Layout) -> *mut u8 {
            if nozone() {
                if l.align() > 16 {
                    let mut p: *mut c_void = std::ptr::null_mut();
                    if posix_memalign(&mut p, l.align(), l.size()) == 0 {
                        return p as *mut u8;
                    }
                    return std::ptr::null_mut();
                }
                return malloc(l.size()) as *mut u8;
            }
            if l.align() > 16 {
                malloc_zone_memalign(zone(), l.align(), l.size()) as *mut u8
            } else {
                malloc_zone_malloc(zone(), l.size()) as *mut u8
            }
        }
    }

    unsafe impl GlobalAlloc for ZoneAlloc {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let p = self.alloc_inner(l);
            if !p.is_null() {
                count_alloc_ptr(l.size(), p);
            }
            p
        }

        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            // Route through `alloc` so >16-byte alignments are honored
            // in every mode (calloc/malloc_zone_calloc cap at 16).
            let p = self.alloc(l);
            if !p.is_null() {
                std::ptr::write_bytes(p, 0, l.size());
            }
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, _l: Layout) {
            if leak() {
                return;
            }
            count_dealloc(_l.size());
            if nozone() {
                return free(p as *mut c_void);
            }
            malloc_zone_free(zone(), p as *mut c_void)
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            if leak() {
                let np = self.alloc(Layout::from_size_align_unchecked(n, l.align()));
                if !np.is_null() {
                    std::ptr::copy_nonoverlapping(p, np, l.size().min(n));
                }
                return np;
            }
            if l.align() > 16 {
                // libc realloc doesn't preserve over-aligned storage —
                // move through alloc so the new block honors `l.align()`.
                let np = self.alloc(Layout::from_size_align_unchecked(n, l.align()));
                if !np.is_null() {
                    std::ptr::copy_nonoverlapping(p, np, l.size().min(n));
                    self.dealloc(p, l);
                }
                return np;
            }
            if nozone() {
                // realloc (not reallocf): on failure the old block must
                // stay live — reallocf frees it and Rust would touch or
                // double-free a dead pointer on the error path.
                let np = realloc(p as *mut c_void, n) as *mut u8;
                if !np.is_null() {
                    count_dealloc(l.size());
                    count_alloc_ptr(n, np);
                }
                return np;
            }
            let np = malloc_zone_realloc(zone(), p as *mut c_void, n) as *mut u8;
            if !np.is_null() {
                count_dealloc(l.size());
                count_alloc_ptr(n, np);
            }
            np
        }
    }

    /// Copy a fixed-size diagnostic sample from a pointer captured by the
    /// allocator ring. Only used by opt-in memory-leak diagnostics.
    pub(crate) fn sample24(p: usize) -> [u8; 24] {
        let mut bytes = [0u8; 24];
        unsafe { std::ptr::copy_nonoverlapping(p as *const u8, bytes.as_mut_ptr(), 24) };
        bytes
    }

    #[global_allocator]
    static A: ZoneAlloc = ZoneAlloc;
}

enum Cmd {
    Inspect {
        apk: PathBuf,
        json: bool,
    },
    Install {
        apks: Vec<PathBuf>,
        json: bool,
    },
    Run {
        app: String,
    },
    Diagnose {
        apk: PathBuf,
        json: bool,
    },
    Gate {
        path: PathBuf,
    },
    /// Disassemble a dex method for debugging (`apk class.method?`).
    Disas {
        apk: PathBuf,
        class: String,
        method: Option<String>,
    },
    Help,
}

fn parse_args(argv: &[String]) -> Result<Cmd, OveloError> {
    let sub = argv.get(1).map(|s| s.as_str()).unwrap_or("help");
    // `--` ends option parsing so `-foo.apk` filenames still work —
    // flags after it are positional args, not options.
    let mut json = false;
    let mut pos: Vec<&String> = Vec::new();
    let mut seen_sep = false;
    let mut unknown_flag = false;
    for a in argv.iter().skip(2) {
        if !seen_sep && a == "--" {
            seen_sep = true;
        } else if !seen_sep && a == "--json" {
            json = true;
        } else if !seen_sep && a.starts_with('-') {
            unknown_flag = true;
        } else {
            pos.push(a);
        }
    }
    // `install` accepts a split set (base + config.* APKs); every other
    // subcommand takes exactly one positional arg.
    let (min_args, max_args) = match sub {
        "install" => (1, usize::MAX),
        "disas" => (2, 3),
        _ => (1, 1),
    };
    if sub != "help"
        && sub != "--help"
        && sub != "-h"
        && (unknown_flag || pos.len() < min_args || pos.len() > max_args)
    {
        return Err(err("cli.usage"));
    }
    let arg = pos.first().copied();
    match (sub, arg) {
        ("inspect", Some(p)) => Ok(Cmd::Inspect {
            apk: p.into(),
            json,
        }),
        ("install", Some(_)) => Ok(Cmd::Install {
            apks: pos.iter().map(|p| PathBuf::from(*p)).collect(),
            json,
        }),
        ("run", Some(a)) => Ok(Cmd::Run { app: a.clone() }),
        ("diagnose", Some(p)) => Ok(Cmd::Diagnose {
            apk: p.into(),
            json,
        }),
        ("gate", Some(p)) => Ok(Cmd::Gate { path: p.into() }),
        ("disas", Some(a)) => Ok(Cmd::Disas {
            apk: a.into(),
            class: pos.get(1).map(|s| s.to_string()).unwrap_or_default(),
            method: pos.get(2).map(|s| s.to_string()),
        }),
        ("help", _) | ("--help", _) | ("-h", _) => Ok(Cmd::Help),
        _ => Err(err("cli.usage")),
    }
}

const USAGE: &str = "ovelo — Android app compatibility runtime for macOS

USAGE:
    ovelo inspect  <apk> [--json]   manifest/features/ABIs/dex inventory
    ovelo install  <apk> [splits.apk ...] [--json]
                                  verify signature(s) + commit to the store
    ovelo run      <package>        launch the installed app
    ovelo diagnose <apk>  [--json]  compatibility report (+ ledger record)
    ovelo gate     <binary|.app>    distribution gate: sign/entitlements/notarization
";

fn read_apk(p: &Path) -> Result<Vec<u8>, OveloError> {
    std::fs::read(p).map_err(|e| err("cli.apk.read").with_detail(format!("{}: {e}", p.display())))
}

/// Escape control characters before printing untrusted APK fields to a
/// terminal — a crafted versionName must not be able to inject escape
/// sequences and alter what the user sees.
fn disp(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_control() {
                format!("\\u{{{:x}}}", c as u32)
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// `{:?}`-formatted JSON for an `Option` (`null` or the value).
fn jopt<T: std::fmt::Debug>(o: &Option<T>) -> String {
    match o {
        Some(v) => format!("{v:?}"),
        None => "null".to_string(),
    }
}

fn print_inspect(info: &ApkInfo, json: bool) {
    let m = &info.manifest;
    if json {
        println!("{{");
        println!("  \"package\": {:?},", m.package);
        println!("  \"versionCode\": {},", m.version_code);
        println!("  \"versionName\": {},", jopt(&m.version_name));
        println!("  \"minSdk\": {},", jopt(&m.min_sdk));
        println!("  \"targetSdk\": {},", jopt(&m.target_sdk));
        println!("  \"activities\": {:?},", m.activities);
        println!("  \"features\": {:?},", m.features);
        println!("  \"permissions\": {:?},", m.permissions);
        println!("  \"abis\": {:?},", info.abis);
        println!("  \"dexEntries\": {:?},", info.dex_entries);
        println!("  \"hasResources\": {},", info.has_resources);
        println!("  \"signedV2OrV3\": {},", info.signed_v2_or_v3);
        println!("  \"sha256\": {:?}", info.sha256);
        println!("}}");
    } else {
        println!("package       {}", disp(&m.package));
        println!(
            "version       {} ({})",
            m.version_code,
            m.version_name
                .as_deref()
                .map(disp)
                .unwrap_or_else(|| "-".into())
        );
        println!(
            "minSdk        {}",
            m.min_sdk
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into())
        );
        println!(
            "targetSdk     {}",
            m.target_sdk
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into())
        );
        println!("activities    {}", disp(&m.activities.join(", ")));
        println!("features      {}", disp(&m.features.join(", ")));
        println!("permissions   {}", disp(&m.permissions.join(", ")));
        println!("abis          {}", info.abis.join(", "));
        println!("dex           {}", info.dex_entries.join(", "));
        println!(
            "resources     {}",
            if info.has_resources { "yes" } else { "no" }
        );
        println!(
            "signed v2/v3  {}",
            if info.signed_v2_or_v3 { "yes" } else { "no" }
        );
        println!("sha256        {}", info.sha256);
    }
}

/// Per-dex verification result for the diagnose ledger.
struct DexReport {
    name: String,
    ok: bool,
    cause: String,
}

#[allow(clippy::type_complexity)]
fn verify_dexes(
    bytes: &[u8],
    info: &ApkInfo,
) -> Result<(Vec<DexReport>, Vec<(String, DexFile)>), OveloError> {
    let (_cd, entries) = parse_central_directory(bytes, &ZipLimits::default())?;
    let mut jobs = Vec::new();
    for d in &info.dex_entries {
        let e = entries
            .iter()
            .find(|e| &e.name == d)
            .ok_or_else(|| err("cli.dex.missing"))?;
        jobs.push((d.clone(), e));
    }
    let mut raws = Vec::new();
    if jobs.len() <= 1 {
        for (_, e) in &jobs {
            raws.push(read_entry(bytes, e)?);
        }
    } else {
        // Multi-dex APKs pay cold-start ZIP decompression once per dex.
        // Those reads are independent and can be large, while DexFile is
        // deliberately single-threaded because of its lazy Rc caches — so
        // parallelize only the IO/decompression stage, then parse serially
        // in manifest order and reuse the parsed files below as before.
        std::thread::scope(|scope| {
            let handles: Vec<_> = jobs
                .iter()
                .map(|(_, e)| scope.spawn(move || read_entry(bytes, e)))
                .collect();
            for handle in handles {
                raws.push(handle.join().expect("dex zip reader panicked")?);
            }
            Ok::<(), OveloError>(())
        })?;
    }
    let mut out = Vec::new();
    let mut parsed = Vec::new();
    for ((d, _), raw) in jobs.iter().zip(raws) {
        // Parse once, verify once — the parsed files are reused for the
        // runtime below instead of a second full parse per dex.
        let r = DexFile::open(raw);
        out.push(DexReport {
            name: d.clone(),
            ok: r.is_ok(),
            cause: r.as_ref().err().map(|e| e.cause().to_string()).unwrap_or_default(),
        });
        if let Ok(f) = r {
            parsed.push((d.clone(), f));
        }
    }
    Ok((out, parsed))
}


/// Disassemble the methods of `class` (descriptor like
/// `Lpkg/Foo;`) in the APK's dexes — debugging aid for guest crashes.
fn disas(apk: &[u8], class: &str, method: Option<&str>) -> Result<(), OveloError> {
    let (_cd, entries) = parse_central_directory(apk, &ZipLimits::default())?;
    for e in entries
        .iter()
        .filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex"))
    {
        let dex = DexFile::open(read_entry(apk, e)?)?;
        for (class_idx, em) in dex.methods()? {
            if dex.type_descriptor(class_idx).ok().as_deref() != Some(class) {
                continue;
            }
            let mid = dex.method(em.method_idx)?;
            let name = dex.string(mid.name_idx)?;
            if let Some(want) = method {
                if name != want {
                    continue;
                }
            }
            let proto = dex
                .proto(mid.proto_idx as u32)
                .and_then(|p| {
                    let ps = dex
                        .proto_params(p)?
                        .iter()
                        .filter_map(|&t| dex.type_descriptor(t as u32).ok())
                        .collect::<Vec<_>>()
                        .join("");
                    let ret = dex
                        .type_descriptor(p.return_type_idx)
                        .unwrap_or_else(|_| "?".into());
                    Ok(format!("({ps}){ret}"))
                })
                .unwrap_or_else(|_| "(?)".into());
            println!(
                "{class}.{name}{proto} [#{midx} {e_name}]",
                midx = em.method_idx,
                e_name = e.name
            );
            let Some(code) = dex.code_item(em.code_off)? else {
                continue;
            };
            for i in ovelo_dex::decode_all(&code.insns)? {
                if i.is_payload() {
                    continue;
                }
                let mut line = format!("  {:04x} {:<22}", i.offset, i.name);
                if !i.regs.is_empty() {
                    line.push_str(&format!(" v{:?}", i.regs));
                }
                if let Some(idx) = i.idx {
                    line.push_str(&format!(" #{} {}", idx, resolve_idx(&dex, i.opcode, idx)));
                }
                if let Some(lit) = i.lit {
                    if i.idx.is_none() {
                        line.push_str(&format!(" {lit}"));
                    }
                }
                if let Some(t) = i.target {
                    line.push_str(&format!(" -> {:04x}", t));
                }
                println!("{line}");
            }
        }
    }
    Ok(())
}

/// Best-effort operand resolution for a dex table index.
fn resolve_idx(dex: &DexFile, op: u8, idx: u32) -> String {
    let r = match op {
        // const-string
        0x1a | 0x1b => dex.string(idx).map(|s| format!("\"{s}\"")),
        // type-table ops (const-class, cast, instanceof, new, arrays)
        0x1c | 0x1f..=0x26 => dex.type_descriptor(idx),
        // instance + static fields
        0x52..=0x6d => dex.field(idx).and_then(|f| {
            Ok(format!(
                "{}.{}:{}",
                dex.type_descriptor(f.class_idx as u32)?,
                dex.string(f.name_idx)?,
                dex.type_descriptor(f.type_idx as u32)?
            ))
        }),
        // invokes
        0x6e..=0x78 | 0xf0..=0xf2 => dex.method(idx).and_then(|m| {
            Ok(format!(
                "{}.{}",
                dex.type_descriptor(m.class_idx as u32)?,
                dex.string(m.name_idx)?
            ))
        }),
        _ => return String::new(),
    };
    r.unwrap_or_else(|e| format!("<{e}>"))
}

/// Find an installed record for `package` (any signer) in `store`.
fn find_record(store: &InstallStore, package: &str) -> Result<InstallRecord, OveloError> {
    let apps = store.root().join("apps");
    if let Ok(rd) = std::fs::read_dir(&apps) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if let Some((pkg, signer)) = name.split_once('@') {
                if pkg == package {
                    let app = AppId {
                        package: pkg.to_string(),
                        signer: signer.to_string(),
                    };
                    if let Some(rec) = store.current(&app)? {
                        return Ok(rec);
                    }
                }
            }
        }
    }
    Err(err("cli.app.not_installed").with_detail(package))
}

/// Host overrides on dex-defined library methods that can't run in the
/// runtime — appcompat's vector-drawable inflation, whose full path
/// needs a working XmlResourceParser + Drawable backend we don't have
/// yet. `getDrawable` answers a placeholder so menu/icon inflation
/// keeps going.
fn register_compat_shims(
    v: &mut ovelo_dexrt::Vm,
    initializers: &[String],
    components: std::rc::Rc<std::cell::RefCell<hashbrown::HashMap<String, ovelo_dexrt::V>>>,
    provider_ran: std::rc::Rc<std::cell::Cell<bool>>,
    manifest: &ovelo_apk::manifest::ManifestInfo,
) {
    use hashbrown::HashMap;
    use ovelo_dexrt::{HostState, Obj, V};
    use std::cell::RefCell;
    use std::rc::Rc;

    // androidx menus (MenuBuilder/SubMenuBuilder/MenuInflater) share
    // the host menu model — see Vm::register_menu_overrides.
    v.register_menu_overrides();
    v.register_library_fastpaths();

    let drawable = |vm: &mut ovelo_dexrt::Vm, res_id: i64| -> V {
        if res_id > 0 {
            // Real pixels when the resource is a vector or bitmap;
            // a bare Drawable placeholder otherwise.
            return vm.drawable_for_res(res_id as u32);
        }
        V::Ref(vm.heap.alloc(Obj::Host {
            class_idx: u64::MAX,
            desc: "Landroid/graphics/drawable/Drawable;".to_string(),
            fields: HashMap::new(),
            state: HostState::Empty,
        }))
    };
    for (class, name, sig, arg_idx) in [
        // Instance method — compact args put the receiver first, so
        // the res id sits at index 2.
        (
            "Landroidx/appcompat/widget/ResourceManagerInternal;",
            "getDrawable",
            "(Landroid/content/Context;I)Landroid/graphics/drawable/Drawable;",
            2usize,
        ),
        (
            "Landroidx/appcompat/widget/ResourceManagerInternal;",
            "getDrawable",
            "(Landroid/content/Context;IZ)Landroid/graphics/drawable/Drawable;",
            2,
        ),
        (
            "Landroidx/appcompat/content/res/AppCompatResources;",
            "getDrawable",
            "(Landroid/content/Context;I)Landroid/graphics/drawable/Drawable;",
            1,
        ),
        (
            "Landroidx/appcompat/widget/TintTypedArray;",
            "getDrawable",
            "(I)Landroid/graphics/drawable/Drawable;",
            1,
        ),
        (
            "Landroidx/appcompat/widget/TintTypedArray;",
            "getDrawableIfKnown",
            "(I)Landroid/graphics/drawable/Drawable;",
            1,
        ),
    ] {
        let _ = v.register_host(
            class,
            name,
            sig,
            Rc::new(RefCell::new(move |vm: &mut ovelo_dexrt::Vm, a: &[V]| {
                let res_id = match a.get(arg_idx).copied().unwrap_or(V::I32(0)) {
                    V::I32(i) => i as i64,
                    V::I64(i) => i,
                    _ => 0,
                };
                // TintTypedArray's arg is a styleable index into the wrapped
                // TypedArray — resolve it there for real drawable pixels.
                if class.contains("TintTypedArray") {
                    let ta_h = match a.first() {
                        Some(V::Ref(h)) => *h,
                        _ => 0,
                    };
                    let inner = vm
                        .get_object_field(
                            ta_h,
                            "Landroidx/appcompat/widget/TintTypedArray;",
                            "mWrapped",
                        )
                        .and_then(|v| match v {
                            V::Ref(h) if h != 0 => Some(h),
                            _ => None,
                        })
                        .unwrap_or(ta_h);
                    if let Some(d) = vm.typed_array_drawable(inner, res_id as usize) {
                        return Ok(Some(d));
                    }
                    // z299: absent styleable attrs must answer null —
                    // appcompat guards every install with `if (d != null)`
                    // (Toolbar logo/navigationIcon/collapseIcon), and the
                    // former non-null empty shell defeated the guard,
                    // planting phantom drawables into the toolbar.
                    return Ok(Some(V::Ref(0)));
                }
                Ok(Some(drawable(vm, res_id)))
            })) as ovelo_dexrt::HostCall,
        );
    }
    // kotlinx-coroutines: only the Android main dispatcher needs a host
    // shim — `MainDispatcherLoader` discovers it through ServiceLoader
    // (empty here) and otherwise manufactures a throwing placeholder.
    // `Dispatchers.getMain()` then stores this singleton in dex statics,
    // while Default/IO/Unconfined keep their real dex schedulers.
    let _ = v.register_host(
        "Lkotlinx/coroutines/internal/MainDispatcherLoader;",
        "loadMainDispatcher",
        "()Lkotlinx/coroutines/MainCoroutineDispatcher;",
        Rc::new(RefCell::new(move |vm: &mut ovelo_dexrt::Vm, _a: &[V]| {
            Ok(Some(V::Ref(vm.heap.alloc(Obj::Host {
                class_idx: u64::MAX,
                desc: "Lkotlinx/coroutines/MainCoroutineDispatcher;".to_string(),
                fields: HashMap::new(),
                state: HostState::Empty,
            }))))
        })) as ovelo_dexrt::HostCall,
    );
    // Compose 1.9 graphics layers normally record into RenderNode and
    // then replay that display list. Our Canvas backend is software —
    // declaring software support makes GraphicsLayer.draw invoke the
    // recorded drawBlock directly instead, preserving content without
    // implementing the Android display-list object graph.
    for owner in [
        "Landroidx/compose/ui/graphics/layer/GraphicsLayerImpl;",
        "Landroidx/compose/ui/graphics/layer/GraphicsViewLayer;",
    ] {
        let _ = v.register_host(
            owner,
            "getSupportsSoftwareRendering",
            "()Z",
            Rc::new(RefCell::new(|_vm: &mut ovelo_dexrt::Vm, _a: &[V]| {
                Ok(Some(V::I32(1)))
            })) as ovelo_dexrt::HostCall,
        );
    }
    // androidx.profileinstaller: `ProfileInstallerInitializer` schedules
    // `writeProfile` on the first doFrame — under interpretation that
    // write churns for minutes while the window never opens. The
    // baseline profile is advisory (a performance hint, not behavior),
    // so the call is a no-op here.
    let _ = v.register_host(
        "Landroidx/profileinstaller/ProfileInstaller;",
        "writeProfile",
        "(Landroid/content/Context;Ljava/util/concurrent/Executor;Landroidx/profileinstaller/ProfileInstaller$DiagnosticsCallback;Z)V",
        Rc::new(RefCell::new(|_vm: &mut ovelo_dexrt::Vm, _a: &[V]| Ok(None)))
            as ovelo_dexrt::HostCall,
    );
    // androidx.startup: `initializeComponent` enforces that the
    // initializer was discovered via manifest meta-data — our runtime
    // runs discovered initializers itself (see startup_initializers),
    // so the check is satisfied by construction; make it a no-op.
    for sig in [
        "(Ljava/lang/Class;)Ljava/lang/Object;",
        "(Ljava/lang/Class;Ljava/util/Set;)Ljava/lang/Object;",
    ] {
        let components2 = components.clone();
        let provider_ran2 = provider_ran.clone();
        let _ = v.register_host(
            "Landroidx/startup/AppInitializer;",
            "initializeComponent",
            sig,
            Rc::new(RefCell::new(move |vm: &mut ovelo_dexrt::Vm, a: &[V]| {
                // The real provider already ran discoverAndInitialize:
                // delegate to the dex body so the guest's own mInitialized
                // cache answers — never a second create().
                if provider_ran2.get() {
                    if let Some(V::Ref(ai)) = a.first().copied() {
                        if let Ok(r) = vm.call_virtual_direct(ai, "initializeComponent", &a[1..]) {
                            return Ok(r);
                        }
                    }
                }
                // Answer the component instance the caller expects:
                // instantiate the Initializer named by the Class argument
                // and return its `create(context)` result, the way AOSP's
                // AppInitializer.initializeComponent does. Results are
                // cached — AOSP returns the same component per class and
                // never runs create twice.
                let desc = match a.get(1).copied() {
                    Some(V::Ref(h)) => vm.class_descriptor_of(h),
                    _ => None,
                };
                if let Some(d) = desc {
                    if let Some(v) = components2.borrow().get(&d).copied() {
                        return Ok(Some(v));
                    }
                    if let Ok(ih) = vm.instantiate(&d) {
                        // The context field is R8-renamed in shipped
                        // apps (biglybt: `c`) — select it by TYPE the
                        // way the getInstance override does, never by
                        // its unobfuscated source name. Reading by name
                        // answered null, create(null) NPE'd, and the
                        // fallback below then handed the caller the
                        // initializer INSTANCE — an object shape real
                        // Android can never produce — which is what
                        // emoji2's check-cast to LifecycleOwner died on
                        // (cont.1433).
                        let ctx = match a.first().copied() {
                            Some(V::Ref(ai)) => vm
                                .get_object_field_typed(
                                    ai,
                                    "Landroidx/startup/AppInitializer;",
                                    "Landroid/content/Context;",
                                )
                                .unwrap_or(V::Ref(0)),
                            _ => V::Ref(0),
                        };
                        if let Ok(Some(v)) = vm.call_virtual(ih, "create", &[ctx]) {
                            components2.borrow_mut().insert(d, v);
                            return Ok(Some(v));
                        }
                        // AOSP never returns the initializer from
                        // initializeComponent — when create throws, the
                        // StartupException propagates. Fabricating the
                        // initializer instance here violated the type
                        // contract downstream; null is the honest answer
                        // only insofar as the caller's own error handling
                        // must now see the failure rather than a wrong-
                        // typed object.
                        return Ok(Some(V::Ref(0)));
                    }
                }
                Ok(Some(V::Ref(0)))
            })) as ovelo_dexrt::HostCall,
        );
    }
    // `AppInitializer.getInstance(context).mDiscovered` holds the
    // Class mirrors of manifest-discovered initializers — lazily
    // invoked initializers (ProcessLifecycleInitializer) check
    // membership before initializing.
    let discovered: Vec<String> = initializers
        .iter()
        .map(|i| format!("L{};", i.replace('.', "/")))
        .collect();
    let _ = v.register_host(
        "Landroidx/startup/AppInitializer;",
        "getInstance",
        "(Landroid/content/Context;)Landroidx/startup/AppInitializer;",
        Rc::new(RefCell::new(move |vm: &mut ovelo_dexrt::Vm, a: &[V]| {
            // Return the guest's singleton when present. R8 renames
            // sInstance in shipped apps, so select it by type rather
            // than by its unobfuscated source name.
            let owner = "Landroidx/startup/AppInitializer;";
            if let Some(V::Ref(h)) = vm.get_static_typed(owner, owner) {
                if h != 0 {
                    return Ok(Some(V::Ref(h)));
                }
            }
            let ctx = a.first().copied().unwrap_or(V::Ref(0));
            // Prefer the dex constructor: obfuscated builds still use
            // it to initialize the context/discovered/initialized
            // fields under their real names. Populate the discovered
            // HashSet through its guest API instead of writing named
            // fields that no longer exist after R8.
            if let Ok(aih) = vm.instantiate_with(owner, &[ctx]) {
                vm.set_static_typed(owner, owner, V::Ref(aih));
                if let Some(V::Ref(sh)) = vm
                    .get_object_field_typed(aih, owner, "Ljava/util/HashSet;")
                    .or_else(|| vm.get_object_field_typed(aih, owner, "Ljava/util/Set;"))
                {
                    for d in &discovered {
                        let ch = vm.class_handle(d);
                        let _ = vm.call_virtual(sh, "add", &[V::Ref(ch)]);
                    }
                }
                return Ok(Some(V::Ref(aih)));
            }
            let set = discovered
                .iter()
                .map(|d| V::Ref(vm.class_handle(d)))
                .collect::<Vec<_>>();
            let hs = V::Ref(vm.heap.alloc(Obj::Host {
                class_idx: u64::MAX,
                desc: "Ljava/util/HashSet;".to_string(),
                fields: HashMap::new(),
                state: HostState::List(set),
            }));
            let ai = V::Ref(vm.heap.alloc(Obj::Host {
                class_idx: u64::MAX,
                desc: "Landroidx/startup/AppInitializer;".to_string(),
                fields: HashMap::new(),
                state: HostState::Empty,
            }));
            if let V::Ref(h) = ai {
                vm.set_object_field(h, "Landroidx/startup/AppInitializer;", "mDiscovered", hs);
                // `doInitialize(class, set)` reads mContext for the
                // initializer's create() argument.
                vm.set_object_field(
                    h,
                    "Landroidx/startup/AppInitializer;",
                    "mContext",
                    a.first().copied().unwrap_or(V::Ref(0)),
                );
                let init = V::Ref(vm.heap.alloc(Obj::Host {
                    class_idx: u64::MAX,
                    desc: "Ljava/util/HashMap;".to_string(),
                    fields: HashMap::new(),
                    state: HostState::Map(vec![]),
                }));
                vm.set_object_field(h, "Landroidx/startup/AppInitializer;", "mInitialized", init);
            }
            Ok(Some(ai))
        })) as ovelo_dexrt::HostCall,
    );
    // androidx.startup's `InitializationProvider.onCreate` reads
    // `getProviderInfo(component, GET_META_DATA).metaData` — the
    // manifest <meta-data> bundle mapping each initializer's class
    // name to "androidx.startup". The builtin arm hands back an
    // empty ProviderInfo, so attach the real manifest data here;
    // then the provider's own `discoverAndInitialize` populates
    // the (obfuscated) AppInitializer fields genuinely.
    let meta_names: Vec<String> = initializers.to_vec();
    let _ = v.register_host(
        "Landroid/content/pm/PackageManager;",
        "getProviderInfo",
        "(Landroid/content/ComponentName;I)Landroid/content/pm/ProviderInfo;",
        Rc::new(RefCell::new(move |vm: &mut ovelo_dexrt::Vm, a: &[V]| {
            // Only the startup provider gets the meta-data bundle —
            // read the requested ComponentName's mClass so other
            // providers don't see android.startup data.
            let wants_startup = match a.get(1).copied() {
                Some(V::Ref(cn)) => {
                    let cls = vm
                        .get_object_field(cn, "Landroid/content/ComponentName;", "mClass")
                        .and_then(|v| match v {
                            V::Ref(h) => vm.heap.str_val(h).map(|t| t.to_string()),
                            _ => None,
                        })
                        .unwrap_or_default();
                    cls.is_empty() || cls.ends_with("InitializationProvider")
                }
                _ => false,
            };
            if !wants_startup {
                return Ok(Some(V::Ref(vm.heap.alloc(Obj::Host {
                    class_idx: u64::MAX,
                    desc: "Landroid/content/pm/ProviderInfo;".to_string(),
                    fields: HashMap::new(),
                    state: HostState::Empty,
                }))));
            }
            let pairs: Vec<(ovelo_dexrt::V, ovelo_dexrt::V)> = meta_names
                .iter()
                .map(|n| {
                    (
                        V::Ref(vm.heap.intern_str(n)),
                        V::Ref(vm.heap.intern_str("androidx.startup")),
                    )
                })
                .collect();
            let bundle = V::Ref(vm.heap.alloc(Obj::Host {
                class_idx: u64::MAX,
                desc: "Landroid/os/Bundle;".to_string(),
                fields: HashMap::new(),
                state: HostState::Map(pairs),
            }));
            let pi = V::Ref(vm.heap.alloc(Obj::Host {
                class_idx: u64::MAX,
                desc: "Landroid/content/pm/ProviderInfo;".to_string(),
                fields: HashMap::new(),
                state: HostState::Empty,
            }));
            if let (V::Ref(h), V::Ref(b)) = (pi, bundle) {
                ovelo_dexrt::pseudo_set(vm, h, ovelo_dexrt::P_META, V::Ref(b));
            }
            Ok(Some(pi))
        })) as ovelo_dexrt::HostCall,
    );

    // Manifest-declared components: libraries that resolve components
    // through PackageManager — media3's SessionToken finds the app's
    // MediaBrowserService via queryIntentServices/resolveService and
    // reads ResolveInfo.serviceInfo — get real ResolveInfo objects
    // instead of the builtin's empty list. An Intent naming a specific
    // component filters to that class; no component means "all".
    // The Intent's target class: the component lives in P_COMPONENT
    // (setComponent/setClass/ctor) as a ComponentName, a Class mirror
    // or a bare class-name string; ComponentName keeps it in P_DATA.
    fn intent_class(vm: &ovelo_dexrt::Vm, v: Option<ovelo_dexrt::V>) -> Option<String> {
        let V::Ref(ih) = v? else {
            return None;
        };
        let V::Ref(ch) = ovelo_dexrt::pseudo_get(vm, ih, ovelo_dexrt::P_COMPONENT)? else {
            return None;
        };
        if let Some(t) = vm.heap.str_val(ch).map(|t| t.to_string()) {
            return Some(t);
        }
        if let Some(V::Ref(sh)) = ovelo_dexrt::pseudo_get(vm, ch, ovelo_dexrt::P_DATA) {
            if let Some(t) = vm.heap.str_val(sh).map(|t| t.to_string()) {
                return Some(t);
            }
        }
        vm.class_descriptor_of(ch).map(|d| {
            d.trim_start_matches('L')
                .trim_end_matches(';')
                .replace('/', ".")
        })
    }
    fn intent_package(vm: &ovelo_dexrt::Vm, v: Option<ovelo_dexrt::V>) -> Option<String> {
        let V::Ref(ih) = v? else {
            return None;
        };
        if let Some(V::Ref(sh)) = ovelo_dexrt::pseudo_get(vm, ih, ovelo_dexrt::P_PACKAGE) {
            if let Some(t) = vm.heap.str_val(sh).map(|t| t.to_string()) {
                return Some(t);
            }
        }
        let V::Ref(ch) = ovelo_dexrt::pseudo_get(vm, ih, ovelo_dexrt::P_COMPONENT)? else {
            return None;
        };
        if let Some(V::Ref(sh)) = ovelo_dexrt::pseudo_get(vm, ch, ovelo_dexrt::P_COMPONENT) {
            return vm.heap.str_val(sh).map(|t| t.to_string());
        }
        None
    }

    fn mint_info(
        vm: &mut ovelo_dexrt::Vm,
        info_desc: &str,
        name: &str,
        pkg: &str,
    ) -> ovelo_dexrt::V {
        let info = V::Ref(vm.heap.alloc(Obj::Host {
            class_idx: u64::MAX,
            desc: info_desc.to_string(),
            fields: HashMap::new(),
            state: HostState::Empty,
        }));
        if let V::Ref(h) = info {
            let n = V::Ref(vm.heap.intern_str(name));
            let p = V::Ref(vm.heap.intern_str(pkg));
            ovelo_dexrt::pseudo_set(vm, h, ovelo_dexrt::P_DATA, n);
            ovelo_dexrt::pseudo_set(vm, h, ovelo_dexrt::P_COMPONENT, p);
            // ComponentInfo.applicationInfo — guests read
            // `activityInfo.applicationInfo.packageName` on query
            // results (fossify home's launcher list).
            let ai = V::Ref(vm.heap.alloc(Obj::Host {
                class_idx: u64::MAX,
                desc: "Landroid/content/pm/ApplicationInfo;".to_string(),
                fields: HashMap::new(),
                state: HostState::Empty,
            }));
            if let V::Ref(ah) = ai {
                ovelo_dexrt::pseudo_set(vm, ah, ovelo_dexrt::P_COMPONENT, p);
            }
            ovelo_dexrt::pseudo_set(vm, h, ovelo_dexrt::P_APPINFO, ai);
            // ComponentInfo.metaData — androidx appcompat/startup read
            // the component's manifest <meta-data> bundle off the info
            // object; the builtin pm_call path attaches it but this
            // CLI-side mint shadows that dispatch.
            let b = ovelo_dexrt::meta_bundle(vm, name);
            ovelo_dexrt::pseudo_set(vm, h, ovelo_dexrt::P_METABUNDLE, b);
        }
        info
    }
    fn mint_ri(vm: &mut ovelo_dexrt::Vm, info_desc: &str, name: &str, pkg: &str) -> ovelo_dexrt::V {
        let info = mint_info(vm, info_desc, name, pkg);
        let ri = V::Ref(vm.heap.alloc(Obj::Host {
            class_idx: u64::MAX,
            desc: "Landroid/content/pm/ResolveInfo;".to_string(),
            fields: HashMap::new(),
            state: HostState::Empty,
        }));
        if let (V::Ref(rh), V::Ref(ih)) = (ri, info) {
            ovelo_dexrt::pseudo_set(vm, rh, ovelo_dexrt::P_TARGET, V::Ref(ih));
        }
        ri
    }
    // queryIntent* → List<ResolveInfo> over the declared names
    // (activity, package) pairs — launchers additionally enumerate
    // every installed app's launcher activity so a home app can list
    // launchable apps like AOSP does.
    let mut launcher_pairs: Vec<(String, String)> = manifest
        .activities
        .iter()
        .map(|a| (a.clone(), manifest.package.clone()))
        .collect();
    for (p, a) in &v.installed_launchers {
        if *p != manifest.package {
            launcher_pairs.push((a.clone(), p.clone()));
        }
    }
    let own_pkg = manifest.package.clone();
    for (info_desc, meth, names, launcher_scope, intent_filters) in [
        (
            "Landroid/content/pm/ServiceInfo;",
            "queryIntentServices",
            manifest
                .services
                .iter()
                .map(|s| (s.clone(), manifest.package.clone()))
                .collect::<Vec<_>>(),
            false,
            manifest.service_intent_filters.clone(),
        ),
        (
            "Landroid/content/pm/ActivityInfo;",
            "queryIntentActivities",
            launcher_pairs.clone(),
            true,
            manifest.activity_intent_filters.clone(),
        ),
        (
            "Landroid/content/pm/ActivityInfo;",
            "queryBroadcastReceivers",
            manifest
                .receivers
                .iter()
                .map(|s| (s.clone(), manifest.package.clone()))
                .collect::<Vec<_>>(),
            false,
            manifest.receiver_intent_filters.clone(),
        ),
        (
            "Landroid/content/pm/ProviderInfo;",
            "queryIntentContentProviders",
            manifest
                .providers
                .iter()
                .map(|s| (s.clone(), manifest.package.clone()))
                .collect::<Vec<_>>(),
            false,
            vec![],
        ),
    ] {
        let _ = v.register_host(
            "Landroid/content/pm/PackageManager;",
            meth,
            "(Landroid/content/Intent;I)Ljava/util/List;",
            {
                let own_pkg = own_pkg.clone();
                Rc::new(RefCell::new(move |vm: &mut ovelo_dexrt::Vm, a: &[V]| {
                    let want = intent_class(vm, a.get(1).copied());
                    let package_constraint = intent_package(vm, a.get(1).copied());
                    let action = match a.get(1).copied() {
                        Some(V::Ref(ih)) => ovelo_dexrt::pseudo_get(vm, ih, ovelo_dexrt::P_ACTION)
                            .and_then(|v| match v {
                                V::Ref(s) => vm.heap.str_val(s).map(str::to_string),
                                _ => None,
                            }),
                        _ => None,
                    };
                    // Other apps' launcher activities only answer a
                    // MAIN query — an implicit VIEW/EDIT intent must not
                    // see unrelated apps (their filters don't match).
                    let main_query = launcher_scope
                        && match a.get(1).copied() {
                            Some(V::Ref(ih)) => {
                                ovelo_dexrt::pseudo_get(vm, ih, ovelo_dexrt::P_ACTION)
                                    .and_then(|v| match v {
                                        V::Ref(s) => vm
                                            .heap
                                            .str_val(s)
                                            .map(|t| t == "android.intent.action.MAIN"),
                                        _ => None,
                                    })
                                    .unwrap_or(false)
                            }
                            _ => false,
                        };
                    let infos: Vec<V> = names
                        .iter()
                        .filter(|(n, p)| {
                            want.as_deref().is_none_or(|c| n.ends_with(c) || *n == c)
                                && package_constraint.as_deref().is_none_or(|pkg| *p == pkg)
                                && (*p == own_pkg || want.is_some() || main_query)
                                && (want.is_some()
                                    || action.is_none()
                                    || (*p != own_pkg && main_query)
                                    || intent_filters.iter().any(|f| {
                                        f.enabled
                                            && f.activity == *n
                                            && action.as_ref().is_some_and(|act| {
                                                f.actions.iter().any(|a| a == act)
                                            })
                                    }))
                        })
                        .map(|(n, p)| mint_ri(vm, info_desc, n, p))
                        .collect();
                    if std::env::var_os("PMDEBUG").is_some() {
                        eprintln!(
                            "[pmdbg] {meth} want={want:?} names={names:?} -> {} infos",
                            infos.len()
                        );
                    }
                    Ok(Some(V::Ref(vm.heap.alloc(Obj::Host {
                        class_idx: u64::MAX,
                        desc: "Ljava/util/List;".to_string(),
                        fields: HashMap::new(),
                        state: HostState::List(infos),
                    }))))
                })) as ovelo_dexrt::HostCall
            },
        );
    }
    // resolveService / resolveActivity → the first match or null.
    for (info_desc, meth, names) in [
        (
            "Landroid/content/pm/ServiceInfo;",
            "resolveService",
            manifest.services.clone(),
        ),
        (
            "Landroid/content/pm/ActivityInfo;",
            "resolveActivity",
            manifest.activities.clone(),
        ),
    ] {
        let pkg = manifest.package.clone();
        let _ = v.register_host(
            "Landroid/content/pm/PackageManager;",
            meth,
            "(Landroid/content/Intent;I)Landroid/content/pm/ResolveInfo;",
            Rc::new(RefCell::new(move |vm: &mut ovelo_dexrt::Vm, a: &[V]| {
                let want = intent_class(vm, a.get(1).copied());
                let hit = names
                    .iter()
                    .find(|n| want.as_deref().is_none_or(|c| n.ends_with(c) || *n == c))
                    .map(|n| mint_ri(vm, info_desc, n, &pkg))
                    .unwrap_or(V::Ref(0));
                if std::env::var_os("PMDEBUG").is_some() {
                    eprintln!("[pmdbg] {meth} want={want:?} names={names:?} -> {hit:?}");
                }
                Ok(Some(hit))
            })) as ovelo_dexrt::HostCall,
        );
    }
    // getServiceInfo/getReceiverInfo/getActivityInfo → the declared
    // info object, or NameNotFoundException like a real PackageManager.
    for (info_desc, meth, ret_desc, names, enabled) in [
        (
            "Landroid/content/pm/ServiceInfo;",
            "getServiceInfo",
            "(Landroid/content/ComponentName;I)Landroid/content/pm/ServiceInfo;",
            manifest.services.clone(),
            Some(manifest.service_enabled.clone()),
        ),
        (
            "Landroid/content/pm/ActivityInfo;",
            "getReceiverInfo",
            "(Landroid/content/ComponentName;I)Landroid/content/pm/ActivityInfo;",
            manifest.receivers.clone(),
            None,
        ),
        (
            "Landroid/content/pm/ActivityInfo;",
            "getActivityInfo",
            "(Landroid/content/ComponentName;I)Landroid/content/pm/ActivityInfo;",
            manifest.activities.clone(),
            None,
        ),
    ] {
        let pkg = manifest.package.clone();
        let _ = v.register_host(
            "Landroid/content/pm/PackageManager;",
            meth,
            ret_desc,
            Rc::new(RefCell::new(move |vm: &mut ovelo_dexrt::Vm, a: &[V]| {
                // ComponentName stores its pieces in pseudo slots
                // (P_DATA = class, P_COMPONENT = package) — a field read
                // finds nothing because host-minted objects have no dex
                // fields. Read the pseudo first, then the field as a
                // fallback for dex-defined subclasses.
                let want = match a.get(1).copied() {
                    Some(V::Ref(ch)) => {
                        let pseudo = ovelo_dexrt::pseudo_get(vm, ch, ovelo_dexrt::P_DATA)
                            .and_then(|v| match v {
                                V::Ref(sh) => vm.heap.str_val(sh).map(|t| t.to_string()),
                                _ => None,
                            });
                        pseudo.or_else(|| {
                            vm.get_object_field(ch, "Landroid/content/ComponentName;", "mClass")
                                .and_then(|v| match v {
                                    V::Ref(sh) => vm.heap.str_val(sh).map(|t| t.to_string()),
                                    _ => None,
                                })
                        })
                    }
                    _ => None,
                };
                if std::env::var_os("PMDEBUG").is_some() {
                    eprintln!("[pmdbg] {meth} want={want:?} names={}", names.len());
                }
                // Direct component-name lookups resolve even for
                // enabled=false components on a real PackageManager —
                // the MATCH_DISABLED filtering only applies to intent
                // resolution. camera-core's MetadataHolderService is the
                // proof case: declared enabled=false in every camera app,
                // and CameraX initialization depends on the lookup
                // succeeding anyway. (enabled flags stay parsed for the
                // future intent-resolution path.)
                let _ = &enabled;
                let hit = names
                    .iter()
                    .find(|n| want.as_deref().is_none_or(|c| n.ends_with(c) || **n == c))
                    .map(|n| mint_info(vm, info_desc, n, &pkg));
                if std::env::var_os("PMDEBUG").is_some() {
                    eprintln!("[pmdbg] {meth} want={want:?} -> {hit:?}");
                }
                match hit {
                    Some(h) => Ok(Some(h)),
                    None => {
                        // Absent component — a real PackageManager throws
                        // NameNotFoundException and guests DO catch it
                        // (appcompat's isAutoStorageOptedIn probes exactly
                        // this way). The host_throw side-channel makes the
                        // throw guest-catchable; the return value is
                        // discarded by the dispatcher.
                        let detail = want.clone().unwrap_or_else(|| meth.to_string());
                        vm.host_throw_builtin(
                            "Landroid/content/pm/PackageManager$NameNotFoundException;",
                            &detail,
                        );
                        Ok(Some(V::Ref(0)))
                    }
                }
            })) as ovelo_dexrt::HostCall,
        );
    }
}
/// Intent) — the target replaces the finished one on the same VM and
/// window (single-task model). Its own `android:theme` and the caller's
/// Intent come along. Bounded: a chain of redirects still terminates.
fn drain_pending_activity(
    vm: &mut ovelo_dexrt::Vm,
    this: &mut u32,
    callbacks: &[String],
    manifest: &ovelo_apk::manifest::ManifestInfo,
) {
    for _ in 0..4 {
        let Some((next, intent, target_package)) = vm.pending_activity.take() else {
            break;
        };
        // Resolve the target's own theme before instantiation — theme-
        // scoped obtainStyledAttributes reads vm.theme_id. Restore it
        // when the launch fails: the previous Activity keeps running
        // under its own theme.
        let qualified = next
            .trim_start_matches('L')
            .trim_end_matches(';')
            .replace('/', ".");
        let prev_theme = vm.theme_id;
        let prev_layers = vm.theme_layers.clone();
        ovelo_dexrt::reset_theme_layers(
            vm,
            manifest
                .activity_themes
                .get(&qualified)
                .copied()
                .or(manifest.theme)
                .unwrap_or(0),
        );
        // API 31+ platform splashscreen behavior: the system applies the
        // theme's postSplashScreenTheme once the splash ends. Nothing in
        // the guest or the runtime performs that application, so without
        // this the activity runs permanently under the splash theme —
        // whose chain lacks material attrs like colorError, leaking raw
        // attr ids into ResourcesCompat downstream.
        if std::env::var_os("OVELO_NO_POSTSPLASH").is_none() { if let Some(res) = vm.apk_res.as_ref() {
            if std::env::var_os("OVELO_THEMEDBG").is_some() {
                eprintln!("[themedbg] attr_id_named={:?}", res.attr_id_named("postSplashScreenTheme"));
            }
            if let Some(attr) = res.attr_id_named("postSplashScreenTheme") {
                // Full platform semantics: the value may itself be an attr
                // reference (?attr/x, data_type 0x02) — chase those through
                // the theme until a resource reference or dead end, exactly
                // as TypedArray resolution would.
                let mut ev_opt = res.style_item(vm.theme_id, attr).cloned();
                if std::env::var_os("OVELO_THEMEDBG").is_some() {
                    eprintln!("[themedbg] chase start attr={attr:#x} first={ev_opt:?}");
                }
                for _ in 0..8 {
                    let Some(ev) = ev_opt else { break };
                    if ev.data_type == 0x02 {
                        ev_opt = res.style_item(vm.theme_id, ev.data).cloned();
                        if std::env::var_os("OVELO_THEMEDBG").is_some() {
                            eprintln!("[themedbg] chase step data={:#x} next={ev_opt:?}", ev.data);
                        }
                        continue;
                    }
                    if ev.data_type == 0x01 && ev.data != 0 {
                        if std::env::var_os("OVELO_THEMEDBG").is_some() {
                            eprintln!("[themedbg] postSplashScreenTheme {:#x} -> {:#x}", vm.theme_id, ev.data);
                        }
                        ovelo_dexrt::reset_theme_layers(vm, ev.data);
                    }
                    break;
                }
            }
        } }
        if std::env::var_os("OVELO_THEMEDBG").is_some() {
            eprintln!("[themedbg] {qualified} -> theme {:#x} (explicit={:?} app={:?})", vm.theme_id, manifest.activity_themes.get(&qualified), manifest.theme);
        }
        // AOSP ordering: the outgoing activity is paused BEFORE the new
        // one is created, and stopped+saved after the new one resumes.
        // Without this the covered activity never leaves Resumed — its
        // fragments never cascade performPause/performStop, and app
        // state machines (menu invalidation, db saves) never fire.
        // (cont.1438 — KeePassDX navigates by activity switch.)
        let outgoing = if *this != 0 && !vm.is_finishing(*this) {
            Some(*this)
        } else {
            None
        };
        // A finish()ing outgoing activity is not queued for resume, but
        // AOSP still delivers its full teardown cascade when the new
        // activity displaces it — skipping it here meant the activity
        // evaporated untracked: zero onPause/onStop/onDestroy, fragment
        // autosave and dex cleanup never ran, and retire never happened
        // (AnkiDroid intro after startActivity+finish, cont.967).
        let outgoing_finishing = if *this != 0 && vm.is_finishing(*this) {
            Some(*this)
        } else {
            None
        };
        if let Some(old) = outgoing {
            let pause = ["onPause".to_string()];
            run_activity_cbs(vm, old, &pause);
        }
        if let Some(old) = outgoing_finishing {
            let pause = ["onPause".to_string()];
            run_activity_cbs(vm, old, &pause);
        }
        match vm.instantiate(&next) {
            Ok(h2) => {
                println!("activity {} (started)", disp(&next));
                let appv = ovelo_dexrt::V::Ref(vm.app_handle());
                if let Err(e) = vm.call_virtual(h2, "attachBaseContext", &[appv]) {
                    println!("activity attachBaseContext failed: {e}");
                }

                // Stamp the resolved theme on the activity context —
                // TypedArray resolution reads the receiver's P_THEME_ID
                // before falling back to the global, and launch-time
                // vm.theme_id is a transient (restored after the
                // transition), so object-local is the durable home.
                if vm.theme_id != 0 {
                    ovelo_dexrt::pseudo_set(
                        vm,
                        h2,
                        ovelo_dexrt::P_THEME_ID,
                        ovelo_dexrt::V::I32(vm.theme_id as i32),
                    );
                }
                if *this != 0 && *this != h2 && !vm.is_finishing(*this) {
                    vm.activity_themes.insert(*this, prev_theme);
                    vm.activity_theme_layers.insert(*this, prev_layers.clone());
                    vm.activity_back.push(*this);
                }
                vm.activity_themes.insert(h2, vm.theme_id);
                vm.activity_theme_layers.insert(h2, vm.theme_layers.clone());
                vm.set_activity_intent(h2, intent);
                if let Some(caller) = vm.pending_activity_caller.take() {
                    vm.activity_callers.insert(h2, caller);
                } else {
                    vm.activity_callers.remove(&h2);
                }
                *this = h2;
                run_activity_cbs(vm, *this, callbacks);
                // Covered activity completes the transition after the new
                // one resumes (AOSP order): onStop then onSaveInstanceState.
                if let Some(old) = outgoing {
                    // AOSP: the covered activity only stops once the new
                    // one is actually visible. An activity that finish()es
                    // in its onCreate never becomes visible, so the
                    // activity beneath it is paused-then-resumed without
                    // ever stopping — and its onStart never re-fires.
                    // Stopping it unconditionally made pilldroid loop
                    // forever: DrugListActivity.onStart unconditionally
                    // launches WelcomeActivity, which correctly finish()es
                    // itself once onboarding is done, but every restore
                    // re-ran onStart and relaunched it.
                    if old != *this && !vm.is_finishing(old) && !vm.is_finishing(*this) {
                        let stop = [
                            "onStop".to_string(),
                            "onSaveInstanceState".to_string(),
                        ];
                        run_activity_cbs(vm, old, &stop);
                        ovelo_dexrt::pseudo_set(vm, old, ovelo_dexrt::P_ACT_STOPPED, ovelo_dexrt::V::I32(1));
                        // Restore the foreground scoping the stop pass
                        // clobbered — content lookups must stay on the
                        // resumed activity.
                        vm.set_activity(*this);
                    }
                }
                // finish()ing outgoing: full teardown after the new
                // activity is up (AOSP order), then retire — this is the
                // only place a mid-transition finish gets its cascade,
                // since the activity never re-enters the back stack.
                if let Some(old) = outgoing_finishing {
                    if ovelo_dexrt::pseudo_get(vm, old, ovelo_dexrt::P_TEARDOWN_DONE).is_none() {
                        ovelo_dexrt::pseudo_set(
                            vm,
                            old,
                            ovelo_dexrt::P_TEARDOWN_DONE,
                            ovelo_dexrt::V::I32(1),
                        );
                        let teardown = ["onStop".to_string(), "onDestroy".to_string()];
                        run_activity_cbs(vm, old, &teardown);
                        vm.set_activity(*this);
                    }
                    vm.retire_activity(old);
                }
            }
            Err(e) => {
                // Package installers (F-Droid) launch activities belonging to
                // other installed APKs. This runtime cannot add a second dex
                // to the live VM, so launch the owning package as a separate
                // ovelo process instead of reporting the launcher activity as
                // missing from the foreground app's dex.
                let target = next
                    .trim_start_matches('L')
                    .trim_end_matches(';')
                    .replace('/', ".");
                let external = target_package
                    .as_deref()
                    .and_then(|want| {
                        vm.installed_launchers
                            .iter()
                            .find(|(pkg, act)| *pkg == want && *act == target)
                            .map(|(pkg, _)| pkg.clone())
                    })
                    .or_else(|| {
                        let mut matches = vm
                            .installed_launchers
                            .iter()
                            .filter(|(pkg, act)| *pkg != manifest.package && *act == target);
                        let first = matches.next().map(|(pkg, _)| pkg.clone());
                        (first.is_some() && matches.next().is_none()).then_some(first?)
                    })
                    .or_else(|| {
                        target_package
                            .as_deref()
                            .filter(|pkg| vm.installed_apk_paths.contains_key(*pkg))
                            .map(str::to_string)
                    });
                if let Some(pkg) = external {
                    match std::env::current_exe().map(|exe| {
                        std::process::Command::new(exe)
                            .arg("run")
                            .arg(&pkg)
                            .env("OVELO_LAUNCH_ACTIVITY", &target)
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn()
                    }) {
                        Ok(Ok(_)) => {
                            println!("activity {} launched external package {pkg}", disp(&next));
                        }
                        Ok(Err(spawn_err)) => {
                            println!(
                                "activity {} external package {pkg} not launched: {spawn_err}",
                                disp(&next)
                            );
                        }
                        Err(exe_err) => {
                            println!(
                                "activity {} external package {pkg} not launched: {exe_err}",
                                disp(&next)
                            );
                        }
                    }
                } else {
                    println!("activity {} not launched: {e}", disp(&next));
                }
                vm.theme_id = prev_theme;
                vm.theme_layers = prev_layers;
                // Launch failed after the pause already fired — AOSP never
                // pauses when resolution fails, so restore the foreground.
                if let Some(old) = outgoing {
                    if !vm.is_finishing(old) {
                        let resume = ["onResume".to_string()];
                        run_activity_cbs(vm, old, &resume);
                    }
                }
                break;
            }
        }
    }
}

/// Restore the top unfinished caller after Activity.finish(). The
/// runtime keeps a single window, so finishing is a back-stack pop plus
/// retargeting materialization at the previous activity's tree.
fn pop_finished_activity(vm: &mut ovelo_dexrt::Vm, this: &mut u32) -> bool {
    if !vm.is_finishing(*this) {
        return false;
    }
    // AOSP finish() threads the teardown lifecycle through the finishing
    // activity before it is destroyed: onPause first, the resumed
    // activity's cascade second, then onStop/onDestroy. Without this
    // delivery the dex fragment cascade never runs — fragment autosave
    // chains (fossify notes TextFragment.onPause -> saveText) and any
    // dex-side cleanup silently never execute (cont.1623). Runs once per
    // activity; the tick loop revisits finishing roots every frame.
    let finished_now = *this;
    // AOSP finish() is asynchronous: the teardown cascade is delivered on
    // later main-loop iterations, so work a dex finish() override posts to
    // the main dispatcher FIRST (notally launches its save coroutine
    // inside finish()) drains before onDestroy cancels lifecycleScope.
    // Running the whole cascade in the detection pass killed every
    // save-on-finish coroutine before its first drain (z139). Count the
    // finishing visits: onPause on the first, onStop/onDestroy only after
    // the coroutine chain has had its drain window.
    let visits = match ovelo_dexrt::pseudo_get(vm, finished_now, ovelo_dexrt::P_TEARDOWN_DONE) {
        Some(ovelo_dexrt::V::I32(n)) => n + 1,
        _ => 1,
    };
    ovelo_dexrt::pseudo_set(
        vm,
        finished_now,
        ovelo_dexrt::P_TEARDOWN_DONE,
        ovelo_dexrt::V::I32(visits),
    );
    let first_pass = visits == 1;
    if first_pass {
        let pause = ["onPause".to_string()];
        run_activity_cbs(vm, finished_now, &pause);
    }
    let teardown_due = visits >= 10;
    if !teardown_due {
        return false;
    }
    while let Some(prev) = vm.activity_back.pop() {
        if !vm.is_finishing(prev) {
            let finished = *this;
            *this = prev;
            vm.set_activity(prev);
            if let Some(theme) = vm.activity_themes.get(&prev).copied() {
                if let Some(layers) = vm.activity_theme_layers.get(&prev).cloned() {
                    vm.theme_layers = layers;
                    vm.theme_id = vm.theme_layers.last().copied().unwrap_or(theme);
                } else {
                    ovelo_dexrt::reset_theme_layers(vm, theme);
                }
            }
            if let Some((caller, request_code)) = vm.activity_callers.remove(&finished) {
                if caller == prev {
                    let (result_code, data) = vm.activity_result(finished);
                    let intent = data.unwrap_or(ovelo_dexrt::V::Ref(0));
                    if let Err(e) = vm.call_virtual(
                        prev,
                        "onActivityResult",
                        &[
                            ovelo_dexrt::V::I32(request_code),
                            ovelo_dexrt::V::I32(result_code),
                            intent,
                        ],
                    ) {
                        println!("onActivityResult crashed: {e}");
                    }
                }
            }
            let was_stopped = matches!(
                ovelo_dexrt::pseudo_get(vm, prev, ovelo_dexrt::P_ACT_STOPPED),
                Some(ovelo_dexrt::V::I32(1))
            );
            ovelo_dexrt::pseudo_set(vm, prev, ovelo_dexrt::P_ACT_STOPPED, ovelo_dexrt::V::I32(0));
            let resume: Vec<String> = if was_stopped {
                vec!["onStart".to_string(), "onResume".to_string()]
            } else {
                vec!["onResume".to_string()]
            };
            run_activity_cbs(vm, prev, &resume);
            // Result callbacks often mutate adapter data without the
            // dex RecyclerView's requestLayout reaching the host root.
            // Resuming an activity is exactly the point where those
            // mutations become visible, so force one fresh layout pass.
            {
                // JNI worker threads can mutate the heap concurrently;
                // even this small root-state write must use the VM lock.
                let _vmg = ovelo_dexrt::lock_vm();
                if let Some(root) = vm.activity_content(prev) {
                    ovelo_dexrt::mark_layout_requested(vm, root);
                }
            }
            // AOSP order: the resumed activity is up before the finishing
            // one's onStop/onDestroy land.
            let teardown = ["onStop".to_string(), "onDestroy".to_string()];
            run_activity_cbs(vm, finished, &teardown);
            vm.set_activity(prev);
            vm.retire_activity(finished);
            return true;
        }
    }
    // No prior activity to return to — the root is finishing and the
    // process exits. Android still delivers the full teardown cascade
    // before death, and the autosave/db-write chains it kicks off are
    // exactly what must not be skipped (the queued writes drain in the
    // frames before the exit request is acted on). First pass only —
    // the tick loop revisits the finishing root every frame until the
    // exit lands, and onDestroy must not re-run.
    if teardown_due {
        let teardown_rest = ["onStop".to_string(), "onDestroy".to_string()];
        run_activity_cbs(vm, finished_now, &teardown_rest);
    }
    false
}

/// Deliver the queued lifecycle callbacks to a guest Activity:
/// `finish()` stops the sequence, and the options menu is prepared
/// before `onResume` the way AOSP lazily creates it on first use.
fn run_activity_cbs(vm: &mut ovelo_dexrt::Vm, this: u32, callbacks: &[String]) {
    // Content/decor roots attach under the running activity — keep
    // each activity's trees scoped to itself for lookups and render.
    if std::env::var("OVELO_CBDBG").is_ok() {
        eprintln!("[cbdbg] run_activity_cbs h{this} cbs={callbacks:?}");
    }
    vm.set_activity(this);
    for cb in callbacks {
        // Startup/resume callbacks must not reach a dying activity, but
        // the teardown cascade itself is exactly what finish() needs:
        // without onPause/onStop/onDestroy delivery, fragment autosave
        // chains (fossify notes) and dex cleanup never run (cont.1623).
        let teardown = matches!(cb.as_str(), "onPause" | "onStop" | "onDestroy");
        if vm.is_finishing(this) && !teardown {
            break;
        }
        if std::env::var("OVELO_CBDBG").is_ok() && cb == "onCreate" {
            eprintln!("[cbdbg] onCreate first-pass h{this}");
        }
        // Bundle-carrying callbacks must get their (null) bundle on the
        // first pass: a zero-arg first pass can still execute the dex
        // method through the builtin fallback, and the retry then runs
        // the body a second time — androidx's performRestore is not
        // idempotent and throws "SavedStateRegistry was already
        // restored" on the re-entry, so the whole onCreate chain dies
        // mid-way (counter, and any androidx.activity app).
        let bundle_cb = matches!(
            cb.as_str(),
            "onCreate" | "onPostCreate" | "onSaveInstanceState" | "onRestoreInstanceState"
        );
        // onSaveInstanceState is the one bundle callback whose bundle is
        // never null: the framework mints it and the app writes its state
        // into it. androidx's kotlin non-null contract rejects the null
        // every other callback correctly receives (ausgaben teardown).
        let save_bundle = if cb == "onSaveInstanceState" {
            Some(ovelo_dexrt::V::Ref(vm.alloc_host(
                "Landroid/os/Bundle;",
                ovelo_dexrt::HostState::Map(vec![]),
            )))
        } else {
            None
        };
        let first_args: &[ovelo_dexrt::V] = if let Some(b) = save_bundle.as_ref() {
            std::slice::from_ref(b)
        } else if bundle_cb {
            &[ovelo_dexrt::V::Ref(0)]
        } else {
            &[]
        };
        // No retry: every lifecycle callback has a fixed AOSP signature
        // and `first_args` now matches it. A void dex method returns
        // Ok(None) on success, so a None-retry always re-executed the
        // body — androidx's performRestore is not idempotent and the
        // second pass throws "SavedStateRegistry was already restored".
        // Child fragment managers (NavHostFragment's) come into existence
        // during the transactions of the PREVIOUS callback — backfill
        // their mNonConfig BEFORE this callback's dex body runs, since
        // the attach chain inside onStart/onPostResume reads it
        // (cont.10549z97: the already-attached loop is a downstream
        // symptom of the first attach dying on the mNonConfig NPE).
        // Restore the activity registry BEFORE the onCreate body: real
        // Android performs it inside super.onCreate ahead of any app
        // code, and the lazy nav-controller consume in the app body
        // throws "only after super.onCreate" otherwise (mafia z105).
        // The probe inside makes it a no-op when the dex chain already
        // restored effectively.
        if cb == "onCreate" && std::env::var_os("OVELO_PRE_ONCREATE_RESTORE").is_some() {
            // z106: with the FragmentContainerView constructor path fixed,
            // mafia no longer needs this pre-drive — and for intact-chain
            // apps it double-restores ahead of the dex super.onCreate's
            // own performRestore ("already restored" crash in k9). Kept
            // behind an env gate as an experiment lever only.
            ovelo_dexrt::ensure_activity_registry_restored(vm, this);
        }
        if cb == "onCreate" && std::env::var_os("OVELO_PRE_ONCREATE_FIRE").is_some() {
            // z276g experiment: the real-platform ordering inside
            // ComponentActivity.onCreate is performRestore THEN the
            // ON_CREATE dispatch THEN user code — the consume inside
            // setContentView requires the registry at CREATED. Combined
            // with OVELO_PRE_ONCREATE_RESTORE this approximates both
            // halves before the dex body runs.
            ovelo_dexrt::pre_drive_activity_state(vm, this);
        }
        if cb == "onCreate" || cb == "onStart" || cb == "onResume" || cb == "onPostResume" {
            // z97: pre-onCreate too — the first fragment transactions
            // execute INSIDE onCreate's dex body, and the top manager
            // exists from the activity constructor. If the first
            // mNonConfig NPE is what starts the self-sustaining
            // attach-abort loop, seeding before the body breaks it at
            // the origin.
            vm.backfill_activity_fragment_manager(this);
            // EXPERIMENT (z97): fragment attach retries die at
            // performAttach's already-attached guard because the FIRST
            // attempt attached the registry and then aborted deeper
            // (mNonConfig NPE) — the retry never gets past the guard.
            // Resetting the flag emulates the never-completed first
            // attach; if the fragment layer then comes alive the loop
            // theory is proven.
            if std::env::var_os("OVELO_RESET_ATTACHED").is_some() {
                vm.experimental_reset_attached_flags();
            }
        }
        if cb == "onCreate" {
            vm.oncreate_depth += 1;
        }
        let r = vm
            .call_virtual(this, cb, first_args)
            .inspect_err(|e| println!("callback {cb} crashed: {e}"));
        if cb == "onCreate" {
            vm.oncreate_depth = vm.oncreate_depth.saturating_sub(1);
        }
        if cb == "onCreate" {
            // cont.10549r NEGATIVE RESULT: draining the main queue in
            // this gap (theory: fragment transactions should execute
            // before the registry leaves INITIALIZED) RAISED the
            // doodle Restarter throw count 20→27 — more attaches were
            // attempted but the invariant failed identically. The
            // initialization-stage failure is not transaction timing.
            // cont.10545g experiment: real Android dispatches ON_CREATE
            // through ReportFragment after onCreate returns — firing it
            // pre-onCreate hits the enableSavedStateHandles observer's
            // consume with isRestored still false (chicken-and-egg).
            if std::env::var_os("OVELO_NO_PREDRIVE").is_none() {
                ovelo_dexrt::pre_drive_activity_state(vm, this);
            }
        }
        let ran = matches!(r, Ok(Some(_)));
        // z114: deliver the matching lifecycle event into the activity's
        // registry after each callback completes — AOSP ordering.
        // activity_stage is never written by anyone, so the
        // advance_activity_lifecycle gate has silently pinned every
        // activity-scoped lifecycle observer (LiveData delivery requires
        // STARTED) inactive in every app since the lane was built —
        // mnemosyne's Room-backed list observer never fires because of
        // this. fire_activity_lifecycle_event resolves the registry
        // structurally (survives full-mode R8) and each event fires
        // exactly once per activity here because the callbacks do —
        // ordinal-ascending and non-repeating, so no registry flap.
        if ran && cb == "onStart" {
            ovelo_dexrt::fire_activity_lifecycle_event(vm, this, "ON_START");
        }
        if ran && cb == "onResume" {
            ovelo_dexrt::fire_activity_lifecycle_event(vm, this, "ON_RESUME");
        }
        // cont.10549z97 addendum 11: the activity registry must be
        // restored before onStart's fragment attach chain consumes it —
        // resolving through the activity's own getSavedStateRegistry pins
        // the exact instance the dex consume hits.
        if cb == "onCreate" && ran {
            ovelo_dexrt::ensure_activity_registry_restored(vm, this);
        }
        println!(
            "callback {} ({})",
            cb,
            if ran { "dex" } else { "framework" }
        );
        // AOSP lazily creates the options menu when the window is first
        // drawn — which happens after onResume completes, not before it.
        // Apps that populate their adapter/state in onResume and read it
        // from onPrepareOptionsMenu (osmtracker's TrackManager) NPE when
        // the menu is prepared early.
        if cb == "onResume" {
            let menu = vm.menu_for(this);
            for menu_cb in ["onCreateOptionsMenu", "onPrepareOptionsMenu"] {
                if menu_cb == "onCreateOptionsMenu" && !vm.activity_menu_created.insert(this) {
                    continue;
                }
                vm.call_virtual(this, menu_cb, &[menu])
                    .inspect_err(|e| println!("callback {menu_cb} crashed: {e}"))
                    .ok();
                vm.dispatch_legacy_options_menu(this, menu, menu_cb);
            }
            vm.sync_legacy_action_bar(this);
        }
        // AOSP ActivityThread calls onPostResume after onResume; androidx
        // FragmentActivity dispatches FragmentManager resume from there —
        // without it fragments stay capped at STARTED forever.
        if cb == "onCreate" {
            // Repair the broken androidx fragment-manager attach ordering
            // before onStart's noteStateNotSaved chain reads it.
            vm.backfill_activity_fragment_manager(this);
            // AOSP performCreate calls onPostCreate after the activity's
            // own onCreate; small legacy games often create their content
            // there rather than in onCreate itself. ActivityThread skips
            // the call entirely when the activity already finished itself
            // in onCreate (`if (!r.activity.mFinished)`) — AnkiDroid's
            // first-run path finish()es DeckPicker before initNavigationDrawer
            // runs, so dispatching onPostCreate there crashes on the
            // deliberately-uninitialized lateinit drawerToggle.
            let r2 = (!vm.is_finishing(this)).then(|| {
                vm
                .call_virtual(this, "onPostCreate", &[])
                .and_then(|v| match v {
                    s @ Some(_) => Ok(s),
                    None => vm.call_virtual(this, "onPostCreate", &[ovelo_dexrt::V::Ref(0)]),
                })
                .inspect_err(|e| println!("callback onPostCreate crashed: {e}"))
            });
            if let Some(r2) = r2 {
                println!(
                    "callback onPostCreate ({})",
                    if matches!(r2, Ok(Some(_))) {
                        "dex"
                    } else {
                        "framework"
                    }
                );
            }
        }
        if cb == "onResume" {
            let r2 = vm
                .call_virtual(this, "onPostResume", &[])
                .inspect_err(|e| println!("callback onPostResume crashed: {e}"));
            println!(
                "callback onPostResume ({})",
                if matches!(r2, Ok(Some(_))) {
                    "dex"
                } else {
                    "framework"
                }
            );
        }
        dispatch_alc(vm, this, cb);
    }
}

/// AOSP `Activity.performX` fans each lifecycle stage out to the
/// Application's registered `ActivityLifecycleCallbacks` (pre, mid and
/// post variants — impls override whichever they need; unresolved
/// names just skip). androidx `ReportFragment` registers one to drive
/// `ComponentActivity.mLifecycleRegistry` — without these calls the
/// registry stays INITIALIZED and Compose's `WrappedComposition` never
/// sees ON_RESUME, so `setContent` never runs.
fn dispatch_alc(vm: &mut ovelo_dexrt::Vm, this: u32, stage: &str) {
    use ovelo_dexrt::V;
    let (stem, bundle) = match stage {
        "onCreate" => ("Created", true),
        "onStart" => ("Started", false),
        "onResume" => ("Resumed", false),
        "onPause" => ("Paused", false),
        "onStop" => ("Stopped", false),
        "onSaveInstanceState" => ("SaveInstanceState", true),
        "onDestroy" => ("Destroyed", false),
        _ => return,
    };
    let names = [
        format!("onActivityPre{stem}"),
        format!("onActivity{stem}"),
        format!("onActivityPost{stem}"),
    ];
    let ord = match stage {
        "onCreate" => 1,
        "onStart" => 2,
        "onResume" => 3,
        _ => 0,
    };
    if ord > 0 {
        let e = vm.activity_stage.entry(this).or_insert(0);
        if ord > *e {
            *e = ord;
        }
    }
    let callbacks = vm.activity_callbacks();
    if std::env::var_os("OVELO_FRAGDBG").is_some() {
        eprintln!(
            "[fragdbg] dispatch_alc {stage} callbacks={}",
            callbacks.len()
        );
    }
    // AOSP: ActivityLifecycleCallbacks save-state fan-out passes the SAME
    // non-null outState bundle the activity itself received — androidx
    // kotlin listeners (EmptyActivityLifecycleCallbacks) declare the
    // parameter non-null and crash on a null (wave231 cryptomator.lite).
    // Create/restore stems keep the nullable contract (null on first
    // creation).
    let save_bundle = if stage == "onSaveInstanceState" {
        Some(V::Ref(vm.alloc_host(
            "Landroid/os/Bundle;",
            ovelo_dexrt::HostState::Map(vec![]),
        )))
    } else {
        None
    };
    for cb in callbacks {
        for name in &names {
            let mut args = vec![V::Ref(this)];
            if bundle {
                args.push(save_bundle.unwrap_or(V::Ref(0)));
            }
            let out = vm.call_virtual(cb, name, &args);
            if std::env::var_os("OVELO_FRAGDBG").is_some() {
                eprintln!("[fragdbg] alc h{cb} {name}: {out:?}");
            }
            out.inspect_err(|e| println!("activity lifecycle {name} crashed: {e}"))
                .ok();
        }
    }
}

/// AOSP `AppInitializer.doInitialize`: an initializer's `dependencies()`
/// run before its own `create`. The `seen` set guards manifest/dex
/// dependency cycles and dedupes shared deps.
fn run_initializer(
    v: &mut ovelo_dexrt::Vm,
    desc: &str,
    ctx: ovelo_dexrt::V,
    seen: &mut hashbrown::HashSet<String>,
    components: &std::rc::Rc<std::cell::RefCell<hashbrown::HashMap<String, ovelo_dexrt::V>>>,
) {
    if !seen.insert(desc.to_string()) {
        return;
    }
    let Ok(ih) = v.instantiate(desc) else {
        println!("initializer {desc} not instantiated");
        return;
    };
    let mut deps: Vec<String> = Vec::new();
    if let Ok(Some(ovelo_dexrt::V::Ref(lh))) = v.call_virtual(ih, "dependencies", &[]) {
        if let Some(ovelo_dexrt::Obj::Host {
            state: ovelo_dexrt::HostState::List(items),
            ..
        }) = v.heap.get(lh)
        {
            deps = items
                .iter()
                .filter_map(|x| match x {
                    ovelo_dexrt::V::Ref(ch) => v.class_descriptor_of(*ch),
                    _ => None,
                })
                .collect();
        }
    }
    for d in deps {
        run_initializer(v, &d, ctx, seen, components);
    }
    match v.call_virtual(ih, "create", &[ctx]) {
        Ok(Some(out)) => {
            components.borrow_mut().insert(desc.to_string(), out);
        }
        Ok(None) => {}
        Err(e) => println!("initializer {desc} create failed: {e}"),
    }
}

/// Extract the APK asset tree for a native browser overlay and translate
/// one Android WebView URL into a host request. JavaScript pseudo-URLs are
/// returned separately by the caller because they do not need extraction.
fn extract_webview_assets(
    vm: &ovelo_dexrt::Vm,
    data_dir: &std::path::Path,
) -> Option<std::path::PathBuf> {
    let res = vm.apk_res.as_ref()?;
    let root = data_dir.join("files/webview-assets");
    for zip_path in res.asset_paths() {
        let Some(rel) = zip_path.strip_prefix("assets/") else {
            continue;
        };
        // APK entries are app-controlled, but never let an archive path
        // escape the extraction root when mirrored onto the host FS.
        if rel
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        {
            continue;
        }
        let Some(bytes) = res.read(zip_path) else {
            continue;
        };
        let out = root.join(rel);
        if std::fs::read(&out).ok().as_deref() == Some(bytes.as_slice()) {
            continue;
        }
        if let Some(parent) = out.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::write(&out, bytes).is_err() {
            return None;
        }
    }
    Some(root)
}

/// Serve extracted WebView assets on loopback. `file:` pages do not expose
/// WebCrypto in WebKit, while password/generator apps treat the Android
/// asset-loader origin as a secure browser origin. Loopback is likewise a
/// potentially trustworthy origin and preserves relative module imports.
fn webview_asset_server(root: &Path) -> Option<u16> {
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Mutex, OnceLock};

    fn serve(mut stream: std::net::TcpStream, root: PathBuf) {
        let mut buf = [0u8; 8192];
        let Ok(n) = stream.read(&mut buf) else { return };
        let text = String::from_utf8_lossy(&buf[..n]);
        let Some(line) = text.lines().next() else {
            return;
        };
        let mut parts = line.split_whitespace();
        if parts.next() != Some("GET") {
            return;
        }
        let Some(raw_path) = parts.next() else { return };
        let raw_path = raw_path.split(['?', '#']).next().unwrap_or("/");
        let mut decoded = Vec::with_capacity(raw_path.len());
        let bytes = raw_path.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                let hex = |b: u8| (b as char).to_digit(16);
                if let (Some(a), Some(b)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    decoded.push((a * 16 + b) as u8);
                    i += 3;
                    continue;
                }
            }
            decoded.push(bytes[i]);
            i += 1;
        }
        let rel = String::from_utf8_lossy(&decoded).into_owned();
        let rel = rel.trim_start_matches('/');
        if rel.split('/').any(|part| part == ".." || part == ".") {
            let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
            return;
        }
        let rel = if rel.is_empty() || rel.ends_with('/') {
            format!("{rel}index.html")
        } else {
            rel.to_string()
        };
        let path = root.join(rel);
        let Ok(bytes) = std::fs::read(&path) else {
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
            return;
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        let mime = match ext {
            "html" => "text/html; charset=utf-8",
            "js" | "mjs" => "text/javascript; charset=utf-8",
            "css" => "text/css; charset=utf-8",
            "json" | "webmanifest" => "application/json",
            "svg" => "image/svg+xml",
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "woff" => "font/woff",
            "woff2" => "font/woff2",
            _ => "application/octet-stream",
        };
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\n\r\n",
            bytes.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&bytes);
    }

    static SERVERS: OnceLock<Mutex<HashMap<PathBuf, u16>>> = OnceLock::new();
    let servers = SERVERS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut servers = servers.lock().ok()?;
    if let Some(port) = servers.get(root) {
        return Some(*port);
    }
    // The port must be STABLE per asset root across launches: WKWebView
    // partitions localStorage/IndexedDB by origin, so an ephemeral port
    // means every run is a new origin and webview storage never persists.
    // Derive a deterministic port from the root path; fall back to an
    // ephemeral one only when the stable port is already taken.
    fn stable_port(root: &Path) -> u16 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        root.hash(&mut h);
        20000 + (h.finish() % 40000) as u16
    }
    let listener = TcpListener::bind(("127.0.0.1", stable_port(root)))
        .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
        .ok()?;
    let port = listener.local_addr().ok()?.port();
    let root_owned = root.to_path_buf();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let root = root_owned.clone();
            std::thread::spawn(move || serve(stream, root));
        }
    });
    servers.insert(root.to_path_buf(), port);
    Some(port)
}

fn resolve_webview_asset(root: &std::path::Path, asset: &str) -> String {
    if root.join(asset).exists() {
        return asset.to_string();
    }
    // Apps commonly cache-bust their WebViewAssetLoader URL with a virtual
    // version segment (`/assets/v19/...`) while their interception layer maps
    // the remainder onto the real asset tree. The host overlay performs that
    // final mapping itself, so resolve the versioned spelling to the shipped
    // asset when the literal path does not exist.
    let Some((first, rest)) = asset.split_once('/') else {
        return asset.to_string();
    };
    if first.len() > 1
        && first.starts_with('v')
        && first[1..].chars().all(|c| c.is_ascii_digit())
        && root.join(rest).exists()
    {
        return rest.to_string();
    }
    asset.to_string()
}

fn webview_file_request(
    vm: &ovelo_dexrt::Vm,
    data_dir: &std::path::Path,
    url: &str,
) -> Option<ovelo_host::WebViewRequest> {
    for scheme in ["https://localhost", "http://localhost"] {
        if let Some(rest) = url.strip_prefix(scheme) {
            let root = extract_webview_assets(vm, data_dir)?;
            // Capacitor's local bridge origin represents the configured
            // webDir (`public` in the stock template), not the APK asset root.
            let web_root = if root.join("public/index.html").is_file() {
                root.join("public")
            } else if root.join("www/index.html").is_file() {
                // Cordova serves the virtual `https://localhost` origin from
                // the APK's `assets/www` tree through WebViewAssetLoader.
                root.join("www")
            } else {
                root
            };
            let port = webview_asset_server(&web_root)?;
            let path = rest.split(['?', '#']).next().unwrap_or_default();
            return Some(ovelo_host::WebViewRequest::LoadUrl(format!(
                "http://127.0.0.1:{port}/{path}"
            )));
        }
    }
    if let Some(asset) = url
        .strip_prefix("https://appassets.androidplatform.net/assets/")
        .or_else(|| url.strip_prefix("https://appassets.androidplatform.net/"))
    {
        // Apps with a custom WebViewAssetLoader domain config (or the
        // internal-resources tunnel) address the asset tree at the origin
        // root — puzzlepress loads `/index.html` with no /assets/ prefix.
        let asset = asset.split(['?', '#']).next().unwrap_or_default();
        if asset.is_empty() {
            return None;
        }
        let root = extract_webview_assets(vm, data_dir)?;
        let asset = resolve_webview_asset(&root, asset);
        let port = webview_asset_server(&root)?;
        return Some(ovelo_host::WebViewRequest::LoadUrl(format!(
            "http://127.0.0.1:{port}/{asset}"
        )));
    }
    let asset = url
        .strip_prefix("file:///android_asset/")?
        .split(['?', '#'])
        .next()
        .unwrap_or_default();
    if asset.is_empty() {
        return None;
    }
    let root = extract_webview_assets(vm, data_dir)?;
    let asset = resolve_webview_asset(&root, asset);
    // Serve even the legacy file:///android_asset spelling over loopback.
    // WKWebView file: pages do not run module scripts and lack several
    // secure-web capabilities that Android WebView asset pages use in
    // practice (Karui's petite-vue module bootstrap is the canonical blank
    // page). The deterministic loopback port keeps storage stable across
    // launches while preserving relative subresource imports.
    let port = webview_asset_server(&root)?;
    Some(ovelo_host::WebViewRequest::LoadUrl(format!(
        "http://127.0.0.1:{port}/{asset}"
    )))
}

fn webview_html_request(
    vm: &ovelo_dexrt::Vm,
    data_dir: &std::path::Path,
    encoded: &str,
) -> Option<ovelo_host::WebViewRequest> {
    let (base, html) = encoded.strip_prefix("ovelo-html:")?.split_once('\u{1f}')?;
    let mut base_file = None;
    let mut base_url = None;
    if !base.is_empty() {
        if let Some(asset) = base.strip_prefix("file:///android_asset/") {
            let root = extract_webview_assets(vm, data_dir)?;
            let asset = asset.split(['?', '#']).next().unwrap_or_default();
            base_file = Some(if asset.is_empty() {
                root
            } else {
                root.join(asset)
            });
        } else if base.starts_with("http://")
            || base.starts_with("https://")
            || base.starts_with("data:")
            || base.starts_with("about:")
        {
            base_url = Some(base.to_string());
        }
    }
    Some(ovelo_host::WebViewRequest::LoadHtml {
        html: html.to_string(),
        base_file,
        base_url,
    })
}

fn run_app(store: &InstallStore, package: &str) -> Result<(), OveloError> {
    #[cfg(target_os = "macos")]
    rustzone::publish();
    let rec = find_record(store, package)?;
    let bytes = store.apk_bytes(&rec)?;
    let info = inspect_apk(&bytes)?;
    // Launch pipeline pieces that exist today: dex parse + verify.
    let (dexes, parsed_dexes) = verify_dexes(&bytes, &info)?;
    let mut parsed_dexes = Some(parsed_dexes);
    let bad: Vec<&str> = dexes
        .iter()
        .filter(|d| !d.ok)
        .map(|d| d.name.as_str())
        .collect();
    if !bad.is_empty() {
        return Err(OveloError::new(
            ErrorCategory::DexUnsupported,
            Phase::DexLoad,
            "cli.dex.verify",
        )
        .with_detail(bad.join(", ")));
    }
    let requested = std::env::var("OVELO_LAUNCH_ACTIVITY")
        .ok()
        .filter(|activity| !activity.is_empty());
    let launcher = requested
        .filter(|activity| info.manifest.activities.contains(activity))
        .or_else(|| info.manifest.launcher_activity.clone())
        .or_else(|| info.manifest.activities.first().cloned())
        .unwrap_or_default();
    println!("ready   {}", disp(&rec.app.package));
    println!("activity {}", disp(&launcher));
    println!("dexes   {} verified", dexes.len());

    // Launch pipeline: Context → Activity lifecycle (via dexrt when the
    // class is in the DEX) → Presenter → window.
    let data_dir = store.app_dir(&rec.app).join("data");
    // Native activities run in this process rather than an Android sandbox.
    // Give apps that support Torch-style storage overrides writable
    // app-private host directories before any native threads can read them.
    let native_config = data_dir.join("files/native/config");
    let native_assets = data_dir.join("files/native/assets");
    let _ = std::fs::create_dir_all(&native_config);
    let _ = std::fs::create_dir_all(&native_assets);
    std::env::set_var("MC_CLIENT_CONFIG_DIR", &native_config);
    std::env::set_var("MC_ASSET_DIR", &native_assets);
    let _ctx = ovelo_framework::Context::new(rec.app.package.clone(), &data_dir);
    let mut activity = ovelo_framework::Activity::new();
    activity.launch().map_err(|e| {
        OveloError::new(
            ErrorCategory::ServiceMissing,
            Phase::Service,
            "cli.run.lifecycle",
        )
        .with_detail(e.to_string())
    })?;
    let callbacks: Vec<String> = {
        let mut v = Vec::new();
        while let Some(cb) = activity.delivered() {
            v.push(cb.to_string());
        }
        v
    };

    // dexrt dispatch: instantiate the launcher Activity's class, then run
    // each queued lifecycle callback as a virtual call. Callbacks that
    // take a Bundle get a null for now — real marshaling lands with the
    // object bridge; a class missing from the DEX keeps the framework
    // model's behavior.
    let desc = format!("L{};", launcher.replace('.', "/"));
    let desc_safe = disp(&desc);
    // Guest view bridge: guest view objects (`new TextView` etc.) bind to
    // host widgets hung off this root, and onClick listeners queue back
    // into the VM. Registered BEFORE instantiate so a constructor that
    // builds views in <init>/onCreate hits live stubs.
    let mut fonts = ovelo_ui::FontSet::new();
    // Android's system typeface is Roboto — pin the provisioned faces
    // first so host-side measure AND draw agree with the dexrt canvas
    // lane (bitmap_fonts) and with real devices. Before this, the host
    // widget fontset fell back to Arial/Helvetica: narrower advances
    // made wrap_content text measure narrower than a device's Roboto
    // while the dex canvas lane measured wider — the memento wrap
    // family (cont.10511).
    if let Ok(home) = std::env::var("HOME") {
        for w in ["Regular", "Medium", "Bold", "Light"] {
            fonts.load_file(&format!("{home}/.ovelo/fonts/Roboto-{w}.ttf"));
        }
    }
    // macOS directory order starts with specialist faces (numeric,
    // Braille, symbols) that nevertheless claim Latin coverage. Pin
    // normal text faces first; the directory scan remains fallback.
    for f in [
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
        "/System/Library/Fonts/HelveticaNeue.ttc",
        "/System/Library/Fonts/Geneva.ttf",
    ] {
        fonts.load_file(f);
    }
    fonts.load_dirs(&[
        "/System/Library/Fonts",
        "/System/Library/Fonts/Supplemental",
    ]);
    let fonts = std::rc::Rc::new(fonts);
    // P3 worker supervision: the whole guest dispatch (VM build → register
    // → instantiate → lifecycle callbacks) runs under catch_unwind. A panic
    // writes a crash report and bumps the generation; the worker restarts
    // once, then stays down — a guest failure never propagates to the host.
    // Each attempt gets a fresh GuestUi: guest view objects bind host
    // handles inside it, so a crashed attempt's views/listeners must not
    // leak into the restarted VM.
    let mut sup = worker::Supervisor::new(data_dir.join("diagnostics"));
    let (mut guest, ui) = loop {
        let fonts2 = fonts.clone();
        let out = sup.supervise("guest-dispatch", || {
            // VM mutex for the whole dispatch — serializes every
            // interpreter step + driver-side heap touch against JNI
            // calls from guest-spawned pthreads (call_native releases
            // all levels so .so threads can reach JNI while it runs).
            let _vmg = ovelo_dexrt::lock_vm();
            let ui = ovelo_framework::GuestUi::new(720, 1280, fonts2);
            // Components returned by initializer `create()` — shared
            // between the startup pass and `initializeComponent` so a
            // component initializes once per run.
            let components = std::rc::Rc::new(std::cell::RefCell::new(hashbrown::HashMap::<
                String,
                ovelo_dexrt::V,
            >::new()));
            // Set when the real androidx.startup InitializationProvider
            // ran — the AppInitializer shims then delegate to dex code
            // (the guest singletons carry the discovered state).
            let provider_ran = std::rc::Rc::new(std::cell::Cell::new(false));
            let vm = (|| -> Result<_, OveloError> {
                let (_cd, entries) = parse_central_directory(&bytes, &ZipLimits::default())?;
                // Multi-dex: the Vm merges every classes*.dex into one
                // index space — a method defined in classes2.dex resolves
                // from an invoke in classes.dex. Put the launcher-defining
                // dex first so its refs become canonical identities.
                let mut dex_files: Vec<DexFile> = match parsed_dexes.take() {
                    Some(files) => files.into_iter().map(|(_, f)| f).collect(),
                    // Worker restart: the first attempt consumed the
                    // pre-parsed files — reparse from the apk bytes.
                    None => {
                        let mut v = Vec::new();
                        for e in entries
                            .iter()
                            .filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex"))
                        {
                            v.push(DexFile::open(read_entry(&bytes, e)?)?);
                        }
                        v
                    }
                };
                if dex_files.is_empty() {
                    return Err(err("cli.dex.missing"));
                }
                // The launcher class must be *defined* in the dex — a
                // type reference alone (type_index_of) is satisfied by
                // dexes that only invoke it.
                let pos = dex_files
                    .iter()
                    .position(|d| {
                        d.class_defs().iter().any(|cd| {
                            d.type_descriptor(cd.class_idx).ok().as_deref() == Some(desc.as_str())
                        })
                    })
                    .unwrap_or(0);
                let mut v = ovelo_dexrt::Vm::new_boxed(dex_files.swap_remove(pos))?;
                for d in dex_files {
                    v.add_dex(d)?;
                }
                // Seed the REAL logical window size before any dex code
                // runs: the baked-in (360,640) default is a phantom size
                // generation, and apps that allocate size-dependent cache
                // bitmaps at first measure strand their rendered content
                // in it when the real size arrives (solitaire_cg board
                // never displays, cont.9617). Orientation mirrors the
                // window creation below.
                {
                    let land = info
                        .manifest
                        .activity_orientations
                        .get(&launcher)
                        .is_some_and(|o| *o == 0 || *o == 6 || *o == 8);
                    let (iw, ih) = if land { (891, 411) } else { (411, 891) };
                    v.set_window_size(iw, ih);
                }
                v.guest_root = data_dir.join("files");
                // Shared external storage is part of the install store,
                // not per-app private data and not volatile temp storage:
                // media/document providers, file managers and apps saving
                // into /sdcard all need the same files to survive restarts.
                v.external_root = store
                    .root()
                    .join("shared-storage")
                    .join("emulated")
                    .join("0");
                let legacy_external = std::env::temp_dir()
                    .join("ovelo-guest")
                    .join("storage")
                    .join("emulated")
                    .join("0");
                let migration_done = store.root().join("shared-storage").join(".legacy-migrated");
                if !migration_done.exists()
                    && migrate_external_storage_tree(&legacy_external, &v.external_root)
                {
                    let _ = std::fs::create_dir_all(&v.external_root);
                    let _ = std::fs::write(migration_done, b"done\n");
                }
                // The app's real package name — `getPackageName` and
                // `Telephony.getDefaultSmsPackage` both answer with it, and
                // SMS apps compare the two to decide they are the default
                // handler (an empty answer sends them to a setup screen).
                v.guest_package = Some(rec.app.package.clone());
                v.guest_app_class = info.manifest.application_class.clone();
                let map_filters = |filters: &[ovelo_apk::manifest::IntentFilterEntry]| {
                    filters
                        .iter()
                        .map(|f| ovelo_dexrt::ActivityIntentFilter {
                            activity: f.activity.clone(),
                            actions: f.actions.clone(),
                            categories: f.categories.clone(),
                            mime_types: f.mime_types.clone(),
                            schemes: f.schemes.clone(),
                        })
                        .collect::<Vec<_>>()
                };
                v.activity_intent_filters = map_filters(&info.manifest.activity_intent_filters);
                v.service_intent_filters = map_filters(&info.manifest.service_intent_filters);
                // Launcher queries (home screen) enumerate every
                // installed app's launcher activity. Parsing every
                // installed APK on every boot cost half the cold-boot
                // time once the store held ~2k apps — cache the three
                // products keyed by a fingerprint of the installed
                // records; any install/remove/upgrade invalidates it.
                let cache_path = store.root().join("launcher-cache-v1.txt");
                let mut fp: u64 = 1469598103934665603;
                for r in store.installed() {
                    for b in format!("{}@{};{}|", r.app.package, r.app.signer, r.installed_at).bytes() {
                        fp = (fp ^ u64::from(b)).wrapping_mul(1099511628211);
                    }
                }
                let mut cache_hit = false;
                if let Ok(text) = std::fs::read_to_string(&cache_path) {
                    let mut lines = text.lines();
                    if lines.next() == Some(format!("fp {fp}").as_str()) {
                        for line in lines {
                            let mut parts = line.splitn(3, ' ');
                            match (parts.next(), parts.next(), parts.next()) {
                                (Some("launcher"), Some(pkg), Some(act)) => {
                                    v.installed_launchers.push((pkg.to_string(), act.to_string()));
                                }
                                (Some("apkpath"), Some(pkg), Some(path)) => {
                                    v.installed_apk_paths.insert(pkg.to_string(), std::path::PathBuf::from(path));
                                }
                                (Some("updated"), Some(pkg), Some(ms)) => {
                                    if let Ok(ms) = ms.parse::<i64>() {
                                        v.installed_apk_updated_at_ms.insert(pkg.to_string(), ms);
                                    }
                                }
                                _ => {}
                            }
                        }
                        cache_hit = true;
                    }
                }
                if !cache_hit {
                    for r in store.installed() {
                        let Ok(bytes) = store.apk_bytes(&r) else {
                            continue;
                        };
                        let Ok(ai) = ovelo_apk::inspect_apk(&bytes) else {
                            continue;
                        };
                        if let Some(act) = ai.manifest.launcher_activity {
                            v.installed_launchers
                                .push((ai.manifest.package.clone(), act));
                        }
                        // Icon/label readers re-read the APK lazily — keep
                        // the path, not the bytes, so non-launcher apps
                        // don't pin every installed APK in memory.
                        v.installed_apk_updated_at_ms.insert(
                            ai.manifest.package.clone(),
                            i64::try_from(r.installed_at.saturating_mul(1000)).unwrap_or(i64::MAX),
                        );
                        v.installed_apk_paths
                            .insert(ai.manifest.package, r.apk_path.clone());
                    }
                    let mut out = format!("fp {fp}
");
                    for (pkg, act) in &v.installed_launchers {
                        out.push_str(&format!("launcher {pkg} {act}
"));
                    }
                    for (pkg, path) in &v.installed_apk_paths {
                        out.push_str(&format!("apkpath {pkg} {}
", path.display()));
                    }
                    for (pkg, ms) in &v.installed_apk_updated_at_ms {
                        out.push_str(&format!("updated {pkg} {ms}
"));
                    }
                    let _ = std::fs::write(&cache_path, out);
                }
                // Seed shared external storage once so file managers
                // have something to list (safe: only fills what's absent).
                let ext = &v.external_root;
                for d in ["Documents", "Download", "Pictures"] {
                    let _ = std::fs::create_dir_all(ext.join(d));
                }
                for (f, body) in [
                    ("readme.md", "ovelo guest storage\n".as_bytes().to_vec()),
                    (
                        "Documents/notes.txt",
                        "hello from ovelo\n".as_bytes().to_vec(),
                    ),
                    (
                        "Pictures/sunset.png",
                        include_bytes!("../assets/seed-sunset.png").to_vec(),
                    ),
                    (
                        "Pictures/mountain.png",
                        include_bytes!("../assets/seed-mountain.png").to_vec(),
                    ),
                    (
                        "Pictures/forest.png",
                        include_bytes!("../assets/seed-forest.png").to_vec(),
                    ),
                    (
                        "Pictures/ocean.png",
                        include_bytes!("../assets/seed-ocean.png").to_vec(),
                    ),
                ] {
                    let p = ext.join(f);
                    if !p.exists() {
                        let _ = std::fs::write(p, body);
                    }
                }
                // Music-player apps list tracks via the MediaStore
                // audio cursor — give it real files to find.
                let music = ext.join("Music");
                let _ = std::fs::create_dir_all(&music);
                for (i, freq) in [440.0f32, 550.0, 660.0].iter().enumerate() {
                    let p = music.join(format!("seed-tone-{}.wav", i + 1));
                    if !p.exists() {
                        let _ = std::fs::write(p, wav_tone(*freq));
                    }
                }
                v.apk_res = ovelo_dexrt::res::ApkResources::open(bytes.clone()).map(Box::new);
                if std::env::var_os("OVELO_RESDBG").is_some() {
                    if let Some(res) = v.apk_res.as_ref() {
                        for (aname, aattr) in [("windowNoTitle", 0x01010056u32), ("windowActionBar", 0x010102cd)] {
                            let hit = res.style_item(v.theme_id, aattr);
                            eprintln!("[resdbg] theme={:#x} {aname} = {:?}", v.theme_id, hit.map(|e| (e.data_type, e.data)));
                        }
                    }
                }
                ovelo_dexrt::reset_theme_layers(
                    &mut v,
                    info.manifest
                        .activity_themes
                        .get(&launcher)
                        .copied()
                        .or(info.manifest.theme)
                        .unwrap_or(0),
                );
                if std::env::var_os("OVELO_THEMEDBG").is_some() {
                    eprintln!("[themedbg] boot launcher={launcher} acthit={:?} apptheme={:?} -> {:#x}", info.manifest.activity_themes.get(&launcher), info.manifest.theme, v.theme_id);
                }
                // Install-time grants: manifest <uses-permission> ∩
                // normal-level; the rest stay denied until the app
                // calls requestPermissions.
                v.grant_manifest_permissions(&info.manifest.permissions);
                v.manifest_meta_data = info.manifest.meta_data.clone();
                if std::env::var_os("OVELO_NO_AOT").is_none() {
                    v.enable_aot_lazy();
                }
                register_compat_shims(
                    &mut v,
                    &info.manifest.startup_initializers,
                    components.clone(),
                    provider_ran.clone(),
                    &info.manifest,
                );
                Ok(v)
            })();
            let mut g = vm
                .and_then(|mut v| {
                    ovelo_framework::GuestUi::register(&ui, &mut v);
                    // Android startup order: androidx.startup initializers
                    // run *before* Application.onCreate — regardless of
                    // whether the manifest names an Application subclass.
                    let app_h = info
                        .manifest
                        .application_class
                        .as_ref()
                        .and_then(|app| v.instantiate(&format!("L{};", app.replace('.', "/"))).ok())
                        .unwrap_or_else(|| {
                            v.heap.alloc(ovelo_dexrt::Obj::Host {
                                class_idx: u64::MAX,
                                desc: "Landroid/app/Application;".to_string(),
                                fields: hashbrown::HashMap::new(),
                                state: ovelo_dexrt::HostState::Empty,
                            })
                        });
                    // Android attaches the base context before providers
                    // and onCreate: apps that initialise frameworks in
                    // attachBaseContext (Koin in K-9/Thunderbird, for
                    // instance) depend on this running even though the
                    // super call is a host no-op.
                    if info.manifest.application_class.is_some() {
                        if let Err(e) = v.call_virtual(
                            app_h,
                            "attachBaseContext",
                            &[ovelo_dexrt::V::Ref(app_h)],
                        ) {
                            println!("application attachBaseContext failed: {e}");
                        }
                    }
                    // Android installs enabled main-process
                    // ContentProviders before Application.onCreate,
                    // ordered by android:initOrder (higher first). This
                    // includes androidx.startup's InitializationProvider
                    // and library utility providers such as Compose
                    // Multiplatform's AndroidContextProvider.
                    let mut providers: Vec<_> = info
                        .manifest
                        .provider_details
                        .iter()
                        .filter(|p| {
                            p.enabled
                                && p.process
                                    .as_deref()
                                    .is_none_or(|proc| proc == info.manifest.package)
                        })
                        .map(|p| {
                            let order = p
                                .init_order_ref
                                .and_then(|id| v.apk_res.as_ref().and_then(|r| r.integer_of(id)))
                                .unwrap_or(p.init_order);
                            (p, order)
                        })
                        .collect();
                    providers.sort_by_key(|(_, order)| -*order);
                    for (entry, _) in providers {
                        let provider = entry.name.as_str();
                        let startup = provider == "androidx.startup.InitializationProvider";
                        let desc = format!("L{};", provider.replace('.', "/"));
                        match v.instantiate(&desc) {
                            Ok(ph) => {
                                v.set_provider_context(ph, ovelo_dexrt::V::Ref(app_h));
                                if let Some(authorities) = &entry.authorities {
                                    for authority in
                                        authorities.split(';').filter(|a| !a.is_empty())
                                    {
                                        if std::env::var_os("OVELO_CONTENTDBG").is_some() {
                                            eprintln!("[content] provider {authority} -> h{ph}");
                                        }
                                        v.provider_authorities.insert(authority.to_string(), ph);
                                    }
                                }
                                match v.call_virtual(ph, "onCreate", &[]) {
                                    Ok(_) => {
                                        if startup {
                                            provider_ran.set(true);
                                        }
                                    }
                                    Err(e) if startup => {
                                        println!("startup provider onCreate failed: {e}")
                                    }
                                    _ => {}
                                }
                            }
                            Err(e) if startup => {
                                println!("startup provider not instantiated: {e}")
                            }
                            _ => {}
                        }
                    }
                    if !provider_ran.get() {
                        let mut seen = hashbrown::HashSet::new();
                        for init in &info.manifest.startup_initializers {
                            run_initializer(
                                &mut v,
                                &format!("L{};", init.replace('.', "/")),
                                ovelo_dexrt::V::Ref(app_h),
                                &mut seen,
                                &components,
                            );
                        }
                    }
                    if let Some(app) = &info.manifest.application_class {
                        if let Err(e) = v.call_virtual(app_h, "onCreate", &[]) {
                            println!("application {app} onCreate failed: {e}");
                        }
                    }
                    v.instantiate(&desc).map(|h| {
                        if let Err(e) = v.call_virtual(
                            h,
                            "attachBaseContext",
                            &[ovelo_dexrt::V::Ref(app_h)],
                        ) {
                            println!("activity attachBaseContext failed: {e}");
                        }

                        // First-launcher path bypasses drain's per-activity
                        // resolution — stamp the boot-time theme here too.
                        let boot_theme = v.theme_id;
                        if boot_theme != 0 {
                            ovelo_dexrt::pseudo_set(
                                &mut v,
                                h,
                                ovelo_dexrt::P_THEME_ID,
                                ovelo_dexrt::V::I32(boot_theme as i32),
                            );
                        }
                        (v, h)
                    })
                })
                .map_err(|e| {
                    println!("guest    {desc_safe} not dispatched: {e}");
                })
                .ok();
            if let Some((vm, this)) = &mut g {
                run_activity_cbs(vm, *this, &callbacks);
                drain_pending_activity(vm, this, &callbacks, &info.manifest);
            }
            (g, ui)
        });
        match out {
            worker::Outcome::Ok(pair) => break pair,
            worker::Outcome::Crashed(path) => {
                println!("crash    guest dispatch panicked -> {}", path.display());
                if sup.restartable() {
                    sup.note_restart();
                    println!("restart  worker generation {}", sup.generation());
                    continue;
                }
                // Still need a ui for the fallback demo tree.
                break (
                    None,
                    ovelo_framework::GuestUi::new(720, 1280, fonts.clone()),
                );
            }
        }
    };
    println!("dispatch done — opening window");
    // Debug hook: OVELO_AUTOSTART_SERVICE=<descriptor> instantiates the
    // service and runs onCreate+onStartCommand once the window is up —
    // exercises the service path without a UI trigger.
    if let Some(desc) = std::env::var("OVELO_AUTOSTART_SERVICE")
        .ok()
        .filter(|d| !d.is_empty())
    {
        if let Some((vm, _)) = &mut guest {
            let intent = {
                let ih = vm.heap.alloc(ovelo_dexrt::Obj::Host {
                    class_idx: u64::MAX,
                    desc: "Landroid/content/Intent;".into(),
                    fields: hashbrown::HashMap::new(),
                    state: ovelo_dexrt::HostState::Empty,
                });
                ovelo_dexrt::V::Ref(ih)
            };
            match vm.instantiate(&desc) {
                Ok(sh) => {
                    let _ = vm.call_virtual(sh, "onCreate", &[]);
                    let r = vm.call_virtual(
                        sh,
                        "onStartCommand",
                        &[intent, ovelo_dexrt::V::I32(0), ovelo_dexrt::V::I32(1)],
                    );
                    println!("[autosvc] {desc} onStartCommand -> {r:?}");
                }
                Err(e) => println!("[autosvc] {desc} instantiate failed: {e}"),
            }
        }
    }
    // Honor the launcher activity's fixed screen orientation for the
    // initial viewport. Apps with landscape-only custom measurement logic
    // (for example signal generators and games) otherwise measure against
    // a portrait root and collapse their controls.
    let landscape = info
        .manifest
        .activity_orientations
        .get(&launcher)
        .is_some_and(|o| *o == 0 || *o == 6 || *o == 8);
    let mut presenter = ovelo_host::Presenter::new();
    let (pw, ph) = if landscape { (891, 411) } else { (411, 891) };
    let sid = presenter.attach(3, pw, ph)?;
    let win = ovelo_host::HostWindow::new(&disp(&rec.app.package), sid, presenter, landscape);
    // Fallback demo tree when the Activity wasn't dispatched (e.g. class
    // missing): proves the render+tap path without a guest.
    if guest.is_none() {
        let mut col = ovelo_framework::ViewGroup::new(
            ovelo_framework::Length::MatchParent,
            ovelo_framework::Length::WrapContent,
        );
        let fonts2 = {
            let g = ui.borrow();
            g.fonts.clone()
        };
        let mut title = ovelo_framework::TextView::new(
            rec.app.package.clone(),
            24.0,
            ovelo_ui::Color::srgb(0x20, 0x20, 0x20),
            fonts2.clone(),
        );
        title.view.padding = (16, 16, 16, 16);
        col.children.push(Box::new(title));
        let taps = std::rc::Rc::new(std::cell::Cell::new(0u32));
        let mut ok = ovelo_framework::Button::new(
            "Tap me",
            18.0,
            ovelo_ui::Color::srgb(0x30, 0x30, 0x30),
            fonts2,
        );
        let taps2 = taps.clone();
        ok.on_click = Some(Box::new(move || {
            taps2.set(taps2.get() + 1);
        }));
        col.children.push(Box::new(ok));
        ui.borrow_mut().root.set_content_view(Box::new(col));
    }
    let ui2 = ui.clone();
    let mut dex_frame = 0u32;
    let mut wvdbg_last = std::time::Instant::now();
    let mut memdbg_last = std::time::Instant::now();
    let mut last_layout_pass = std::time::Instant::now();
    let mut layout_gen_seen: u64 = 0;
    let mut layout_gen_last_move = std::time::Instant::now();
    let mut layout_gen_storm_start = std::time::Instant::now();
    let mut dex_grab = false;
    let mut focus_sent_for: Option<u32> = None;
    // Some androidx DrawerLayout versions animate close through dex code
    // that the host bridge cannot yet drive to completion. Game lifecycle
    // scripts are therefore retained as a narrow fallback signal: the
    // generic sibling-occlusion result remains the primary z-order input.
    let mut webview_script_visible: Option<bool> = None;
    let mut webview_pending_callbacks = std::collections::VecDeque::new();
    // Scripted input injection (OVELO_INPUT_SCRIPT): deterministic
    // verification driving that bypasses macOS event delivery entirely.
    // Lines: `<ms> tap <x> <y>` / `<ms> hold <x> <y>` / `<ms> type
    // <text>` / `<ms> key <keycode|back>` / `<ms> swipe <x1> <y1> <x2> <y2>` — ms is
    // relative to the previous command,
    // coordinates are logical surface pixels. Expanded to a timeline of
    // primitive events before the loop starts.
    let mut script_events: Vec<(u128, i32, i32, i32, i32, i32)> = Vec::new();
    let mut tapview_targets: Vec<String> = Vec::new();
    let mut clicked_needles: std::collections::HashSet<String> = std::collections::HashSet::new();
    // tapview down-coordinate pairing: needle key -> resolved down center,
    // so the paired up event lifts at the press position regardless of
    // intervening recomposition.
    let mut tapview_down_coords: std::collections::HashMap<i32, (i32, i32)> =
        std::collections::HashMap::new();
    if let Some(path) = std::env::var_os("OVELO_INPUT_SCRIPT") {
        let script_body = std::fs::read_to_string(&path);
        if let Err(err) = &script_body {
            // A missing/unreadable script silently injects NOTHING and the
            // resulting dead-probe evidence is indistinguishable from a
            // runtime input wedge — entire investigation threads have been
            // lost to a stale /tmp path (cont.10228). Scream about it.
            eprintln!(
                "[input-script] WARNING: cannot read {:?}: {} — no events will fire",
                path,
                err
            );
        }
        if let Ok(body) = script_body {
            // (at_ms, kind, a, b, c, d): kind 0=touch, 1=key
            let mut t: u128 = 0;
            let keycode_of = |c: char| -> (i32, i32) {
                match c {
                    'a'..='z' => (29 + c as i32 - 'a' as i32, c as i32),
                    'A'..='Z' => (29 + c as i32 - 'A' as i32, c as i32),
                    '0'..='9' => (7 + c as i32 - '0' as i32, c as i32),
                    ' ' => (62, 32),
                    _ => (0, c as i32),
                }
            };
            for line in body.lines() {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() < 2 {
                    continue;
                }
                let Ok(ms) = parts[0].parse::<u128>() else { continue };
                t += ms;
                match parts[1] {
                    "tap" if parts.len() >= 4 => {
                        let (x, y) = (parts[2].parse().unwrap_or(0), parts[3].parse().unwrap_or(0));
                        script_events.push((t, 0, x, y, 0, 0));
                        script_events.push((t + 90, 0, x, y, 1, 0));
                    }
                    "tapgap" if parts.len() >= 5 => {
                        // Tap with an explicit down→up gap in ms: the
                        // default 90ms pair can collapse into one dispatch
                        // cycle when the frame loop is busy (post-nav
                        // recomposition churn), killing the gesture —
                        // tapgap discriminates timing leaves from real ones.
                        let (x, y) = (parts[2].parse().unwrap_or(0), parts[3].parse().unwrap_or(0));
                        let gap: u128 = parts[4].parse().unwrap_or(90);
                        script_events.push((t, 0, x, y, 0, 0));
                        script_events.push((t + gap, 0, x, y, 1, 0));
                        t += gap.saturating_sub(90);
                    }
                    "hold" if parts.len() >= 4 => {
                        let (x, y) = (parts[2].parse().unwrap_or(0), parts[3].parse().unwrap_or(0));
                        script_events.push((t, 0, x, y, 0, 0));
                        // Keep the pointer down well beyond Android's
                        // 500ms long-press timeout. The dispatch loop can
                        // process down/up back-to-back when a frame is
                        // busy; 700ms made scripted holds race the poll.
                        script_events.push((t + 1400, 0, x, y, 1, 0));
                        t += 1460;
                    }
                    "holdms" if parts.len() >= 5 => {
                        // Hold with explicit duration — long-press timeout
                        // discrimination (cont.485): if coroutine delays
                        // are dilated, a much longer hold changes behavior.
                        let (x, y) = (parts[2].parse().unwrap_or(0), parts[3].parse().unwrap_or(0));
                        let ms: u128 = parts[4].parse().unwrap_or(1400);
                        script_events.push((t, 0, x, y, 0, 0));
                        script_events.push((t + ms, 0, x, y, 1, 0));
                        t += ms + 60;
                    }
                    "tapview" if parts.len() >= 3 => {
                        // Coordinate-independent tap: at fire time the
                        // target view is located by visible text and the
                        // tap lands at its actual center, wherever the
                        // (possibly collapsed) layout put it.
                        let needle = parts[2..].join(" ");
                        let key = tapview_targets.len() as i32;
                        tapview_targets.push(needle);
                        script_events.push((t, 3, key, 0, 0, 0));
                        script_events.push((t + 90, 3, key, 0, 1, 0));
                        t += 120;
                    }
                    "tryview" if parts.len() >= 3 => {
                        // Fire-once tapview: same resolution but the event
                        // carries meta=60 so the miss-retry never re-arms —
                        // multi-needle probe scripts can sweep a whole
                        // vocabulary without one absent needle stalling
                        // every later event ~42s behind it.
                        let needle = parts[2..].join(" ");
                        let key = tapview_targets.len() as i32;
                        tapview_targets.push(needle);
                        script_events.push((t, 3, key, 0, 0, 200));
                        script_events.push((t + 90, 3, key, 0, 1, 200));
                        t += 120;
                    }
                    "webclick" if parts.len() >= 3 => {
                        // Hybrid-app click: resolve the target INSIDE the
                        // page by visible text and click it via javascript —
                        // logical→CSS coordinate chains are too imprecise
                        // for dense web UIs (cont.10063).
                        let needle = parts[2..].join(" ");
                        let key = tapview_targets.len() as i32;
                        tapview_targets.push(needle);
                        script_events.push((t, 8, key, 0, 0, 0));
                        t += 120;
                    }
                    "webfill" if parts.len() >= 4 => {
                        // webfill <field-needle> = <text...> — fill a web
                        // input matched by placeholder/label and fire
                        // input+change events (web text-input lane).
                        let joined = parts[2..].join(" ");
                        let (needle, text) = match joined.split_once('=') {
                            Some((a, b)) => (a.trim().to_string(), b.trim().replace("\\n", "\n")),
                            None => (parts[2].to_string(), parts[3..].join(" ")),
                        };
                        let key = tapview_targets.len() as i32;
                        tapview_targets.push(format!("{needle}\u{0}{text}"));
                        script_events.push((t, 9, key, 0, 0, 0));
                        t += 120;
                    }
                    "webeval" if parts.len() >= 3 => {
                        // Diagnostic eval: run arbitrary JS in the primary
                        // webview with result capture; the drain loop logs
                        // orphan results as [webeval] lines.
                        let js = parts[2..].join(" ");
                        let key = tapview_targets.len() as i32;
                        tapview_targets.push(js);
                        script_events.push((t, 10, key, 0, 0, 0));
                        t += 120;
                    }
                    "clickview" if parts.len() >= 3 => {
                        // Hit-test-bypassing click: resolves the clickable
                        // view by text and invokes performClick directly —
                        // for flows whose frames are hit-test-inconsistent.
                        let needle = parts[2..].join(" ");
                        let key = tapview_targets.len() as i32;
                        tapview_targets.push(needle);
                        script_events.push((t, 4, key, 0, 0, 0));
                        t += 120;
                    }
                    "type" if parts.len() >= 3 => {
                        let text = parts[2..].join(" ");
                        let mut kt = t;
                        for c in text.chars() {
                            let (kc, uni) = keycode_of(c);
                            script_events.push((kt, 1, kc, uni, 0, 0));
                            script_events.push((kt + 60, 1, kc, uni, 1, 0));
                            kt += 160;
                        }
                        t = kt;
                    }
                    "key" if parts.len() >= 3 => {
                        let code = match parts[2].to_ascii_lowercase().as_str() {
                            "back" => 4,
                            "menu" => 82,
                            // KEYCODE_DEL (67) — backward delete. Distinct
                            // from KEYCODE_BACK (4, navigation): soft IMEs
                            // delete via deleteSurroundingText, but hardware
                            // key events are the legitimate test path for
                            // compose text fields' key-input handling.
                            "del" => 67,
                            "enter" => 66,
                            "tab" => 61,
                            "space" => 62,
                            "dpad_up" => 19,
                            "dpad_down" => 20,
                            "dpad_left" => 21,
                            "dpad_right" => 22,
                            raw => raw.parse().unwrap_or_else(|_| {
                                eprintln!("[input-script] unknown key name '{raw}' — keycode 0");
                                0
                            }),
                        };
                        script_events.push((t, 1, code, 0, 0, 0));
                        script_events.push((t + 90, 1, code, 0, 1, 0));
                        t += 120;
                    }
                    "skey" if parts.len() >= 3 => {
                        // Shift-modified key (META_SHIFT_ON=1 on both the
                        // down and up events) — hardware shift+DPAD text
                        // selection, which exercises the selection write
                        // path with no long-press gesture coroutine
                        // involved (cont.491 discriminator).
                        let code: i32 = parts[2].parse().unwrap_or(0);
                        script_events.push((t, 1, code, 0, 0, 1));
                        script_events.push((t + 90, 1, code, 0, 1, 1));
                        t += 120;
                    }
                    "holdkey" if parts.len() >= 4 => {
                        // Held key: down at t, up after <ms> — sustained
                        // DPAD holds drive the sensor tilt emulation long
                        // enough for sensor-polled apps (level, compass)
                        // to observe nonzero acceleration.
                        let code = match parts[2].to_ascii_lowercase().as_str() {
                            "back" => 4,
                            "dpad_up" => 19,
                            "dpad_down" => 20,
                            "dpad_left" => 21,
                            "dpad_right" => 22,
                            raw => raw.parse().unwrap_or(0),
                        };
                        let ms: u128 = parts[3].parse().unwrap_or(1000);
                        script_events.push((t, 1, code, 0, 0, 0));
                        script_events.push((t + ms, 1, code, 0, 1, 0));
                        t += ms + 30;
                    }
                    "pause" => {
                        // Lifecycle probe primitive (cont.317): fire the
                        // onPause/onStop sequence on the current activity —
                        // exercises save-on-pause app behavior, which the
                        // runtime otherwise never triggers (there is no
                        // background path). kind=5 marker.
                        script_events.push((t, 5, 0, 0, 0, 0));
                        t += 150;
                    }
                    "resume" => {
                        // Counterpart to pause: re-fire the resume chain.
                        script_events.push((t, 6, 0, 0, 0, 0));
                        t += 150;
                    }
                    "dumpview" => {
                        // Logical view-tree diagnostic: reports view existence,
                        // text, visibility and frames independently of raster
                        // rendering. kind=7 marker.
                        script_events.push((t, 7, 0, 0, 0, 0));
                    }
                    "shot" if parts.len() >= 3 => {
                        // Chrome-free surface capture: the next presented
                        // frame is written as a PNG at the logical surface
                        // resolution — the ovelo counterpart of apksim's
                        // control `shot`, for oracle pixel comparison.
                        // kind=11 marker, path rides the tapview target list.
                        let key = tapview_targets.len() as i32;
                        tapview_targets.push(parts[2].to_string());
                        script_events.push((t, 11, key, 0, 0, 0));
                    }
                    "waitidle" if parts.len() >= 3 => {
                        // Pause the script until the frame generation has
                        // been stable for the given quiet milliseconds —
                        // deterministic navigation across frame-rate-
                        // dependent transitions (cont.232). kind=2 marker.
                        let quiet: i32 = parts[2].parse().unwrap_or(500);
                        script_events.push((t, 2, quiet, 0, 0, 0));
                    }
                    "swipe" if parts.len() >= 6 => {
                        let (x1, y1) = (parts[2].parse().unwrap_or(0), parts[3].parse().unwrap_or(0));
                        let (x2, y2) = (parts[4].parse().unwrap_or(0), parts[5].parse().unwrap_or(0));
                        script_events.push((t, 0, x1, y1, 0, 0));
                        for i in 1..=8 {
                            let xi = x1 + (x2 - x1) * i / 8;
                            let yi = y1 + (y2 - y1) * i / 8;
                            script_events.push((t + 30 * i as u128, 0, xi, yi, 2, 0));
                        }
                        script_events.push((t + 280, 0, x2, y2, 1, 0));
                        t += 300;
                    }
                    other => {
                        eprintln!("[input-script] unknown command '{other}' — ignored");
                    }
                }
            }
        }
    }
    // Start scripted input when the host event loop first gains control,
    // not when the CLI process starts. APK verification, dex loading and
    // first-frame layout can take several seconds; counting that startup
    // time made multi-step probes fire back-to-back before their target UI
    // existed, especially on a cold install store.
    let mut script_start: Option<std::time::Instant> = None;
    let mut script_pos = 0usize;
    let mut script_done_logged = false;
    let mut waitidle_state: Option<(u64, std::time::Instant, std::time::Instant)> = None;
    ovelo_host::run(win, move |w| {
        let mut dead = false;
        if std::env::var_os("OVELO_BEATDBG").is_some() {
            use std::sync::atomic::{AtomicU64, Ordering};
            static BEATN: AtomicU64 = AtomicU64::new(0);
            static BEATT: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
            let n = BEATN.fetch_add(1, Ordering::Relaxed) + 1;
            {
                let mut g = BEATT.lock().unwrap();
                let nowi = std::time::Instant::now();
                if let Some(prev) = *g {
                    let per = nowi.duration_since(prev).as_millis();
                    if per > 40 {
                        eprintln!("[beatdbg] beat#{n} period {per}ms");
                    }
                }
                *g = Some(nowi);
            }
        }
        let script_started = *script_start.get_or_insert_with(std::time::Instant::now);
        // Fire due scripted events through the identical dispatch path as
        // host-delivered input (the dex tree is authoritative either way).
        // Same-pass down/up separation: when the frame loop outruns the
        // script clock (post-navigation recomposition churn, a blocking
        // dex operation), a tap's down and up both fall due and would
        // dispatch back-to-back inside ONE drain pass — no frame renders
        // between press and release, unlike any real device where input
        // is vsync-quantized. Gesture detection downstream (compose tap
        // detection, view pressed-state machinery) depends on that frame
        // boundary; the collapse kills the click. Enforcement: a touch
        // up event never fires in the same pass that dispatched a touch
        // down — it waits for the next iteration (one frame, ~16ms,
        // gesture-neutral) while keys/lifecycle events are unaffected.
        let mut down_fired_this_pass = false;
        if std::env::var_os("OVELO_INPUTDBG").is_some() && script_pos < script_events.len() {
            use std::sync::atomic::{AtomicU64, Ordering};
            static CLOCKN: AtomicU64 = AtomicU64::new(0);
            let n = CLOCKN.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(60) {
                eprintln!("[inputdbg] clock pos={script_pos} elapsed={} due={}", script_started.elapsed().as_millis(), script_events[script_pos].0);
            }
        }
        while script_pos < script_events.len()
            && script_started.elapsed().as_millis() >= script_events[script_pos].0
        {
            let (_, kind, a1, a2, act, meta) = script_events[script_pos];
            if std::env::var_os("OVELO_INPUTDBG").is_some() {
                eprintln!("[inputdbg] fire idx={script_pos} kind={kind} act={act} at={}ms", script_started.elapsed().as_millis());
            }
            if down_fired_this_pass && (kind == 0 || kind == 3) && act != 0 {
                break;
            }
            if (kind == 0 || kind == 3) && act == 0 {
                down_fired_this_pass = true;
            }
            // Stall pacing: the run loop can block inside long boot/dex work
            // for tens of seconds after the script clock started — every
            // event falls overdue at once and taps meant to be seconds apart
            // dump compressed into milliseconds, destroying navigation
            // sequences (cont.827). The gaps between events are the semantic
            // content, not the absolute times: when an event fires more than
            // a second late, shift every later event by the excess so the
            // relative pacing survives the stall.
            if kind != 2 {
                let due = script_events[script_pos].0;
                let late = script_started.elapsed().as_millis().saturating_sub(due);
                if late > 1000 {
                    let shift = late - 1000;
                    for ev in script_events[script_pos + 1..].iter_mut() {
                        ev.0 += shift;
                    }
                    if std::env::var_os("OVELO_INPUTDBG").is_some() {
                        eprintln!("[inputdbg] stall-pacing shift {shift}ms at pos {script_pos}");
                    }
                }
            }
            if kind == 2 {
                // waitidle marker: hold the script here until the frame
                // generation is unchanged for `a1` quiet milliseconds,
                // then shift every subsequent event by the time lost so
                // the rest of the script keeps its relative pacing.
                let gen = guest.as_ref().map(|(vm, _)| vm.draw_gen).unwrap_or(0);
                let now = std::time::Instant::now();
                match waitidle_state {
                    Some((g, since, first)) if g == gen => {
                        let held = now.duration_since(first).as_millis();
                        // Cap the total hold: a blinking cursor or any other
                        // periodic invalidation keeps the frame generation
                        // advancing forever, which would starve every
                        // subsequent scripted event. Ten quiet windows (at
                        // least 5s) is ample settle time for real content.
                        let cap = (a1 as u128) * 10 + 5000;
                        if now.duration_since(since).as_millis() >= a1 as u128 || held >= cap {
                            for ev in script_events[script_pos + 1..].iter_mut() {
                                ev.0 += held;
                            }
                            if std::env::var_os("OVELO_INPUTDBG").is_some() {
                                eprintln!("[inputdbg] waitidle held {held}ms");
                            }
                            script_pos += 1;
                            waitidle_state = None;
                            continue;
                        }
                        break;
                    }
                    Some((_, _, first)) => {
                        // Frame generation moved: restart the quiet window
                        // but keep the first-contact instant for the cap.
                        // The cap itself must also be evaluated here: a
                        // blinking selection handle can advance generation
                        // on EVERY frame, meaning two equal samples never
                        // occur and the equality-only cap check is unreachable
                        // (waitidle generation-churn cap).
                        let held = now.duration_since(first).as_millis();
                        let cap = (a1 as u128) * 10 + 5000;
                        if held >= cap {
                            for ev in script_events[script_pos + 1..].iter_mut() {
                                ev.0 += held;
                            }
                            if std::env::var_os("OVELO_INPUTDBG").is_some() {
                                eprintln!("[inputdbg] waitidle churn-capped {held}ms");
                            }
                            script_pos += 1;
                            waitidle_state = None;
                            continue;
                        }
                        waitidle_state = Some((gen, now, first));
                        break;
                    }
                    None => {
                        waitidle_state = Some((gen, now, now));
                        break;
                    }
                }
            }
            script_pos += 1;
            if let Some((vm, _)) = &mut guest {
                if kind == 7 {
                    let _ = sup.supervise("viewdump", move || vm.view_debug_dump());
                } else if kind == 5 || kind == 6 {
                    let act = vm.current_activity();
                    if act != 0 {
                        let cbs: Vec<String> = if kind == 5 {
                            vec!["onPause".to_string(), "onStop".to_string()]
                        } else {
                            vec!["onStart".to_string(), "onResume".to_string()]
                        };
                        let _ = sup.supervise("lifecycle", move || {
                            run_activity_cbs(vm, act, &cbs);
                        });
                        if std::env::var_os("OVELO_INPUTDBG").is_some() {
                            eprintln!("[inputdbg] lifecycle {} fired on h{act}", if kind == 5 { "pause" } else { "resume" });
                        }
                    }
                } else if kind == 11 {
                    let path = tapview_targets.get(a1 as usize).cloned().unwrap_or_default();
                    if !path.is_empty() {
                        w.request_shot(std::path::PathBuf::from(path));
                    }
                } else if kind == 9 {
                    let stored = tapview_targets.get(a1 as usize).cloned().unwrap_or_default();
                    let (needle, text) = match stored.split_once('\u{0}') {
                        Some((a, b)) => (a.to_string(), b.to_string()),
                        None => (stored.clone(), String::new()),
                    };
                    let r = sup.supervise("webfill", move || -> ovelo_error::Result<bool> {
                        Ok(vm.web_fill_text(&needle, &text))
                    });
                    let hit = matches!(r, worker::Outcome::Ok(Ok(true)));
                    if std::env::var_os("OVELO_INPUTDBG").is_some() {
                        eprintln!("[inputdbg] webfill fired hit={hit}");
                    }
                    drop(r);
                } else if kind == 10 {
                    let js = tapview_targets.get(a1 as usize).cloned().unwrap_or_default();
vm.probe_eval_webview(&js);
                } else if kind == 8 {
                    let needle = tapview_targets.get(a1 as usize).cloned().unwrap_or_default();
                    let n2 = needle.clone();
                    let r = sup.supervise("webclick", move || -> ovelo_error::Result<bool> { Ok(vm.web_click_text(&n2)) });
                    let hit = matches!(r, worker::Outcome::Ok(Ok(true)));
                    if std::env::var_os("OVELO_INPUTDBG").is_some() {
                        eprintln!("[inputdbg] webclick {needle:?} fired hit={hit}");
                    }
                    if hit {
                        clicked_needles.insert(needle.clone());
                    }
                    let stale = clicked_needles.contains(&needle);
                    if !hit && !stale && meta < 60 {
                        let ev_idx = script_pos - 1;
                        script_events[ev_idx].0 = script_started.elapsed().as_millis() + 700;
                        script_events[ev_idx].5 = meta + 1;
                        script_pos -= 1;
                        break;
                    }
                    drop(r);
                } else if kind == 4 {
                    let needle = tapview_targets.get(a1 as usize).cloned().unwrap_or_default();
                    let n2 = needle.clone();
                    let r = sup.supervise("clickview", move || vm.view_click_by_text(&n2));
                    let hit = matches!(r, worker::Outcome::Ok(Ok(true)));
                    if std::env::var_os("OVELO_INPUTDBG").is_some() {
                        eprintln!("[inputdbg] clickview {needle:?} fired hit={hit}");
                    }
                    if hit {
                        clicked_needles.insert(needle.clone());
                    }
                    // A needle that already hit once belongs to a screen the
                    // script has since left: the manual retry lines for it
                    // can never match again, so skip their retry window
                    // entirely instead of burning 42s per stale line.
                    let stale = clicked_needles.contains(&needle);
                    if !hit && !stale && meta < 60 {
                        // Miss: the boot/slow-layout clock is unpredictable,
                        // so a fixed-time semantic click fires before its
                        // target exists. Re-arm the same event ~700ms out
                        // (up to ~42s) instead of advancing — scripts no
                        // longer need manual retry spam for every click.
                        // NB: script_pos was already advanced for dispatch,
                        // so the event lives at script_pos - 1; rewinding
                        // the cursor makes the loop revisit it when due.
                        let ev_idx = script_pos - 1;
                        script_events[ev_idx].0 = script_started.elapsed().as_millis() + 700;
                        script_events[ev_idx].5 = meta + 1;
                        script_pos -= 1;
                        break;
                    }
                    drop(r);
                } else if kind == 3 {
                    let needle = tapview_targets.get(a1 as usize).cloned().unwrap_or_default();
                    // Compose-content fallback: pure-compose UIs expose no
                    // android View text, but every rendered label passes
                    // through the raster canvas — the frame-text index
                    // recovers semantic targeting for them (cont.1539).
                    // The up event reuses the down event's resolved
                    // coordinates instead of re-resolving: a real pointer
                    // lifts where it pressed, and gesture detection breaks
                    // when the pair straddles a recomposition that moved
                    // (or transiently un-resolves) the target text.
                    let center = if act != 0 {
                        tapview_down_coords.get(&a1).copied()
                    } else {
                        // Aggregate-only scan matches center on the
                        // container, which is dead space whenever the
                        // interactive children are spread out (dialog
                        // button bars — cont.1605): the raster text index
                        // knows where the label actually is. Direct
                        // matches keep the view-derived center (correct
                        // for icon targets and edge-straddling text).
                        let raw = match vm.view_center_by_text_kind(&needle) {
                            Some((x, y, true)) => Some((x, y)),
                            Some((x, y, false)) => {
                                frame_text_center_in(&needle, pw as i32, ph as i32)
                                    .or(Some((x, y)))
                            }
                            None => frame_text_center_in(&needle, pw as i32, ph as i32),
                        };
                        // Visibility guard: compose rasterizes the full
                        // scrolling column and clips at the canvas, so
                        // frame_texts carries runs positioned OUTSIDE the
                        // visible surface — tapping those coordinates hits
                        // nothing (feeder's add-feed OK resolved at y=802
                        // in a 780-tall surface and two verification runs
                        // silently missed). An out-of-surface resolution
                        // is a miss: fall into the re-arm path so the tap
                        // fires only once the target is actually visible.
                        raw.and_then(|(x, y)| {
                            if x >= 0 && y >= 0 && x < pw as i32 && y < ph as i32 {
                                Some((x, y))
                            } else {
                                if std::env::var_os("OVELO_INPUTDBG").is_some() {
                                    eprintln!("[inputdbg] tapview {needle:?} resolved ({x},{y}) outside surface {pw}x{ph} — treating as miss");
                                }
                                None
                            }
                        })
                    };
                    if std::env::var_os("OVELO_INPUTDBG").is_some() {
                        eprintln!("[inputdbg] tapview {needle:?} -> {center:?} a{act}");
                    }
                    if let Some((cx, cy)) = center {
                        if act == 0 {
                            tapview_down_coords.insert(a1, (cx, cy));
                        }
                        ovelo_dexrt::native_input_push(cx, cy, act);
                        let _ = sup.supervise("touch", move || vm.dispatch_touch(cx, cy, act));
                    } else if act == 0 && meta < 160 {
                        // Miss on the down event: compose text resolution is
                        // timing-sensitive — the target composes seconds to
                        // minutes into boot (cont.838). Re-arm like clickview
                        // (~700ms out, ~112s budget) and shift the paired up
                        // event with it so the two never invert.
                        let ev_idx = script_pos - 1;
                        let rearm = script_started.elapsed().as_millis() + 700;
                        script_events[ev_idx].0 = rearm;
                        script_events[ev_idx].5 = meta + 1;
                        if ev_idx + 1 < script_events.len()
                            && script_events[ev_idx + 1].1 == 3
                            && script_events[ev_idx + 1].2 == a1
                        {
                            script_events[ev_idx + 1].0 = rearm + 90;
                        }
                        script_pos -= 1;
                        break;
                    }
                } else if kind == 0 {
                    if std::env::var_os("OVELO_INPUTDBG").is_some() {
                        eprintln!("[inputdbg] script touch x={a1} y={a2} a{act} t={:?}", script_started.elapsed());
                    }
                    ovelo_dexrt::native_input_push(a1, a2, act);
                    let r = sup.supervise("touch", move || vm.dispatch_touch(a1, a2, act));
                    if std::env::var_os("OVELO_INPUTDBG").is_some() {
                        eprintln!("[inputdbg] touch x={a1} y={a2} a{act} returned");
                        drop(r);
                    }
                } else {
                    if std::env::var_os("OVELO_KEYDBG").is_some() {
                        eprintln!("[keydbg] script@{} a{act} code{a1} u{a2}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0));
                    }
                    ovelo_dexrt::native_key_push(act, a1, 0, 0);
                    let _ = sup.supervise("key", move || vm.dispatch_key(act, a1, a2, false, meta));
                }
            }
        }
        if !script_done_logged
            && !script_events.is_empty()
            && script_pos >= script_events.len()
        {
            script_done_logged = true;
            eprintln!("[inputdbg] script complete pos={script_pos}");
        }
        for key in w.take_keys() {
            if let Some((vm, _)) = &mut guest {
                let (action, keycode, unicode, repeat, meta_state) = (
                    key.action,
                    key.keycode,
                    key.unicode,
                    key.repeat,
                    key.meta_state,
                );
                if std::env::var_os("OVELO_KEYDBG").is_some() {
                    eprintln!("[keydbg] host a{action} code{keycode} u{unicode} repeat{repeat}");
                }
                ovelo_dexrt::native_key_push(action, keycode, i32::from(repeat), meta_state);
                let _ = sup.supervise("key", move || {
                    vm.dispatch_key(action, keycode, unicode, repeat, meta_state)
                });
            }
        }
        for ev in w.take_input() {
            let Some(pt) = ev.pointers.get(ev.action_index) else {
                continue;
            };
            let (tx, ty) = (pt.x as i32, pt.y as i32);
            if std::env::var_os("OVELO_INPUTDBG").is_some() {
                eprintln!("[inputdbg] host x={tx} y={ty} raw=({},{})", pt.x, pt.y);
            }
            if ev.action == ovelo_host::MotionAction::Scroll {
                let px = |v: f32| {
                    let r = v.round() as i32;
                    if r == 0 && v != 0.0 {
                        v.signum() as i32
                    } else {
                        r
                    }
                };
                let (dx, dy) = (px(ev.scroll.0), px(ev.scroll.1));
                if let Some((vm, _)) = &mut guest {
                    match sup.supervise("scroll", || vm.dispatch_scroll(tx, ty, dx, dy)) {
                        worker::Outcome::Ok(Ok(Some((h, sx, sy)))) => {
                            if let Ok(mut u) = ui2.try_borrow_mut() { u.apply_scroll_state(h, sx, sy); }
                        }
                        worker::Outcome::Ok(Ok(None)) => {}
                        worker::Outcome::Ok(Err(e)) => {
                            println!("scroll crashed: {}", e.cause());
                        }
                        worker::Outcome::Crashed(p) => {
                            println!("scroll panic -> {}", p.display());
                            dead = true;
                            break;
                        }
                    }
                }
                continue;
            }
            // Android MotionEvent action codes.
            let a = match ev.action {
                ovelo_host::MotionAction::Down => 0,
                ovelo_host::MotionAction::Up => 1,
                ovelo_host::MotionAction::Move => 2,
                ovelo_host::MotionAction::PointerDown => 5,
                ovelo_host::MotionAction::PointerUp => 6,
                ovelo_host::MotionAction::Cancel => 3,
                _ => continue,
            };
            ovelo_dexrt::native_input_push(tx, ty, a);
            // The dex view tree is authoritative: when it claims the
            // point the guest framework (OnTouchListener / performClick
            // / onTouchEvent) owns the gesture. The host widget tree —
            // only covering host-materialized views — sees a touch
            // solely when dex did not claim it, so a view mirrored in
            // both trees never fires the same listener twice.
            let mut claimed = false;
            if let Some((vm, _)) = &mut guest {
                match sup.supervise("touch", || vm.dispatch_touch(tx, ty, a)) {
                    worker::Outcome::Ok(Ok(b)) => claimed = b,
                    worker::Outcome::Ok(Err(e)) => {
                        println!("touch crashed: {}", e.cause());
                    }
                    worker::Outcome::Crashed(p) => {
                        println!("touch panic -> {}", p.display());
                        dead = true;
                        break;
                    }
                }
            }
            if std::env::var_os("OVELO_INPUTDBG").is_some() {
                eprintln!("[inputdbg] touch x={tx} y={ty} a{a} claimed={claimed}");
            }
            if a == 0 {
                dex_grab = claimed;
            }
            if a == 3 {
                dex_grab = false;
            }
            if dex_grab || claimed {
                continue;
            }
            // Reentrancy-tolerant (probe55 crash at this site): the dex
            // touch dispatch above runs guest code that can re-enter the
            // pump. Losing one host-tree touch is acceptable — dex
            // claimed it first in the reentrant scenario anyway.
            let Ok(mut u) = ui2.try_borrow_mut() else {
                continue;
            };
            match a {
                0 => {
                    let _ = u.root.dispatch_touch(true, tx, ty);
                }
                1 => {
                    let _ = u.root.dispatch_touch(false, tx, ty);
                }
                _ => {}
            }
        }
        if let Some((vm, _)) = &mut guest {
            let _ = sup.supervise("long-press", || vm.poll_long_press());
        }
        // Deferred onClick dispatches — queued during touch handling,
        // pumped here so the VM is free to run guest code that mutates
        // the same views (RefCell re-entrancy avoided).
        // Reentrancy-tolerant (probe56 crash): clicks stay queued and
        // drain next frame when a borrow is already held.
        let pending = ui2.try_borrow().map(|u| u.drain_clicks()).unwrap_or_default();
        if let Some((vm, this)) = &mut guest {
            for (l, vh) in pending {
                match sup.supervise("onClick", || {
                    vm.call_virtual(l, "onClick", &[ovelo_dexrt::V::Ref(vh)])
                }) {
                    worker::Outcome::Ok(Err(e)) => {
                        println!("onClick crashed: {}", e.cause());
                    }
                    worker::Outcome::Ok(_) => {}
                    worker::Outcome::Crashed(p) => {
                        println!("onClick panic -> {}", p.display());
                        dead = true;
                        break;
                    }
                }
            }
            // A click handler may call startActivity — launch the target
            // the same way the initial-lifecycle drain does. The drain
            // runs guest code (ctor + lifecycle), so it stays under
            // supervision like every other guest dispatch.
            if !dead && vm.pending_activity.is_some() {
                match sup.supervise("activity-start", || {
                    drain_pending_activity(vm, this, &callbacks, &info.manifest);
                }) {
                    worker::Outcome::Ok(_) => {}
                    worker::Outcome::Crashed(p) => {
                        println!("activity-start panic -> {}", p.display());
                        dead = true;
                    }
                }
            }
        }
        // Panicked worker: drop its surface generation so no stale frame
        // displays, and never dispatch into the dead VM again.
        if dead {
            w.presenter().stop_worker(sid);
            guest = None;
        }
        // Apps that inflate layout xml (setContentView(res)) live in the
        // VM's dex view tree — materialize it into drawable host views.
        if let Some((vm, this)) = &mut guest {
            if vm.is_finishing(*this) {
                if pop_finished_activity(vm, this) {
                    if let Ok(mut u) = ui2.try_borrow_mut() { u.invalidate_dex_tree(); }
                    println!("activity finished — restoring previous");
                } else if !vm.has_started_services() {
                    // Finishing the root activity terminates an Android
                    // application unless a started/foreground service is
                    // keeping the process alive (music players rely on
                    // exactly that notification-only lifetime). The exit
                    // must wait out the teardown deferral window: work a
                    // dex finish() override posts first (save-on-finish
                    // coroutines) drains exactly in these frames (z139).
                    let draining = matches!(
                        ovelo_dexrt::pseudo_get(vm, *this, ovelo_dexrt::P_TEARDOWN_DONE),
                        Some(ovelo_dexrt::V::I32(n)) if n < 10
                    );
                    if !draining {
                        eprintln!("[exitdbg] root activity finishing with no services — requesting exit");
                        w.request_exit();
                    }
                }
            }
            // One lock for the whole tick — drain_runnables, GC and
            // the layout pass all touch the heap between invokes, and
            // guest-pthread JNI calls must not alias them.
            let _vmg = ovelo_dexrt::lock_vm();
            dex_frame = dex_frame.wrapping_add(1);
            // Probe output on stdout is block-buffered when piped, so a
            // pkill'ed boot loses every println! the investigation was
            // after (AGENTS.md warns negative METHDBG evidence is
            // meaningless for exactly this reason). Flushing once per
            // second of frames keeps the evidence tail intact without
            // measurable cost — the flush is a no-op when the buffer is
            // empty.
            if dex_frame.is_multiple_of(60) {
                use std::io::Write;
                let _ = std::io::stdout().flush();
            }
            if dex_frame.is_multiple_of(60) && cli_dbg_flag("OVELO_FRAMEDBG") {
                eprintln!("[framedbg] frame={dex_frame} t={:?}", std::time::Instant::now());
            }
            // OVELO_STEPDBG — deterministic perf metric: dex steps/sec
            // every ~5s. Warm-up progress comparisons across perf
            // experiments need this; wall-clock appdbg counts proved
            // too noisy (high run-to-run variance).
            if cli_dbg_flag("OVELO_STEPDBG") && dex_frame.is_multiple_of(300) {
                eprintln!("[stepdbg] frame={dex_frame} total_steps={} {}", vm.total_steps, vm.sched_state_dump());
            }
            // Drain queued background work (`Thread.start`/
            // `Executor.execute`/`Handler.post*`) on the same cadence
            // as the layout pass — media scans, DB loads and adapter
            // fills all live on this queue after the lifecycle drains
            // end. Without it they stall once the window opens.
            let hqr = vm.has_queued_runnables();
            if cli_dbg_flag("OVELO_BEATDBG") && dex_frame.is_multiple_of(30) {
                eprintln!("[beatdbg] frame={dex_frame} hqr={hqr} steps={}", vm.total_steps);
            }
            if dex_frame.is_multiple_of(30) || hqr {
                let _dt = std::time::Instant::now();
                let _work = vm.drain_runnables(64);
                if cli_dbg_flag("OVELO_BEATDBG") {
                    let el = _dt.elapsed().as_millis();
                    if el > 30 {
                        eprintln!("[beatdbg] frame={dex_frame} pass took {el}ms work={_work}");
                    }
                }
                // GC when the heap passes its growth mark — interpreter
                // churn otherwise grows the heap unboundedly. Only runs
                // between dex activations (collect_garbage gates itself).
                // Same frame-pacing blindness as wvdbg — dex-bound apps
                // advance single-digit frames per boot; pace on wall-clock.
                let memdbg_due = memdbg_last.elapsed().as_secs() >= 4;
                if memdbg_due { memdbg_last = std::time::Instant::now(); }
                if cli_dbg_flag("OVELO_MEMDBG")
                    && memdbg_due {
                        let c = vm.memdbg_counts();
                        let extra: String = vm
                            .memdbg_counts2()
                            .iter()
                            .map(|(n, name)| format!(" {name}={n}"))
                            .collect();
                        eprintln!(
                            "[mem] frame={dex_frame} heap={} occupied={} mark={} delayed={} sleepers={} ready={} pending={} framecb={} unparkd={}{extra}",
                            vm.heap.len(),
                            vm.heap.occupied(),
                            vm.gc_mark,
                            c.0, c.1, c.2, c.3, c.4, c.5,
                        );
                        {
                            use std::sync::atomic::Ordering::Relaxed;
                            let b = &rustzone::ALLOC_BINS;
                            eprintln!(
                                "[memalloc] frame={dex_frame} live={}k b16={} b32={} b64={} b128={} b256={} b512={} big={}",
                                rustzone::ALLOC_LIVE_BYTES.load(Relaxed) / 1024,
                                b[0].load(Relaxed), b[1].load(Relaxed), b[2].load(Relaxed),
                                b[3].load(Relaxed), b[4].load(Relaxed), b[5].load(Relaxed), b[6].load(Relaxed),
                            );
                            // Content introspection of the newest sample in
                            // the leaking bins: the most recent ring entry is
                            // seconds old at worst, so the block is almost
                            // certainly still live (and if it is one of the
                            // leaked majority it persists forever). Debug-only
                            // path — never gate correctness on these bytes.
                            for (ring, tag) in [(&rustzone::SAMPLE32, 32usize), (&rustzone::SAMPLE256, 256usize)] {
                                for slot in ring.iter().rev().take(2) {
                                    let p = slot.load(Relaxed);
                                    if p == 0 { continue; }
                                    let bytes = rustzone::sample24(p);
                                    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
                                    let ascii: String = bytes.iter().map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '.' }).collect();
                                    eprintln!("[memsample{tag}] @{p:x} {hex} |{ascii}|");
                                }
                            }
                            // Allocation-site attribution: the newest
                            // captured backtrace of a bin-1/4 allocation,
                            // filtered to ovelo frames (cont.502). The
                            // sample stream mixes transients with the
                            // leaked population, but the dominant mint
                            // site is the lead either way.
                            if let Ok(g) = rustzone::BT_RING.try_lock() {
                                if let Some(trace) = g.last() {
                                    let frames: Vec<&str> = trace
                                        .lines()
                                        .filter(|l| l.contains("ovelo"))
                                        .take(10)
                                        .collect();
                                    eprintln!("[membt] {}", frames.join(" <= "));
                                }
                            }
                        }
                    }
                if vm.heap.occupied() >= vm.gc_mark && std::env::var_os("OVELO_NOGC").is_none() {
                    let mut roots = ui2.try_borrow().map(|u| u.guest_handles()).unwrap_or_default().into_iter();
                    vm.collect_garbage(&mut roots);
                }
                // Drive the expensive layout pass only when guest view
                // state mutated since the last pass, plus a periodic
                // catch-all for fills that don't bump view_gen (adapter
                // attaches do). Background workers often stay busy during
                // media playback without touching the view tree; treating
                // their progress as a layout change re-ran the recursive
                // interpreter measure pass on every tick.
                // Rate-limit mutation-triggered passes: during bulk
                // view mutation (keepassdx parse progress updates bump
                // view_gen continuously) the pass otherwise runs every
                // tick — each pass re-measures the whole tree through
                // the dex interpreter, starving the main thread so
                // parked worker threads never see their completions
                // drained. 30fps layout latency is imperceptible; the
                // generation check still guarantees eventual passes.
                let layout_rate_ms: u128 = std::env::var("OVELO_LAYOUT_RATE_MS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(33);
                let layout_due = last_layout_pass.elapsed().as_millis() >= layout_rate_ms;
                // Mutation-storm debounce (cont.680+): during bulk dex
                // mutation (keepassdx parse progress bumps view_gen many
                // times per second) every pass re-measures the whole tree
                // through the interpreter — back-to-back passes then starve
                // the very inflation/parse work they measure, a self-
                // reinforcing stall. Skip the pass while the generation is
                // still moving, but force one after a second of continuous
                // mutation so interactive feedback never freezes.
                let quiet_ms: u128 = std::env::var("OVELO_DEBOUNCE_QUIET_MS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(120);
                let storm_ms: u128 = std::env::var("OVELO_DEBOUNCE_STORM_MS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1000);
                let gen_now = vm.view_gen;
                if gen_now != layout_gen_seen {
                    // A move after a quiet spell opens a new storm window.
                    if layout_gen_last_move.elapsed().as_millis() >= quiet_ms {
                        layout_gen_storm_start = std::time::Instant::now();
                    }
                    layout_gen_seen = gen_now;
                    layout_gen_last_move = std::time::Instant::now();
                }
                let gen_settled = layout_gen_last_move.elapsed().as_millis() >= quiet_ms;
                let storm_long = layout_gen_storm_start.elapsed().as_millis() >= storm_ms;
                // Debounce is opt-in (cont.ab: fdroid startup PROGRESS depends on
                // layout passes executing — gating them at any rate leaves the
                // window solid gray, while keepassdx parse-storms need the
                // opposite. Correctness wins by default; perf investigations
                // opt in with OVELO_DEBOUNCE=1. OVELO_NO_DEBOUNCE forces it off
                // even then, for A/B probes.)
                let debounce_off = std::env::var_os("OVELO_DEBOUNCE").is_none()
                    || std::env::var_os("OVELO_NO_DEBOUNCE").is_some();
                let measure_gate = vm.view_gen != vm.layout_gen_done.get()
                    && layout_due
                    && (debounce_off || gen_settled || storm_long);
                if measure_gate
                    || vm.scroll_animation_active()
                    || dex_frame.is_multiple_of(600)
                    || (cli_dbg_flag("OVELO_RVDBG") && dex_frame.is_multiple_of(120))
                {
                    last_layout_pass = std::time::Instant::now();
                    // Run adapter containers' layout pass OUTSIDE the ui
                    // borrow — guest code re-enters bridged view methods.
                    // The dex measure/layout pass must run in the window's
                    // logical coordinate space — the same unit input
                    // hit-testing and the host mirror tree use. `u.root`
                    // tracks the surface's physical pixels (the presenter
                    // buffer is hardcoded 2×), so feeding it raw made
                    // first-pass measures run at double size and oscillate
                    // against the logical frames later passes settle into —
                    // collapsing custom views to 0x0.
                    let (win_w, win_h) = w.logical_size();
                    if std::env::var("OVELO_WINSIZE_DBG").is_ok() && dex_frame.is_multiple_of(600) {
                        eprintln!("[winsize] logical {win_w}x{win_h}");
                    }
                    vm.set_window_size(win_w, win_h);
                    ovelo_framework::drive_dex_layout_pass(vm, *this, dex_frame, win_w, win_h);
                }
            }
            // Reentrancy guard (probe53 crash): the dex layout pass above
            // runs guest code that can re-enter this frame pump while the
            // outer ui2 borrow is still live — borrow_mut() then panics
            // "RefCell already borrowed". The pump repeats every frame, so
            // a skipped refresh is retried one frame later with no
            // observable loss.
            if std::env::var_os("OVELO_GENCENSUS").is_some() {
                use std::sync::atomic::{AtomicU64, Ordering};
                static REACHN: AtomicU64 = AtomicU64::new(0);
                let n = REACHN.fetch_add(1, Ordering::Relaxed) + 1;
                if n.is_multiple_of(120) {
                    eprintln!("[gencensus] refresh-section reached n={n}");
                }
            }
            if let Ok(mut u) = ui2.try_borrow_mut() {
                u.refresh_dex_tree(vm, *this);
            } else if std::env::var_os("OVELO_GENCENSUS").is_some() {
                use std::sync::atomic::{AtomicU64, Ordering};
                static SKIPN: AtomicU64 = AtomicU64::new(0);
                let n = SKIPN.fetch_add(1, Ordering::Relaxed) + 1;
                if n.is_multiple_of(120) {
                    eprintln!("[gencensus] refresh-skip borrow-blocked n={n}");
                }
            }
            // View attachments queued during materialize — dispatch
            // outside the GuestUi borrow: the callback runs guest code
            // (data loads, runOnUiThread) that re-enters bridged calls.
            let attaches = ui2.try_borrow_mut().map(|mut u| u.take_attach_pending()).unwrap_or_default();
            for h in attaches {
                if !vm.view_is_attached(h) {
                    vm.view_window_attached(h);
                }
            }
            if focus_sent_for != Some(*this) {
                // Views have been given their first attach chance, and
                // the window is already open. Activities use focus to
                // unpause; a newly foregrounded activity needs it too.
                let _ = vm.call_virtual(*this, "onWindowFocusChanged", &[ovelo_dexrt::V::I32(1)]);
                focus_sent_for = Some(*this);
            }
        }
        if let Some((vm, _)) = &mut guest {
            let events = vm.drain_webview_requests();
            let active = vm.primary_webview_document().map(|(h, _)| h);
            let mut requests = Vec::new();
            for (view, url, callback) in events {
                // Cookie operations are jar-global (no owning webview) —
                // they push with handle 0 and must bypass the primary filter.
                if !url.starts_with("ovelo-cookie-") && active.is_some_and(|h| h != view) {
                    continue;
                }
                if let Some(rest) = url.strip_prefix("ovelo-cookie-set:") {
                    if let Some((page_url, line)) = rest.split_once('\u{1f}') {
                        requests.push(ovelo_host::WebViewRequest::SetCookie {
                            url: page_url.to_string(),
                            line: line.to_string(),
                        });
                    }
                    continue;
                }
                if url == "ovelo-cookie-clear" {
                    requests.push(ovelo_host::WebViewRequest::ClearCookies);
                    continue;
                }
                if let Some(v) = url.strip_prefix("ovelo-webview-js:") {
                    requests.push(ovelo_host::WebViewRequest::SetJavaScriptEnabled(v == "true"));
                } else if let Some(v) = url.strip_prefix("ovelo-webview-textzoom:") {
                    if let Ok(z) = v.parse::<f64>() {
                        requests.push(ovelo_host::WebViewRequest::SetTextZoom(z));
                    }
                } else if let Some(ua) = url.strip_prefix("ovelo-webview-ua:") {
                    requests.push(ovelo_host::WebViewRequest::SetUserAgent(ua.to_string()));
                } else if let Some(rest) = url.strip_prefix("ovelo-userscript-add:") {
                    if let Some((id_s, source)) = rest.split_once('\u{1f}') {
                        if let Ok(id) = id_s.parse::<u32>() {
                            requests.push(ovelo_host::WebViewRequest::AddUserScript {
                                id,
                                source: source.to_string(),
                            });
                        }
                    }
                } else if let Some(id_s) = url.strip_prefix("ovelo-userscript-remove:") {
                    if let Ok(id) = id_s.parse::<u32>() {
                        requests.push(ovelo_host::WebViewRequest::RemoveUserScript { id });
                    }
                } else if url.starts_with("ovelo-html:") {
                    if let Some(req) = webview_html_request(vm, &data_dir, &url) {
                        requests.push(req);
                    }
                } else if let Some(script) = url.strip_prefix("javascript-eval:") {
                    let capture_result = callback.is_some();
                    if let Some(cb) = callback {
                        webview_pending_callbacks.push_back(cb);
                    }
                    requests.push(ovelo_host::WebViewRequest::Script {
                        source: script.to_string(),
                        capture_result,
                    });
                } else if let Some(script) = url.strip_prefix("javascript-probe:") {
                    requests.push(ovelo_host::WebViewRequest::Script {
                        source: script.to_string(),
                        capture_result: true,
                    });
                } else if let Some(script) = url.strip_prefix("javascript:") {
                    if script.starts_with("pauseGame") {
                        webview_script_visible = Some(false);
                    } else if script.starts_with("resumeGame") || script.starts_with("ppreset") {
                        webview_script_visible = Some(true);
                    }
                    requests.push(ovelo_host::WebViewRequest::Script {
                        source: script.to_string(),
                        capture_result: false,
                    });
                } else {
                    if let Some(req) = webview_file_request(vm, &data_dir, &url) {
                        requests.push(req);
                    } else {
                        requests.push(ovelo_host::WebViewRequest::LoadUrl(url));
                    }
                }
            }
            let webview = vm.primary_webview_document();
            let webview_visible = webview
                .as_ref()
                .is_some_and(|(h, _)| webview_script_visible.unwrap_or(!vm.webview_occluded(*h)));
            // Frame-count pacing is useless when the app is dex-bound —
            // kotlin-heavy boots advance only a handful of frames in 15s
            // and the probe never fires. Wall-clock pacing (~4s) keeps the
            // evidence flowing regardless of frame rate.
            let wvdbg_tick = std::env::var_os("OVELO_WVDBG").is_some() && {
                let tick = std::time::Instant::now();
                let due = wvdbg_last.elapsed().as_secs() >= 4;
                if due { wvdbg_last = tick; }
                let _ = tick;
                due
            };
            if std::env::var_os("OVELO_WVDBG").is_some() && (wvdbg_tick || dex_frame == 120) {
                eprintln!("[wvdbg] frame={dex_frame} primary={:?} visible={webview_visible} cur_act={}", webview.as_ref().map(|(h, u)| (*h, u.clone())), vm.current_activity());
            }
            let frame = webview.and_then(|(h, _)| {
                let f = vm.view_abs_frame(h)?;
                // Chrome-overlap clipping (cont.7069 leaf): the native
                // overlay composites above the entire dex framebuffer, so
                // chrome the app intentionally overlaps (bottom bars,
                // edge strips) is invisible and untouchable. The
                // framebuffer already renders that chrome — clipping the
                // overlay frame to exclude edge-touching overlap regions
                // exposes it with correct visuals AND input in one move.
                let overlaps = vm.webview_overlap_rects(h);
                if std::env::var_os("OVELO_CLIPDBG").is_some() {
                    static TICK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                    let n = TICK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if n.is_multiple_of(240) {
                        eprintln!("[clipdbg] h{h} frame={f:?} overlaps={overlaps:?}");
                    }
                }
                let clipped = clip_webview_frame(f, &overlaps);
                if std::env::var_os("OVELO_CLIPDBG").is_some() && clipped != f {
                    static TICK2: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                    if TICK2.fetch_add(1, std::sync::atomic::Ordering::Relaxed).is_multiple_of(240) {
                        eprintln!("[clipdbg] clipped {f:?} -> {clipped:?}");
                    }
                }
                Some(clipped)
            });
            w.sync_webview(webview_visible, requests, frame);
            for event in w.drain_webview_nav_events() {
                // The host suppresses its own teardown about:blank loads
                // precisely; everything else is an app navigation — including
                // loadHTMLString(nil-base) finishes that report about:blank,
                // which ARE legitimate Android onPageFinished deliveries.
                match event {
                    ovelo_host::WebViewNavEvent::Started(url) => {
                        vm.webview_navigation_event(&url, false);
                    }
                    ovelo_host::WebViewNavEvent::Finished(url) => {
                        vm.webview_navigation_event(&url, true);
                    }
                    ovelo_host::WebViewNavEvent::Failed { url, code, desc } => {
                        vm.webview_error_event(&url, code as i32, &desc);
                    }
                }
            }
            for result in w.drain_webview_script_results() {
                let Some(cb) = webview_pending_callbacks.pop_front() else {
                    if let Some(s) = &result {
                        eprintln!("[webeval] {}", &s[..s.len().min(400)]);
                    }
                    continue;
                };
                let arg = result
                    .map(|s| ovelo_dexrt::V::Ref(vm.intern_str(&s)))
                    .unwrap_or(ovelo_dexrt::V::Ref(0));
                let _ = vm.call_virtual(cb, "onReceiveValue", &[arg]);
            }
        }
        // Reentrancy-tolerant (probe54 crash): guest code in the dex
        // pass above can re-enter the pump; skipping the traversal for
        // one frame is invisible because the pump repeats.
        let Some(mut u) = ui2.try_borrow_mut().ok() else {
            return;
        };
        if let Ok(prod) = w.presenter().producer(sid) {
            // Track window resizes: the buffer queue follows the new size
            // and the root re-lays out on the next traversal.
            let (bw, bh) = (prod.queue().width() as i32, prod.queue().height() as i32);
            if (bw, bh) != (u.root.w, u.root.h) {
                u.root.resize(bw, bh);
            }
            let posted = u.root.perform_traversals(prod);
            if cli_dbg_flag("OVELO_VIEWDBG") && posted.ok().flatten().is_some() {
                if let Some(c) = &u.root.content {
                    eprintln!(
                        "[viewdbg] drew root measured={:?} lp={:?}",
                        c.measured(),
                        c.lp()
                    );
                }
            }
        }
    })
}

/// Subtract edge-touching overlap rects from the webview frame.
///
/// The overlay is a single native rect; general rect subtraction is not
/// expressible, so only chrome touching the frame's own edges is
/// subtracted (bars/strips — the real-world overlapping-chrome family).
/// Center-floating chrome is skipped: hiding it is the status quo, and
/// over-subtracting a floating rect would destroy far more page content
/// than the chrome covers. Subtraction prefers the axis that reclaims
/// more area when a rect touches a corner. Overlaps are applied largest
/// first, capped, and the frame never degenerates below 1px.
fn clip_webview_frame(
    frame: (i32, i32, i32, i32),
    overlaps: &[(i32, i32, i32, i32)],
) -> (i32, i32, i32, i32) {
    let (mut l, mut t, mut r, mut b) = frame;
    let mut sorted: Vec<_> = overlaps.to_vec();
    sorted.sort_by_key(|o| -((o.2 - o.0).max(0) as i64 * (o.3 - o.1).max(0) as i64));
    for o in sorted.iter().take(8) {
        // Skip rects that do not actually overlap the current frame.
        if o.0 >= r || o.2 <= l || o.1 >= b || o.3 <= t {
            continue;
        }
        let touches_top = o.1 <= t;
        let touches_bottom = o.3 >= b;
        let touches_left = o.0 <= l;
        let touches_right = o.2 >= r;
        // Only edge/corner-touching chrome is subtractable.
        if !(touches_top || touches_bottom || touches_left || touches_right) {
            continue;
        }
        // Candidate subtractions, scored by area retained.
        let area = |l2: i32, t2: i32, r2: i32, b2: i32| -> i64 {
            (r2 - l2).max(0) as i64 * (b2 - t2).max(0) as i64
        };
        let mut best: Option<(i64, i32, i32, i32, i32)> = None;
        let mut consider = |nl: i32, nt: i32, nr: i32, nb: i32| {
            if nr - nl < 1 || nb - nt < 1 {
                return;
            }
            let a = area(nl, nt, nr, nb);
            if best.is_none_or(|(ba, _, _, _, _)| a > ba) {
                best = Some((a, nl, nt, nr, nb));
            }
        };
        if touches_bottom {
            consider(l, t, r, o.1.min(b));
        }
        if touches_top {
            consider(l, o.3.max(t), r, b);
        }
        if touches_right {
            consider(l, t, o.0.min(r), b);
        }
        if touches_left {
            consider(o.2.max(l), t, r, b);
        }
        if let Some((_, nl, nt, nr, nb)) = best {
            // Never let one strip claim the whole view: a subtraction
            // that leaves less than a quarter of the current frame is a
            // misattributed occlusion (dim layers, transient sheets) —
            // keep the frame and let the occlusion logic decide.
            if area(nl, nt, nr, nb) * 4 >= area(l, t, r, b) {
                l = nl;
                t = nt;
                r = nr;
                b = nb;
            }
        }
    }
    (l, t, r.max(l + 1), b.max(t + 1))
}

#[cfg(test)]
mod webview_clip_tests {
    use super::clip_webview_frame;

    #[test]
    fn bottom_bar_shrinks_height() {
        // fossbrowser: bar 0,700-360,780 over webview 0,0-360,780.
        let f = clip_webview_frame((0, 0, 360, 780), &[(0, 700, 360, 780)]);
        assert_eq!(f, (0, 0, 360, 700));
    }

    #[test]
    fn top_strip_shrinks_from_top() {
        let f = clip_webview_frame((0, 0, 360, 780), &[(0, 0, 360, 60)]);
        assert_eq!(f, (0, 60, 360, 780));
    }

    #[test]
    fn floating_chrome_is_untouched() {
        // Center-floating FAB: no edge contact — frame unchanged.
        let f = clip_webview_frame((0, 0, 360, 780), &[(150, 400, 210, 460)]);
        assert_eq!(f, (0, 0, 360, 780));
    }

    #[test]
    fn corner_chrome_picks_larger_remainder() {
        // Bottom-right corner box: bottom subtraction keeps 360x700;
        // right subtraction keeps 300x780 — bottom wins on area here.
        let f = clip_webview_frame((0, 0, 360, 780), &[(300, 700, 360, 780)]);
        assert_eq!(f, (0, 0, 360, 700));
    }

    #[test]
    fn full_cover_does_not_degenerate() {
        // A rect covering nearly everything is not edge-subtracted into
        // nothing — the quarter-floor refuses the subtraction.
        let f = clip_webview_frame((0, 0, 360, 780), &[(0, 0, 360, 780)]);
        assert_eq!(f, (0, 0, 360, 780));
    }

    #[test]
    fn disjoint_overlap_ignored() {
        let f = clip_webview_frame((0, 0, 360, 780), &[(400, 900, 500, 1000)]);
        assert_eq!(f, (0, 0, 360, 780));
    }
}

/// A tiny valid WAV (8 kHz mono 8-bit, ~0.4 s sine) — big enough for
/// MediaStore to index and players to probe, no asset file needed.
fn wav_tone(freq_hz: f32) -> Vec<u8> {
    const RATE: u32 = 8000;
    let n = (RATE as f32 * 10.0) as usize;
    let mut data = Vec::with_capacity(n + 44);
    let data_len = n as u32;
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(36 + data_len).to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&16u32.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes()); // PCM
    data.extend_from_slice(&1u16.to_le_bytes()); // mono
    data.extend_from_slice(&RATE.to_le_bytes());
    data.extend_from_slice(&RATE.to_le_bytes()); // byte rate
    data.extend_from_slice(&1u16.to_le_bytes()); // block align
    data.extend_from_slice(&8u16.to_le_bytes()); // bits/sample
    data.extend_from_slice(b"data");
    data.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        data.push((128.0 + 100.0 * (t * freq_hz * std::f32::consts::TAU).sin()) as u8);
    }
    data
}

fn cmd() -> Result<(), OveloError> {
    let argv: Vec<String> = std::env::args().collect();
    match parse_args(&argv)? {
        Cmd::Help => {
            print!("{USAGE}");
            Ok(())
        }
        Cmd::Inspect { apk, json } => {
            let info = inspect_apk(&read_apk(&apk)?)?;
            print_inspect(&info, json);
            Ok(())
        }
        Cmd::Install { apks, json } => {
            let store = default_store()?;
            let mut inputs: Vec<(String, Vec<u8>)> = Vec::with_capacity(apks.len());
            for p in &apks {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.display().to_string());
                inputs.push((name, read_apk(p)?));
            }
            let refs: Vec<(&str, &[u8])> = inputs
                .iter()
                .map(|(n, b)| (n.as_str(), b.as_slice()))
                .collect();
            let rec = install_split_set(&store, &refs, &DeviceProfile::default())?;
            if json {
                println!(
                    "{{\n  \"package\": {:?},\n  \"versionCode\": {},\n  \"sha256\": {:?},\n  \"splits\": {}\n}}",
                    rec.app.package,
                    rec.version_code,
                    rec.apk_sha256,
                    rec.splits.len()
                );
            } else {
                println!(
                    "installed {} v{} -> {}",
                    rec.app.package,
                    rec.version_code,
                    rec.apk_path.display()
                );
                for s in &rec.splits {
                    println!("  split   {} -> {}", disp(&s.name), &s.sha256[..16]);
                }
            }
            Ok(())
        }
        Cmd::Run { app } => run_app(&default_store()?, &app),
        Cmd::Disas { apk, class, method } => disas(&read_apk(&apk)?, &class, method.as_deref()),
        Cmd::Gate { path } => {
            let items = gate::evaluate(&path)?;
            for i in &items {
                let v = match &i.verdict {
                    gate::Verdict::Pass => "pass".to_string(),
                    gate::Verdict::Warn(w) => format!("warn: {w}"),
                    gate::Verdict::Fail(f) => format!("FAIL: {f}"),
                    gate::Verdict::Skip(s) => format!("skip: {s}"),
                };
                println!("gate    {:<14} {v}", i.name);
            }
            if gate::passed(&items) {
                Ok(())
            } else {
                Err(OveloError::new(
                    ErrorCategory::PkgInvalid,
                    Phase::Install,
                    "gate.failed",
                ))
            }
        }
        Cmd::Diagnose { apk, json } => {
            let bytes = read_apk(&apk)?;
            let info = inspect_apk(&bytes)?;
            let (dexes, _) = verify_dexes(&bytes, &info)?;
            let sig = if info.signed_v2_or_v3 {
                "v2/v3"
            } else {
                "v1-or-none"
            };
            if json {
                let dx: Vec<String> = dexes
                    .iter()
                    .map(|d| {
                        format!(
                            "{{\"name\":{:?},\"ok\":{},\"cause\":{:?}}}",
                            d.name, d.ok, d.cause
                        )
                    })
                    .collect();
                println!(
                    "{{\n  \"package\": {:?},\n  \"signature\": {:?},\n  \"abis\": {:?},\n  \"dexes\": [{}],\n  \"sha256\": {:?}\n}}",
                    info.manifest.package,
                    sig,
                    info.abis,
                    dx.join(", "),
                    info.sha256
                );
            } else {
                println!("diagnose {}", disp(&info.manifest.package));
                println!("  signature : {sig}");
                println!("  abis      : {}", info.abis.join(", "));
                for d in &dexes {
                    println!(
                        "  dex {} : {}",
                        d.name,
                        if d.ok { "ok".into() } else { d.cause.clone() }
                    );
                }
            }
            // §14: every diagnose appends a ledger record — pass only for
            // this (apk sha, scenario, runtime) combination.
            let bad: Vec<String> = dexes
                .iter()
                .filter(|d| !d.ok)
                .map(|d| format!("{}:{}", d.name, d.cause))
                .collect();
            // A present-but-corrupt signature block is a fail: signing
            // must *verify*, not just exist.
            let signer = apk_signer(&bytes);
            let (result, detail) = if bad.is_empty() && !signer.is_empty() {
                ("pass", String::new())
            } else if bad.is_empty() {
                ("fail", "unsigned-or-invalid-signature".to_string())
            } else {
                ("fail", bad.join(", "))
            };
            ledger_record(
                &info,
                &signer,
                "inspect-only",
                "diagnose",
                result,
                &detail,
                !json,
            );
            Ok(())
        }
    }
}

/// Diagnostic SIGABRT trap (cont.492): the spontaneous death is
/// status-134 SIGABRT with no crash report and no stderr output — so
/// none of the instrumented abort sites fired. Catch the signal in
/// process, dump a backtrace of the aborting thread to stderr, then
/// re-raise the default disposition so the exit status is unchanged.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn install_abort_tracer() {
    extern "C" {
        fn write(fd: i32, buf: *const std::ffi::c_void, n: usize) -> isize;
        fn signal(sig: i32, f: usize) -> usize;
        fn raise(sig: i32) -> i32;
    }
    const SIGABRT: i32 = 6;
    const SIGBUS: i32 = 10;
    extern "C" fn on_bus(_sig: i32) {
        let bt = std::backtrace::Backtrace::force_capture();
        let msg = format!("\n[sigbus] SIGBUS caught — backtrace:\n{bt}\n");
        unsafe {
            write(2, msg.as_ptr() as *const _, msg.len());
            signal(SIGBUS, 0);
            raise(SIGBUS);
        }
    }
    extern "C" fn on_abrt(_sig: i32) {
        let bt = std::backtrace::Backtrace::force_capture();
        // Raw write — stderr may be interlocked at the abort site.
        let msg = format!("\n[abrt] SIGABRT caught — backtrace:\n{bt}\n");
        unsafe {
            write(2, msg.as_ptr() as *const _, msg.len());
            signal(SIGABRT, 0);
            raise(SIGABRT);
        }
    }
    unsafe {
        signal(SIGABRT, on_abrt as *const () as usize);
        signal(SIGBUS, on_bus as *const () as usize);
    }
    // SA_SIGINFO variant: capture faulting pc/lr/addr from ucontext so the
    // crash instruction can be symbolicated offline (signal-delivered
    // backtraces land on whatever thread the kernel picked, often not the
    // faulting one).
    #[cfg(target_os = "macos")]
    unsafe {
        use std::ffi::c_void;
        extern "C" fn on_bus_sig(sig: i32, info: *mut libc::siginfo_t, ctx: *mut c_void) {
            extern "C" {
                fn write(fd: i32, buf: *const c_void, n: usize) -> isize;
                fn raise(sig: i32) -> i32;
                fn signal(sig: i32, f: usize) -> usize;
                fn _exit(code: i32) -> !;
            }
            unsafe {
                // macOS arm64 ucontext_t: uc_mcontext is a pointer at
                // byte offset 16 within ucontext_t (after uc_onstack i32,
                // uc_sigmask u32, uc_stack 24 bytes -> padded). Read the
                // machine context defensively: the layout we need is
                // __darwin_arm_thread_state64 at the mcontext start:
                // x[0..29], fp(x29), lr(x30), sp, pc — actually:
                // __ss: x[29] regs then fp, lr, sp, pc as u64 fields.
                // ucontext64: onstack+sigmask 8B + sigaltstack 24B + link
                // ptr 8B + mcsize 8B = uc_mcontext64 ptr at byte 48 (usize
                // index 6). mcontext64: exception-state 16 bytes (2 u64),
                // then thread state: x[29], fp@29, lr@30, sp@31, pc@32 —
                // absolute u64 indices fp=31, lr=32, sp=33, pc=34.
                let uc = ctx as *const usize;
                let mctx = *uc.add(6) as *const u64;
                let mut pc: u64 = 0;
                let mut lr: u64 = 0;
                let mut fpv: u64 = 0;
                if !mctx.is_null() {
                    fpv = *mctx.add(31);
                    lr = *mctx.add(32);
                    pc = *mctx.add(34);
                }
                let faddr = if info.is_null() { 0usize } else { (*info).si_addr as usize };
                let base = &_mh_execute_header as *const _ as usize;
                let msg = format!(
                    "\n[sigbus-pc] pc={pc:#x} lr={lr:#x} fp={fpv:#x} fault_addr={faddr:#x} slide_base={base:#x} pc_off={:#x} lr_off={:#x}\n",
                    pc.wrapping_sub(base as u64),
                    lr.wrapping_sub(base as u64),
                );
                write(2, msg.as_ptr() as *const c_void, msg.len());
                // Walk the frame-pointer chain captured in the interrupted
                // context — each frame is [saved_fp, saved_lr], giving the
                // true caller chain even when pc/lr are corrupted.
                let mut fpcur = fpv as usize;
                for depth in 0..24usize {
                    if fpcur == 0 || fpcur & 7 != 0 || fpcur < 0x10000 {
                        break;
                    }
                    let fpp = fpcur as *const usize;
                    let next = *fpp;
                    let flr = *fpp.add(1) as u64;
                    // mask ptrauth high bits — userland arm64e pointers
                    // carry authentication bits above bit 39ish
                    let flr_m = flr & 0x0000_00ff_ffff_ffff;
                    let line = format!(
                        "[sigbus-bt] #{depth:02} lr={flr_m:#x} off={:#x} fp={fpcur:#x}\n",
                        flr_m.wrapping_sub(base as u64),
                    );
                    write(2, line.as_ptr() as *const c_void, line.len());
                    if next <= fpcur || next - fpcur > 0x100000 {
                        break;
                    }
                    fpcur = next;
                }
                signal(sig, 0);
                raise(sig);
                _exit(138);
            }
        }
        extern "C" {
            static _mh_execute_header: c_void;
        }
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = on_bus_sig as *const () as usize;
        sa.sa_flags = libc::SA_SIGINFO;
        libc::sigaction(SIGBUS, &sa, std::ptr::null_mut());
    }
}

fn main() -> ExitCode {
    #[cfg(target_os = "macos")]
    install_abort_tracer();
    match cmd() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ovelo: {e}");
            if e.cause() == "cli.usage" {
                eprint!("{USAGE}");
                ExitCode::from(2)
            } else {
                ExitCode::FAILURE
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arg_parse() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        match parse_args(&v(&["ovelo", "inspect", "a.apk", "--json"])).unwrap() {
            Cmd::Inspect { apk, json } => {
                assert_eq!(apk, PathBuf::from("a.apk"));
                assert!(json);
            }
            _ => panic!(),
        }
        match parse_args(&v(&["ovelo", "run", "com.x"])).unwrap() {
            Cmd::Run { app } => assert_eq!(app, "com.x"),
            _ => panic!(),
        }
        match parse_args(&v(&["ovelo", "install", "b.apk"])).unwrap() {
            Cmd::Install { json, .. } => assert!(!json),
            _ => panic!(),
        }
        match parse_args(&v(&["ovelo", "diagnose", "d.apk"])).unwrap() {
            Cmd::Diagnose { .. } => {}
            _ => panic!(),
        }
        assert!(parse_args(&v(&["ovelo", "bogus"])).is_err());
        assert!(parse_args(&v(&["ovelo", "inspect"])).is_err());
        assert!(parse_args(&v(&["ovelo", "inspect", "-demo.apk"])).is_err());
        match parse_args(&v(&["ovelo", "inspect", "--", "-demo.apk"])).unwrap() {
            Cmd::Inspect { apk, .. } => assert_eq!(apk, PathBuf::from("-demo.apk")),
            _ => panic!(),
        }
        assert!(parse_args(&v(&["ovelo", "inspect", "a.apk", "extra"])).is_err());
        matches!(parse_args(&v(&["ovelo"])).unwrap(), Cmd::Help);
    }
}
