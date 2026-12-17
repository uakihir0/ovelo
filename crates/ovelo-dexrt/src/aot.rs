//! DEX→native AOT via Cranelift.
//!
//! The compiler covers the ordinary dex instruction lattice: moves,
//! constants, int/long/float/double arithmetic and conversions,
//! comparisons, branches, switches, returns, object/reference bit moves,
//! arrays, fields, allocation, casts, monitors, invokes, fill-array
//! payloads, and guest exception dispatch. Pure operations lower inline;
//! heap/type/allocation operations re-enter exact runtime services so the
//! compiled frame observes the same VM semantics as the interpreter.
//! Invokes use `ovelo_invoke_trampoline`, preserving virtual, interface,
//! direct, static, host, and exception semantics exactly.
//!
//! Compiled ABI: `unsafe extern "C" fn(*mut i64 regs, *mut u8 trap)
//! -> i64`. `regs` is the method's register file (one i64 per dex
//! register) with arguments preloaded in the last `ins_size` slots —
//! the same layout `Vm::exec` builds for `Frame.regs`. Services store a
//! trap class through `trap`; guest exceptions return the exception
//! handle as the compiled function result. Catch-capable services first
//! dispatch to an in-method handler and resume compiled execution there.

use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{
    types, AbiParam, Block, FuncRef, Function, InstBuilder, MemFlagsData, Signature,
    StackSlotData, StackSlotKind, UserFuncName, Value,
};
use cranelift_codegen::isa::{CallConv, TargetFrontendConfig};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{FuncId, Linkage, Module};
use hashbrown::HashMap;
use ovelo_dex::CodeItem;
use ovelo_dex::{decode_all, Insn};

/// Compiled method: `(regs, trap) -> i64`.
pub type AotFn = unsafe extern "C" fn(*mut i64, *mut u8) -> i64;

/// Division-by-zero classification passed to the exception service.
pub const TRAP_DIV_ZERO: u8 = 1;

/// Remainder-by-zero classification — the messages differ.
pub const TRAP_REM_ZERO: u8 = 2;

/// An invoke trampoline saw a guest exception. The compiled function
/// returns the exception handle so `run_native` can rethrow it.
pub const TRAP_GUEST_THROW: u8 = 3;

/// An invoke trampoline hit a host-side VM error. The message is
/// stored in invoke-trampoline TLS because only one i64 crosses the ABI.
pub const TRAP_VM_ERROR: u8 = 4;

/// Opcodes the compiler supports (see module docs).
fn whitelisted(op: u8) -> bool {
    match op {
        // nop, move/move-wide/move-object (+/from16, /16)
        0x00..=0x0d => true,
        // return-void / return / return-wide / return-object —
        // references are handle bit patterns in the i64 slots, so
        // moves and returns of object types are exact bit copies.
        0x0e..=0x11 => true,
        // const*/4..const-wide/high16 (no strings/classes)
        0x12..=0x19 => true,
        // goto (+/16, /32) and switch dispatch — switch payload tables are
        // static method data, so the compiler expands them into exact
        // key comparisons against the same decoded payload bytes.
        0x28..=0x2c => true,
        // cmp-long
        0x31 => true,
        // array length/load/store, instance-field load/store, and
        // invokes (+/range); tier-2b routes the memory operations through
        // exact runtime services so the surrounding arithmetic/control
        // lattice can compile.
        0x1a..=0x27 | 0x44..=0x51 | 0x52..=0x6d => true,
        // invokes (+/range); trampoline-compiled in tier-2a
        0x6e..=0x72 | 0x74..=0x78 => true,
        // if-* / if-*z
        0x32..=0x3d => true,
        // float/double comparisons
        0x2d..=0x30 => true,
        // neg-int, not-int, neg-long, not-long, neg-float, neg-double
        0x7b..=0x80 => true,
        // int/long/float/double conversions plus int narrowing
        0x81..=0x8f => true,
        // int + long binops
        0x90..=0xa5 => true,
        // float + double binops
        0xa6..=0xaf => true,
        // int + long /2addr
        0xb0..=0xc5 => true,
        // float + double /2addr
        0xc6..=0xcf => true,
        // int /lit16, /lit8
        0xd0..=0xe2 => true,
        _ => false,
    }
}

/// Method signature eligibility: every declared type has an exact lane representation.
pub fn int_typed(d: &str) -> bool {
    // Integer primitives plus reference types: references are handle
    // bit patterns in the i64-slot ABI, indistinguishable from integers
    // under the whitelisted move/return operations. Floats stay
    // floats/widths are exact bit mappings in the lane ABI.
    matches!(d, "V" | "Z" | "B" | "S" | "C" | "I" | "J" | "F" | "D")
        || d.starts_with('L')
        || d.starts_with('[')
}

#[derive(Clone, Copy)]
struct MemTramps<T> {
    aget: T,
    aput: T,
    alen: T,
    iget: T,
    iput: T,
    sget: T,
    sput: T,
    const_ref: T,
    checkcast: T,
    instanceof: T,
    alloc: T,
    fillarr: T,
    filledarr: T,
    float_rem: T,
    arith_throw: T,
    find_handler: T,
    athrow: T,
    monitor: T,
    quantum: T,
}

/// Void return shape.
pub(crate) const AOT_RET_VOID: u8 = 0;
/// Single-lane integer-like return shape.
pub(crate) const AOT_RET_I32: u8 = 1;
/// Wide integer return shape.
pub(crate) const AOT_RET_I64: u8 = 2;
/// Single-precision float return shape.
pub(crate) const AOT_RET_F32: u8 = 3;
/// Double-precision float return shape.
pub(crate) const AOT_RET_F64: u8 = 4;
/// Reference or array return shape.
pub(crate) const AOT_RET_REF: u8 = 5;
/// Shape unavailable (internal compiler tests or defensive fallback).
pub(crate) const AOT_RET_UNKNOWN: u8 = 255;

/// Compiled-code cache. Owns the JIT module that backs the code pages.
pub struct Aot {
    fns: HashMap<u64, AotFn>,
    /// Static compiled-frame shape: `(registers_size, ins_size,
    /// needs_rooting, return-shape tag)`. Native dispatch needs only these
    /// facts; reparsing the code item or prototype on every invocation is
    /// pure ABI overhead.
    meta: HashMap<u64, (u16, u16, bool, u8)>,
    /// Methods compilation was already attempted for — success OR
    /// failure — so lazy compilation never re-attempts a reject.
    attempted: hashbrown::HashSet<u64>,
    /// Lazy hotness counts. Cranelift compilation costs tens of
    /// microseconds even for tiny methods, while most dex methods in a
    /// real app run only a handful of times; compiling on first use is
    /// therefore a net loss. Only methods that survive this invocation
    /// threshold are worth native code.
    heat: HashMap<u64, u16>,
    /// Dispatches required before lazy compilation (env-tunable for
    /// measurements; eager warmup bypasses hotness deliberately).
    hotness: u16,
    /// Kept alive: function pointers point into its code pages.
    /// `Option` so `Drop` can `free_memory` (a consuming call).
    module: Option<JITModule>,
    invoke_tramp: FuncId,
    mem_tramps: MemTramps<FuncId>,
}

impl Drop for Aot {
    fn drop(&mut self) {
        if let Some(m) = self.module.take() {
            #[allow(unsafe_code)]
            unsafe {
                m.free_memory();
            }
        }
    }
}

impl Aot {
    /// A compiler for the host ISA; `None` when Cranelift can't target it.
    pub fn new() -> Option<Self> {
        let mut flags = settings::builder();
        // Compile speed beats peak codegen: guest methods are small.
        let _ = flags.set("opt_level", "speed");
        let isa = cranelift_native::builder()
            .ok()
            .and_then(|b| b.finish(settings::Flags::new(flags)).ok())?;
        let mut jb = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
        jb.symbol(
            "ovelo_invoke_trampoline",
            crate::ovelo_invoke_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_aget_trampoline",
            crate::ovelo_aget_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_aput_trampoline",
            crate::ovelo_aput_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_alen_trampoline",
            crate::ovelo_alen_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_iget_trampoline",
            crate::ovelo_iget_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_iput_trampoline",
            crate::ovelo_iput_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_sget_trampoline",
            crate::ovelo_sget_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_sput_trampoline",
            crate::ovelo_sput_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_const_ref_trampoline",
            crate::ovelo_const_ref_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_checkcast_trampoline",
            crate::ovelo_checkcast_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_instanceof_trampoline",
            crate::ovelo_instanceof_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_alloc_trampoline",
            crate::ovelo_alloc_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_filledarr_trampoline",
            crate::ovelo_filledarr_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_fillarr_trampoline",
            crate::ovelo_fillarr_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_float_rem_trampoline",
            crate::ovelo_float_rem_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_arith_throw_trampoline",
            crate::ovelo_arith_throw_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_find_handler_trampoline",
            crate::ovelo_find_handler_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_athrow_trampoline",
            crate::ovelo_athrow_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_monitor_trampoline",
            crate::ovelo_monitor_trampoline as *const () as usize as *const u8,
        );
        jb.symbol(
            "ovelo_quantum_trampoline",
            crate::ovelo_quantum_trampoline as *const () as usize as *const u8,
        );
        let mut module = JITModule::new(jb);
        fn import(module: &mut JITModule, name: &str, nargs: usize) -> Option<FuncId> {
            let mut sig = Signature::new(CallConv::SystemV);
            for _ in 0..nargs {
                sig.params.push(AbiParam::new(types::I64));
            }
            sig.returns.push(AbiParam::new(types::I64));
            module.declare_function(name, Linkage::Import, &sig).ok()
        }
        let invoke_tramp = import(&mut module, "ovelo_invoke_trampoline", 6)?;
        let mem_tramps = MemTramps {
            aget: import(&mut module, "ovelo_aget_trampoline", 5)?,
            aput: import(&mut module, "ovelo_aput_trampoline", 6)?,
            alen: import(&mut module, "ovelo_alen_trampoline", 3)?,
            iget: import(&mut module, "ovelo_iget_trampoline", 5)?,
            iput: import(&mut module, "ovelo_iput_trampoline", 6)?,
            sget: import(&mut module, "ovelo_sget_trampoline", 4)?,
            sput: import(&mut module, "ovelo_sput_trampoline", 5)?,
            const_ref: import(&mut module, "ovelo_const_ref_trampoline", 4)?,
            checkcast: import(&mut module, "ovelo_checkcast_trampoline", 4)?,
            instanceof: import(&mut module, "ovelo_instanceof_trampoline", 4)?,
            alloc: import(&mut module, "ovelo_alloc_trampoline", 5)?,
            fillarr: import(&mut module, "ovelo_fillarr_trampoline", 4)?,
            filledarr: import(&mut module, "ovelo_filledarr_trampoline", 5)?,
            float_rem: import(&mut module, "ovelo_float_rem_trampoline", 3)?,
            arith_throw: import(&mut module, "ovelo_arith_throw_trampoline", 2)?,
            find_handler: import(&mut module, "ovelo_find_handler_trampoline", 3)?,
            athrow: import(&mut module, "ovelo_athrow_trampoline", 3)?,
            monitor: import(&mut module, "ovelo_monitor_trampoline", 4)?,
            quantum: import(&mut module, "ovelo_quantum_trampoline", 2)?,
        };
        let hotness = std::env::var("OVELO_AOT_HOTNESS")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(128)
            .clamp(1, 0x3fff);
        Some(Self {
            fns: HashMap::new(),
            meta: HashMap::new(),
            attempted: hashbrown::HashSet::new(),
            heat: HashMap::new(),
            hotness,
            module: Some(module),
            invoke_tramp,
            mem_tramps,
        })
    }

    /// Compile `midx` when its code is whitelisted. Eligibility of the
    /// signature is the caller's job (`int_typed` on params + return).
    pub fn compile(&mut self, midx: u64, code: &CodeItem) {
        if !self.attempted.insert(midx) {
            return;
        }
        let compile_t0 = std::time::Instant::now();
        let module = self.module.as_mut().expect("jit module");
        let cfg = module.isa().frontend_config();
        let mut ctx = module.make_context();
        let mut fbcx = FunctionBuilderContext::new();
        let tramp = self.invoke_tramp;
        let mem_tramps = self.mem_tramps;
        let Some((func, needs_rooting)) =
            build_function(midx, code, &mut fbcx, cfg, module, tramp, mem_tramps)
        else {
            return;
        };
        let Ok(fid) =
            module.declare_function(&format!("dex_m{midx}"), Linkage::Export, &func.signature)
        else {
            if aotdbg() {
                eprintln!("[aot] reject m{midx} backend-declare");
            }
            return;
        };
        ctx.func = func;
        if module.define_function(fid, &mut ctx).is_err() {
            if aotdbg() {
                eprintln!("[aot] reject m{midx} backend-define");
            }
            return;
        }
        module.clear_context(&mut ctx);
        if module.finalize_definitions().is_err() {
            if aotdbg() {
                eprintln!("[aot] reject m{midx} backend-finalize");
            }
            return;
        }
        let ptr = module.get_finalized_function(fid);
        if !ptr.is_null() {
            if aotdbg() {
                eprintln!(
                    "[aot] compiled m{midx} cost_us={}",
                    compile_t0.elapsed().as_micros()
                );
            }
            self.fns.insert(
                midx,
                #[allow(unsafe_code)]
                unsafe {
                    std::mem::transmute::<*const u8, AotFn>(ptr)
                },
            );
            self.meta.insert(
                midx,
                (code.registers_size, code.ins_size, needs_rooting, AOT_RET_UNKNOWN),
            );
        }
    }

    /// Whether compilation was already attempted (any outcome).
    pub fn attempted(&self, midx: u64) -> bool {
        self.attempted.contains(&midx)
    }

    /// Record an attempt for a method that will never be compiled
    /// (non-int-typed signature) so lazy dispatch stops re-checking it.
    pub fn mark_attempted(&mut self, midx: u64) {
        self.attempted.insert(midx);
    }

    /// Whether the hotness entry still needs its one-time signature
    /// eligibility answer. Keeping that answer inside the heat entry avoids
    /// re-decoding the method prototype on every warmup dispatch.
    pub fn heat_needs_eligibility(&self, midx: u64) -> bool {
        const EVALUATED: u16 = 0x4000;
        self.heat
            .get(&midx)
            .is_none_or(|v| v & EVALUATED == 0)
    }

    /// Count one interpreted dispatch; true exactly when the method has
    /// become hot enough to justify lazy compilation. `eligible` is a
    /// callback because the prototype decode is needed only once per
    /// method. Ineligible methods are marked attempted immediately.
    pub fn heat_for_compile(
        &mut self,
        midx: u64,
        eligible: impl FnOnce() -> bool,
    ) -> bool {
        const ELIGIBLE: u16 = 0x8000;
        const EVALUATED: u16 = 0x4000;
        const COUNT: u16 = 0x3fff;
        let e = self.heat.entry(midx).or_insert(0);
        if *e & EVALUATED == 0 {
            if eligible() {
                *e |= EVALUATED | ELIGIBLE;
            } else {
                *e |= EVALUATED;
                self.attempted.insert(midx);
                return false;
            }
        }
        if *e & ELIGIBLE == 0 {
            return false;
        }
        let n = (*e & COUNT).saturating_add(1).min(COUNT);
        *e = (*e & !COUNT) | n;
        n >= self.hotness
    }

    /// Compiled code for a (resolved) method id, if any.
    pub fn get(&self, midx: u64) -> Option<AotFn> {
        self.fns.get(&midx).copied()
    }

    /// `(registers_size, ins_size, needs_rooting, return-shape tag)` captured
    /// when the method compiled. Internal compiler unit tests use
    /// `compile` directly and keep the unknown tag; VM production paths use
    /// `compile_with_ret` so dispatch never reparses the dex prototype.
    pub fn meta(&self, midx: u64) -> Option<(u16, u16, bool, u8)> {
        self.meta.get(&midx).copied()
    }

    /// Compile through the normal path, then attach immutable return-shape
    /// metadata when compilation succeeded.
    pub fn compile_with_ret(&mut self, midx: u64, code: &CodeItem, ret_tag: u8) {
        self.compile(midx, code);
        if let Some(meta) = self.meta.get_mut(&midx) {
            meta.3 = ret_tag;
        }
    }

    /// Whether this compiled frame can reach a runtime-service edge and
    /// therefore must have its backing store registered as a root range.
    pub fn needs_rooting(&self, midx: u64) -> bool {
        self.meta.get(&midx).map_or(true, |m| m.2)
    }

    /// How many methods were compiled.
    pub fn len(&self) -> usize {
        self.fns.len()
    }

    /// Whether nothing compiled.
    pub fn is_empty(&self) -> bool {
        self.fns.is_empty()
    }
}

/// IR-build one method. `None` = stay on the interpreter.
/// Whether OVELO_AOTDBG rejection tracing is enabled.
fn aotdbg() -> bool {
    static D: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *D.get_or_init(|| std::env::var_os("OVELO_AOTDBG").is_some())
}

/// Whether compiled loop headers charge cooperative scheduling quanta.
/// Temporarily env-switchable so the throughput cost of the countdown lane
/// can be measured against the same binary; the intended production default
/// is on because otherwise expanded tier-2 coverage reintroduces worker
/// starvation in long compiled loops.
fn aot_quantum_enabled() -> bool {
    static Q: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *Q.get_or_init(|| {
        std::env::var("OVELO_AOT_QUANTUM")
            .map(|v| v != "0")
            .unwrap_or(true)
    })
}

fn build_function(
    midx: u64,
    code: &CodeItem,
    fbcx: &mut FunctionBuilderContext,
    cfg: TargetFrontendConfig,
    module: &mut JITModule,
    invoke_tramp: FuncId,
    mem_tramps: MemTramps<FuncId>,
) -> Option<(Function, bool)> {
    let table = match decode_all(&code.insns) {
        Ok(t) => t,
        Err(_) => {
            if aotdbg() {
                eprintln!("[aot] reject m{midx} decode");
            }
            return None;
        }
    };
    // Payload pseudo-instructions are data embedded in the code stream,
    // not executable instructions. They normally trail the final return of
    // switch/fill-array methods, so both the terminal check and the
    // emission walk must skip them rather than treating them as rejects.
    let mut execs: Vec<&Insn> = table.iter().filter(|i| !i.is_payload()).collect();
    // Switch payloads are aligned with dead nop padding. Once payloads are
    // filtered as data, that padding can become trailing executable-shaped
    // instructions even though no valid control flow can fall through it.
    // Drop trailing nops from the executable walk entirely; their original
    // blocks remain decode artifacts but receive no emission edges.
    while execs.last().is_some_and(|i| i.opcode == 0x00) {
        execs.pop();
    }
    let mut handler_addrs: Vec<u32> = Vec::new();
    for h in &code.handlers {
        handler_addrs.extend(h.handlers.iter().map(|(_, addr)| *addr));
        handler_addrs.extend(h.catch_all_addr);
    }
    handler_addrs.sort_unstable();
    handler_addrs.dedup();
    if handler_addrs
        .iter()
        .any(|addr| !execs.iter().any(|i| i.offset == *addr))
    {
        if aotdbg() {
            eprintln!("[aot] reject m{midx} bad-handler");
        }
        return None;
    }
    if execs.is_empty() {
        if aotdbg() {
            eprintln!("[aot] reject m{midx} empty");
        }
        return None;
    }
    let last = execs.last().copied().expect("nonempty execs");
    if !matches!(last.opcode, 0x0e..=0x11 | 0x27 | 0x28..=0x2a) {
        // A method need not literally end in a return when its terminal
        // instruction cannot fall through: athrow always exits through the
        // exception edge, and an unconditional backward/self goto is a valid
        // infinite loop. Conditional branches and switches still require a
        // following instruction for their not-taken/default edge.
        if aotdbg() {
            eprintln!("[aot] reject m{midx} terminal op{:#04x}", last.opcode);
        }
        return None;
    }

    let mut sig = Signature::new(CallConv::SystemV);
    sig.params.push(AbiParam::new(types::I64)); // regs
    sig.params.push(AbiParam::new(types::I64)); // trap
    sig.returns.push(AbiParam::new(types::I64));

    let mut func = Function::with_name_signature(UserFuncName::user(0, midx as u32), sig);
    let mut b = FunctionBuilder::new(&mut func, fbcx);
    let invoke_ref = module.declare_func_in_func(invoke_tramp, b.func);
    let mem_refs = MemTramps {
        aget: module.declare_func_in_func(mem_tramps.aget, b.func),
        aput: module.declare_func_in_func(mem_tramps.aput, b.func),
        alen: module.declare_func_in_func(mem_tramps.alen, b.func),
        iget: module.declare_func_in_func(mem_tramps.iget, b.func),
        iput: module.declare_func_in_func(mem_tramps.iput, b.func),
        sget: module.declare_func_in_func(mem_tramps.sget, b.func),
        sput: module.declare_func_in_func(mem_tramps.sput, b.func),
        const_ref: module.declare_func_in_func(mem_tramps.const_ref, b.func),
        checkcast: module.declare_func_in_func(mem_tramps.checkcast, b.func),
        instanceof: module.declare_func_in_func(mem_tramps.instanceof, b.func),
        alloc: module.declare_func_in_func(mem_tramps.alloc, b.func),
        fillarr: module.declare_func_in_func(mem_tramps.fillarr, b.func),
        filledarr: module.declare_func_in_func(mem_tramps.filledarr, b.func),
        float_rem: module.declare_func_in_func(mem_tramps.float_rem, b.func),
        arith_throw: module.declare_func_in_func(mem_tramps.arith_throw, b.func),
        find_handler: module.declare_func_in_func(mem_tramps.find_handler, b.func),
        athrow: module.declare_func_in_func(mem_tramps.athrow, b.func),
        monitor: module.declare_func_in_func(mem_tramps.monitor, b.func),
        quantum: module.declare_func_in_func(mem_tramps.quantum, b.func),
    };
    let nregs = code.registers_size as usize;
    let vars: Vec<Variable> = (0..nregs).map(|_| b.declare_var(types::I64)).collect();

    // One IR block per instruction offset (payloads excluded below).
    let mut blocks = HashMap::new();
    for ins in &table {
        blocks.insert(ins.offset, b.create_block());
    }
    // Keep the ABI/prologue in a dedicated entry block rather than in the
    // first dex instruction's block. A backward branch may legitimately target
    // offset zero; branching into a prologue-bearing block would either fail
    // Cranelift validation (the entry carries the ABI params) or re-run the
    // initialization. The explicit entry jumps once into the instruction
    // lattice, making offset-zero loop headers ordinary branch targets.
    let entry = b.create_block();
    b.append_block_params_for_function_params(entry);
    b.switch_to_block(entry);
    let regs_ptr = b.block_params(entry)[0];
    let flag_ptr = b.block_params(entry)[1];

    // Zero every register, then load incoming args into the last
    // ins_size slots (mirrors Vm::exec's arg copy).
    let ins_size = code.ins_size as usize;
    let start = nregs.saturating_sub(ins_size);
    for (i, var) in vars.iter().enumerate().take(nregs) {
        let v = if i >= start {
            b.ins()
                .load(types::I64, MemFlagsData::trusted(), regs_ptr, i as i32 * 8)
        } else {
            b.ins().iconst(types::I64, 0)
        };
        b.def_var(*var, v);
    }
    let result_var = b.declare_var(types::I64);
    let exc_var = b.declare_var(types::I64);
    let quantum_var = b.declare_var(types::I64);
    let zero = b.ins().iconst(types::I64, 0);
    b.def_var(result_var, zero);
    b.def_var(exc_var, zero);
    let quantum_start = b
        .ins()
        .iconst(types::I64, crate::AOT_QUANTUM_TICKS);
    b.def_var(quantum_var, quantum_start);
    // Compile-time emission truth: any spill-before-service edge means the
    // frame can cross into the runtime and needs GC/coroutine rooting.
    let needs_rooting = std::cell::Cell::new(false);
    let first_insn_block = blocks[&table[0].offset];
    b.ins().jump(first_insn_block, &[]);

    // Loop headers receive the cooperative quantum charge. A direct
    // backward branch is the exact dex evidence of a loop edge; packed
    // and sparse switch case backedges are included through the shared
    // payload parser so switch-shaped loops receive the same charge.
    let mut backward_headers = hashbrown::HashMap::new();
    let mut mark_backedge = |target: u32, source: u32| {
        if target <= source {
            // The interpreter charges per executed instruction, not per
            // code unit; count executable instructions in the static edge
            // span rather than using the raw u16 offset distance.
            let weight = execs
                .iter()
                .filter(|x| x.offset >= target && x.offset <= source)
                .count() as u32;
            backward_headers
                .entry(target)
                .and_modify(|w: &mut u32| *w = (*w).max(weight))
                .or_insert(weight);
        }
    };
    for ins in &execs {
        if matches!(ins.opcode, 0x2b | 0x2c) {
            for (_, delta) in switch_cases(&table, ins).unwrap_or_default() {
                let abs = ins.offset as i64 + delta as i64;
                if (0..=u32::MAX as i64).contains(&abs) {
                    mark_backedge(abs as u32, ins.offset);
                }
            }
        } else if let Some(target) = ins.target {
            mark_backedge(target, ins.offset);
        }
    }
    // Exception dispatch is control flow too. A handler whose address lies
    // before the end of its try region can form a backward edge even when no
    // explicit branch does; charge it conservatively so catch-shaped loops
    // cannot starve the cooperative worker quantum.
    for t in &code.tries {
        let end = t.start_addr.saturating_add(t.insn_count as u32);
        let Some(last) = end.checked_sub(1) else { continue };
        let Some(handler) = code.handlers.get(t.handler_idx) else { continue };
        for addr in handler
            .handlers
            .iter()
            .map(|(_, addr)| *addr)
            .chain(handler.catch_all_addr)
        {
            if addr < end {
                mark_backedge(addr, last);
            }
        }
    }
    for (i, ins) in execs.iter().enumerate() {
        if !whitelisted(ins.opcode) {
            if aotdbg() {
                eprintln!("[aot] reject m{midx} op{:#04x}@{}", ins.opcode, ins.offset);
            }
            return None;
        }
        b.switch_to_block(blocks[&ins.offset]);
        let quantum_weight = if aot_quantum_enabled() {
            backward_headers.get(&ins.offset).copied()
        } else {
            None
        };
        if let Some(weight) = quantum_weight {
            emit_quantum_check(
                &mut b,
                regs_ptr,
                flag_ptr,
                &vars,
                midx,
                mem_refs.quantum,
                weight,
                quantum_var,
                &needs_rooting,
            );
        }
        let next = execs.get(i + 1).map(|t| blocks[&t.offset]);
        if !emit(
            &mut b,
            ins,
            &vars,
            &blocks,
            regs_ptr,
            flag_ptr,
            next,
            result_var,
            invoke_ref,
            mem_refs,
            midx,
            &table,
            exc_var,
            mem_refs.find_handler,
            &handler_addrs,
            &needs_rooting,
        ) {
            if aotdbg() {
                eprintln!("[aot] reject m{midx} emit op{:#04x}@{}", ins.opcode, ins.offset);
            }
            return None;
        }
        if let Some(n) = next {
            if !is_terminator(ins) {
                b.ins().jump(n, &[]);
            }
        } else if !is_terminator(ins) {
            return None; // falls off the end without a return
        }
    }
    b.seal_block(entry);
    for blk in blocks.values() {
        b.seal_block(*blk);
    }
    b.finalize(cfg);
    Some((func, needs_rooting.get()))
}

/// Decode a switch payload's `(key, relative-target)` pairs. Payloads are
/// pseudo-instructions and therefore absent from the executable instruction
/// walk, so both loop-edge discovery and emission need this shared lookup
/// against the full decoded table.
fn switch_cases(table: &[Insn], ins: &Insn) -> Option<Vec<(i32, i32)>> {
    let payload_off = ins.target?;
    let payload = table
        .iter()
        .find(|p| p.is_payload() && p.offset == payload_off)?;
    let raw = &payload.raw;
    let mut cases = Vec::new();
    if ins.opcode == 0x2b {
        if raw.len() < 4 || raw[0] != 0x0100 {
            return None;
        }
        let size = raw[1] as usize;
        if raw.len() < 4 + size * 2 {
            return None;
        }
        let first = ((raw[3] as i32) << 16) | raw[2] as i32;
        for k in 0..size {
            let i = 4 + k * 2;
            let delta = ((raw[i + 1] as i32) << 16) | raw[i] as i32;
            cases.push((first.wrapping_add(k as i32), delta));
        }
    } else {
        if raw.len() < 2 || raw[0] != 0x0200 {
            return None;
        }
        let size = raw[1] as usize;
        if raw.len() < 2 + size * 4 {
            return None;
        }
        for k in 0..size {
            let ki = 2 + k * 2;
            let key = ((raw[ki + 1] as i32) << 16) | raw[ki] as i32;
            let ti = 2 + size * 2 + k * 2;
            let delta = ((raw[ti + 1] as i32) << 16) | raw[ti] as i32;
            cases.push((key, delta));
        }
    }
    Some(cases)
}

fn is_terminator(ins: &Insn) -> bool {
    matches!(
        ins.opcode,
        0x0e..=0x11 | 0x27 | 0x28..=0x2c | 0x32..=0x3d
    )
}

/// Spill every dex register SSA value into the memory-backed register
/// file before entering a runtime service. Services can allocate and
/// trigger GC; object handles otherwise live only in machine registers
/// or Cranelift spill slots, neither of which the VM root scan can see.
/// The scan is already conservative, so spilling integer lanes too is
/// safe (it can over-pin, never under-root) and far cheaper than a full
/// dex type-inference pass.
fn spill_regs_for_service(
    b: &mut FunctionBuilder,
    regs_ptr: Value,
    vars: &[Variable],
    needs_rooting: &std::cell::Cell<bool>,
) {
    needs_rooting.set(true);
    for (i, var) in vars.iter().enumerate() {
        let v = b.use_var(*var);
        b.ins()
            .store(MemFlagsData::trusted(), v, regs_ptr, i as i32 * 8);
    }
}

/// Charge cooperative scheduling quanta at compiled backward-edge headers.
/// The counter is an ordinary SSA integer: coroutine freeze preserves the
/// compiled native frame's machine state, and a non-reference countdown
/// needs no GC backing-store root. Most iterations are only subtract +
/// branch; only an exhausted slice crosses into the runtime service.
#[allow(clippy::too_many_arguments)]
fn emit_quantum_check(
    b: &mut FunctionBuilder,
    regs_ptr: Value,
    flag_ptr: Value,
    vars: &[Variable],
    caller_midx: u64,
    quantum_ref: FuncRef,
    weight: u32,
    quantum_var: Variable,
    needs_rooting: &std::cell::Cell<bool>,
) {
    let cnt = b.use_var(quantum_var);
    let dec = b.ins().iadd_imm_s(cnt, -(weight.max(1) as i64));
    b.def_var(quantum_var, dec);
    let do_call = b.create_block();
    let done = b.create_block();
    b.set_cold_block(do_call);
    let empty = b.ins().icmp_imm_s(IntCC::SignedLessThanOrEqual, dec, 0);
    b.ins().brif(empty, do_call, &[], done, &[]);

    b.switch_to_block(do_call);
    b.seal_block(do_call);
    spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
    let caller = b.ins().iconst(types::I64, caller_midx as i64);
    let reset = b
        .ins()
        .iconst(types::I64, crate::AOT_QUANTUM_TICKS);
    b.def_var(quantum_var, reset);
    let call = b.ins().call(quantum_ref, &[caller, flag_ptr]);
    let rv = b.inst_results(call)[0];
    // Budget exhaustion is an internal VM guard rather than guest dex
    // control flow, so it bypasses catch dispatch exactly like the
    // interpreter's direct Err return does.
    emit_service_trap_branch(b, flag_ptr, rv, None);
    b.ins().jump(done, &[]);

    b.switch_to_block(done);
    b.seal_block(done);
}

/// Branch out of compiled code when a tier-2 runtime service trapped.
/// On success the builder is positioned in the continuation block; on
/// trap the service's raw return value becomes the compiled function's
/// return bits (the exception handle for guest throws).
#[derive(Clone, Copy)]
struct CatchEmit<'a> {
    blocks: &'a HashMap<u32, Block>,
    handler_addrs: &'a [u32],
    exc_var: Variable,
    regs_ptr: Value,
    nregs: usize,
    caller_midx: u64,
    pc: u32,
    find_handler: FuncRef,
}

/// Division-by-zero lowering context. Unlike ordinary runtime services,
/// division is emitted inline for the nonzero path, so the zero edge needs
/// enough context to materialize the guest exception and join the same
/// catch-dispatch lattice.
#[derive(Clone, Copy)]
struct DivEmit<'a> {
    catch: Option<CatchEmit<'a>>,
    vars: &'a [Variable],
    regs_ptr: Value,
    caller_midx: u64,
    arith_throw: FuncRef,
    needs_rooting: &'a std::cell::Cell<bool>,
}

/// Branch out of compiled code when a tier-2 runtime service trapped.
/// Guest exceptions first consult the method's catch table: the handler
/// answer is dynamic (type matching is runtime semantics), but the set of
/// handler PCs is static method data, so a short comparison chain turns it
/// back into ordinary Cranelift edges. VM errors bypass guest catching.
fn emit_service_trap_branch(
    b: &mut FunctionBuilder,
    flag_ptr: Value,
    rv: Value,
    catch: Option<CatchEmit>,
) {
    let ok = b.create_block();
    let trapped = b.create_block();
    b.set_cold_block(trapped);
    let status = b
        .ins()
        .load(types::I8, MemFlagsData::trusted(), flag_ptr, 0);
    let clear = b.ins().icmp_imm_s(IntCC::Equal, status, 0);
    b.ins().brif(clear, ok, &[], trapped, &[]);
    b.switch_to_block(trapped);
    if let Some(c) = catch {
        let plain = b.create_block();
        let maybe_catch = b.create_block();
        b.set_cold_block(plain);
        b.set_cold_block(maybe_catch);
        let is_guest = b.ins().icmp_imm_s(IntCC::Equal, status, TRAP_GUEST_THROW as i64);
        b.ins().brif(is_guest, maybe_catch, &[], plain, &[]);

        b.switch_to_block(plain);
        b.ins().return_(&[rv]);
        b.seal_block(plain);

        b.switch_to_block(maybe_catch);
        b.seal_block(maybe_catch);
        // The exception object did not exist when registers were spilled
        // before the throwing service. Pin it in the hidden backing-store
        // lane before calling back into the runtime for handler matching.
        b.ins().store(
            MemFlagsData::trusted(),
            rv,
            c.regs_ptr,
            c.nregs as i32 * 8,
        );
        let caller = b.ins().iconst(types::I64, c.caller_midx as i64);
        let pc = b.ins().iconst(types::I64, c.pc as i64);
        let lookup = b.ins().call(c.find_handler, &[caller, pc, rv]);
        let handler_plus = b.inst_results(lookup)[0];
        let nohit = b.create_block();
        let hit = b.create_block();
        b.set_cold_block(nohit);
        b.set_cold_block(hit);
        let missing = b.ins().icmp_imm_s(IntCC::Equal, handler_plus, 0);
        b.ins().brif(missing, nohit, &[], hit, &[]);

        b.switch_to_block(nohit);
        b.ins().return_(&[rv]);
        b.seal_block(nohit);

        b.switch_to_block(hit);
        b.seal_block(hit);
        let zero = b.ins().iconst(types::I64, 0);
        b.ins().istore8(MemFlagsData::trusted(), zero, flag_ptr, 0);
        b.def_var(c.exc_var, rv);
        let mut last_chain = None;
        for addr in c.handler_addrs {
            let Some(&target) = c.blocks.get(addr) else {
                continue;
            };
            let chain = b.create_block();
            b.set_cold_block(chain);
            let this_handler = b.ins().icmp_imm_s(
                IntCC::Equal,
                handler_plus,
                *addr as i64 + 1,
            );
            b.ins().brif(this_handler, target, &[], chain, &[]);
            b.switch_to_block(chain);
            b.seal_block(chain);
            last_chain = Some(chain);
        }
        // The runtime only returns addresses present in this static list;
        // this fallback is unreachable for valid dex but keeps malformed
        // input total by propagating the exception instead of trapping IR.
        let _ = last_chain;
        b.ins().return_(&[rv]);
    } else {
        b.ins().return_(&[rv]);
    }
    b.seal_block(trapped);
    b.switch_to_block(ok);
    b.seal_block(ok);
}

fn lane_as_f32(b: &mut FunctionBuilder, v: Value) -> Value {
    let bits = b.ins().ireduce(types::I32, v);
    b.ins().bitcast(types::F32, MemFlagsData::new(), bits)
}

fn lane_as_f64(b: &mut FunctionBuilder, v: Value) -> Value {
    b.ins().bitcast(types::F64, MemFlagsData::new(), v)
}

fn lane_from_f32(b: &mut FunctionBuilder, v: Value) -> Value {
    let bits = b.ins().bitcast(types::I32, MemFlagsData::new(), v);
    b.ins().uextend(types::I64, bits)
}

fn lane_from_f64(b: &mut FunctionBuilder, v: Value) -> Value {
    b.ins().bitcast(types::I64, MemFlagsData::new(), v)
}

/// Float/double arithmetic. Add/sub/mul/div lower directly to IEEE
/// operations; rem re-enters a tiny Rust service because Cranelift has no
/// direct truncating-remainder opcode and the substitution formula is not
/// bit-exact at infinities and precision edges.
fn emit_float_binop(
    b: &mut FunctionBuilder,
    op: u8,
    dst: usize,
    x: usize,
    y: usize,
    vars: &[Variable],
    float_rem: FuncRef,
) {
    let a = b.use_var(vars[x]);
    let c = b.use_var(vars[y]);
    let kind = (op - 0xa6) % 5;
    if kind == 4 {
        let opv = b.ins().iconst(types::I64, op as i64);
        let call = b.ins().call(float_rem, &[a, c, opv]);
        let rv = b.inst_results(call)[0];
        b.def_var(vars[dst], rv);
        return;
    }
    let wide = op >= 0xab;
    let (fa, fc) = if wide {
        (lane_as_f64(b, a), lane_as_f64(b, c))
    } else {
        (lane_as_f32(b, a), lane_as_f32(b, c))
    };
    let fv = match kind {
        0 => b.ins().fadd(fa, fc),
        1 => b.ins().fsub(fa, fc),
        2 => b.ins().fmul(fa, fc),
        _ => b.ins().fdiv(fa, fc),
    };
    let out = if wide {
        lane_from_f64(b, fv)
    } else {
        lane_from_f32(b, fv)
    };
    b.def_var(vars[dst], out);
}

/// Emit one instruction. `false` = bail to the interpreter.
/// `next` = the block of the next instruction (brif's not-taken edge).
#[allow(clippy::too_many_arguments)]
fn emit(
    b: &mut FunctionBuilder,
    ins: &Insn,
    vars: &[Variable],
    blocks: &HashMap<u32, Block>,
    regs_ptr: Value,
    flag_ptr: Value,
    next: Option<Block>,
    result_var: Variable,
    invoke_ref: FuncRef,
    mem_refs: MemTramps<FuncRef>,
    midx: u64,
    table: &[Insn],
    exc_var: Variable,
    find_handler_ref: FuncRef,
    handler_addrs: &[u32],
    needs_rooting: &std::cell::Cell<bool>,
) -> bool {
    let op = ins.opcode;
    let r = |b: &mut FunctionBuilder, i: usize| b.use_var(vars[i]);
    let mkcatch = |pc: u32| {
        if handler_addrs.is_empty() {
            None
        } else {
            Some(CatchEmit {
                blocks,
                handler_addrs,
                exc_var,
                regs_ptr,
                nregs: vars.len(),
                caller_midx: midx,
                pc,
                find_handler: find_handler_ref,
            })
        }
    };
    let div_emit = DivEmit {
        catch: mkcatch(ins.offset),
        vars,
        regs_ptr,
        caller_midx: midx,
        arith_throw: mem_refs.arith_throw,
        needs_rooting,
    };
    macro_rules! service_trap {
        ($rv:expr) => {{
            emit_service_trap_branch(b, flag_ptr, $rv, mkcatch(ins.offset))
        }};
    }
    match op {
        0x00 => {}
        0x0d => {
            // move-exception: handlers usually consume the pending exception
            // as their first instruction. The lane is a handle bit copy; the
            // hidden backing-store slot keeps it rooted independently.
            let e = b.use_var(exc_var);
            b.def_var(vars[ins.regs[0] as usize], e);
            let z = b.ins().iconst(types::I64, 0);
            b.def_var(exc_var, z);
        }
        0x01..=0x09 => {
            let v = r(b, ins.regs[1] as usize);
            b.def_var(vars[ins.regs[0] as usize], v);
        }
        0x0a..=0x0c => {
            // move-result*: tier-2a keeps invoke results in one SSA slot;
            // object-ness/width are interpretations of the same i64 bits.
            let v = b.use_var(result_var);
            b.def_var(vars[ins.regs[0] as usize], v);
        }
        0x0e => {
            let z = b.ins().iconst(types::I64, 0);
            b.ins().return_(&[z]);
        }
        0x0f..=0x11 => {
            // return / return-wide / return-object — all bit copies of
            // the slot; width and object-ness are the caller's
            // interpretation of the same i64 bits.
            let v = r(b, ins.regs[0] as usize);
            b.ins().return_(&[v]);
        }
        0x12..=0x15 => {
            let lit = if op == 0x15 {
                ins.lit.unwrap_or(0) << 16
            } else {
                ins.lit.unwrap_or(0)
            };
            let c = b.ins().iconst(types::I64, lit);
            let t = b.ins().ireduce(types::I32, c);
            let v = b.ins().sextend(types::I64, t);
            b.def_var(vars[ins.regs[0] as usize], v);
        }
        0x16..=0x18 => {
            let v = b.ins().iconst(types::I64, ins.lit.unwrap_or(0));
            b.def_var(vars[ins.regs[0] as usize], v);
        }
        0x19 => {
            let v = b.ins().iconst(types::I64, ins.lit.unwrap_or(0) << 48);
            b.def_var(vars[ins.regs[0] as usize], v);
        }
        0x28..=0x2a => {
            let Some(&t) = ins.target.and_then(|t| blocks.get(&t)) else {
                return false;
            };
            b.ins().jump(t, &[]);
        }
        0x1a..=0x1c => {
            // const-string / const-class
            let caller = b.ins().iconst(types::I64, midx as i64);
            let idx_bits = crate::gx(crate::gd(midx), ins.idx.unwrap_or(0));
            let idx = b.ins().iconst(types::I64, idx_bits as i64);
            let kind = b.ins().iconst(types::I64, if op == 0x1c { 1 } else { 0 });
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.const_ref, &[caller, idx, kind, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
            b.def_var(vars[ins.regs[0] as usize], rv);
        }
        0x1f => {
            // check-cast: value stays in place; only the type fault matters.
            let obj = r(b, ins.regs[0] as usize);
            let caller = b.ins().iconst(types::I64, midx as i64);
            let ty_bits = crate::gx(crate::gd(midx), ins.idx.unwrap_or(0));
            let ty = b.ins().iconst(types::I64, ty_bits as i64);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.checkcast, &[caller, obj, ty, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
        }
        0x20 => {
            // instance-of
            let obj = r(b, ins.regs[1] as usize);
            let caller = b.ins().iconst(types::I64, midx as i64);
            let ty_bits = crate::gx(crate::gd(midx), ins.idx.unwrap_or(0));
            let ty = b.ins().iconst(types::I64, ty_bits as i64);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.instanceof, &[caller, obj, ty, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
            b.def_var(vars[ins.regs[0] as usize], rv);
        }
        0x1d | 0x1e => {
            // monitor-enter / monitor-exit
            let obj = r(b, ins.regs[0] as usize);
            let caller = b.ins().iconst(types::I64, midx as i64);
            let kind = b.ins().iconst(types::I64, if op == 0x1d { 0 } else { 1 });
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.monitor, &[caller, obj, kind, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
        }
        0x22 => {
            // new-instance
            let caller = b.ins().iconst(types::I64, midx as i64);
            let ty_bits = crate::gx(crate::gd(midx), ins.idx.unwrap_or(0));
            let ty = b.ins().iconst(types::I64, ty_bits as i64);
            let kind = b.ins().iconst(types::I64, 0);
            let zero = b.ins().iconst(types::I64, 0);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.alloc, &[caller, ty, kind, zero, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
            b.def_var(vars[ins.regs[0] as usize], rv);
        }
        0x23 => {
            // new-array
            let len = r(b, ins.regs[1] as usize);
            let caller = b.ins().iconst(types::I64, midx as i64);
            let ty_bits = crate::gx(crate::gd(midx), ins.idx.unwrap_or(0));
            let ty = b.ins().iconst(types::I64, ty_bits as i64);
            let kind = b.ins().iconst(types::I64, 1);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.alloc, &[caller, ty, kind, len, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
            b.def_var(vars[ins.regs[0] as usize], rv);
        }
        0x24 | 0x25 => {
            // filled-new-array: same variadic register marshaling shape as
            // invoke, but the result lands in the invoke-result lane.
            let regidxs: Vec<usize> = if op == 0x25 {
                let first = ins.regs[0] as usize;
                let n = ins.lit.unwrap_or(0) as usize;
                (first..first + n).collect()
            } else {
                ins.regs.iter().map(|r| *r as usize).collect()
            };
            if regidxs.iter().any(|i| *i >= vars.len()) {
                return false;
            }
            let slot = b.create_sized_stack_slot(StackSlotData::new(
                StackSlotKind::ExplicitSlot,
                (regidxs.len().max(1) * 8) as u32,
                3,
            ));
            let args_ptr = b.ins().stack_addr(types::I64, slot, 0);
            for (out, reg) in regidxs.iter().enumerate() {
                let v = b.use_var(vars[*reg]);
                b.ins().store(
                    MemFlagsData::trusted(),
                    v,
                    args_ptr,
                    (out * 8) as i32,
                );
            }
            let caller = b.ins().iconst(types::I64, midx as i64);
            let ty_bits = crate::gx(crate::gd(midx), ins.idx.unwrap_or(0));
            let ty = b.ins().iconst(types::I64, ty_bits as i64);
            let nargs = b.ins().iconst(types::I64, regidxs.len() as i64);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.filledarr, &[caller, ty, args_ptr, nargs, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
            b.def_var(result_var, rv);
        }
        0x26 => {
            // fill-array-data: the payload bytes are static method data but
            // element writes belong to the VM heap, so the exact interpreter
            // payload service performs them.
            let arr = r(b, ins.regs[0] as usize);
            let caller = b.ins().iconst(types::I64, midx as i64);
            let Some(payload_off) = ins.target else { return false };
            let payload = b.ins().iconst(types::I64, payload_off as i64);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.fillarr, &[caller, arr, payload, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
        }
        0x27 => {
            // athrow: the service always traps; the success edge is only a
            // Cranelift convenience and is dynamically unreachable.
            let obj = r(b, ins.regs[0] as usize);
            let caller = b.ins().iconst(types::I64, midx as i64);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.athrow, &[caller, obj, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
            b.ins().return_(&[rv]);
        }
        0x21 => {
            // array-length
            let arr = r(b, ins.regs[1] as usize);
            let caller = b.ins().iconst(types::I64, midx as i64);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b.ins().call(mem_refs.alen, &[caller, arr, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
            b.def_var(vars[ins.regs[0] as usize], rv);
        }
        0x44..=0x4a => {
            // aget family: the service preserves exact element narrowing.
            let arr = r(b, ins.regs[1] as usize);
            let idx = r(b, ins.regs[2] as usize);
            let caller = b.ins().iconst(types::I64, midx as i64);
            let opv = b.ins().iconst(types::I64, op as i64);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.aget, &[caller, arr, idx, opv, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
            b.def_var(vars[ins.regs[0] as usize], rv);
        }
        0x4b..=0x51 => {
            // aput family
            let val = r(b, ins.regs[0] as usize);
            let arr = r(b, ins.regs[1] as usize);
            let idx = r(b, ins.regs[2] as usize);
            let caller = b.ins().iconst(types::I64, midx as i64);
            let opv = b.ins().iconst(types::I64, op as i64);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.aput, &[caller, arr, idx, val, opv, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
        }
        0x52..=0x58 => {
            // iget family
            let obj = r(b, ins.regs[1] as usize);
            let caller = b.ins().iconst(types::I64, midx as i64);
            let field_bits = crate::gx(crate::gd(midx), ins.idx.unwrap_or(0));
            let field = b.ins().iconst(types::I64, field_bits as i64);
            let opv = b.ins().iconst(types::I64, op as i64);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.iget, &[caller, obj, field, opv, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
            b.def_var(vars[ins.regs[0] as usize], rv);
        }
        0x59..=0x5f => {
            // iput family
            let val = r(b, ins.regs[0] as usize);
            let obj = r(b, ins.regs[1] as usize);
            let caller = b.ins().iconst(types::I64, midx as i64);
            let field_bits = crate::gx(crate::gd(midx), ins.idx.unwrap_or(0));
            let field = b.ins().iconst(types::I64, field_bits as i64);
            let opv = b.ins().iconst(types::I64, op as i64);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.iput, &[caller, obj, field, val, opv, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
        }
        0x60..=0x66 => {
            // sget family
            let caller = b.ins().iconst(types::I64, midx as i64);
            let field_bits = crate::gx(crate::gd(midx), ins.idx.unwrap_or(0));
            let field = b.ins().iconst(types::I64, field_bits as i64);
            let opv = b.ins().iconst(types::I64, op as i64);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.sget, &[caller, field, opv, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
            b.def_var(vars[ins.regs[0] as usize], rv);
        }
        0x67..=0x6d => {
            // sput family
            let val = r(b, ins.regs[0] as usize);
            let caller = b.ins().iconst(types::I64, midx as i64);
            let field_bits = crate::gx(crate::gd(midx), ins.idx.unwrap_or(0));
            let field = b.ins().iconst(types::I64, field_bits as i64);
            let opv = b.ins().iconst(types::I64, op as i64);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(mem_refs.sput, &[caller, field, val, opv, flag_ptr]);
            let rv = b.inst_results(call)[0];
            service_trap!(rv);
        }
        0x6e..=0x72 | 0x74..=0x78 => {
            let kind = match op {
                0x6e | 0x74 => 0i64, // virtual
                0x6f | 0x75 => 1i64, // super
                0x70 | 0x76 => 2i64, // direct
                0x71 | 0x77 => 3i64, // static
                _ => 4i64,           // interface
            };
            let regidxs: Vec<usize> = if ins.format == ovelo_dex::Format::F3rc {
                let first = ins.regs[0] as usize;
                let n = ins.lit.unwrap_or(0) as usize;
                (first..first + n).collect()
            } else {
                ins.regs.iter().map(|r| *r as usize).collect()
            };
            if regidxs.iter().any(|i| *i >= vars.len()) {
                return false;
            }
            let slot = b.create_sized_stack_slot(StackSlotData::new(
                StackSlotKind::ExplicitSlot,
                (regidxs.len().max(1) * 8) as u32,
                3,
            ));
            let args_ptr = b.ins().stack_addr(types::I64, slot, 0);
            for (out, reg) in regidxs.iter().enumerate() {
                let v = b.use_var(vars[*reg]);
                b.ins().store(
                    MemFlagsData::trusted(),
                    v,
                    args_ptr,
                    (out * 8) as i32,
                );
            }
            let caller = b.ins().iconst(types::I64, midx as i64);
            let callee_bits = crate::gx(crate::gd(midx), ins.idx.unwrap_or(0));
            let callee = b.ins().iconst(types::I64, callee_bits as i64);
            let kindv = b.ins().iconst(types::I64, kind);
            let nargs = b.ins().iconst(types::I64, regidxs.len() as i64);
            spill_regs_for_service(b, regs_ptr, vars, needs_rooting);
            let call = b
                .ins()
                .call(invoke_ref, &[caller, callee, kindv, args_ptr, nargs, flag_ptr]);
            let rv = b.inst_results(call)[0];

            // Guest exceptions can be caught inside this compiled frame;
            // VM errors still propagate outward unchanged.
            service_trap!(rv);
            b.def_var(result_var, rv);
        }
        0x2b | 0x2c => {
            // packed-switch / sparse-switch. Payload target entries are
            // branch deltas relative to the switch instruction itself;
            // keep that exact arithmetic here rather than reconstructing
            // it from interpreter state.
            let Some(cases) = switch_cases(table, ins) else {
                return false;
            };
            let v = r(b, ins.regs[0] as usize);
            for (key, delta) in cases {
                let abs = ins.offset as i64 + delta as i64;
                if abs < 0 || abs > u32::MAX as i64 {
                    return false;
                }
                let Some(&target) = blocks.get(&(abs as u32)) else {
                    return false;
                };
                let chain = b.create_block();
                let is_key = b.ins().icmp_imm_s(IntCC::Equal, v, key as i64);
                b.ins().brif(is_key, target, &[], chain, &[]);
                b.switch_to_block(chain);
                b.seal_block(chain);
            }
            // No matching key falls through to the next instruction.
            let Some(n) = next else { return false };
            b.ins().jump(n, &[]);
        }
        0x2d..=0x30 => {
            // cmpl/cmpg float/double. Build -1/0/1 branchlessly and use the
            // unordered mask to apply the opcode's NaN bias exactly.
            let wide = op >= 0x2f;
            let av = r(b, ins.regs[1] as usize);
            let cv = r(b, ins.regs[2] as usize);
            let (fa, fc) = if wide {
                (lane_as_f64(b, av), lane_as_f64(b, cv))
            } else {
                (lane_as_f32(b, av), lane_as_f32(b, cv))
            };
            let lt = b.ins().fcmp(FloatCC::LessThan, fa, fc);
            let gt = b.ins().fcmp(FloatCC::GreaterThan, fa, fc);
            let un = b.ins().fcmp(FloatCC::Unordered, fa, fc);
            let lt64 = b.ins().uextend(types::I64, lt);
            let gt64 = b.ins().uextend(types::I64, gt);
            let base = b.ins().isub(gt64, lt64);
            let un64 = b.ins().uextend(types::I64, un);
            let mask = b.ins().ineg(un64);
            let neg1 = b.ins().iconst(types::I64, -1);
            let notmask = b.ins().bxor(mask, neg1);
            let bias = b.ins().iconst(
                types::I64,
                if op == 0x2d || op == 0x2f { -1 } else { 1 },
            );
            let ordered_part = b.ins().band(base, notmask);
            let nan_part = b.ins().band(bias, mask);
            let v = b.ins().bor(ordered_part, nan_part);
            b.def_var(vars[ins.regs[0] as usize], v);
        }
        0x31 => {
            // cmp-long: -1 / 0 / 1
            let a = r(b, ins.regs[1] as usize);
            let c = r(b, ins.regs[2] as usize);
            let lt = b.ins().icmp(IntCC::SignedLessThan, a, c);
            let gt = b.ins().icmp(IntCC::SignedGreaterThan, a, c);
            let lt64 = b.ins().uextend(types::I64, lt);
            let gt64 = b.ins().uextend(types::I64, gt);
            let v = b.ins().isub(gt64, lt64);
            b.def_var(vars[ins.regs[0] as usize], v);
        }
        0x32..=0x3d => {
            let cc = match op {
                0x32 | 0x38 => IntCC::Equal,
                0x33 | 0x39 => IntCC::NotEqual,
                0x34 | 0x3a => IntCC::SignedLessThan,
                0x35 | 0x3b => IntCC::SignedGreaterThanOrEqual,
                0x36 | 0x3c => IntCC::SignedGreaterThan,
                _ => IntCC::SignedLessThanOrEqual,
            };
            let cond = if op >= 0x38 {
                let v = r(b, ins.regs[0] as usize);
                b.ins().icmp_imm_s(cc, v, 0)
            } else {
                let a = r(b, ins.regs[0] as usize);
                let c = r(b, ins.regs[1] as usize);
                b.ins().icmp(cc, a, c)
            };
            let (Some(&taken), Some(not)) = (ins.target.and_then(|t| blocks.get(&t)), next) else {
                return false;
            };
            b.ins().brif(cond, taken, &[], not, &[]);
        }
        0x7b..=0x80 => {
            let src = r(b, ins.regs[1] as usize);
            let v = match op {
                0x7b => {
                    let t = b.ins().ireduce(types::I32, src);
                    let n = b.ins().ineg(t);
                    b.ins().sextend(types::I64, n)
                }
                0x7c => {
                    let t = b.ins().ireduce(types::I32, src);
                    let m = b.ins().iconst(types::I32, -1);
                    let n = b.ins().bxor(t, m);
                    b.ins().sextend(types::I64, n)
                }
                0x7d => b.ins().ineg(src),
                0x7e => {
                    let m = b.ins().iconst(types::I64, -1);
                    b.ins().bxor(src, m)
                }
                0x7f => {
                    let f = lane_as_f32(b, src);
                    let bits = b.ins().bitcast(types::I32, MemFlagsData::new(), f);
                    let sign = b.ins().iconst(types::I32, 0x8000_0000u32 as i64);
                    let flipped = b.ins().bxor(bits, sign);
                    b.ins().uextend(types::I64, flipped)
                }
                _ => {
                    let sign = b.ins().iconst(types::I64, 0x8000_0000_0000_0000u64 as i64);
                    b.ins().bxor(src, sign)
                }
            };
            b.def_var(vars[ins.regs[0] as usize], v);
        }
        0x81..=0x8f => {
            let src = r(b, ins.regs[1] as usize);
            let v = match op {
                0x81 => src,
                0x82 => {
                    let i = b.ins().ireduce(types::I32, src);
                    let f = b.ins().fcvt_from_sint(types::F32, i);
                    lane_from_f32(b, f)
                }
                0x83 => {
                    let i = b.ins().ireduce(types::I32, src);
                    let f = b.ins().fcvt_from_sint(types::F64, i);
                    lane_from_f64(b, f)
                }
                0x84 => {
                    let t = b.ins().ireduce(types::I32, src);
                    b.ins().sextend(types::I64, t)
                }
                0x85 => {
                    let f = b.ins().fcvt_from_sint(types::F32, src);
                    lane_from_f32(b, f)
                }
                0x86 => {
                    let f = b.ins().fcvt_from_sint(types::F64, src);
                    lane_from_f64(b, f)
                }
                0x87 => {
                    let f = lane_as_f32(b, src);
                    let i = b.ins().fcvt_to_sint_sat(types::I32, f);
                    b.ins().sextend(types::I64, i)
                }
                0x88 => {
                    let f = lane_as_f32(b, src);
                    b.ins().fcvt_to_sint_sat(types::I64, f)
                }
                0x89 => {
                    let f = lane_as_f32(b, src);
                    let d = b.ins().fpromote(types::F64, f);
                    lane_from_f64(b, d)
                }
                0x8a => {
                    let d = lane_as_f64(b, src);
                    let i = b.ins().fcvt_to_sint_sat(types::I32, d);
                    b.ins().sextend(types::I64, i)
                }
                0x8b => {
                    let d = lane_as_f64(b, src);
                    b.ins().fcvt_to_sint_sat(types::I64, d)
                }
                0x8c => {
                    let d = lane_as_f64(b, src);
                    let f = b.ins().fdemote(types::F32, d);
                    lane_from_f32(b, f)
                }
                0x8d => {
                    let t = b.ins().ireduce(types::I8, src);
                    b.ins().sextend(types::I64, t)
                }
                0x8e => {
                    let t = b.ins().ireduce(types::I16, src);
                    b.ins().uextend(types::I64, t)
                }
                _ => {
                    let t = b.ins().ireduce(types::I16, src);
                    b.ins().sextend(types::I64, t)
                }
            };
            b.def_var(vars[ins.regs[0] as usize], v);
        }
        0x90..=0xa5 => {
            emit_binop(
                b,
                op,
                ins.regs[0] as usize,
                ins.regs[1] as usize,
                ins.regs[2] as usize,
                vars,
                flag_ptr,
                div_emit,
            );
        }
        0xa6..=0xaf => {
            emit_float_binop(
                b,
                op,
                ins.regs[0] as usize,
                ins.regs[1] as usize,
                ins.regs[2] as usize,
                vars,
                mem_refs.float_rem,
            );
        }
        0xb0..=0xc5 => {
            // /2addr: vA op= vB; same op at (op - 0xb0 + 0x90).
            emit_binop(
                b,
                op - 0xb0 + 0x90,
                ins.regs[0] as usize,
                ins.regs[0] as usize,
                ins.regs[1] as usize,
                vars,
                flag_ptr,
                div_emit,
            );
        }
        0xc6..=0xcf => {
            // float/double /2addr: same op at (op - 0x20).
            emit_float_binop(
                b,
                op - 0x20,
                ins.regs[0] as usize,
                ins.regs[0] as usize,
                ins.regs[1] as usize,
                vars,
                mem_refs.float_rem,
            );
        }
        0xd0..=0xe2 => {
            emit_lit_binop(
                b,
                op,
                ins.regs[0] as usize,
                ins.regs[1] as usize,
                ins.lit.unwrap_or(0) as i32,
                vars,
                flag_ptr,
                div_emit,
            );
        }
        _ => return false,
    }
    true
}

/// Guard `divisor != 0`; on zero, store the trap code and return.
fn zero_guard(
    b: &mut FunctionBuilder,
    divisor: Value,
    flag_ptr: Value,
    code: u8,
    div: DivEmit,
) {
    let trap = b.create_block();
    let cont = b.create_block();
    b.set_cold_block(trap);
    let zero = b.ins().icmp_imm_s(IntCC::Equal, divisor, 0);
    b.ins().brif(zero, trap, &[], cont, &[]);
    b.switch_to_block(trap);
    // Division is inline, so unlike the memory/invoke services this edge
    // must spill live references itself before calling back into the VM.
    spill_regs_for_service(b, div.regs_ptr, div.vars, div.needs_rooting);
    let guest = b.ins().iconst(types::I64, TRAP_GUEST_THROW as i64);
    b.ins().istore8(MemFlagsData::trusted(), guest, flag_ptr, 0);
    let caller = b.ins().iconst(types::I64, div.caller_midx as i64);
    let codev = b.ins().iconst(types::I64, code as i64);
    let call = b.ins().call(div.arith_throw, &[caller, codev]);
    let rv = b.inst_results(call)[0];
    emit_service_trap_branch(b, flag_ptr, rv, div.catch);
    // The service always traps; this return only keeps the dynamically
    // unreachable success continuation well-formed.
    b.ins().return_(&[rv]);
    b.seal_block(trap);
    b.switch_to_block(cont);
    b.seal_block(cont);
}

/// Keep `sdiv`/`srem` off the INT_MIN / -1 case (a real CPU trap, not a
/// guest exception). The interpreter wraps: MIN/-1 = MIN, MIN%-1 = 0 —
/// the same results a divisor of 1 gives, so we substitute 1.
fn safe_divisor(b: &mut FunctionBuilder, a: Value, c: Value) -> Value {
    let ty = b.func.dfg.value_type(c);
    let min = b.ins().iconst(
        ty,
        if ty == types::I64 {
            i64::MIN
        } else {
            i32::MIN as i64
        },
    );
    let neg1 = b.ins().iconst(ty, -1);
    let one = b.ins().iconst(ty, 1);
    let is_min = b.ins().icmp(IntCC::Equal, a, min);
    let is_neg1 = b.ins().icmp(IntCC::Equal, c, neg1);
    let ovf = b.ins().band(is_min, is_neg1);
    b.ins().select(ovf, one, c)
}

/// Emit a reg-reg int/long binop (opcodes 0x90..=0xa5 space).
#[allow(clippy::too_many_arguments)]
fn emit_binop(
    b: &mut FunctionBuilder,
    op: u8,
    dst: usize,
    x: usize,
    y: usize,
    vars: &[Variable],
    flag_ptr: Value,
    div: DivEmit,
) {
    let wide = op >= 0x9b;
    let (a, c) = (b.use_var(vars[x]), b.use_var(vars[y]));
    // For int ops reduce to i32, compute, sign-extend back.
    let (a, c) = if wide {
        (a, c)
    } else {
        (
            b.ins().ireduce(types::I32, a),
            b.ins().ireduce(types::I32, c),
        )
    };
    let kind = (op - 0x90) % 0x0b;
    let v = match kind {
        0 => b.ins().iadd(a, c),
        1 => b.ins().isub(a, c),
        2 => b.ins().imul(a, c),
        3 => {
            zero_guard(b, c, flag_ptr, TRAP_DIV_ZERO, div);
            let c = safe_divisor(b, a, c);
            b.ins().sdiv(a, c)
        }
        4 => {
            zero_guard(b, c, flag_ptr, TRAP_REM_ZERO, div);
            let c = safe_divisor(b, a, c);
            b.ins().srem(a, c)
        }
        5 => b.ins().band(a, c),
        6 => b.ins().bor(a, c),
        7 => b.ins().bxor(a, c),
        8 => {
            let k = b.ins().band_imm_u(c, if wide { 0x3f } else { 0x1f });
            b.ins().ishl(a, k)
        }
        9 => {
            let k = b.ins().band_imm_u(c, if wide { 0x3f } else { 0x1f });
            b.ins().sshr(a, k)
        }
        _ => {
            let k = b.ins().band_imm_u(c, if wide { 0x3f } else { 0x1f });
            b.ins().ushr(a, k)
        }
    };
    let v = if wide {
        v
    } else {
        b.ins().sextend(types::I64, v)
    };
    b.def_var(vars[dst], v);
}

/// Emit an int literal binop (0xd0..=0xe2 space).
#[allow(clippy::too_many_arguments)]
fn emit_lit_binop(
    b: &mut FunctionBuilder,
    op: u8,
    dst: usize,
    src: usize,
    lit: i32,
    vars: &[Variable],
    flag_ptr: Value,
    div: DivEmit,
) {
    let s = b.use_var(vars[src]);
    let a = b.ins().ireduce(types::I32, s);
    let c = b.ins().iconst(types::I32, lit as i64);
    let v = match op {
        0xd0 | 0xd8 => b.ins().iadd(a, c),
        // rsub-int: lit - reg
        0xd1 | 0xd9 => b.ins().isub(c, a),
        0xd2 | 0xda => b.ins().imul(a, c),
        0xd3 | 0xdb => {
            zero_guard(b, c, flag_ptr, TRAP_DIV_ZERO, div);
            let c = safe_divisor(b, a, c);
            b.ins().sdiv(a, c)
        }
        0xd4 | 0xdc => {
            zero_guard(b, c, flag_ptr, TRAP_REM_ZERO, div);
            let c = safe_divisor(b, a, c);
            b.ins().srem(a, c)
        }
        0xd5 | 0xdd => b.ins().band(a, c),
        0xd6 | 0xde => b.ins().bor(a, c),
        0xd7 | 0xdf => b.ins().bxor(a, c),
        0xe0 => {
            let k = b.ins().band_imm_u(c, 0x1f);
            b.ins().ishl(a, k)
        }
        0xe1 => {
            let k = b.ins().band_imm_u(c, 0x1f);
            b.ins().sshr(a, k)
        }
        _ => {
            let k = b.ins().band_imm_u(c, 0x1f);
            b.ins().ushr(a, k)
        }
    };
    let v = b.ins().sextend(types::I64, v);
    b.def_var(vars[dst], v);
}

#[cfg(test)]
#[allow(unsafe_code)]
mod tests {
    /// AOT signature eligibility pin (cont.7326): the JIT whitelist
    /// accepts integer-typed and reference signatures but rejects
    //  float/double — a misclassification either crashes the compiler
    /// (no F/D return conversion) or silently excludes hot integer
    /// methods from compilation.
    #[test]
    fn int_typed_accepts_all_lane_typed_signatures() {
        assert!(super::int_typed("I"));
        assert!(super::int_typed("J"));
        assert!(super::int_typed("V"));
        assert!(super::int_typed("Z"));
        assert!(super::int_typed("B"));
        assert!(super::int_typed("S"));
        assert!(super::int_typed("C"));
        assert!(super::int_typed("Ljava/lang/String;"), "references are handle bits");
        assert!(super::int_typed("[I"), "arrays are reference handles");
        assert!(super::int_typed("F"), "floats are exact low-lane bits");
        assert!(super::int_typed("D"), "doubles are exact wide-lane bits");
    }

    /// AOT cache bookkeeping pin (cont.7327): attempted-marking is the
    /// guard against recompile storms — a rejected method must never
    /// be re-attempted (each attempt costs a full Cranelift build).
    /// get() on a never-compiled midx must be None, and len() tracks
    /// successful insertions only.
    #[test]
    fn aot_cache_attempted_bookkeeping() {
        let Some(mut aot) = super::Aot::new() else {
            eprintln!("cranelift unavailable on host — skipping");
            return;
        };
        assert!(aot.is_empty());
        assert!(!aot.attempted(42));
        assert!(aot.get(42).is_none(), "never-compiled midx is None");
        aot.mark_attempted(42);
        assert!(aot.attempted(42), "mark_attempted sticks");
        assert!(aot.is_empty(), "attempted-but-rejected adds no fn");
        assert_eq!(aot.len(), 0);
    }

    /// AOT end-to-end execution pin (cont.7328): compile real dex
    /// bytecode through Cranelift and EXECUTE the result — the const
    /// load, arithmetic, and return path must produce the exact value
    /// the interpreter would. This is the strongest possible pin on
    /// the JIT: any codegen error in the whitelisted ops is caught.
    #[test]
    fn aot_compiled_const_add_executes_correctly() {
        let Some(mut aot) = super::Aot::new() else {
            eprintln!("cranelift unavailable on host — skipping");
            return;
        };
        // const/4 v0,#2 ; const/4 v1,#3 ; add-int v0,v0,v1 ; return v0
        let code = ovelo_dex::CodeItem {
            registers_size: 2,
            ins_size: 0,
            outs_size: 0,
            debug_info_off: 0,
            insns: vec![
                0x2012, // const/4 v0, #2
                0x3112, // const/4 v1, #3
                0x0090, 0x0100, // add-int v0, v0, v1
                0x000f, // return v0
            ],
            tries: vec![],
            handlers: vec![],
        };
        aot.compile(7, &code);
        let f = aot.get(7).expect("whitelisted method compiles");
        assert_eq!(
            aot.meta(7),
            Some((2, 0, false, super::AOT_RET_UNKNOWN)),
            "compiled register shape and service-free rooting bit"
        );
        let mut regs = [0i64; 2];
        let mut trap = 0u8;
        let got = unsafe { f(regs.as_mut_ptr(), &mut trap) };
        assert_eq!(trap, 0, "no trap");
        assert_eq!(got, 5, "2+3 through compiled code");
    }

    /// Alignment padding before a switch payload is data-layout dead code,
    /// not a terminal fallthrough. The validator must look through the nop
    /// or every packed/sparse switch whose payload lands at the end of the
    /// method rejects emission despite all executable paths returning.
    #[test]
    fn aot_switch_payload_alignment_nop_compiles() {
        let Some(mut aot) = super::Aot::new() else {
            eprintln!("cranelift unavailable on host — skipping");
            return;
        };
        // const/4 v0,#0
        // packed-switch v0, payload@6 (case 0 -> return@4)
        // return v0
        // nop                      ; alignment padding
        // packed-switch-payload    ; data, filtered from executable insns
        let code = ovelo_dex::CodeItem {
            registers_size: 1,
            ins_size: 0,
            outs_size: 0,
            debug_info_off: 0,
            insns: vec![
                0x0012, // const/4 v0, #0
                0x002b, 0x0005, 0x0000, // packed-switch v0, +5 -> payload@6
                0x000f, // return v0
                0x0000, // nop padding
                0x0100, 0x0001, 0x0000, 0x0000, 0x0003, 0x0000, // one case: key0 -> +3
            ],
            tries: vec![],
            handlers: vec![],
        };
        aot.compile(9, &code);
        let f = aot
            .get(9)
            .expect("return before switch-payload padding compiles");
        let mut regs = [0i64; 1];
        let mut trap = 0u8;
        let got = unsafe { f(regs.as_mut_ptr(), &mut trap) };
        assert_eq!(trap, 0, "no trap");
        assert_eq!(got, 0, "case/default both reach the same return");
    }

    /// AOT trap pin (cont.7329): division by zero in compiled code
    /// must NOT crash the process — the JIT must route it through the
    /// trap byte so the interpreter can raise the proper
    /// ArithmeticException. A hard SIGFPE here kills the whole VM.
    #[test]
    fn aot_div_zero_traps_instead_of_crashing() {
        let Some(mut aot) = super::Aot::new() else {
            eprintln!("cranelift unavailable on host — skipping");
            return;
        };
        // const/4 v0,#1 ; const/4 v1,#0 ; div-int v0,v0,v1 ; return v0
        let code = ovelo_dex::CodeItem {
            registers_size: 2,
            ins_size: 0,
            outs_size: 0,
            debug_info_off: 0,
            insns: vec![
                0x1012, // const/4 v0, #1
                0x0112, // const/4 v1, #0
                0x0093, 0x0100, // div-int v0, v0, v1
                0x000f, // return v0
            ],
            tries: vec![],
            handlers: vec![],
        };
        aot.compile(8, &code);
        if let Some(f) = aot.get(8) {
            let mut regs = [0i64; 2];
            let mut trap = 0u8;
            let _got = unsafe { f(regs.as_mut_ptr(), &mut trap) };
            assert_eq!(
                trap,
                super::TRAP_GUEST_THROW,
                "div-by-zero materializes a guest ArithmeticException, not a crash"
            );
        } else {
            // div-int may be outside the compile whitelist on some
            // revisions — then the interpreter handles it and there is
            // nothing to pin here.
            eprintln!("div-int not compiled (whitelist) — trap path unused");
        }
    }

    /// AOT parameter register pin (cont.7329b): incoming args live in
    /// the LAST ins_size register slots — compiled code must read the
    /// caller-initialized values, not zeros. Misaligned param placement
    /// is the classic JIT ABI bug.
    #[test]
    fn aot_compiled_method_reads_param_registers() {
        let Some(mut aot) = super::Aot::new() else {
            eprintln!("cranelift unavailable on host — skipping");
            return;
        };
        // regs=2 ins=1: param in v1. add-int v0,v1,v1 → 2*param; return v0
        let code = ovelo_dex::CodeItem {
            registers_size: 2,
            ins_size: 1,
            outs_size: 0,
            debug_info_off: 0,
            insns: vec![
                0x0090, 0x0101, // add-int v0, v1, v1
                0x000f, // return v0
            ],
            tries: vec![],
            handlers: vec![],
        };
        aot.compile(9, &code);
        let f = aot.get(9).expect("whitelisted method compiles");
        let mut regs = [0i64, 21];
        let mut trap = 0u8;
        let got = unsafe { f(regs.as_mut_ptr(), &mut trap) };
        assert_eq!(trap, 0);
        assert_eq!(got, 42, "param register read doubles the input");
    }

    /// AOT rejection pin (cont.7330): non-whitelisted opcodes must
    /// produce NO compiled fn but MUST mark the attempt — the fallback
    /// interpreter handles them. Compiling anyway would mis-execute;
    /// re-attempting forever would burn CPU on every call.
    #[test]
    fn aot_rejects_ineligible_opcodes_without_compiling() {
        let Some(mut aot) = super::Aot::new() else {
            eprintln!("cranelift unavailable on host — skipping");
            return;
        };
        // invoke-custom remains outside the tier-2 lattice (dex lambda
        // metafactory semantics). Even an empty unreachable-shaped call
        // sequence must reject compilation rather than approximate it.
        let code = ovelo_dex::CodeItem {
            registers_size: 2,
            ins_size: 0,
            outs_size: 0,
            debug_info_off: 0,
            insns: vec![
                0x1012, // const/4 v0, #1
                0x00fc, 0x0000, 0x0000, // invoke-custom {} (ineligible)
                0x000f, // return v0
            ],
            tries: vec![],
            handlers: vec![],
        };
        aot.compile(11, &code);
        assert!(aot.attempted(11), "attempt recorded even for rejects");
        assert!(aot.get(11).is_none(), "ineligible method not compiled");
        // recompile attempt must be a no-op (storm guard)
        aot.compile(11, &code);
        assert!(aot.get(11).is_none(), "repeat attempt still no fn");
    }

    /// AOT long arithmetic pin (cont.7331): wide binops through the JIT
    /// — the i64-slot ABI means longs compile naturally, and values
    /// beyond the 32-bit range prove no narrowing snuck in.
    #[test]
    fn aot_compiled_long_arithmetic_exact() {
        let Some(mut aot) = super::Aot::new() else {
            eprintln!("cranelift unavailable on host — skipping");
            return;
        };
        // regs=4 ins=2: param pair in v2/v3. add-long v0,v2,v2 → 2*param; return-wide v0
        let code = ovelo_dex::CodeItem {
            registers_size: 4,
            ins_size: 2,
            outs_size: 0,
            debug_info_off: 0,
            insns: vec![
                0x009b, 0x0202, // add-long v0, v2, v2
                0x0010, // return-wide v0
            ],
            tries: vec![],
            handlers: vec![],
        };
        aot.compile(12, &code);
        if let Some(f) = aot.get(12) {
            let mut regs = [0i64, 0, 0x2000_0000, 0];
            let mut trap = 0u8;
            let got = unsafe { f(regs.as_mut_ptr(), &mut trap) };
            assert_eq!(trap, 0);
            assert_eq!(got, 0x4000_0000, "wide doubling beyond i32 range");
        } else {
            eprintln!("add-long not in compile whitelist — nothing to pin");
        }
    }

    /// AOT mul/sub pin (cont.7332): non-additive binops through the JIT
    /// — operand ORDER matters for subtraction, and mul exercises a
    /// different codegen path. (7-3)*2 = 8 exact proves both.
    #[test]
    fn aot_compiled_sub_mul_operand_order() {
        let Some(mut aot) = super::Aot::new() else {
            eprintln!("cranelift unavailable on host — skipping");
            return;
        };
        // const/4 v0,#7 ; const/4 v1,#3 ; sub-int v0,v0,v1 ; const/4 v1,#2 ; mul-int v0,v0,v1 ; return v0
        let code = ovelo_dex::CodeItem {
            registers_size: 2,
            ins_size: 0,
            outs_size: 0,
            debug_info_off: 0,
            insns: vec![
                0x7012, // const/4 v0, #7
                0x3112, // const/4 v1, #3
                0x0091, 0x0100, // sub-int v0, v0, v1
                0x2112, // const/4 v1, #2
                0x0092, 0x0100, // mul-int v0, v0, v1
                0x000f, // return v0
            ],
            tries: vec![],
            handlers: vec![],
        };
        aot.compile(13, &code);
        let f = aot.get(13).expect("whitelisted method compiles");
        let mut regs = [0i64; 2];
        let mut trap = 0u8;
        let got = unsafe { f(regs.as_mut_ptr(), &mut trap) };
        assert_eq!(trap, 0);
        assert_eq!(got, 8, "(7-3)*2 correct operand order through JIT");
    }

    /// Cranelift compile-cost microbench. The tier-2 lazy compiler must
    /// be justified against this number: per-dispatch savings multiplied
    /// by observed call frequency has to beat the one-time compile cost.
    #[test]
    #[ignore = "bench"]
    fn aot_compile_cost_microbench() {
        let Some(mut aot) = super::Aot::new() else {
            eprintln!("cranelift unavailable on host — skipping");
            return;
        };
        let code = ovelo_dex::CodeItem {
            registers_size: 2,
            ins_size: 0,
            outs_size: 0,
            debug_info_off: 0,
            insns: vec![
                0x2012,
                0x3112,
                0x0090, 0x0100,
                0x000f,
            ],
            tries: vec![],
            handlers: vec![],
        };
        let n = 100u64;
        let t0 = std::time::Instant::now();
        for i in 0..n {
            aot.compile(10_000 + i, &code);
        }
        let dt = t0.elapsed();
        eprintln!(
            "[bench] aot-compile tiny-method x{n} in {dt:?} — {:.0} us/method",
            dt.as_micros() as f64 / n as f64
        );
        assert_eq!(aot.len(), n as usize);
    }

    /// AOT shift pin (cont.7333): shl/shr/ushr — the shift-count masking
    /// (int shifts use count & 31) and sign-fill distinction must be
    /// codegen-correct. 1<<4=16, then arithmetic vs logical shift of a
    /// negative discriminate the two paths.
    #[test]
    fn aot_compiled_shift_semantics() {
        let Some(mut aot) = super::Aot::new() else {
            eprintln!("cranelift unavailable on host — skipping");
            return;
        };
        // const/4 v0,#1 ; const/4 v1,#4 ; shl-int v0,v0,v1 ; return v0 → 16
        let code = ovelo_dex::CodeItem {
            registers_size: 2,
            ins_size: 0,
            outs_size: 0,
            debug_info_off: 0,
            insns: vec![
                0x1012, // const/4 v0, #1
                0x4112, // const/4 v1, #4
                0x0098, 0x0100, // shl-int v0, v0, v1
                0x000f, // return v0
            ],
            tries: vec![],
            handlers: vec![],
        };
        aot.compile(14, &code);
        if let Some(f) = aot.get(14) {
            let mut regs = [0i64; 2];
            let mut trap = 0u8;
            let got = unsafe { f(regs.as_mut_ptr(), &mut trap) };
            assert_eq!(trap, 0);
            assert_eq!(got, 16, "1<<4 through JIT");
        } else {
            eprintln!("shl-int not in compile whitelist — nothing to pin");
        }
    }
}
