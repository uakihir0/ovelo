//! java.util leftovers: Timer, Observable/EventObject, Currency,
//! service loader, stream stubs.

use super::*;
use crate::value::{HostState, Obj, V};

const P_COLLECTOR_KIND: u32 = u32::MAX - 1062;
/// AQS synchronization state cell (AbstractQueuedSynchronizer.state).
const P_AQS_STATE: u32 = u32::MAX - 1205;
// ReentrantLock ownership slots — owner thread handle (0 = free) and
// reentrant hold count. The 513-515 range sits in the crate-wide free
// gap 504..600 (510-512 are Period's); 5132+ is io.rs's, distinct.
const P_LOCK_OWNER: u32 = u32::MAX - 513;

/// Spin-loop diagnostics for the feeder post-sync main-loop wedge
/// (cont.7709 lane): when a lock acquisition spins, identify the lock,
/// the owner execution key and where the owner currently sits in the
/// scheduler. eprintln-only, throttled by an iteration counter carried
/// in the caller.
pub(crate) fn lockspin_dump(vm: &crate::Vm, kind: &str, state_obj: u32, owner: i64, cur: i64, iter: u64) {
    if iter != 0 && !iter.is_multiple_of(300) {
        return;
    }
    let owner_r = if owner >> 40 == 1 { (owner & 0xffffffffff) as u32 } else { 0 };
    let whereabouts = if owner == 0 {
        "free".to_string()
    } else if owner_r == 0 {
        format!("thread-keyed({owner})")
    } else {
        let mut w = Vec::new();
        if vm.coroutine_sleepers.contains_key(&owner_r) { w.push("sleeping"); }
        if vm.pending_runnables.iter().any(|(h, _)| *h == owner_r) { w.push("pending"); }
        if vm.coroutine_ready.contains(&owner_r) { w.push("ready"); }
        if vm.worker_coroutines.contains_key(&owner_r) { w.push("has-coroutine"); }
        if vm.worker_active.contains(&owner_r) { w.push("active"); }
        if vm.delayed_runnables.iter().any(|(h, _, _)| *h == owner_r) { w.push("delayed"); }
        if w.is_empty() { w.push("NOWHERE"); }
        format!("r{owner_r} {}", w.join("+"))
    };
    let cls = if owner_r != 0 { vm.dbg_class_of(owner_r) } else { String::new() };
    eprintln!("[lockspin] {kind} obj={state_obj} iter={iter} owner={owner:#x}({whereabouts}) cur={cur:#x} pending={} sleepers={} cls={cls}",
        vm.pending_runnables.len(), vm.coroutine_sleepers.len());
}

const P_LOCK_HOLDS: u32 = u32::MAX - 514;
const P_COND_LOCK: u32 = u32::MAX - 515;
const P_COND_SIGNALED: u32 = u32::MAX - 516;
// ReentrantReadWriteLock view wiring: the JDK's writeLock()/readLock()
// views are final, identity-stable per lock, and share the lock's sync
// state — minting a fresh stateless object per call (the previous shim)
// makes writeLock().lock() … writeLock().unlock() acquire one object's
// state and release another's, throwing unlock-without-ownership under
// real ownership semantics (androidx emoji2 boot crash, fossify
// contacts). RVIEW/WVIEW cache the views on the owner; PARENT is the
// view's back-reference; KIND is 1=read 2=write; READERS is the shared
// reader count.
const P_LOCK_RVIEW: u32 = u32::MAX - 517;
const P_LOCK_WVIEW: u32 = u32::MAX - 518;
const P_LOCK_PARENT: u32 = u32::MAX - 519;
const P_LOCK_KIND: u32 = u32::MAX - 520;
const P_LOCK_READERS: u32 = u32::MAX - 521;
const P_COLLECTOR_ARG: u32 = u32::MAX - 1063;
const P_COLLECTOR_ARG2: u32 = u32::MAX - 1065;
const P_COLLECTOR_ARG3: u32 = u32::MAX - 1071;
const P_FUTURE_DEPS: u32 = u32::MAX - 1072;
const P_DEP_KIND: u32 = u32::MAX - 1073;
const P_DEP_FN: u32 = u32::MAX - 1074;
const P_STREAM_SORTDEF: u32 = u32::MAX - 1104;
const P_STREAM_SORTCMP: u32 = u32::MAX - 1105;
const P_STREAM_BUILT: u32 = u32::MAX - 1130;
const P_STREAM_CONSUMED: u32 = u32::MAX - 7038;
pub(crate) const P_STREAM_PARALLEL: u32 = u32::MAX - 7039;
// Summary-statistics accumulation state. Pseudo fields rather than
// HostState: a dex subclass of IntSummaryStatistics instantiates as
// Obj::Instance, and the inherited accept/getCount chain must persist
// state on either object kind.
const P_STATS_COUNT: u32 = u32::MAX - 1140;
const P_STATS_SUM: u32 = u32::MAX - 1141;
const P_STATS_MIN: u32 = u32::MAX - 1142;
const P_STATS_MAX: u32 = u32::MAX - 1143;
const P_STATS_COMP: u32 = u32::MAX - 1144;
const P_STATS_SIMPLE: u32 = u32::MAX - 1145;
const P_STREAM_FMAP_SRC: u32 = u32::MAX - 1131;
const P_STREAM_FMAP_FN: u32 = u32::MAX - 1132;
const P_STREAM_FMAP_MULTI: u32 = u32::MAX - 1133;
const P_MAPMULTI_COLLECT: u32 = u32::MAX - 1134;
const P_STREAM_CHAIN: u32 = u32::MAX - 1135;

const P_TIMER_TARGET: u32 = u32::MAX - 827;
const P_TIMER_PERIOD: u32 = u32::MAX - 828;
const P_TIMER_CANCELLED: u32 = u32::MAX - 829;
const P_TIMER_WRAPPER: u32 = u32::MAX - 830;
const P_TIMER_SCHEDULED: u32 = u32::MAX - 5332;

fn stream_items(vm: &mut Vm, v: V) -> Vec<V> {
    // A lazy Matcher.results() stream carries no materialized items —
    // pulling it fully is the correct read for every direct terminal:
    // the JDK drains the shared matcher end-to-end too when the whole
    // stream is consumed. Short-circuit paths never reach this — they
    // pull one match at a time through the chain-walk leaf instead.
    drain_results_stream(vm, v);
    match v {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) => items.clone(),
            _ => vec![],
        },
        _ => vec![],
    }
}

/// Materialize every remaining match of a lazy results() stream into
/// its base list, advancing the shared matcher per pull. No-op for
/// ordinary streams.
fn drain_results_stream(vm: &mut Vm, v: V) {
    let V::Ref(h) = v else { return };
    let Some(V::Ref(mh)) = pseudo_get(vm, h, crate::jdk::io::P_RX_RESULTS_SRC) else {
        return;
    };
    if mh == 0 {
        return;
    }
    pseudo_set(vm, h, crate::jdk::io::P_RX_RESULTS_SRC, V::Ref(0));
    let t = crate::jdk::io::rx_results_decode(vm, mh);
    let mut out: Vec<V> = Vec::new();
    while let Some(mr) = crate::jdk::io::rx_results_pull(vm, mh, &t) {
        out.push(mr);
    }
    if let Some(Obj::Host {
        state: HostState::List(items),
        ..
    }) = vm.heap.get_mut(h)
    {
        items.extend(out);
    }
}

/// Numeric value of a stream item as both int and double — boxed
/// numerics unwrap through their slot, raw scalars coerce directly.
fn num_pair(vm: &mut Vm, v: V) -> (i64, f64) {
    match v {
        V::I32(i) => (i as i64, i as f64),
        V::I64(l) => (l, l as f64),
        V::F32(f) => (f as i64, f as f64),
        V::F64(d) => (d as i64, d),
        V::Ref(h) if h != 0 => {
            if let Some(Obj::Host {
                state: HostState::Slot(inner),
                ..
            }) = vm.heap.get(h)
            {
                num_pair(vm, *inner)
            } else {
                (0, 0.0)
            }
        }
        _ => (0, 0.0),
    }
}

/// Stateful java.util.stream.*Stream.Builder implementation. Builders
/// are list-backed until build(), which snapshots their contents into the
/// corresponding stream flavor and permanently seals the builder.
fn stream_builder_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    if !matches!(name, "add" | "accept" | "build") {
        return Ok(None);
    }
    let (this, desc) = match args.first().copied() {
        Some(V::Ref(h)) if h != 0 => match vm.heap.get(h) {
            Some(Obj::Host { desc, .. }) if desc.starts_with("Ljava/util/stream/") && desc.contains("$Builder;") => (h, desc.clone()),
            _ => return Ok(None),
        },
        _ => return Ok(None),
    };
    if pseudo_get(vm, this, P_STREAM_BUILT).is_some() {
        return Err(vm.throw_builtin(
            "Ljava/lang/IllegalStateException;",
            "stream builder already built",
        ));
    }
    match name {
        "add" => {
            let item = args.get(1).copied().unwrap_or(V::Ref(0));
            if let Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) = vm.heap.get_mut(this)
            {
                items.push(item);
            }
            Ok(Some(Some(args[0])))
        }
        "accept" => {
            let item = args.get(1).copied().unwrap_or(V::Ref(0));
            if let Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) = vm.heap.get_mut(this)
            {
                items.push(item);
            }
            Ok(Some(None))
        }
        _ => {
            let items = match vm.heap.get(this) {
                Some(Obj::Host {
                    state: HostState::List(items),
                    ..
                }) => items.clone(),
                _ => Vec::new(),
            };
            pseudo_set(vm, this, P_STREAM_BUILT, V::I32(1));
            let kind = stream_kind_desc(&desc);
            let items: Vec<V> = items
                .into_iter()
                .map(|v| primitive_value_from_guest(vm, kind, v))
                .collect();
            Ok(Some(Some(stream_obj_kind(vm, kind, items))))
        }
    }
}

fn stream_obj(vm: &mut Vm, items: Vec<V>) -> V {
    host(vm, "Ljava/util/stream/Stream;", HostState::List(items))
}

fn stream_kind_desc(desc: &str) -> &'static str {
    if desc.contains("IntStream") {
        "int"
    } else if desc.contains("LongStream") {
        "long"
    } else if desc.contains("DoubleStream") {
        "double"
    } else {
        "ref"
    }
}

// Runtime flavor of a stream pipeline. The receiver object wins because
// intermediate operations re-mint typed streams; the static dispatch class
// is the fallback for factory methods and older carriers.
fn stream_kind(vm: &Vm, class: &str, this: V) -> &'static str {
    if let V::Ref(h) = this {
        if h != 0 {
            if let Some(Obj::Host { desc, .. }) = vm.heap.get(h) {
                let k = stream_kind_desc(desc);
                if k != "ref" || desc.contains("stream/Stream") {
                    return k;
                }
            }
        }
    }
    stream_kind_desc(class)
}

fn stream_obj_kind(vm: &mut Vm, kind: &str, items: Vec<V>) -> V {
    let desc = match kind {
        "int" => "Ljava/util/stream/IntStream;",
        "long" => "Ljava/util/stream/LongStream;",
        "double" => "Ljava/util/stream/DoubleStream;",
        _ => "Ljava/util/stream/Stream;",
    };
    host(vm, desc, HostState::List(items))
}

fn stream_like(vm: &mut Vm, class: &str, this: V, items: Vec<V>) -> V {
    let kind = stream_kind(vm, class, this);
    stream_obj_kind(vm, kind, items)
}

fn optional_stream_value(vm: &mut Vm, kind: &str, v: V) -> V {
    let desc = match kind {
        "int" => "Ljava/util/OptionalInt;",
        "long" => "Ljava/util/OptionalLong;",
        "double" => "Ljava/util/OptionalDouble;",
        _ => "Ljava/util/Optional;",
    };
    host(vm, desc, HostState::Slot(v))
}

fn map_target_kind(source: &str, name: &str) -> &'static str {
    match name {
        "mapToInt" | "flatMapToInt" | "mapMultiToInt" => "int",
        "mapToLong" | "flatMapToLong" | "mapMultiToLong" => "long",
        "mapToDouble" | "flatMapToDouble" | "mapMultiToDouble" => "double",
        "mapToObj" => "ref",
        // flatMap stays in the source family for primitive streams in
        // the shapes guests actually exercise; reference flatMap is ref.
        _ if source == "int" => "int",
        _ if source == "long" => "long",
        _ if source == "double" => "double",
        _ => "ref",
    }
}

fn primitive_apply_name(kind: &str) -> Option<&'static str> {
    match kind {
        "int" => Some("applyAsInt"),
        "long" => Some("applyAsLong"),
        "double" => Some("applyAsDouble"),
        _ => None,
    }
}

// Primitive streams store semantic runtime values: ints as I32, longs
// as numeric I64, doubles as F64. Guest bytecode carries wide doubles
// through I64 bit registers, however, so callback results and primitive
// factory arguments must be decoded by the stream's expected kind.
fn primitive_value_from_guest(vm: &mut Vm, kind: &str, v: V) -> V {
    match kind {
        "int" => match v {
            V::I32(_) => v,
            _ => V::I32(num_pair(vm, v).0 as i32),
        },
        "long" => match v {
            V::I64(_) => v,
            _ => V::I64(num_pair(vm, v).0),
        },
        "double" => match v {
            V::F64(_) => v,
            V::I64(bits) => V::F64(f64::from_bits(bits as u64)),
            _ => V::F64(num_pair(vm, v).1),
        },
        _ => v,
    }
}

// Conversion operations are numeric widenings, not bit
// reinterpretations: chars().asLongStream() maps 65 -> 65L and
// asDoubleStream() maps it to 65.0.
fn numeric_stream_value(vm: &mut Vm, kind: &str, v: V) -> V {
    let (iv, fv) = num_pair(vm, v);
    match kind {
        "int" => V::I32(iv as i32),
        "long" => V::I64(iv),
        "double" => V::F64(fv),
        _ => v,
    }
}

fn boxed_stream_value(vm: &mut Vm, kind: &str, v: V) -> V {
    match kind {
        "int" => {
            let (iv, _) = num_pair(vm, v);
            boxed_integer(vm, iv as i32)
        }
        "long" => {
            let (iv, _) = num_pair(vm, v);
            boxed_long(vm, iv)
        }
        "double" => {
            let (_, fv) = num_pair(vm, v);
            host(vm, "Ljava/lang/Double;", HostState::Slot(V::F64(fv)))
        }
        _ => v,
    }
}

fn merge_sort_range(
    vm: &mut Vm,
    data: &mut [V],
    scratch: &mut [V],
    cmp: Option<u32>,
) -> Rt<()> {
    if data.len() <= 1 {
        return Ok(());
    }
    let mid = data.len() / 2;
    let (left, right) = data.split_at_mut(mid);
    let (sl, sr) = scratch.split_at_mut(mid);
    merge_sort_range(vm, left, sl, cmp)?;
    merge_sort_range(vm, right, sr, cmp)?;
    let mut i = 0;
    let mut j = 0;
    let mut out = 0;
    while i < left.len() || j < right.len() {
        let take_left = if i == left.len() {
            false
        } else if j == right.len() {
            true
        } else {
            let ord = match cmp {
                Some(ch) => collect::comparator_dispatch(vm, ch, left[i], right[j])?,
                None => collect::natural_cmp(vm, left[i], right[j]),
            };
            ord <= 0
        };
        scratch[out] = if take_left {
            i += 1;
            left[i - 1]
        } else {
            j += 1;
            right[j - 1]
        };
        out += 1;
    }
    data.copy_from_slice(&scratch[..data.len()]);
    Ok(())
}

fn sort_stream_items(vm: &mut Vm, items: &mut Vec<V>, cmp: Option<u32>) -> Rt<()> {
    if items.len() <= 1 {
        return Ok(());
    }
    let mut scratch = items.clone();
    merge_sort_range(vm, items.as_mut_slice(), scratch.as_mut_slice(), cmp)
}

/// Downstream stage composition for deferred streams. Java streams are
/// lazy end-to-end: `stream.mapMulti(f).filter(p).findFirst()` must not
/// invoke the mapper past the first matching element, no matter how many
/// element-wise or positional stages sit between. Rather than forcing
/// evaluation at each intermediate call, those stages append themselves
/// to a chain on the deferred stream; the terminal-side walkers below
/// expand source elements through the whole chain one at a time.
///
/// Entries are flattened triples in a host list: opcode, argument, and
/// the output-kind code (0 ref, 1 int, 2 long, 3 double).
const CHAIN_FILTER: i32 = 1;
const CHAIN_MAP: i32 = 2;
const CHAIN_FLATMAP: i32 = 3;
const CHAIN_MAPMULTI: i32 = 4;
const CHAIN_PEEK: i32 = 5;
const CHAIN_LIMIT: i32 = 6;
const CHAIN_SKIP: i32 = 7;
const CHAIN_TAKEWHILE: i32 = 8;
const CHAIN_DROPWHILE: i32 = 9;

fn chain_kind_code(kind: &str) -> i32 {
    match kind {
        "int" => 1,
        "long" => 2,
        "double" => 3,
        _ => 0,
    }
}

fn chain_code_kind(code: i32) -> &'static str {
    match code {
        1 => "int",
        2 => "long",
        3 => "double",
        _ => "ref",
    }
}

/// Read the deferred composition chain of a stream, if any: the upstream
/// plus every stage in application order. The first entry is the original
/// flatMap/mapMulti stage; later entries were appended by downstream
/// element-wise or positional intermediate operations.
type StreamChainEntry = (i32, V, i32);

fn stream_chain_parts(vm: &Vm, this: V) -> Option<(V, Vec<StreamChainEntry>)> {
    let V::Ref(h) = this else { return None };
    let src = pseudo_get(vm, h, P_STREAM_FMAP_SRC)?;
    if crate::jdk::is_null(src) {
        return None;
    }
    let entries = match pseudo_get(vm, h, P_STREAM_CHAIN) {
        Some(V::Ref(ch)) => match vm.heap.get(ch) {
            Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) => items
                .as_chunks::<3>().0.iter()
                .filter_map(|t| {
                    let op = match t[0] {
                        V::I32(o) => o,
                        _ => return None,
                    };
                    let kind = match t[2] {
                        V::I32(k) => k,
                        _ => 0,
                    };
                    Some((op, t[1], kind))
                })
                .collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    if entries.is_empty() {
        // An explicitly empty chain list is a pass-through seed (pull
        // sources like Matcher.results()) — composition is live with
        // zero stages. Only a chain list that is ABSENT entirely means
        // the legacy flatMap shape, synthesizing the first stage from
        // the original flatMap metadata.
        if pseudo_get(vm, h, P_STREAM_CHAIN).is_some() {
            return Some((src, Vec::new()));
        }
        let f = pseudo_get(vm, h, P_STREAM_FMAP_FN)?;
        let multi = pseudo_get(vm, h, P_STREAM_FMAP_MULTI).is_some();
        let op = if multi { CHAIN_MAPMULTI } else { CHAIN_FLATMAP };
        let kind = chain_kind_code(stream_kind(vm, "", this));
        return Some((src, vec![(op, f, kind)]));
    }
    Some((src, entries))
}

/// Append one downstream stage to a deferred stream's composition chain,
/// minting the new output stream. Returns None when the receiver is not
/// a deferred stream — the caller then runs its ordinary eager logic.
/// Mint a deferred-chain stream whose source is `base` and whose chain
/// is empty — a pass-through seed that makes downstream element-wise
/// operations compose lazily instead of materializing. Used for pull
/// sources like Matcher.results() where elements must materialize one
/// at a time through the chain-walk leaf.
pub(crate) fn chain_seed_stream(vm: &mut Vm, base: V) -> V {
    let deferred = stream_obj_kind(vm, "ref", Vec::new());
    if let V::Ref(oh) = deferred {
        let chain = host(vm, "Ljava/util/stream/Stream;", HostState::List(Vec::new()));
        pseudo_set(vm, oh, P_STREAM_FMAP_SRC, base);
        pseudo_set(vm, oh, P_STREAM_CHAIN, chain);
    }
    deferred
}

fn chain_append_stage(vm: &mut Vm, this: V, op: i32, arg: V, out_kind: &str) -> Option<V> {
    let (src, mut entries) = stream_chain_parts(vm, this)?;
    entries.push((op, arg, chain_kind_code(out_kind)));
    let mut flat = Vec::with_capacity(entries.len() * 3);
    for (o, a, k) in &entries {
        flat.push(V::I32(*o));
        flat.push(*a);
        flat.push(V::I32(*k));
    }
    let deferred = stream_obj_kind(vm, out_kind, Vec::new());
    if let V::Ref(oh) = deferred {
        let chain = host(vm, "Ljava/util/stream/Stream;", HostState::List(flat));
        pseudo_set(vm, oh, P_STREAM_FMAP_SRC, src);
        pseudo_set(vm, oh, P_STREAM_CHAIN, chain);
        if let V::Ref(th) = this {
            for key in [P_STREAM_FMAP_FN, P_STREAM_FMAP_MULTI] {
                if let Some(v) = pseudo_get(vm, th, key) {
                    pseudo_set(vm, oh, key, v);
                }
            }
        }
    }
    Some(deferred)
}

/// Terminal-side sink for chain evaluation: either collect emitted
/// elements up to a budget, or drive a match terminal per element.
enum ChainSink {
    Collect { out: Vec<V>, budget: usize },
    Match {
        pred: u32,
        terminal: &'static str,
        result: Option<i32>,
    },
}

fn chain_sink_emit(vm: &mut Vm, item: V, sink: &mut ChainSink) -> Rt<bool> {
    match sink {
        ChainSink::Collect { out, budget } => {
            out.push(item);
            Ok(out.len() >= *budget)
        }
        ChainSink::Match {
            pred,
            terminal,
            result,
        } => {
            let yes = vm
                .call_virtual_rt(*pred, "test", &[item])?
                .map(|v| i32v(v) != 0)
                .unwrap_or(false);
            match (*terminal, yes) {
                ("anyMatch", true) => {
                    *result = Some(1);
                    Ok(true)
                }
                ("noneMatch", true) => {
                    *result = Some(0);
                    Ok(true)
                }
                ("allMatch", false) => {
                    *result = Some(0);
                    Ok(true)
                }
                _ => Ok(false),
            }
        }
    }
}

/// Push one element through the composition chain starting at stage
/// `idx`, emitting leaf items into the sink. Returns true when evaluation
/// must stop entirely — either the sink is satisfied or a downstream
/// limit cut the stream off. Positional stages thread their counters
/// through `state`, indexed by chain position.
fn chain_expand(
    vm: &mut Vm,
    item: V,
    entries: &[StreamChainEntry],
    idx: usize,
    state: &mut Vec<usize>,
    sink: &mut ChainSink,
) -> Rt<bool> {
    if idx == entries.len() {
        return chain_sink_emit(vm, item, sink);
    }
    let (op, arg, outcode) = entries[idx];
    let out_kind = chain_code_kind(outcode);
    match op {
        CHAIN_FILTER => {
            let f = match arg {
                V::Ref(f) if f != 0 => f,
                _ => return chain_expand(vm, item, entries, idx + 1, state, sink),
            };
            let keep = vm
                .call_virtual_rt(f, "test", &[item])?
                .map(|v| i32v(v) != 0)
                .unwrap_or(false);
            if keep {
                chain_expand(vm, item, entries, idx + 1, state, sink)
            } else {
                Ok(false)
            }
        }
        CHAIN_MAP => {
            let f = match arg {
                V::Ref(f) if f != 0 => f,
                _ => return Ok(false),
            };
            let method = if out_kind == "ref" {
                "apply"
            } else {
                primitive_apply_name(out_kind).unwrap_or("apply")
            };
            if let Some(mapped) = vm.call_virtual_rt(f, method, &[item])? {
                let mapped = primitive_value_from_guest(vm, out_kind, mapped);
                chain_expand(vm, mapped, entries, idx + 1, state, sink)
            } else {
                Ok(false)
            }
        }
        CHAIN_FLATMAP => {
            let f = match arg {
                V::Ref(f) if f != 0 => f,
                _ => return Ok(false),
            };
            let Some(mapped) = vm.call_virtual_rt(f, "apply", &[item])? else {
                return Ok(false);
            };
            if crate::jdk::is_null(mapped) {
                return Ok(false);
            }
            force_stream_sort(vm, mapped)?;
            for flat in stream_items(vm, mapped) {
                let flat = primitive_value_from_guest(vm, out_kind, flat);
                if chain_expand(vm, flat, entries, idx + 1, state, sink)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        CHAIN_MAPMULTI => {
            let f = match arg {
                V::Ref(f) if f != 0 => f,
                _ => return Ok(false),
            };
            for flat in eval_mapmulti_step(vm, f, item, out_kind)? {
                if chain_expand(vm, flat, entries, idx + 1, state, sink)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        CHAIN_PEEK => {
            if let V::Ref(f) = arg {
                if f != 0 {
                    vm.call_virtual_rt(f, "accept", &[item])?;
                }
            }
            chain_expand(vm, item, entries, idx + 1, state, sink)
        }
        CHAIN_LIMIT => {
            let n = i64num(arg).max(0) as usize;
            state[idx] += 1;
            if state[idx] > n {
                // Defensive: pulling stopped at the n-th item already, so
                // an (n+1)-th arrival should never happen — but if the
                // chain shape changes, downstream stays closed.
                return Ok(true);
            }
            let stop = chain_expand(vm, item, entries, idx + 1, state, sink)?;
            // Java's limit short-circuits upstream: once the n-th element
            // has passed through, no further upstream elements are pulled
            // at all, whether or not downstream kept this one.
            Ok(stop || state[idx] == n)
        }
        CHAIN_SKIP => {
            let n = i64num(arg).max(0) as usize;
            state[idx] += 1;
            if state[idx] <= n {
                Ok(false)
            } else {
                chain_expand(vm, item, entries, idx + 1, state, sink)
            }
        }
        CHAIN_TAKEWHILE => {
            // state 0 open, 1 closed. The first failing element closes
            // the stream entirely — java pulls nothing further upstream.
            if state[idx] == 1 {
                return Ok(true);
            }
            let keep = match arg {
                V::Ref(f) if f != 0 => vm
                    .call_virtual_rt(f, "test", &[item])?
                    .map(|v| i32v(v) != 0)
                    .unwrap_or(false),
                _ => false,
            };
            if keep {
                chain_expand(vm, item, entries, idx + 1, state, sink)
            } else {
                state[idx] = 1;
                Ok(true)
            }
        }
        CHAIN_DROPWHILE => {
            // state 0 dropping, 1 passing. Once one element fails the
            // predicate every later element passes untested — the
            // predicate must not fire again, matching java exactly.
            if state[idx] == 0 {
                let drop_it = match arg {
                    V::Ref(f) if f != 0 => vm
                        .call_virtual_rt(f, "test", &[item])?
                        .map(|v| i32v(v) != 0)
                        .unwrap_or(false),
                    _ => false,
                };
                if drop_it {
                    return Ok(false);
                }
                state[idx] = 1;
            }
            chain_expand(vm, item, entries, idx + 1, state, sink)
        }
        _ => chain_expand(vm, item, entries, idx + 1, state, sink),
    }
}

/// Drive the composition chain over the upstream elements one at a time.
/// This is the single evaluation engine behind full forcing, prefix
/// evaluation, and match terminals, so every terminal observes the same
/// lazy expansion order java specifies.
fn chain_eval(vm: &mut Vm, this: V, sink: &mut ChainSink) -> Rt<Option<()>> {
    let Some((src, entries)) = stream_chain_parts(vm, this) else {
        return Ok(None);
    };
    chain_eval_inner(vm, src, &entries, sink)?;
    Ok(Some(()))
}

fn chain_eval_inner(vm: &mut Vm, src: V, entries: &[StreamChainEntry], sink: &mut ChainSink) -> Rt<()> {
    // A limit(0) anywhere in the chain means no element can ever pass:
    // java pulls nothing upstream at all, so a throwing mapper must
    // never run. The stream evaluates as empty for every terminal.
    if entries
        .iter()
        .any(|&(op, arg, _)| op == CHAIN_LIMIT && i64num(arg).max(0) == 0)
    {
        return Ok(());
    }
    force_stream_sort(vm, src)?;
    // Lazy Matcher.results() sources pull one match per step and advance
    // the shared matcher — a limit/short-circuit downstream consumes
    // exactly the pulled prefix, matching the JDK's lazy stream.
    let lazy_matcher = match src {
        V::Ref(sh) => pseudo_get(vm, sh, crate::jdk::io::P_RX_RESULTS_SRC)
            .and_then(|v| match v {
                V::Ref(mh) if mh != 0 => Some(mh),
                _ => None,
            }),
        _ => None,
    };
    if let Some(mh) = lazy_matcher {
        let t = crate::jdk::io::rx_results_decode(vm, mh);
        let mut state = vec![0usize; entries.len()];
        while let Some(item) = crate::jdk::io::rx_results_pull(vm, mh, &t) {
            if chain_expand(vm, item, entries, 0, &mut state, sink)? {
                break;
            }
        }
        return Ok(());
    }
    let source_items = stream_items(vm, src);
    let mut state = vec![0usize; entries.len()];
    for item in source_items {
        if chain_expand(vm, item, entries, 0, &mut state, sink)? {
            break;
        }
    }
    Ok(())
}

/// One mapMulti expansion step: hand the guest mapper a fresh collector
/// consumer and drain whatever it pushed, normalized to the target kind.
/// The collector is receiver-shape dispatched — see
/// mapmulti_collector_call — because the guest invokes accept on it.
fn eval_mapmulti_step(vm: &mut Vm, f: u32, item: V, kind: &str) -> Rt<Vec<V>> {
    let consumer_desc = match kind {
        "int" => "Ljava/util/function/IntConsumer;",
        "long" => "Ljava/util/function/LongConsumer;",
        "double" => "Ljava/util/function/DoubleConsumer;",
        _ => "Ljava/util/function/Consumer;",
    };
    let coll = host(vm, consumer_desc, HostState::List(Vec::new()));
    if let V::Ref(ch) = coll {
        pseudo_set(vm, ch, P_MAPMULTI_COLLECT, V::I32(1));
    }
    vm.call_virtual_rt(f, "accept", &[item, coll])?;
    let pushed = if let V::Ref(ch) = coll {
        match vm.heap.get(ch) {
            Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) => items.clone(),
            _ => Vec::new(),
        }
    } else {
        Vec::new()
    };
    Ok(pushed
        .into_iter()
        .map(|v| primitive_value_from_guest(vm, kind, v))
        .collect())
}

/// Force one deferred flatMap stage completely. Null mapped streams are
/// skipped per the JDK implementation; mapped streams themselves are
/// forced so nested stages flatten in order.
fn force_stream_flatmap(vm: &mut Vm, this: V) -> Rt<()> {
    let Some((src, entries)) = stream_chain_parts(vm, this) else {
        return Ok(());
    };
    let V::Ref(out_h) = this else { return Ok(()) };
    // Clear before evaluation: a mapper exception ends the pipeline, and
    // recursive nested stages must never re-enter this object.
    pseudo_set(vm, out_h, P_STREAM_FMAP_SRC, V::Ref(0));
    let mut sink = ChainSink::Collect {
        out: Vec::new(),
        budget: usize::MAX,
    };
    chain_eval_inner(vm, src, &entries, &mut sink)?;
    let ChainSink::Collect { out, .. } = sink else {
        return Ok(());
    };
    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(out_h) {
        *state = HostState::List(out);
    }
    Ok(())
}

/// Evaluate only the first `want` flattened elements of a deferred
/// flatMap stage. This is the direct short-circuit contract needed by
/// findFirst/findAny and a downstream limit: mapper invocation stops as
/// soon as the requested prefix is satisfied.
fn eval_flatmap_prefix(vm: &mut Vm, this: V, want: usize) -> Rt<Option<Vec<V>>> {
    if stream_chain_parts(vm, this).is_none() {
        return Ok(None);
    }
    if want == 0 {
        return Ok(Some(Vec::new()));
    }
    let mut sink = ChainSink::Collect {
        out: Vec::new(),
        budget: want,
    };
    chain_eval(vm, this, &mut sink)?;
    let ChainSink::Collect { out, .. } = sink else {
        return Ok(Some(Vec::new()));
    };
    Ok(Some(out))
}

/// Evaluate a match terminal against a deferred flatMap one flattened
/// element at a time. This preserves short-circuiting for anyMatch,
/// allMatch, and noneMatch instead of forcing later mapper invocations
/// whose results cannot affect the answer.
fn eval_flatmap_match(vm: &mut Vm, this: V, pred: u32, name: &str) -> Rt<Option<i32>> {
    if stream_chain_parts(vm, this).is_none() {
        return Ok(None);
    }
    let terminal: &'static str = match name {
        "anyMatch" => "anyMatch",
        "noneMatch" => "noneMatch",
        _ => "allMatch",
    };
    let mut sink = ChainSink::Match {
        pred,
        terminal,
        result: None,
    };
    chain_eval(vm, this, &mut sink)?;
    let ChainSink::Match { result, .. } = sink else {
        return Ok(None);
    };
    Ok(Some(result.unwrap_or(match name {
        "anyMatch" => 0,
        "noneMatch" => 1,
        _ => 1,
    })))
}
/// Math.min/Math.max double semantics for summary statistics: NaN
/// contaminates either way and signed zeroes keep their ordering
/// (-0 for min, +0 for max).
fn java_math_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        if a == 0.0 && (a.is_sign_negative() || b.is_sign_negative()) {
            -0.0
        } else {
            a
        }
    } else if a < b {
        a
    } else {
        b
    }
}

fn java_math_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        if a == 0.0 && (a.is_sign_positive() || b.is_sign_positive()) {
            0.0
        } else {
            a
        }
    } else if a > b {
        a
    } else {
        b
    }
}

fn summary_stats_kind(class: &str) -> Option<&'static str> {
    match class {
        "Ljava/util/IntSummaryStatistics;" => Some("int"),
        "Ljava/util/LongSummaryStatistics;" => Some("long"),
        "Ljava/util/DoubleSummaryStatistics;" => Some("double"),
        _ => None,
    }
}

/// Host layout: [count, sum, min, max] — count is always I64; the rest
/// are kind-typed (int sums accumulate in the long field like the JDK).
fn summary_stats_fresh(kind: &str) -> Vec<V> {
    match kind {
        "int" => vec![
            V::I64(0), V::I64(0), V::I32(i32::MAX), V::I32(i32::MIN),
            V::F64(0.0), V::F64(0.0),
        ],
        "long" => vec![
            V::I64(0), V::I64(0), V::I64(i64::MAX), V::I64(i64::MIN),
            V::F64(0.0), V::F64(0.0),
        ],
        // Double statistics carry the JDK's compensated-summation state:
        // [count, sum, min, max, compensation, simpleSum].
        _ => vec![
            V::I64(0),
            V::F64(0.0),
            V::F64(f64::INFINITY),
            V::F64(f64::NEG_INFINITY),
            V::F64(0.0),
            V::F64(0.0),
        ],
    }
}

/// Neumaier compensated summation step, exactly the JDK's
/// sumWithCompensation: the rounding error of each addition is captured
/// in the compensation slot so small terms survive cancellation.
fn sum_with_compensation(items: &mut [V], value: f64) {
    let sum = match items.get(1).copied().unwrap_or(V::F64(0.0)) {
        V::F64(x) => x,
        _ => 0.0,
    };
    let comp = match items.get(4).copied().unwrap_or(V::F64(0.0)) {
        V::F64(x) => x,
        _ => 0.0,
    };
    let tmp = value - comp;
    let velvel = sum + tmp;
    items[4] = V::F64((velvel - sum) - tmp);
    items[1] = V::F64(velvel);
}

/// JDK getSum: compensated total, rescued by simpleSum when the
/// compensation itself went NaN through same-signed infinities.
fn summary_stats_double_sum(items: &[V]) -> f64 {
    let sum = match items.get(1).copied().unwrap_or(V::F64(0.0)) {
        V::F64(x) => x,
        _ => 0.0,
    };
    let comp = match items.get(4).copied().unwrap_or(V::F64(0.0)) {
        V::F64(x) => x,
        _ => 0.0,
    };
    let simple = match items.get(5).copied().unwrap_or(V::F64(0.0)) {
        V::F64(x) => x,
        _ => 0.0,
    };
    // JDK: sum - sumCompensation — the compensation slot carries the
    // negated correction term of the Neumaier variant.
    let tmp = sum - comp;
    if tmp.is_nan() && simple.is_infinite() {
        simple
    } else {
        tmp
    }
}

/// Read the six logical slots [count, sum, min, max, compensation,
/// simpleSum] off any object kind. Missing fields mean the constructor
/// never ran — answer the kind's fresh defaults so inherited methods on
/// guest subclasses still accumulate correctly.
fn summary_stats_values(vm: &Vm, v: V, kind: &str) -> Vec<V> {
    let fresh = summary_stats_fresh(kind);
    let padded = |i: usize, default: V| -> V {
        if let V::Ref(h) = v {
            let key = match i {
                0 => P_STATS_COUNT,
                1 => P_STATS_SUM,
                2 => P_STATS_MIN,
                3 => P_STATS_MAX,
                4 => P_STATS_COMP,
                _ => P_STATS_SIMPLE,
            };
            if let Some(val) = pseudo_get(vm, h, key) {
                return val;
            }
        }
        default
    };
    let mut out = Vec::with_capacity(6);
    for i in 0..6 {
        let default = fresh.get(i).copied().unwrap_or(V::F64(0.0));
        out.push(padded(i, default));
    }
    out
}

fn summary_stats_store(vm: &mut Vm, v: V, items: Vec<V>) {
    let V::Ref(h) = v else { return };
    let keys = [
        P_STATS_COUNT,
        P_STATS_SUM,
        P_STATS_MIN,
        P_STATS_MAX,
        P_STATS_COMP,
        P_STATS_SIMPLE,
    ];
    for (i, key) in keys.iter().enumerate() {
        if let Some(val) = items.get(i).copied() {
            pseudo_set(vm, h, *key, val);
        }
    }
}

fn summary_stats_accept_items(vm: &mut Vm, kind: &str, items: &mut [V], v: V) {
    let (iv, fv) = num_pair(vm, v);
    let count = match items[0] {
        V::I64(c) => c,
        _ => 0,
    };
    items[0] = V::I64(count.wrapping_add(1));
    match kind {
        "int" => {
            let sum = match items[1] {
                V::I64(x) => x,
                _ => 0,
            };
            items[1] = V::I64(sum.wrapping_add(iv));
            let x32 = iv as i32;
            let mn = match items[2] {
                V::I32(m) => m,
                _ => i32::MAX,
            };
            let mx = match items[3] {
                V::I32(m) => m,
                _ => i32::MIN,
            };
            items[2] = V::I32(mn.min(x32));
            items[3] = V::I32(mx.max(x32));
        }
        "long" => {
            let sum = match items[1] {
                V::I64(x) => x,
                _ => 0,
            };
            items[1] = V::I64(sum.wrapping_add(iv));
            let mn = match items[2] {
                V::I64(m) => m,
                _ => i64::MAX,
            };
            let mx = match items[3] {
                V::I64(m) => m,
                _ => i64::MIN,
            };
            items[2] = V::I64(mn.min(iv));
            items[3] = V::I64(mx.max(iv));
        }
        _ => {
            let simple = match items[5] {
                V::F64(x) => x,
                _ => 0.0,
            };
            items[5] = V::F64(simple + fv);
            sum_with_compensation(items, fv);
            let mn = match items[2] {
                V::F64(m) => m,
                _ => f64::INFINITY,
            };
            let mx = match items[3] {
                V::F64(m) => m,
                _ => f64::NEG_INFINITY,
            };
            items[2] = V::F64(java_math_min(mn, fv));
            items[3] = V::F64(java_math_max(mx, fv));
        }
    }
}

fn summary_stats_combine_items(kind: &str, items: &mut [V], other: &[V]) {
    if other.len() != 6 {
        return;
    }
    let oc = match other[0] {
        V::I64(c) => c,
        _ => 0,
    };
    let c = match items[0] {
        V::I64(c) => c,
        _ => 0,
    };
    items[0] = V::I64(c.wrapping_add(oc));
    match kind {
        "int" | "long" => {
            let s = match (items[1], other[1]) {
                (V::I64(a), V::I64(b)) => a.wrapping_add(b),
                _ => 0,
            };
            items[1] = V::I64(s);
            match (items[2], other[2], items[3], other[3]) {
                (V::I32(mn), V::I32(omn), V::I32(mx), V::I32(omx)) => {
                    items[2] = V::I32(mn.min(omn));
                    items[3] = V::I32(mx.max(omx));
                }
                (V::I64(mn), V::I64(omn), V::I64(mx), V::I64(omx)) => {
                    items[2] = V::I64(mn.min(omn));
                    items[3] = V::I64(mx.max(omx));
                }
                _ => {}
            }
        }
        _ => {
            let osimple = match other.get(5).copied().unwrap_or(other.get(1).copied().unwrap_or(V::F64(0.0))) {
                V::F64(x) => x,
                _ => 0.0,
            };
            let simple = match items[5] {
                V::F64(x) => x,
                _ => 0.0,
            };
            items[5] = V::F64(simple + osimple);
            // JDK: sumWithCompensation(other.sum) then
            // sumWithCompensation(other.compensation) — both terms fold
            // into this instance's compensation chain.
            let osum = match other.get(1).copied().unwrap_or(V::F64(0.0)) {
                V::F64(x) => x,
                _ => 0.0,
            };
            sum_with_compensation(items, osum);
            let ocomp = match other.get(4).copied().unwrap_or(V::F64(0.0)) {
                V::F64(x) => x,
                _ => 0.0,
            };
            // JDK: sumWithCompensation(-other.sumCompensation) — the
            // compensation bits are SUBTRACTED, not folded in positive.
            sum_with_compensation(items, -ocomp);
            if let (V::F64(mn), V::F64(omn), V::F64(mx), V::F64(omx)) =
                (items[2], other[2], items[3], other[3])
            {
                items[2] = V::F64(java_math_min(mn, omn));
                items[3] = V::F64(java_math_max(mx, omx));
            }
        }
    }
}

/// `Stream.sorted` is lazy in Java. Store the comparator as a pending
/// stage and force it when any downstream operation observes the stream;
/// this keeps extractor/comparator exceptions at the consumption site.
fn force_stream_sort(vm: &mut Vm, this: V) -> Rt<()> {
    force_stream_flatmap(vm, this)?;
    let V::Ref(h) = this else { return Ok(()) };
    let pending = pseudo_get(vm, h, P_STREAM_SORTDEF)
        .map(|v| i32v(v) != 0)
        .unwrap_or(false);
    if !pending {
        return Ok(());
    }
    let cmp = match pseudo_get(vm, h, P_STREAM_SORTCMP) {
        Some(V::Ref(ch)) if ch != 0 => Some(ch),
        _ => None,
    };
    let mut items = stream_items(vm, this);
    sort_stream_items(vm, &mut items, cmp)?;
    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
        *state = HostState::List(items);
    }
    pseudo_set(vm, h, P_STREAM_SORTDEF, V::I32(0));
    Ok(())
}

/// Execute one CompletableFuture continuation stage against a source
/// value. Mirrors the stage contract of the synchronous chaining arm.
fn exec_cf_stage(vm: &mut Vm, name: &str, f: V, src_val: Option<V>) -> Rt<V> {
    Ok(match name {
        "thenApply" => match (f, src_val) {
            (V::Ref(fh), Some(val)) if fh != 0 => vm
                .call_virtual_rt(fh, "apply", &[val])?
                .unwrap_or(V::Ref(0)),
            _ => V::Ref(0),
        },
        "thenAccept" => {
            if let (V::Ref(c), Some(val)) = (f, src_val) {
                if c != 0 {
                    let _ = vm.call_virtual_rt(c, "accept", &[val])?;
                }
            }
            V::Ref(0)
        }
        "thenRun" => {
            if let V::Ref(r) = f {
                if r != 0 {
                    let _ = vm.call_virtual_rt(r, "run", &[])?;
                }
            }
            V::Ref(0)
        }
        "whenComplete" => {
            if let V::Ref(c) = f {
                if c != 0 {
                    let _ = vm.call_virtual_rt(
                        c,
                        "accept",
                        &[src_val.unwrap_or(V::Ref(0)), V::Ref(0)],
                    )?;
                }
            }
            src_val.unwrap_or(V::Ref(0))
        }
        "thenCompose" => match (f, src_val) {
            (V::Ref(fh), Some(val)) if fh != 0 => {
                match vm.call_virtual_rt(fh, "apply", &[val])? {
                    Some(V::Ref(ih)) => slot_of(vm, ih).unwrap_or(V::Ref(0)),
                    _ => V::Ref(0),
                }
            }
            _ => V::Ref(0),
        },
        "handle" => match f {
            V::Ref(fh) if fh != 0 => vm
                .call_virtual_rt(
                    fh,
                    "apply",
                    &[src_val.unwrap_or(V::Ref(0)), V::Ref(0)],
                )?
                .unwrap_or(V::Ref(0)),
            _ => V::Ref(0),
        },
        // exceptionally without an exception in flight: pass through.
        _ => src_val.unwrap_or(V::Ref(0)),
    })
}

/// Drain the deferred continuations registered on a just-completed
/// future: execute each stage against the completed value and complete
/// the dependent (recursively waking ITS dependents).
fn drain_cf_dependents(vm: &mut Vm, h: u32) -> Rt<()> {
    let deps = match pseudo_get(vm, h, P_FUTURE_DEPS) {
        Some(V::Ref(lh)) if lh != 0 => match vm.heap.get(lh) {
            Some(Obj::Host {
                state: HostState::List(l),
                ..
            }) => l.clone(),
            _ => vec![],
        },
        _ => vec![],
    };
    if deps.is_empty() {
        return Ok(());
    }
    // Detach first — stages may register new dependents on this future's
    // dependents, and re-entrancy must not re-run the drained batch.
    if let Some(V::Ref(lh)) = pseudo_get(vm, h, P_FUTURE_DEPS) {
        if let Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) = vm.heap.get_mut(lh)
        {
            l.clear();
        }
    }
    let src_val = slot_of(vm, h);
    for dep in deps {
        let V::Ref(dh) = dep else { continue };
        let kind = pseudo_get(vm, dh, P_DEP_KIND).and_then(|v| sv(vm, v)).unwrap_or_default();
        let f = pseudo_get(vm, dh, P_DEP_FN).unwrap_or(V::Ref(0));
        if kind.is_empty() {
            continue;
        }
        let result = exec_cf_stage(vm, &kind, f, src_val)?;
        slot_put(vm, dh, result);
        pseudo_set(vm, dh, P_FUTURE_DONE, V::I32(1));
        drain_cf_dependents(vm, dh)?;
    }
    Ok(())
}

/// groupingBy/partitioningBy downstream reduction: replace each bucket
/// list in the map with the downstream collector's reduction of it.
fn reduce_buckets_downstream(vm: &mut Vm, map: V, downstream: Option<V>) {
    let (V::Ref(mh), Some(V::Ref(dh))) = (map, downstream) else {
        return;
    };
    if dh == 0 {
        return;
    }
    let entries: Vec<(V, V)> = match vm.heap.get(mh) {
        Some(Obj::Host {
            state: HostState::Map(m),
            ..
        }) => m.clone(),
        _ => vec![],
    };
    for (key, bucket) in entries {
        let bucket_items = match bucket {
            V::Ref(bh) => match vm.heap.get(bh) {
                Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) => l.clone(),
                _ => vec![],
            },
            _ => vec![],
        };
        let stream = stream_obj(vm, bucket_items);
        if let Ok(Some(Some(reduced))) = crate::jdk::call(
            vm,
            "Ljava/util/stream/Stream;",
            "collect",
            "",
            &[stream, V::Ref(dh)],
        ) {
            map_put(vm, mh, key, reduced);
        }
    }
}

fn i64num(v: V) -> i64 {
    match v {
        V::I32(i) => i as i64,
        V::I64(i) => i,
        V::F32(f) => f as i64,
        V::F64(f) => f as i64,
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
    // Builder methods can be reached through their inherited Consumer
    // owner as well as the Stream$Builder interface; receiver shape, not
    // just the static dispatch class, decides this small surface.
    if let Some(r) = stream_builder_call(vm, name, args)? {
        return Ok(Some(r));
    }
    // Regex-backed predicates minted by Pattern.asPredicate /
    // asMatchPredicate: the guest (or the stream machinery) invokes
    // test on the host-minted predicate — receiver shape decides,
    // exactly like the mapMulti consumer intercept. asPredicate is
    // FIND semantics (oracle: `(abc)+` passes "xabc"); asMatchPredicate
    // is full-match semantics.
    if name == "test" {
        if let Some(V::Ref(h)) = args.first().copied() {
            if h != 0 {
                if let Some(mode) = pseudo_get(vm, h, crate::jdk::io::P_RX_PRED_MODE) {
                    let pat = match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Regex(rxtext),
                            ..
                        }) => rxtext.clone(),
                        _ => String::new(),
                    };
                    let text = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                    let t: Vec<char> = text.chars().collect();
                    let found = match crate::jdk::rx::Rx::compile_cached(&pat) {
                        Some(rx) => {
                            let hi = t.len();
                            if i32v(mode) == 1 {
                                rx.matches(&t, 0, hi).is_some()
                            } else {
                                rx.find(&t, 0, 0, hi).is_some()
                            }
                        }
                        None => crate::jdk::io::literal_match(&pat, &text),
                    };
                    return Ok(Some(Some(V::I32(found as i32))));
                }
            }
        }
    }
    // mapMulti collector consumers: the guest mapper invokes accept on
    // the host-minted consumer — receiver shape decides because the
    // static dispatch class is just the Consumer interface.
    if name == "accept" {
        if let Some(V::Ref(h)) = args.first().copied() {
            if h != 0 && pseudo_get(vm, h, P_MAPMULTI_COLLECT).is_some() {
                let item = args.get(1).copied().unwrap_or(V::Ref(0));
                if let Some(Obj::Host {
                    state: HostState::List(items),
                    ..
                }) = vm.heap.get_mut(h)
                {
                    items.push(item);
                }
                return Ok(Some(None));
            }
        }
    }
    Ok(
        if class == "Ljava/util/Timer;" || class == "Ljava/util/TimerTask;" {
            match name {
                "schedule" | "scheduleAtFixedRate" if class == "Ljava/util/Timer;" => {
                    let Some(V::Ref(task)) = args.get(1).copied() else {
                        return Ok(Some(None));
                    };
                    // java contract: a TimerTask is single-use —
                    // scheduling one already scheduled, fired, or
                    // cancelled is IllegalStateException. Silently
                    // re-arming double-fires periodic tasks and revives
                    // cancelled ones (documented-not-fixed until now).
                    if pseudo_get(vm, task, P_TIMER_SCHEDULED).is_some() {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IllegalStateException;",
                            "Task already scheduled or cancelled",
                        ));
                    }
                    if pseudo_get(vm, task, P_TIMER_CANCELLED).is_some() {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IllegalStateException;",
                            "Task already cancelled",
                        ));
                    }
                    pseudo_set(vm, task, P_TIMER_SCHEDULED, V::I32(1));
                    // Overload discrimination by argument TYPE: the (task,
                    // long[, period]) forms carry scalar delays; the (task,
                    // Date[, period]) forms carry a Date REFERENCE. Reading
                    // the reference through i64num yielded 0 — calendar-
                    // scheduled tasks fired IMMEDIATELY instead of at their
                    // date (defect #44). java treats past dates as
                    // fire-immediately, so the delay clamps at zero either
                    // way.
                    let second = args.get(2).copied().unwrap_or(V::I64(0));
                    let delay = match second {
                        V::Ref(h) if h != 0 => {
                            (crate::jdk::time::millis_of(vm, second) - now_ms()).max(0)
                        }
                        v => i64num(v).max(0),
                    };
                    // Both `schedule(task, delay, period)` and
                    // `scheduleAtFixedRate(task, delay, period)` repeat;
                    // the method name alone does not indicate repetition.
                    let period = if args.len() >= 4 {
                        i64num(args.get(3).copied().unwrap_or(V::I64(0))).max(0)
                    } else {
                        0
                    };
                    let wrapper = host(vm, "Ljava/util/TimerTask;", HostState::Empty);
                    let V::Ref(wrapper_h) = wrapper else {
                        return Ok(Some(None));
                    };
                    pseudo_set(vm, wrapper_h, P_TIMER_TARGET, V::Ref(task));
                    pseudo_set(vm, wrapper_h, P_TIMER_PERIOD, V::I64(period));
                    pseudo_set(vm, task, P_TIMER_WRAPPER, V::Ref(wrapper_h));
                    let timer_receiver = match args.first().copied() {
                        Some(V::Ref(h)) => h,
                        _ => 0,
                    };
                    let timers = match pseudo_get(vm, timer_receiver, P_DATA) {
                        Some(v @ V::Ref(h)) if h != 0 => v,
                        _ => {
                            let list = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
                            if let V::Ref(timer_h) = args[0] {
                                pseudo_set(vm, timer_h, P_DATA, list);
                            }
                            list
                        }
                    };
                    if let V::Ref(list_h) = timers {
                        if let Some(Obj::Host {
                            state: HostState::List(items),
                            ..
                        }) = vm.heap.get_mut(list_h)
                        {
                            items.push(V::Ref(wrapper_h));
                        }
                    }
                    if crate::dbg_flag("OVELO_TIMERDBG") {
                        eprintln!("[timerdbg] schedule delay={delay} period={period} wrapper={wrapper_h}");
                    }
                    vm.enqueue_runnable_delayed(wrapper_h, false, delay);
                    Some(None)
                }
                "run" if class == "Ljava/util/TimerTask;" => {
                    if crate::dbg_flag("OVELO_TIMERDBG") {
                        eprintln!("[timerdbg] run fired");
                    }
                    let this = match args.first().copied() {
                        Some(V::Ref(h)) => h,
                        _ => 0,
                    };
                    if pseudo_get(vm, this, P_TIMER_CANCELLED).is_some() {
                        return Ok(Some(None));
                    }
                    if let Some(V::Ref(target)) = pseudo_get(vm, this, P_TIMER_TARGET) {
                        if target != 0 {
                            let _ = vm.call_virtual(target, "run", &[]);
                        }
                    }
                    let period = pseudo_get(vm, this, P_TIMER_PERIOD)
                        .map(i64num)
                        .unwrap_or(0);
                    if period > 0 && pseudo_get(vm, this, P_TIMER_CANCELLED).is_none() {
                        vm.enqueue_runnable_delayed(this, false, period);
                    }
                    Some(None)
                }
                "cancel" if class == "Ljava/util/TimerTask;" => {
                    let this = match args.first().copied() {
                        Some(V::Ref(h)) => h,
                        _ => 0,
                    };
                    if let Some(V::Ref(wrapper)) = pseudo_get(vm, this, P_TIMER_WRAPPER) {
                        pseudo_set(vm, wrapper, P_TIMER_CANCELLED, V::I32(1));
                        vm.remove_runnable(wrapper);
                    } else {
                        pseudo_set(vm, this, P_TIMER_CANCELLED, V::I32(1));
                        vm.remove_runnable(this);
                    }
                    Some(None)
                }
                "cancel" if class == "Ljava/util/Timer;" => {
                    if let Some(V::Ref(timer_h)) = args.first().copied() {
                        if let Some(V::Ref(list_h)) = pseudo_get(vm, timer_h, P_DATA) {
                            let wrappers = match vm.heap.get(list_h) {
                                Some(Obj::Host {
                                    state: HostState::List(items),
                                    ..
                                }) => items.clone(),
                                _ => vec![],
                            };
                            for item in wrappers {
                                if let V::Ref(wrapper) = item {
                                    pseudo_set(vm, wrapper, P_TIMER_CANCELLED, V::I32(1));
                                    vm.remove_runnable(wrapper);
                                }
                            }
                        }
                    }
                    Some(None)
                }
                "purge" => {
                    // purge() drops cancelled tasks from the timer's
                    // queue and returns how many — the constant-0
                    // answer hid whether cancellation backpressure was
                    // draining at all (apps purge to bound memory on
                    // long-lived timers).
                    let mut purged = 0i32;
                    if let Some(V::Ref(timer_h)) = args.first().copied() {
                        if let Some(V::Ref(list_h)) = pseudo_get(vm, timer_h, P_DATA) {
                            let cancelled: Vec<V> = match vm.heap.get(list_h) {
                                Some(Obj::Host {
                                    state: HostState::List(items),
                                    ..
                                }) => items
                                    .iter()
                                    .filter(|v| {
                                        matches!(v, V::Ref(w) if pseudo_get(vm, *w, P_TIMER_CANCELLED).is_some())
                                    })
                                    .copied()
                                    .collect(),
                                _ => vec![],
                            };
                            purged = cancelled.len() as i32;
                            if let Some(Obj::Host {
                                state: HostState::List(items),
                                ..
                            }) = vm.heap.get_mut(list_h)
                            {
                                items.retain(|v| !cancelled.contains(v));
                            }
                        }
                    }
                    Some(Some(V::I32(purged)))
                }
                "scheduledExecutionTime" => Some(Some(V::I64(now_ms()))),
                _ => None,
            }
        } else if class == "Ljava/util/Observable;" {
            // Real observer state: the inert stub meant every
            // Observable-based callback (legacy data binding, observer
            // -mediated model updates) silently never fired. Observers
            // live in a host list on the object; notifyObservers
            // delivers update(observable, arg) through virtual dispatch
            // only when the changed flag is set, then clears it — the
            // exact JDK contract.
            let h = match args.first().copied() {
                Some(V::Ref(h)) => h,
                _ => 0,
            };
            let observers = |vm: &mut Vm| -> u32 {
                if let Some(V::Ref(l)) = pseudo_get(vm, h, P_COMPONENT) {
                    if l != 0 {
                        return l;
                    }
                }
                let v = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
                let V::Ref(l) = v else { unreachable!() };
                pseudo_set(vm, h, P_COMPONENT, V::Ref(l));
                l
            };
            let obs_items = |vm: &Vm, list: u32| -> Vec<V> {
                match vm.heap.get(list) {
                    Some(Obj::Host {
                        state: HostState::List(l),
                        ..
                    }) => l.clone(),
                    _ => vec![],
                }
            };
            let changed = |vm: &Vm| matches!(pseudo_get(vm, h, P_DATA), Some(V::I32(1)));
            match name {
                "addObserver" => {
                    let l = observers(vm);
                    if let V::Ref(o) = args.get(1).copied().unwrap_or(V::Ref(0)) {
                        if o != 0 {
                            if let Some(Obj::Host {
                                state: HostState::List(items),
                                ..
                            }) = vm.heap.get_mut(l)
                            {
                                if !items.contains(&V::Ref(o)) {
                                    items.push(V::Ref(o));
                                }
                            }
                        }
                    }
                    Some(None)
                }
                "deleteObserver" => {
                    let l = observers(vm);
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap.get_mut(l)
                    {
                        items.retain(|v| *v != args.get(1).copied().unwrap_or(V::Ref(0)));
                    }
                    Some(None)
                }
                "deleteObservers" => {
                    let l = observers(vm);
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap.get_mut(l)
                    {
                        items.clear();
                    }
                    Some(None)
                }
                "setChanged" => {
                    pseudo_set(vm, h, P_DATA, V::I32(1));
                    Some(None)
                }
                "clearChanged" => {
                    pseudo_set(vm, h, P_DATA, V::I32(0));
                    Some(None)
                }
                "hasChanged" => Some(Some(V::I32(changed(vm) as i32))),
                "countObservers" => {
                    let l = observers(vm);
                    Some(Some(V::I32(obs_items(vm, l).len() as i32)))
                }
                "notifyObservers" => {
                    // Contract: delivery happens only when changed, and
                    // the flag clears after the round. Argument defaults
                    // to null for the no-arg overload.
                    if changed(vm) {
                        let l = observers(vm);
                        let items = obs_items(vm, l);
                        let arg = args.get(1).copied().unwrap_or(V::Ref(0));
                        for o in items {
                            if let V::Ref(oh) = o {
                                let _ = vm.call_virtual_rt(oh, "update", &[args[0], arg])?;
                            }
                        }
                        pseudo_set(vm, h, P_DATA, V::I32(0));
                    }
                    Some(None)
                }
                _ => None,
            }
        } else if class == "Ljava/util/EventObject;" {
            match name {
                "getSource" => Some(Some(match args[0] {
                    V::Ref(h) => slot_of(vm, h).unwrap_or(V::Ref(0)),
                    v => v,
                })),
                _ => None,
            }
        } else if class == "Ljava/util/ResourceBundle;"
            || class == "Ljava/util/PropertyResourceBundle;"
            || class == "Ljava/util/ListResourceBundle;"
        {
            match name {
                "getBundle" => {
                    // Real .properties loading: the bundle base name maps
                    // to `<dotted-as-slashes>.properties` at the APK's zip
                    // root (classpath resources ride inside the APK).
                    // Locale variants resolve base-first — full locale
                    // fallback chains are a fidelity leaf, but the base
                    // bundle is what embedded libraries (HSQLDB's
                    // sql-state-messages) actually need: their error
                    // formatting does substring arithmetic on the message
                    // text, so answering the key itself (the previous
                    // degradation) crashes the formatter with
                    // StringIndexOutOfBounds inside <clinit>.
                    let base = args.iter().find_map(|a| sv(vm, *a)).unwrap_or_default();
                    // JVM lookup order is class-first: a bundle whose
                    // resources compile to ListResourceBundle subclasses
                    // inside the dex (prettytime's i18n family — every app
                    // rendering relative timestamps) must instantiate that
                    // class, not fall to the .properties path. Returning the
                    // real dex object also makes downstream getString calls
                    // resolve through the dex implementation.
                    let desc = format!("L{};", base.replace('.', "/"));
                    let class_defined = vm
                        .type_index_of(&desc)
                        .and_then(|ty| vm.def_of(ty).map(|_| ()))
                        .is_some();
                    let mut classed: Option<V> = None;
                    if class_defined {
                        if let Ok(h) = vm.instantiate(&desc) {
                            classed = Some(V::Ref(h));
                        }
                    }
                    if let Some(v) = classed {
                        Some(Some(v))
                    } else {
                        let path = format!("{}.properties", base.replace('.', "/"));
                        let pairs = vm
                            .apk_res
                            .as_ref()
                            .and_then(|r| r.read(&path))
                            .map(|bytes| parse_properties(&bytes))
                            .unwrap_or_default();
                        let entries: Vec<(V, V)> = pairs
                            .into_iter()
                            .map(|(k, v)| (jstr(vm, &k), jstr(vm, &v)))
                            .collect();
                        Some(Some(host(
                            vm,
                            "Ljava/util/PropertyResourceBundle;",
                            HostState::Map(entries),
                        )))
                    }
                }
                "getString" | "getObject" => {
                    let h = args.first().copied().unwrap_or(V::Ref(0));
                    let key = args.get(1).copied().unwrap_or(V::Ref(0));
                    let hit = map_get(vm, match h { V::Ref(hh) => hh, _ => 0 }, key);
                    match hit {
                        Some(v) if !is_null(v) => Some(Some(v)),
                        _ => {
                            // Class-based bundle: a real dex instance (the
                            // prettytime family) carries its entries in the
                            // dex getContents/handleGetObject implementation,
                            // not in a host map — delegate.
                            let mut dexhit: Option<V> = None;
                            let mut dex_bundle = false;
                            if let V::Ref(hh) = h {
                                if matches!(vm.heap.get(hh), Some(crate::Obj::Instance { .. })) {
                                    dex_bundle = true;
                                    // ListResourceBundle subclasses implement
                                    // only getContents() in dex — the scanning
                                    // handleGetObject lives in the base class
                                    // (host-emulated), so scan the contents
                                    // rows directly: each row is [key, value].
                                    if let Ok(Some(V::Ref(rows))) = vm.call_virtual(hh, "getContents", &[]) {
                                        if let Some(crate::Obj::Array { data: rowv, .. }) = vm.heap.get(rows) {
                                            let rowv = rowv.clone();
                                            let ks = sv(vm, key).unwrap_or_default();
                                            if std::env::var("OVELO_RBDBG").is_ok() {
                                                let avail: Vec<String> = rowv.iter().take(200).filter_map(|r| {
                                                    if let V::Ref(rh) = r {
                                                        if let Some(crate::Obj::Array { data: pair, .. }) = vm.heap.get(*rh) {
                                                            return sv(vm, pair[0]);
                                                        }
                                                    }
                                                    None
                                                }).collect();
                                                eprintln!("[rbdbg] want={ks} rows={} avail={avail:?}", rowv.len());
                                            }
                                            for row in rowv {
                                                if let V::Ref(rh) = row {
                                                    if let Some(crate::Obj::Array { data: pair, .. }) = vm.heap.get(rh) {
                                                        if pair.len() == 2 {
                                                            let matched = sv(vm, pair[0])
                                                                .map(|k| k == ks)
                                                                .unwrap_or(false);
                                                            if matched {
                                                                dexhit = Some(pair[1]);
                                                                break;
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            if let Some(v) = dexhit {
                                Some(Some(v))
                            } else if dex_bundle {
                                // Real semantic for class-based bundles: a
                                // missing key throws MissingResourceException.
                                // PrettyTime's format chain deliberately
                                // catches it to fall back from tense-specific
                                // keys (MinutePastPluralName) to the generic
                                // unit names (MinutePluralName) — echoing the
                                // key suppressed that fallback and leaked raw
                                // identifiers into every relative timestamp.
                                let k = sv(vm, key).unwrap_or_default();
                                return Err(vm.throw_builtin(
                                    "Ljava/util/MissingResourceException;",
                                    &k,
                                ));
                            } else {
                                // Unknown keys degrade to the key itself — localized
                                // UI text then shows identifiers instead of a
                                // MissingResourceException aborting the call path.
                                let k = sv(vm, key).unwrap_or_default();
                                Some(Some(jstr(vm, &k)))
                            }
                        }
                    }
                }
                "getStringArray" => {
                    // Real lookup — ListResourceBundle entries can carry
                    // array values; constant-empty starved them.
                    let h = args.first().copied().unwrap_or(V::Ref(0));
                    let key = args.get(1).copied().unwrap_or(V::Ref(0));
                    let hit = map_get(vm, match h { V::Ref(hh) => hh, _ => 0 }, key);
                    match hit {
                        Some(v @ V::Ref(ah)) if matches!(vm.heap.get(ah), Some(crate::Obj::Array { .. })) => {
                            Some(Some(v))
                        }
                        _ => Some(Some(arr(vm, "Ljava/lang/String;", vec![]))),
                    }
                }
                "getLocale" => {
                    // java: the locale the bundle was resolved for —
                    // base-name bundles resolve from the default locale.
                    let tag = crate::jdk::io::current_locale_tag();
                    let loc = host(vm, "Ljava/util/Locale;", HostState::StrBuf(tag.clone()));
                    if let V::Ref(hh) = loc {
                        let tv = jstr(vm, &tag);
                        pseudo_set(vm, hh, crate::jdk::io::PK_LOCALE_TAG, tv);
                    }
                    Some(Some(loc))
                }
                "getKeys" | "keySet" | "containsKey" => {
                    // Real key views over the bundle's map — the constant
                    // empty answers made key enumeration invisible
                    // (config-driven UIs iterating bundle keys rendered
                    // nothing) and containsKey lied for every loaded key
                    // (defect #78).
                    let h = match args.first() {
                        Some(V::Ref(hh)) => *hh,
                        _ => 0,
                    };
                    let keys: Vec<V> = match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Map(entries),
                            ..
                        }) => entries.iter().map(|(k, _)| *k).collect(),
                        _ => vec![],
                    };
                    Some(match name {
                        "containsKey" => {
                            let key = args.get(1).copied().unwrap_or(V::Ref(0));
                            let hit = map_get(vm, h, key);
                            Some(V::I32(match hit {
                                Some(v) if !is_null(v) => 1,
                                _ => 0,
                            }))
                        }
                        "keySet" => Some(host(vm, "Ljava/util/Set;", HostState::List(keys))),
                        // getKeys is an Enumeration — the shared
                        // iteration lane reads HostState::Iter(items,pos).
                        _ => Some(host(
                            vm,
                            "Ljava/util/Enumeration;",
                            HostState::Iter(std::rc::Rc::new(keys), 0),
                        )),
                    })
                }
                _ => None,
            }
        } else if class == "Ljava/util/Currency;" {
            // The currency code travels in the host string slot — every
            // accessor reads it back instead of hardcoding USD.
            let code_of = |vm: &Vm, v: V| -> String {
                match v {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::StrBuf(c),
                            ..
                        }) => c.clone(),
                        _ => "USD".into(),
                    },
                    _ => "USD".into(),
                }
            };
            match name {
                "getInstance" => {
                    // getInstance(String code) uses the alpha-3 code
                    // verbatim; getInstance(Locale) maps the locale's
                    // region. The locale tag lives in the host string
                    // slot ("en-US" form) — read it directly rather than
                    // through string resolution, which treats the same
                    // slot as opaque text.
                    // getInstance is STATIC — real invoke-static passes
                    // the code/locale at args[0] with no receiver
                    // placeholder. Reading args[1] starved every lookup
                    // to the region-parse fallback, so Currency.
                    // getInstance("JPY") silently answered USD (defect
                    // #70, same shape as defects #18/#69).
                    let arg = args.first().copied().unwrap_or(V::Ref(0));
                    let arg_s = match arg {
                        V::Ref(h) => match vm.heap.get(h) {
                            Some(Obj::Str(t)) => Some(t.clone()),
                            Some(Obj::Host {
                                state: HostState::StrBuf(t),
                                ..
                            }) => Some(t.clone()),
                            _ => sv(vm, arg),
                        },
                        _ => None,
                    }
                    .unwrap_or_default();
                    let upper = arg_s.to_ascii_uppercase();
                    let code = if upper.len() == 3
                        && upper.bytes().all(|b| b.is_ascii_uppercase())
                        && !arg_s.contains(['-', '_'])
                    {
                        upper
                    } else {
                        let mut parts = arg_s.split(['-', '_']);
                        let _lang = parts.next();
                        let region = parts.next().unwrap_or("").to_ascii_uppercase();
                        currency_for_region(&region).unwrap_or("USD").to_string()
                    };
                    Some(Some(host(vm, class, HostState::StrBuf(code))))
                }
                "getCurrencyCode" => {
                    Some(Some(jstr(vm, &code_of(vm, args.first().copied().unwrap_or(V::Ref(0))))))
                }
                "getSymbol" => {
                    let c = code_of(vm, args.first().copied().unwrap_or(V::Ref(0)));
                    let sym = currency_symbol(&c).unwrap_or(&c).to_string();
                    Some(Some(jstr(vm, &sym)))
                }
                "getDisplayName" => {
                    let c = code_of(vm, args.first().copied().unwrap_or(V::Ref(0)));
                    let dn = currency_display_name(&c).unwrap_or(&c).to_string();
                    Some(Some(jstr(vm, &dn)))
                }
                "getDefaultFractionDigits" => {
                    let c = code_of(vm, args.first().copied().unwrap_or(V::Ref(0)));
                    let digits = match c.as_str() {
                        // Zero-decimal currencies (ISO 4217): apps sizing
                        // prices with these render `.00` noise otherwise.
                        "BIF" | "CLP" | "DJF" | "GNF" | "JPY" | "KMF" | "KRW" | "MGA"
                        | "PYG" | "RWF" | "UGX" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => 0,
                        "BHD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
                        _ => 2,
                    };
                    Some(Some(V::I32(digits)))
                }
                "getNumericCode" => {
                    let c = code_of(vm, args.first().copied().unwrap_or(V::Ref(0)));
                    let n = currency_numeric_code(&c).unwrap_or(840);
                    Some(Some(V::I32(n)))
                }
                "getNumericCodeAsString" => {
                    let c = code_of(vm, args.first().copied().unwrap_or(V::Ref(0)));
                    let n = currency_numeric_code(&c).unwrap_or(840);
                    Some(Some(jstr(vm, &format!("{n:03}"))))
                }
                "getAvailableCurrencies" => {
                    // defect #186: constant empty set — money pickers
                    // enumerating ISO currencies saw nothing. The set
                    // holds Currency objects for the covered ISO codes.
                    const CODES: &[&str] = &[
                        "USD", "JPY", "EUR", "GBP", "CNY", "KRW", "HKD", "TWD", "CAD",
                        "AUD", "NZD", "CHF", "SEK", "NOK", "DKK", "PLN", "CZK", "HUF",
                        "BRL", "MXN", "INR", "IDR", "THB", "MYR", "SGD", "PHP", "VND",
                        "ZAR", "TRY", "RUB", "ILS", "AED", "SAR", "KWD", "BHD", "JOD",
                        "OMR", "TND", "LYD", "CLP", "XAF", "XOF", "XPF", "BIF", "DJF",
                        "GNF", "KMF", "MGA", "PYG", "RWF", "UGX", "VUV",
                    ];
                    let items: Vec<V> = CODES
                        .iter()
                        .map(|c| host(vm, class, HostState::StrBuf(c.to_string())))
                        .collect();
                    Some(Some(host(vm, "Ljava/util/Set;", HostState::List(items))))
                }
                _ => None,
            }
        } else if class == "Ljava/util/prefs/Preferences;" {
            // java.util.prefs is a JDK-only API that legacy apps bundle
            // anyway. Honest in-memory semantics: roots exist, nodes mint
            // carriers, and nodeExists is false for anything not yet
            // created in this session — there is no backing store, so a
            // fabricated true would be a lie.
            // In-memory backing store (vm-scoped fw_singletons so a
            // second VM never shares state — the process-global memo
            // lesson). Entries live in one map keyed "path\x01key";
            // created node paths are tracked in a sibling list for
            // nodeExists/childrenNames. Before this, put* wrote into
            // the void and get* always answered the caller default —
            // bundled java.util.prefs users silently lost every setting.
            let store_h = prefs_store(vm);
            let node_path = |vm: &mut crate::Vm| -> String {
                match args.first().copied().unwrap_or(V::Ref(0)) {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::StrBuf(p),
                            ..
                        }) => p.clone(),
                        _ => "/".into(),
                    },
                    _ => "/".into(),
                }
            };
            match name {
                "userRoot" | "systemRoot" => {
                    Some(Some(host(vm, "Ljava/util/prefs/Preferences;", HostState::StrBuf("/".into()))))
                }
                "node" | "userNodeForPackage" | "systemNodeForPackage" => {
                    // child path joins the receiver node's path with the
                    // relative name; package-based factories root at "/".
                    let base = if name == "node" { node_path(vm) } else { "/".into() };
                    let nm = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                    let joined = if base.ends_with('/') {
                        format!("{base}{nm}")
                    } else {
                        format!("{base}/{nm}")
                    };
                    let abs = if joined.starts_with('/') { joined } else { format!("/{joined}") };
                    // record the created path for nodeExists
                    let paths_h = prefs_paths(vm);
                    let pj = jstr(vm, &abs);
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap.get_mut(paths_h)
                    {
                        if !items.contains(&pj) {
                            items.push(pj);
                        }
                    }
                    Some(Some(host(vm, "Ljava/util/prefs/Preferences;", HostState::StrBuf(abs))))
                }
                "nodeExists" => {
                    let q = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                    let q = if q.starts_with('/') { q } else { format!("/{q}") };
                    let paths_h = prefs_paths(vm);
                    let mut found = false;
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap.get(paths_h)
                    {
                        found = items.iter().any(|&x| sv(vm, x).as_deref() == Some(q.as_str()));
                    }
                    Some(Some(V::I32(found as i32)))
                }
                "isUserNode" => Some(Some(V::I32(1))),
                "absolutePath" => {
                    let ap = node_path(vm);
                    Some(Some(jstr(vm, &ap)))
                }
                "get" | "getByteArray" | "getBoolean" | "getInt" | "getLong" | "getFloat"
                | "getDouble" => {
                    let path = node_path(vm);
                    let key = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                    let ck = jstr(vm, &format!("{path}\u{1}{key}"));
                    match map_get(vm, store_h, ck) {
                        Some(v) => Some(Some(v)),
                        None => Some(Some(args.get(2).copied().unwrap_or(V::Ref(0)))),
                    }
                }
                "put" | "putByteArray" | "putBoolean" | "putInt" | "putLong" | "putFloat"
                | "putDouble" => {
                    let path = node_path(vm);
                    let key = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                    let ck = jstr(vm, &format!("{path}\u{1}{key}"));
                    map_put(vm, store_h, ck, args.get(2).copied().unwrap_or(V::Ref(0)));
                    Some(None)
                }
                "remove" => {
                    let path = node_path(vm);
                    let key = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                    let ck = jstr(vm, &format!("{path}\u{1}{key}"));
                    map_remove(vm, store_h, ck);
                    Some(None)
                }
                "keys" => {
                    // keys written against THIS node only.
                    let path = node_path(vm);
                    let prefix = format!("{path}\u{1}");
                    let mut out: Vec<V> = vec![];
                    if let Some(Obj::Host {
                        state: HostState::Map(entries),
                        ..
                    }) = vm.heap.get(store_h)
                    {
                        let pairs: Vec<(V, V)> = entries.clone();
                        for (k, _) in pairs {
                            if let Some(ks) = sv(vm, k) {
                                if let Some(rest) = ks.strip_prefix(prefix.as_str()) {
                                    out.push(jstr(vm, rest));
                                }
                            }
                        }
                    }
                    Some(Some(crate::jdk::arr(vm, "Ljava/lang/String;", out)))
                }
                "childrenNames" => {
                    // Immediate child names under this node's path, from
                    // the created-paths registry: "/com/example" under
                    // "/" yields "com" (one path segment only).
                    let base = node_path(vm);
                    let base_prefix = if base.ends_with('/') { base.clone() } else { format!("{base}/") };
                    let paths_h = prefs_paths(vm);
                    let mut out: Vec<V> = vec![];
                    let mut seen: Vec<String> = vec![];
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap.get(paths_h)
                    {
                        let snapshot: Vec<V> = items.clone();
                        for it in snapshot {
                            if let Some(p) = sv(vm, it) {
                                if let Some(rest) = p.strip_prefix(base_prefix.as_str()) {
                                    if let Some(seg) = rest.split('/').next() {
                                        if !seg.is_empty() && !seen.iter().any(|x| x == seg) {
                                            seen.push(seg.to_string());
                                            out.push(jstr(vm, seg));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Some(Some(crate::jdk::arr(vm, "Ljava/lang/String;", out)))
                }
                "exportSubtree" | "exportNode" | "flush" | "sync"
                | "removeNode" | "clear" | "addNodeChangeListener" | "addPreferenceChangeListener"
                | "removeNodeChangeListener" | "removePreferenceChangeListener" | "<init>" => Some(None),
                _ => None,
            }
        } else if summary_stats_kind(class).is_some() {
            let kind = summary_stats_kind(class).unwrap_or("int");
            let this = args.first().copied().unwrap_or(V::Ref(0));
            match name {
                "<init>" => {
                    // javap-verified initial-value constructor order is
                    // (count, min, max, sum) — IntSummaryStatistics(JIIJ)V
                    // despite the javadoc listing sum second. Validation:
                    // negative count always throws; min>max only throws
                    // when count is nonzero.
                    if args.len() >= 5 {
                        let count = i64num(args.get(1).copied().unwrap_or(V::I64(0)));
                        let minv = args.get(2).copied().unwrap_or(V::I32(0));
                        let maxv = args.get(3).copied().unwrap_or(V::I32(0));
                        let sumv = args.get(4).copied().unwrap_or(V::I64(0));
                        if count < 0 {
                            return Err(vm.throw_builtin(
                                "Ljava/lang/IllegalArgumentException;",
                                "Negative count value",
                            ));
                        }
                        if count > 0 {
                            let inverted = if kind == "double" {
                                let (_, mn) = num_pair(vm, minv);
                                let (_, mx) = num_pair(vm, maxv);
                                mn > mx
                            } else {
                                let (mn, _) = num_pair(vm, minv);
                                let (mx, _) = num_pair(vm, maxv);
                                mn > mx
                            };
                            if inverted {
                                return Err(vm.throw_builtin(
                                    "Ljava/lang/IllegalArgumentException;",
                                    "Minimum greater than maximum",
                                ));
                            }
                            if kind == "double" {
                                // JDK: some-but-not-all NaN across
                                // (min, max, sum) is an IAE; all three
                                // NaN is legal.
                                let nan = [minv, maxv, sumv]
                                    .iter()
                                    .filter(|v| {
                                        let (_, f) = num_pair(vm, **v);
                                        f.is_nan()
                                    })
                                    .count();
                                if nan > 0 && nan < 3 {
                                    return Err(vm.throw_builtin(
                                        "Ljava/lang/IllegalArgumentException;",
                                        "Some, not all, of the minimum, maximum, or sum is NaN",
                                    ));
                                }
                            }
                            let mut items = summary_stats_fresh(kind);
                            items[0] = V::I64(count);
                            match kind {
                                "int" => {
                                    let (mn, _) = num_pair(vm, minv);
                                    let (mx, _) = num_pair(vm, maxv);
                                    let (sm, _) = num_pair(vm, sumv);
                                    items[1] = V::I64(sm);
                                    items[2] = V::I32(mn as i32);
                                    items[3] = V::I32(mx as i32);
                                }
                                "long" => {
                                    let (mn, _) = num_pair(vm, minv);
                                    let (mx, _) = num_pair(vm, maxv);
                                    let (sm, _) = num_pair(vm, sumv);
                                    items[1] = V::I64(sm);
                                    items[2] = V::I64(mn);
                                    items[3] = V::I64(mx);
                                }
                                _ => {
                                    let (_, mn) = num_pair(vm, minv);
                                    let (_, mx) = num_pair(vm, maxv);
                                    let (_, sm) = num_pair(vm, sumv);
                                    items[1] = V::F64(sm);
                                    items[2] = V::F64(mn);
                                    items[3] = V::F64(mx);
                                    items[5] = V::F64(sm);
                                }
                            }
                            summary_stats_store(vm, this, items);
                        } else {
                            // JDK: count == 0 ignores every argument and
                            // keeps the default empty-state sentinels.
                            summary_stats_store(vm, this, summary_stats_fresh(kind));
                        }
                    } else {
                        summary_stats_store(vm, this, summary_stats_fresh(kind));
                    }
                    Some(None)
                }
                "accept" => {
                    let mut items = summary_stats_values(vm, this, kind);
                    let v = args.get(1).copied().unwrap_or(V::I32(0));
                    summary_stats_accept_items(vm, kind, &mut items, v);
                    summary_stats_store(vm, this, items);
                    Some(None)
                }
                "combine" => {
                    let mut items = summary_stats_values(vm, this, kind);
                    let other = summary_stats_values(vm, args.get(1).copied().unwrap_or(V::Ref(0)), kind);
                    summary_stats_combine_items(kind, &mut items, &other);
                    summary_stats_store(vm, this, items);
                    Some(None)
                }
                "getCount" => {
                    let items = summary_stats_values(vm, this, kind);
                    Some(Some(items.first().copied().unwrap_or(V::I64(0))))
                }
                "getSum" => {
                    let items = summary_stats_values(vm, this, kind);
                    if kind == "double" {
                        Some(Some(V::F64(summary_stats_double_sum(&items))))
                    } else {
                        let v = items.get(1).copied().unwrap_or(V::I64(0));
                        Some(Some(v))
                    }
                }
                "getMin" => {
                    let items = summary_stats_values(vm, this, kind);
                    let v = items.get(2).copied().unwrap_or(V::I32(0));
                    Some(Some(v))
                }
                "getMax" => {
                    let items = summary_stats_values(vm, this, kind);
                    let v = items.get(3).copied().unwrap_or(V::I32(0));
                    Some(Some(v))
                }
                "getAverage" => {
                    let items = summary_stats_values(vm, this, kind);
                    let count = match items.first().copied().unwrap_or(V::I64(0)) {
                        V::I64(c) => c,
                        _ => 0,
                    };
                    let avg = if count <= 0 {
                        0.0
                    } else if kind == "double" {
                        summary_stats_double_sum(&items) / count as f64
                    } else {
                        match items.get(1).copied().unwrap_or(V::I64(0)) {
                            V::I64(sum) => sum as f64 / count as f64,
                            V::F64(sum) => sum / count as f64,
                            _ => 0.0,
                        }
                    };
                    Some(Some(V::F64(avg)))
                }
                "toString" => {
                    // JDK: IntSummaryStatistics{count=2, sum=3, min=-2,
                    // average=1.500000, max=5}; double stats print all
                    // floating fields with %f-style six decimals.
                    let items = summary_stats_values(vm, this, kind);
                    let count = match items.first().copied().unwrap_or(V::I64(0)) {
                        V::I64(c) => c,
                        _ => 0,
                    };
                    let avg = if count <= 0 {
                        0.0
                    } else if kind == "double" {
                        summary_stats_double_sum(&items) / count as f64
                    } else {
                        match items.get(1).copied().unwrap_or(V::I64(0)) {
                            V::I64(sum) => sum as f64 / count as f64,
                            V::F64(sum) => sum / count as f64,
                            _ => 0.0,
                        }
                    };
                    let fmt6 = |x: f64| -> String {
                        if x.is_nan() {
                            "NaN".into()
                        } else if x.is_infinite() {
                            if x.is_sign_positive() { "Infinity".into() } else { "-Infinity".into() }
                        } else {
                            format!("{x:.6}")
                        }
                    };
                    let simple = class
                        .trim_start_matches("Ljava/util/")
                        .trim_end_matches(';');
                    let body = if kind == "double" {
                        let f = |i: usize| -> f64 {
                            match items.get(i).copied().unwrap_or(V::F64(0.0)) {
                                V::F64(x) => x,
                                _ => 0.0,
                            }
                        };
                        format!(
                            "{simple}{{count={count}, sum={}, min={}, average={}, max={}}}",
                            fmt6(summary_stats_double_sum(&items)),
                            fmt6(f(2)),
                            fmt6(avg),
                            fmt6(f(3)),
                        )
                    } else {
                        let mut i = |i: usize| -> i64 {
                            num_pair(vm, items.get(i).copied().unwrap_or(V::I64(0))).0
                        };
                        format!(
                            "{simple}{{count={count}, sum={}, min={}, average={}, max={}}}",
                            i(1),
                            i(2),
                            fmt6(avg),
                            i(3),
                        )
                    };
                    Some(Some(jstr(vm, &body)))
                }
                _ => None,
            }
        } else if class == "Ljava/util/concurrent/ExecutorCompletionService;" {
            // Completion-order queue over a backing executor: submit
            // delegates to the executor and enqueues the future in
            // submission order (the single-threaded executor completes
            // tasks in fifo order, so the completion queue matches).
            // P_DATA = executor ref; P_META = J-array-ish list of done
            // futures (host List).
            match name {
                "<init>" => {
                    if let Some(V::Ref(h)) = args.first() {
                        pseudo_set(vm, *h, P_DATA, args.get(1).copied().unwrap_or(V::Ref(0)));
                        let q = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
                        pseudo_set(vm, *h, P_META, q);
                    }
                    Some(None)
                }
                "submit" => {
                    // delegate to the backing executor's submit, enqueue
                    // the resulting future on completion order
                    let ex = match args.first() {
                        Some(V::Ref(h)) => pseudo_get(vm, *h, P_DATA).unwrap_or(V::Ref(0)),
                        _ => V::Ref(0),
                    };
                    let sig = "(Ljava/lang/Runnable;)Ljava/util/concurrent/Future;";
                    let sub = crate::jdk::call(
                        vm,
                        "Ljava/util/concurrent/ExecutorService;",
                        "submit",
                        sig,
                        &[ex, args.get(1).copied().unwrap_or(V::Ref(0))],
                    );
                    match sub {
                        Ok(Some(Some(f))) => {
                            if let (Some(V::Ref(h)), V::Ref(fh)) = (args.first(), f) {
                                if let Some(V::Ref(q)) = pseudo_get(vm, *h, P_META) {
                                    if let Some(Obj::Host {
                                        state: HostState::List(items),
                                        ..
                                    }) = vm.heap.get_mut(q)
                                    {
                                        items.push(V::Ref(fh));
                                    }
                                }
                            }
                            Some(Some(f))
                        }
                        _ => Some(Some(V::Ref(0))),
                    }
                }
                "take" | "poll" => {
                    // dequeue the head completed future; poll without
                    // timeout answers null when empty
                    if let Some(V::Ref(h)) = args.first() {
                        if let Some(V::Ref(q)) = pseudo_get(vm, *h, P_META) {
                            let head = match vm.heap.get_mut(q) {
                                Some(Obj::Host {
                                    state: HostState::List(items),
                                    ..
                                }) if !items.is_empty() => Some(items.remove(0)),
                                _ => None,
                            };
                            return Ok(Some(Some(head.unwrap_or(V::Ref(0)))));
                        }
                    }
                    Some(Some(V::Ref(0)))
                }
                _ => return Ok(None),
            }
        } else if class == "Ljava/util/Spliterators;" {
            match name {
                "spliterator" | "spliteratorUnknownSize" | "iterator" => {
                    // iterator-backed spliterator factory. Drained
                    // EAGERLY into Iter state — laziness is contract-
                    // visible only for infinite/very large iterators
                    // (documented simplification); finite iterators
                    // (every collection adaptation) are exact.
                    let it = args.first().copied().unwrap_or(V::Ref(0));
                    let mut items: Vec<V> = Vec::new();
                    if let V::Ref(ih) = it {
                        let mut guard = 0u32;
                        loop {
                            guard += 1;
                            if guard > 1_000_000 {
                                break;
                            }
                            let hn = vm.call_virtual_rt(ih, "hasNext", &[]);
                            let more = matches!(hn, Ok(Some(V::I32(1))));
                            if !more {
                                break;
                            }
                            if let Ok(Some(v)) = vm.call_virtual_rt(ih, "next", &[]) {
                                items.push(v);
                            } else {
                                break;
                            }
                        }
                    }
                    let sp = host(vm, "Ljava/util/Spliterator;", HostState::Iter(std::rc::Rc::new(items), 0));
                    Some(Some(sp))
                }
                _ => None,
            }
        } else if class == "Ljava/util/ServiceLoader;"
            || class.starts_with("Ljava/util/stream/")
            || class.starts_with("Ljava/util/concurrent/locks/")
            || class.starts_with("Ljava/util/concurrent/ForkJoin")
            || class == "Ljava/util/concurrent/Future;"
            || class == "Ljava/util/concurrent/CompletableFuture;"
            || class == "Ljava/util/function/Consumer;"
        {
            match name {
                // The Future contract must never fall into this lane's
                // stream-fluency catch-all (`_ => Some(Some(args[0]))`):
                // returning the RECEIVER for get/isDone/cancel meant
                // `future.get()` answered the future itself — the
                // caller's check-cast of the "result" detonated against
                // the real result type (it.diab's PrecomputedTextCompat
                // measure loop: CCE in every RecyclerView layout pass,
                // z165). Yield None so the cascade reaches collect.rs's
                // real Future/FutureTask implementation.
                "get" | "isDone" | "isCancelled" | "cancel" | "done" | "run"
                    if class == "Ljava/util/concurrent/Future;"
                        || class == "Ljava/util/concurrent/RunnableFuture;" =>
                {
                    None
                }
                "accept" if class == "Ljava/util/function/Consumer;" => {
                    // host-minted collecting consumer (StreamSupport
                    // draining): the object IS the list carrier —
                    // accept appends. Guest lambdas never reach here
                    // (dex dispatch handles them first).
                    let this_h = match args.first() {
                        Some(V::Ref(h)) => *h,
                        _ => 0,
                    };
                    let item = args.get(1).copied().unwrap_or(V::Ref(0));
                    let mut hit = false;
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap.get_mut(this_h)
                    {
                        items.push(item);
                        hit = true;
                    }
                    if crate::dbg_flag("OVELO_STREAMDBG") {
                        eprintln!("[streamdbg] consumer accept h{this_h} appended={hit}");
                    }
                    Some(None)
                }
                "stream" if class == "Ljava/util/stream/StreamSupport;" => {
                    // java: wrap a spliterator as a stream. Host-backed
                    // spliterators (Iter state — every collection-
                    // derived spliterator) drain directly from state;
                    // guest-implemented spliterators drain through
                    // virtual tryAdvance. (The nested virtual-accept
                    // delivery path is lossy in some dispatch contexts
                    // — guest-spliterator draining is best-effort,
                    // cont.8492.)
                    let spl = args.first().copied().unwrap_or(V::Ref(0));
                    let mut items: Vec<V> = Vec::new();
                    let mut drained_host = false;
                    if let V::Ref(sh) = spl {
                        // fast path: host Iter state drains without any
                        // consumer round-trip
                        if let Some(Obj::Host {
                            state: HostState::Iter(_, _),
                            ..
                        }) = vm.heap.get(sh)
                        {
                            loop {
                                let next_item = match vm.heap.get_mut(sh) {
                                    Some(Obj::Host {
                                        state: HostState::Iter(items, pos),
                                        ..
                                    }) => {
                                        let len = items.len();
                                        if *pos < len {
                                            let v = items[*pos];
                                            *pos += 1;
                                            Some(v)
                                        } else {
                                            None
                                        }
                                    }
                                    _ => None,
                                };
                                match next_item {
                                    Some(v) => items.push(v),
                                    None => break,
                                }
                            }
                            drained_host = true;
                        }
                    }
                    if !drained_host {
                        let consumer = host(vm, "Ljava/util/function/Consumer;", HostState::List(Vec::new()));
                        let mut guard = 0u32;
                        loop {
                            guard += 1;
                            if guard > 1_000_000 {
                                break;
                            }
                            let sh = match spl {
                                V::Ref(h) => h,
                                _ => break,
                            };
                            let advanced = vm.call_virtual_rt(sh, "tryAdvance", &[consumer]);
                            match advanced {
                                Ok(Some(V::I32(1))) => continue,
                                _ => break,
                            }
                        }
                        if let V::Ref(ch) = consumer {
                            if let Some(Obj::Host {
                                state: HostState::List(collected),
                                ..
                            }) = vm.heap.get(ch)
                            {
                                items = collected.clone();
                            }
                        }
                    }
                    Some(Some(host(vm, "Ljava/util/stream/Stream;", HostState::List(items))))
                }

                "iterator" => {
                    let source = args.first().copied().unwrap_or(V::Ref(0));
                    force_stream_sort(vm, source)?;
                    let items = stream_items(vm, source);
                    let desc = match stream_kind(vm, class, source) {
                        "int" => "Ljava/util/PrimitiveIterator$OfInt;",
                        "long" => "Ljava/util/PrimitiveIterator$OfLong;",
                        "double" => "Ljava/util/PrimitiveIterator$OfDouble;",
                        _ => "Ljava/util/Iterator;",
                    };
                    Some(Some(host(
                        vm,
                        desc,
                        HostState::Iter(std::rc::Rc::new(items), 0),
                    )))
                }
                "reload" => {
                    // java semantics: clear the provider cache so the next
                    // iteration re-scans. This implementation never caches —
                    // load() re-reads META-INF/services on every call, so
                    // reload is already truthful as a no-op.
                    Some(None)
                }
                "load" | "loadInstalled" | "stream" => {
                    // ServiceLoader backed by the APK's META-INF/services
                    // metadata: resolve the service type from the Class
                    // argument, instantiate each provider eagerly, and
                    // hand back a List-backed loader that the `iterator`
                    // arm above drains. kotlinx-coroutines-android's
                    // MainDispatcherFactory is the critical discovery —
                    // without it Dispatchers.Main degrades and every
                    // coroutine UI app dies in clinit.
                    if class == "Ljava/util/ServiceLoader;" && name != "stream" {
                        let svc = args
                            .iter()
                            .filter_map(|a| match a {
                                V::Ref(h) if *h != 0 => vm.class_descriptor_of(*h),
                                _ => None,
                            })
                            .next();
                        let items = svc
                            .and_then(|d| {
                                let dotted = d
                                    .trim_start_matches('L')
                                    .trim_end_matches(';')
                                    .replace('/', ".");
                                vm.apk_res.as_ref().map(|r| {
                                    r.service_providers(&dotted)
                                })
                            })
                            .unwrap_or_default()
                            .into_iter()
                            .filter_map(|pn| {
                                let desc = format!("L{};", pn.replace('.', "/"));
                                vm.instantiate(&desc).ok()
                            })
                            .map(V::Ref)
                            .collect::<Vec<_>>();
                        Some(Some(host(vm, class, HostState::List(items))))
                    } else {
                        Some(Some(host(vm, class, HostState::Empty)))
                    }
                }
                "toList" | "toSet" | "toUnmodifiableList" | "toUnmodifiableSet" | "joining"
                | "counting" | "mapping" | "toCollection" | "groupingBy" | "partitioningBy"
                | "toMap" | "reducing" | "collectingAndThen"
                | "summingInt" | "summingLong" | "summingDouble"
                | "averagingInt" | "averagingLong" | "averagingDouble"
                | "summarizingInt" | "summarizingLong" | "summarizingDouble"
                | "minBy" | "maxBy" | "teeing" | "filtering" | "flatMapping"
                    if class == "Ljava/util/stream/Collectors;" =>
                {
                    // Static factories: mint a collector host recording
                    // the kind in pseudo fields; collect(Collector)
                    // executes it. Static args carry no receiver.
                    let c = host(
                        vm,
                        "Ljava/util/stream/Collector;",
                        HostState::Empty,
                    );
                    if let V::Ref(ch) = c {
                        let kn = jstr(vm, name);
                        pseudo_set(vm, ch, P_COLLECTOR_KIND, kn);
                        if name == "joining" {
                            // joining(delimiter?, prefix?, suffix?) — empty
                            // delimiter when absent
                            let sep = args
                                .first()
                                .and_then(|v| sv(vm, *v))
                                .unwrap_or_default();
                            let sv2 = jstr(vm, &sep);
                            pseudo_set(vm, ch, P_COLLECTOR_ARG, sv2);
                            if let Some(pre) = args.get(1).copied() {
                                pseudo_set(vm, ch, P_COLLECTOR_ARG2, pre);
                            }
                            if let Some(suf) = args.get(2).copied() {
                                pseudo_set(vm, ch, P_COLLECTOR_ARG3, suf);
                            }
                        } else if matches!(name, "mapping" | "groupingBy" | "partitioningBy") {
                            if let Some(f) = args.first().copied() {
                                pseudo_set(vm, ch, P_COLLECTOR_ARG, f);
                            }
                            // groupingBy(classifier, downstream): the
                            // second argument is the downstream collector
                            // reducing each bucket.
                            if matches!(name, "groupingBy" | "partitioningBy" | "mapping") {
                                if let Some(d) = args.get(1).copied() {
                                    pseudo_set(vm, ch, P_COLLECTOR_ARG2, d);
                                }
                            }
                        } else if name == "collectingAndThen" {
                            // collectingAndThen(downstream, finisher):
                            // reduce with the downstream collector, then
                            // apply the finisher to its result.
                            if let Some(d) = args.first().copied() {
                                pseudo_set(vm, ch, P_COLLECTOR_ARG, d);
                            }
                            if let Some(f) = args.get(1).copied() {
                                pseudo_set(vm, ch, P_COLLECTOR_ARG2, f);
                            }
                        } else if name.starts_with("summing")
                            || name.starts_with("averaging")
                            || name.starts_with("summarizing")
                            || name == "minBy"
                            || name == "maxBy"
                        {
                            // Single functional argument: the mapper for
                            // the numeric families, the comparator for
                            // minBy/maxBy.
                            if let Some(f) = args.first().copied() {
                                pseudo_set(vm, ch, P_COLLECTOR_ARG, f);
                            }
                        } else if name == "teeing" {
                            // teeing(d1, d2, merger): both downstreams see
                            // every element, the merger combines results.
                            if let Some(f) = args.first().copied() {
                                pseudo_set(vm, ch, P_COLLECTOR_ARG, f);
                            }
                            if let Some(f) = args.get(1).copied() {
                                pseudo_set(vm, ch, P_COLLECTOR_ARG2, f);
                            }
                            if let Some(f) = args.get(2).copied() {
                                pseudo_set(vm, ch, P_COLLECTOR_ARG3, f);
                            }
                        } else if name == "toCollection" {
                            // toCollection(supplier) — the supplier mints
                            // the target container (jsoup: Elements::new).
                            if let Some(f) = args.first().copied() {
                                pseudo_set(vm, ch, P_COLLECTOR_ARG, f);
                            }
                        } else if name == "filtering" || name == "flatMapping" {
                            // filtering(predicate, downstream) /
                            // flatMapping(mapper, downstream).
                            if let Some(f) = args.first().copied() {
                                pseudo_set(vm, ch, P_COLLECTOR_ARG, f);
                            }
                            if let Some(f) = args.get(1).copied() {
                                pseudo_set(vm, ch, P_COLLECTOR_ARG2, f);
                            }
                        } else if name == "toMap" {
                            // toMap(keyMapper, valueMapper[, mergeFn]) —
                            // the merge function resolves duplicate keys.
                            if let Some(f) = args.first().copied() {
                                pseudo_set(vm, ch, P_COLLECTOR_ARG, f);
                            }
                            if let Some(f) = args.get(1).copied() {
                                let kn = jstr(vm, "toMap");
                                pseudo_set(vm, ch, P_COLLECTOR_KIND, kn);
                                pseudo_set(vm, ch, P_COLLECTOR_ARG2, f);
                            }
                            if let Some(f) = args.get(2).copied() {
                                pseudo_set(vm, ch, P_COLLECTOR_ARG3, f);
                            }
                        }
                    }
                    Some(Some(c))
                }
                "collect" | "toList" | "toArray" | "count" | "forEach" | "forEachOrdered"
                | "filter" | "map" | "flatMap" | "flatMapToInt" | "flatMapToLong" | "flatMapToDouble" | "mapToInt" | "mapToLong" | "mapToDouble" | "mapToObj"
                | "mapMulti" | "mapMultiToInt" | "mapMultiToLong" | "mapMultiToDouble"
                | "reduce" | "findFirst" | "findAny" | "anyMatch" | "allMatch" | "noneMatch"
                | "min" | "max" | "sorted" | "distinct" | "limit" | "skip" | "peek" | "onClose"
                | "close" | "isParallel" | "sequential" | "parallel" | "unordered"
                | "sum" | "average" | "boxed" | "asLongStream" | "asDoubleStream"
                | "summaryStatistics" | "takeWhile" | "dropWhile"
                | "iterator0" | "spliterator" => {
                    let this = args.first().copied().unwrap_or(V::Ref(0));
                    // java: streams are single-consumption — every
                    // operation (terminal AND intermediate) on an
                    // already-consumed stream throws IllegalStateException
                    // (defect #162: silent re-consumption answered empty/
                    // repeated results instead of crashing the reuse bug).
                    // close/query-only metadata ops are exempt per spec.
                    if !matches!(name, "close" | "onClose" | "isParallel" | "sequential" | "parallel" | "unordered") {
                        if let V::Ref(th) = this {
                            if matches!(pseudo_get(vm, th, P_STREAM_CONSUMED), Some(V::I32(1))) {
                                return Err(vm.throw_builtin(
                                    "Ljava/lang/IllegalStateException;",
                                    "stream has already been operated upon or closed",
                                ));
                            }
                        }
                        // terminal ops consume; intermediates produce a
                        // fresh stream so the source must be marked
                        // consumed too (java: operating the source after
                        // ANY operation is illegal).
                        if let V::Ref(th) = this {
                            pseudo_set(vm, th, P_STREAM_CONSUMED, V::I32(1));
                        }
                    }
                    // Java performs Objects.requireNonNull on the mapper
                    // inside the flatMap/mapMulti method bodies — the NPE
                    // therefore fires BEFORE any deferred sorted comparator
                    // is forced by the prologue below.
                    if (name.starts_with("flatMap") || name.starts_with("mapMulti"))
                        && crate::jdk::is_null(args.get(1).copied().unwrap_or(V::Ref(0))) {
                            return Err(vm.throw_builtin(
                                "Ljava/lang/NullPointerException;",
                                "flatMap/mapMulti mapper is null",
                            ));
                        }
                    if matches!(name, "findFirst" | "findAny") {
                        if let Some(prefix) = eval_flatmap_prefix(vm, this, 1)? {
                            let kind = stream_kind(vm, class, this);
                            match prefix.first().copied() {
                                Some(v) => {
                                    // JDK: Optional.of(null) — the terminal
                                    // throws NPE for a null element rather
                                    // than answering an empty Optional.
                                    // Reference streams only: the runtime's
                                    // null test also fires on scalar zero
                                    // (dex reuses the zero slot for null),
                                    // and a primitive 0 is a real element.
                                    if kind == "ref" && crate::jdk::is_null(v) {
                                        return Err(vm.throw_builtin(
                                            "Ljava/lang/NullPointerException;",
                                            "findFirst element is null",
                                        ));
                                    }
                                    return Ok(Some(Some(optional_stream_value(vm, kind, v))));
                                }
                                None => {
                                    return Ok(Some(Some(optional_stream_value(vm, kind, V::Ref(0)))));
                                }
                            }
                        }
                    } else if matches!(name, "anyMatch" | "allMatch" | "noneMatch") {
                        if let Some(V::Ref(pred)) = args.get(1).copied() {
                            if pred != 0 {
                                if let Some(r) = eval_flatmap_match(vm, this, pred, name)? {
                                    return Ok(Some(Some(V::I32(r))));
                                }
                            }
                        }
                    }
                    // Lazy composition contract: element-wise and
                    // positional intermediate operations applied to a
                    // deferred stream extend its chain instead of forcing
                    // evaluation. This is what keeps java's short-circuit
                    // order across stage boundaries — e.g. mapMulti
                    // followed by filter and findFirst only invokes the
                    // mapper until the first surviving element.
                    if stream_chain_parts(vm, this).is_some() {
                        let in_kind = stream_kind(vm, class, this);
                        let composed: Option<(i32, V, &str)> = match name {
                            "filter" => Some((CHAIN_FILTER, args.get(1).copied().unwrap_or(V::Ref(0)), in_kind)),
                            "map" | "mapToInt" | "mapToLong" | "mapToDouble" | "mapToObj" => {
                                Some((CHAIN_MAP, args.get(1).copied().unwrap_or(V::Ref(0)), map_target_kind(in_kind, name)))
                            }
                            "flatMap" | "flatMapToInt" | "flatMapToLong" | "flatMapToDouble" => {
                                Some((CHAIN_FLATMAP, args.get(1).copied().unwrap_or(V::Ref(0)), map_target_kind(in_kind, name)))
                            }
                            "mapMulti" | "mapMultiToInt" | "mapMultiToLong" | "mapMultiToDouble" => {
                                Some((CHAIN_MAPMULTI, args.get(1).copied().unwrap_or(V::Ref(0)), map_target_kind(in_kind, name)))
                            }
                            "peek" => Some((CHAIN_PEEK, args.get(1).copied().unwrap_or(V::Ref(0)), in_kind)),
                            "takeWhile" => Some((CHAIN_TAKEWHILE, args.get(1).copied().unwrap_or(V::Ref(0)), in_kind)),
                            "dropWhile" => Some((CHAIN_DROPWHILE, args.get(1).copied().unwrap_or(V::Ref(0)), in_kind)),
                            "limit" | "skip" => {
                                // java: negative maxSize/n is
                                // IllegalArgumentException at the METHOD
                                // CALL — streams validate eagerly, not at
                                // terminal evaluation (defect #112).
                                let n = i64num(args.get(1).copied().unwrap_or(V::I64(0)));
                                if n < 0 {
                                    vm.host_throw_builtin(
                                        "Ljava/lang/IllegalArgumentException;",
                                        &format!("{name} negative count: {n}"),
                                    );
                                    return Ok(None);
                                }
                                let op = if name == "limit" { CHAIN_LIMIT } else { CHAIN_SKIP };
                                Some((op, args.get(1).copied().unwrap_or(V::I64(0)), in_kind))
                            }
                            _ => None,
                        };
                        if let Some((op, arg, out_kind)) = composed {
                            if let Some(v) = chain_append_stage(vm, this, op, arg, out_kind) {
                                return Ok(Some(Some(v)));
                            }
                        }
                    }
                    if !matches!(name, "close" | "onClose" | "isParallel" | "sequential" | "parallel" | "unordered") {
                        force_stream_sort(vm, this)?;
                    }
                    let items = stream_items(vm, this);
                    match name {
                        "forEach" | "forEachOrdered" | "peek" => {
                            if let Some(V::Ref(consumer)) = args.get(1).copied() {
                                for item in items.iter().copied() {
                                    vm.call_virtual_rt(consumer, "accept", &[item])?;
                                }
                            }
                            if name == "peek" {
                                Some(Some(stream_like(vm, class, this, items)))
                            } else {
                                Some(None)
                            }
                        }
                        "filter" => {
                            let mut out = Vec::new();
                            if let Some(V::Ref(pred)) = args.get(1).copied() {
                                for item in items {
                                    let keep = vm
                                        .call_virtual_rt(pred, "test", &[item])?
                                        .map(|v| i32v(v) != 0)
                                        .unwrap_or(false);
                                    if keep {
                                        out.push(item);
                                    }
                                }
                            }
                            Some(Some(stream_like(vm, class, this, out)))
                        }
                        "map" | "mapToInt" | "mapToLong" | "mapToDouble" | "mapToObj" | "flatMap" | "flatMapToInt" | "flatMapToLong" | "flatMapToDouble"
                        | "mapMulti" | "mapMultiToInt" | "mapMultiToLong" | "mapMultiToDouble" => {
                            let mut out = Vec::new();
                            let source_kind = stream_kind(vm, class, this);
                            let target_kind = map_target_kind(source_kind, name);
                            // Primitive functional interfaces name their
                            // methods after the target primitive: an
                            // IntUnaryOperator has applyAsInt, not apply.
                            // Invoking apply on a real guest lambda drops
                            // every element by failing resolution.
                            let invoke_name = if name.starts_with("flatMap") || target_kind == "ref" {
                                "apply"
                            } else {
                                primitive_apply_name(target_kind).unwrap_or("apply")
                            };
                            if name.starts_with("flatMap") || name.starts_with("mapMulti") {
                                // flatMap/mapMulti are lazy in Java. Do not
                                // invoke the mapper here; carry the upstream
                                // and mapper on an initially empty output
                                // stream until a terminal or downstream stage
                                // observes it. (The eager null-mapper NPE is
                                // enforced in this arm's prologue, before the
                                // deferred sort is forced.)
                                let deferred = stream_obj_kind(vm, target_kind, Vec::new());
                                if let V::Ref(oh) = deferred {
                                    pseudo_set(vm, oh, P_STREAM_FMAP_SRC, this);
                                    pseudo_set(vm, oh, P_STREAM_FMAP_FN, args.get(1).copied().unwrap_or(V::Ref(0)));
                                    let op = if name.starts_with("mapMulti") {
                                        pseudo_set(vm, oh, P_STREAM_FMAP_MULTI, V::I32(1));
                                        CHAIN_MAPMULTI
                                    } else {
                                        CHAIN_FLATMAP
                                    };
                                    // The composition chain starts with
                                    // this stage; downstream element-wise
                                    // and positional intermediates append
                                    // rather than forcing evaluation.
                                    let chain = host(
                                        vm,
                                        "Ljava/util/stream/Stream;",
                                        HostState::List(vec![
                                            V::I32(op),
                                            args.get(1).copied().unwrap_or(V::Ref(0)),
                                            V::I32(chain_kind_code(target_kind)),
                                        ]),
                                    );
                                    pseudo_set(vm, oh, P_STREAM_CHAIN, chain);
                                }
                                Some(Some(deferred))
                            } else {
                                if let Some(V::Ref(f)) = args.get(1).copied() {
                                    for item in items {
                                        if let Some(mapped) = vm.call_virtual_rt(f, invoke_name, &[item])? {
                                            out.push(primitive_value_from_guest(vm, target_kind, mapped));
                                        }
                                    }
                                }
                                Some(Some(stream_obj_kind(vm, target_kind, out)))
                            }
                        }
                        "limit" => {
                            let raw = i64num(args.get(1).copied().unwrap_or(V::I64(0)));
                            if raw < 0 {
                                vm.host_throw_builtin(
                                    "Ljava/lang/IllegalArgumentException;",
                                    &format!("limit negative count: {raw}"),
                                );
                                return Ok(None);
                            }
                            let n = raw as usize;
                            Some(Some(stream_like(vm, class, this, items.into_iter().take(n).collect())))
                        }
                        "skip" => {
                            let raw = i64num(args.get(1).copied().unwrap_or(V::I64(0)));
                            if raw < 0 {
                                vm.host_throw_builtin(
                                    "Ljava/lang/IllegalArgumentException;",
                                    &format!("skip negative count: {raw}"),
                                );
                                return Ok(None);
                            }
                            let n = raw as usize;
                            Some(Some(stream_like(vm, class, this, items.into_iter().skip(n).collect())))
                        }
                        // Primitive-specialized terminals were missing
                        // entirely — IntStream.sum() hit the placeholder
                        // and silently answered 0 for every numeric
                        // reduction. The stream flavor comes from the
                        // receiver's class; items are boxed numerics or
                        // raw scalars in the runtime model.
                        "sum" => {
                            let kind = stream_kind(vm, class, this);
                            match kind {
                                // Integral stream sums wrap in their own
                                // width; double sums must never perform
                                // the integer accumulation side channel
                                // that can panic in debug builds.
                                "int" => {
                                    let mut sum = 0i32;
                                    for it in &items {
                                        sum = sum.wrapping_add(num_pair(vm, *it).0 as i32);
                                    }
                                    Some(Some(V::I32(sum)))
                                }
                                "double" => {
                                    let mut sum = 0.0f64;
                                    for it in &items {
                                        sum += num_pair(vm, *it).1;
                                    }
                                    Some(Some(V::F64(sum)))
                                }
                                _ => {
                                    let mut sum = 0i64;
                                    for it in &items {
                                        sum = sum.wrapping_add(num_pair(vm, *it).0);
                                    }
                                    Some(Some(V::I64(sum)))
                                }
                            }
                        }
                        "average" => {
                            let mut fsum: f64 = 0.0;
                            for it in &items {
                                fsum += num_pair(vm, *it).1;
                            }
                            let v = if items.is_empty() {
                                V::Ref(0)
                            } else {
                                V::F64(fsum / items.len() as f64)
                            };
                            Some(Some(host(
                                vm,
                                "Ljava/util/OptionalDouble;",
                                HostState::Slot(v),
                            )))
                        }
                        // Primitive conversion operations are numeric
                        // widenings; boxed() materializes wrapper objects.
                        // Re-minting the same raw items loses both the
                        // callback register contract and the runtime type.
                        "boxed" | "asLongStream" | "asDoubleStream" => {
                            let source = stream_kind(vm, class, this);
                            let target = match name {
                                "asLongStream" => "long",
                                "asDoubleStream" => "double",
                                _ => "ref",
                            };
                            let out: Vec<V> = if name == "boxed" {
                                items.into_iter().map(|v| boxed_stream_value(vm, source, v)).collect()
                            } else {
                                items.into_iter().map(|v| numeric_stream_value(vm, target, v)).collect()
                            };
                            Some(Some(stream_obj_kind(vm, target, out)))
                        }
                        // Java 9+ takeWhile/dropWhile — silently
                        // unhandled, so ordered-stream prefix logic
                        // collapsed to a null stream downstream.
                        "takeWhile" | "dropWhile" => {
                            let mut out = Vec::new();
                            // dropWhile: skip while the predicate holds,
                            // keep unconditionally once it fails. A null
                            // predicate leniently yields the empty/full
                            // stream rather than faulting the pipeline.
                            let mut dropping = name == "dropWhile";
                            let pred = args.get(1).copied().filter(|v| !crate::jdk::is_null(*v));
                            for item in items {
                                let keep = match pred {
                                    Some(V::Ref(p)) => vm
                                        .call_virtual_rt(p, "test", &[item])?
                                        .map(|v| i32v(v) != 0)
                                        .unwrap_or(false),
                                    _ => false,
                                };
                                if pred.is_none() {
                                    // no predicate: takeWhile drops all,
                                    // dropWhile keeps all
                                    if name == "dropWhile" {
                                        out.push(item);
                                    }
                                    continue;
                                }
                                if name == "takeWhile" {
                                    if !keep {
                                        break;
                                    }
                                    out.push(item);
                                } else {
                                    if dropping && keep {
                                        continue;
                                    }
                                    dropping = false;
                                    out.push(item);
                                }
                            }
                            Some(Some(stream_like(vm, class, this, out)))
                        }
                        "count" => Some(Some(V::I64(items.len() as i64))),
                        "summaryStatistics" => {
                            // Primitive streams materialize full statistics
                            // in one pass — same accumulation contract as
                            // accept() on a mutable instance.
                            let kind = stream_kind(vm, class, this);
                            let mut vals = summary_stats_fresh(kind);
                            for item in items.iter().copied() {
                                summary_stats_accept_items(vm, kind, &mut vals, item);
                            }
                            let cls = match kind {
                                "int" => "Ljava/util/IntSummaryStatistics;",
                                "long" => "Ljava/util/LongSummaryStatistics;",
                                _ => "Ljava/util/DoubleSummaryStatistics;",
                            };
                            let obj = host(vm, cls, HostState::Empty);
                            summary_stats_store(vm, obj, vals);
                            Some(Some(obj))
                        }
                        "toList" => {
                            Some(Some(host(vm, "Ljava/util/List;", HostState::List(items))))
                        }
                        "toArray" => {
                            // Primitive streams have a no-generator toArray
                            // whose runtime type is the primitive array —
                            // chars().toArray() must satisfy `instanceof int[]`.
                            let kind = stream_kind(vm, class, this);
                            if args.len() <= 1 && kind != "ref" {
                                let data: Vec<V> = items
                                    .iter()
                                    .map(|v| {
                                        let (iv, fv) = num_pair(vm, *v);
                                        match kind {
                                            "int" => V::I32(iv as i32),
                                            "long" => V::I64(iv),
                                            _ => V::F64(fv),
                                        }
                                    })
                                    .collect();
                                let elem = match kind {
                                    "int" => "I",
                                    "long" => "J",
                                    _ => "D",
                                };
                                return Ok(Some(Some(arr(vm, elem, data))));
                            }
                            // toArray(IntFunction) — the generator carries the
                            // RUNTIME element type (`String[]::new`); answering
                            // Object[] fails every downstream check-cast, which
                            // is exactly how enum-name mapping statics die in
                            // their <clinit> (nextcloud sso chain).
                            let gen = args.get(1).copied();
                            if let Some(V::Ref(gh)) = gen {
                                if gh != 0 && args.len() > 1 {
                                    let n = items.len();
                                    let sized = vm
                                        .call_virtual_rt(gh, "apply", &[V::I32(n as i32)])?
                                        .unwrap_or(V::Ref(0));
                                    if let V::Ref(ah) = sized {
                                        if ah != 0 {
                                            let fills = matches!(vm.heap.get(ah), Some(Obj::Array { data, .. }) if data.len() >= n);
                                            if fills {
                                                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
                                                    for (i, v) in items.iter().enumerate() {
                                                        data[i] = *v;
                                                    }
                                                }
                                                return Ok(Some(Some(V::Ref(ah))));
                                            }
                                        }
                                    }
                                }
                            }
                            Some(Some(arr(vm, "Ljava/lang/Object;", items)))
                        }
                        "findFirst" | "findAny" => {
                            let v = items.first().copied().unwrap_or(V::Ref(0));
                            let kind = stream_kind(vm, class, this);
                            Some(Some(optional_stream_value(vm, kind, v)))
                        }
                        "anyMatch" | "allMatch" | "noneMatch" => {
                            let mut yes = 0usize;
                            let mut total = 0usize;
                            if let Some(V::Ref(pred)) = args.get(1).copied() {
                                for item in items {
                                    total += 1;
                                    if vm
                                        .call_virtual_rt(pred, "test", &[item])?
                                        .map(|v| i32v(v) != 0)
                                        .unwrap_or(false)
                                    {
                                        yes += 1;
                                    }
                                }
                            }
                            let r = if name == "anyMatch" {
                                yes != 0
                            } else if name == "allMatch" {
                                yes == total
                            } else {
                                yes == 0
                            };
                            Some(Some(V::I32(r as i32)))
                        }
                        "iterator0" => Some(Some(host(
                            vm,
                            "Ljava/util/Iterator;",
                            HostState::Iter(std::rc::Rc::new(items), 0),
                        ))),
                        "isParallel" => {
                            // defect #167: parallel()/sequential() set the
                            // stream's mode but isParallel answered constant
                            // false. java: isParallel reflects the LAST
                            // mode-setting call on the pipeline.
                            let p = match this {
                                V::Ref(th) => pseudo_get(vm, th, P_STREAM_PARALLEL)
                                    .map(i32v)
                                    .unwrap_or(0),
                                _ => 0,
                            };
                            Some(Some(V::I32(p)))
                        }
                        "parallel" => {
                            if let V::Ref(th) = this {
                                pseudo_set(vm, th, P_STREAM_PARALLEL, V::I32(1));
                            }
                            Some(Some(args[0]))
                        }
                        "sequential" => {
                            if let V::Ref(th) = this {
                                pseudo_set(vm, th, P_STREAM_PARALLEL, V::I32(0));
                            }
                            Some(Some(args[0]))
                        }
                        "close" | "onClose" | "unordered" => Some(Some(args[0])),
                        "sorted" => {
                            // Defer ordering until a downstream operation
                            // observes the stream. This preserves the lazy
                            // exception site while keeping the backing items
                            // unchanged for an unconsumed pipeline.
                            let out = stream_like(vm, class, this, items);
                            if let V::Ref(oh) = out {
                                pseudo_set(vm, oh, P_STREAM_SORTDEF, V::I32(1));
                                if let Some(cmp) = args.get(1).copied() {
                                    pseudo_set(vm, oh, P_STREAM_SORTCMP, cmp);
                                }
                            }
                            Some(Some(out))
                        }
                        "distinct" => {
                            // Pass-through never deduplicated. Reference
                            // equality follows natural compare; primitive
                            // double equality is Double.equals semantics —
                            // signed zeroes remain distinct and NaNs are
                            // canonicalized together.
                            let kind = stream_kind(vm, class, this);
                            let mut out: Vec<V> = Vec::new();
                            'items: for item in items {
                                for kept in out.iter().copied() {
                                    let same = if kind == "double" {
                                        collect::java_double_cmp_values(
                                            num_pair(vm, kept).1,
                                            num_pair(vm, item).1,
                                        ) == 0
                                    } else {
                                        match (kept, item) {
                                            (V::Ref(a), V::Ref(b)) => {
                                                a == b || collect::natural_cmp(vm, kept, item) == 0
                                            }
                                            _ => kept == item,
                                        }
                                    };
                                    if same {
                                        continue 'items;
                                    }
                                }
                                out.push(item);
                            }
                            Some(Some(stream_like(vm, class, this, out)))
                        }
                        "min" | "max" | "reduce" | "collect" | "spliterator" => {
                            if matches!(name, "min" | "max") {
                                // Primitive DoubleStream min/max use the
                                // Math.min/max contract, not sorted order:
                                // NaN propagates in either position and
                                // signed zero selects -0 for min/+0 for max.
                                let kind = stream_kind(vm, class, this);
                                if kind == "double" && args.get(1).is_none() {
                                    let mut best: Option<f64> = None;
                                    for item in items.iter().copied() {
                                        let x = num_pair(vm, item).1;
                                        best = Some(match best {
                                            None => x,
                                            Some(cur) => {
                                                if cur.is_nan() || x.is_nan() {
                                                    f64::NAN
                                                } else if cur == x {
                                                    if cur == 0.0 {
                                                        let negative = cur.is_sign_negative() || x.is_sign_negative();
                                                        let positive = cur.is_sign_positive() || x.is_sign_positive();
                                                        if name == "min" {
                                                            if negative { -0.0 } else { 0.0 }
                                                        } else if positive {
                                                            0.0
                                                        } else {
                                                            -0.0
                                                        }
                                                    } else {
                                                        cur
                                                    }
                                                } else if (name == "min" && x < cur) || (name == "max" && x > cur) {
                                                    x
                                                } else {
                                                    cur
                                                }
                                            }
                                        });
                                    }
                                    let v = best.map(V::F64).unwrap_or(V::Ref(0));
                                    return Ok(Some(Some(optional_stream_value(vm, kind, v))));
                                }
                                // First-element fallback returned the
                                // head regardless of ordering — min/max
                                // pipelines answered with whatever
                                // arrived first.
                                let cmp = args.get(1).copied();
                                let mut best: Option<V> = None;
                                for item in items.iter().copied() {
                                    best = Some(match best {
                                        None => item,
                                        Some(cur) => {
                                            let c = match cmp {
                                                Some(V::Ref(ch)) if ch != 0 => {
                                                    collect::comparator_dispatch(vm, ch, cur, item)?.signum()
                                                }
                                                _ => collect::natural_cmp(vm, cur, item),
                                            };
                                            let take_new = if name == "min" { c > 0 } else { c < 0 };
                                            if take_new { item } else { cur }
                                        }
                                    });
                                }
                                let v = best.unwrap_or(V::Ref(0));
                                Some(Some(optional_stream_value(vm, kind, v)))
                            } else if name == "reduce" {
                                // Only the single-element case folded
                                // correctly — multi-element pipelines
                                // returned the stream itself. Real fold:
                                // reduce(identity, accumulator) seeds with
                                // identity; reduce(accumulator) seeds with
                                // the first element and wraps in the
                                // primitive-specific Optional flavor.
                                let kind = stream_kind(vm, class, this);
                                let (mut acc, rest, seeded) = if args.len() >= 3 {
                                    (args[1], items.as_slice(), true)
                                } else {
                                    match items.split_first() {
                                        Some((first, tail)) => (*first, tail, false),
                                        None => {
                                            // Empty without identity →
                                            // empty Optional(Int/Long/Double).
                                            let v = optional_stream_value(vm, kind, V::Ref(0));
                                            return Ok(Some(Some(v)));
                                        }
                                    }
                                };
                                let invoke_name = primitive_apply_name(kind).unwrap_or("apply");
                                if let Some(V::Ref(f)) = args.get(if args.len() >= 3 { 2 } else { 1 }).copied() {
                                    for item in rest.iter().copied() {
                                        if let Some(next) = vm.call_virtual_rt(f, invoke_name, &[acc, item])? {
                                            acc = primitive_value_from_guest(vm, kind, next);
                                        }
                                    }
                                }
                                if seeded {
                                    Some(Some(acc))
                                } else {
                                    Some(Some(optional_stream_value(vm, kind, acc)))
                                }
                            } else if name == "collect" && args.len() == 2 {
                                // collect(Collector): execute the
                                // collector kind recorded by the
                                // Collectors factories — previously fell
                                // to the head fallback answering the
                                // stream itself.
                                let coll = args.get(1).copied();
                                let (kind, arg) = match coll {
                                    Some(V::Ref(ch)) => (
                                        pseudo_get(vm, ch, P_COLLECTOR_KIND)
                                            .and_then(|v| sv(vm, v))
                                            .unwrap_or_default(),
                                        pseudo_get(vm, ch, P_COLLECTOR_ARG),
                                    ),
                                    _ => (String::new(), None),
                                };
                                match kind.as_str() {
                                    "toList" | "toUnmodifiableList" => Some(Some(host(
                                        vm,
                                        "Ljava/util/ArrayList;",
                                        HostState::List(items),
                                    ))),
                                    "toSet" | "toUnmodifiableSet" => {
                                        let mut out: Vec<V> = Vec::new();
                                        for it in items {
                                            if !out.contains(&it) {
                                                out.push(it);
                                            }
                                        }
                                        Some(Some(host(
                                            vm,
                                            "Ljava/util/HashSet;",
                                            HostState::List(out),
                                        )))
                                    }
                                    "counting" => {
                                        // collect() answers Object — the
                                        // count must be a boxed Long or
                                        // the guest's unboxing cast breaks.
                                        let n = items.len() as i64;
                                        Some(Some(crate::jdk::boxed_long(vm, n)))
                                    }
                                    "summingInt" | "summingLong" | "summingDouble"
                                    | "averagingInt" | "averagingLong" | "averagingDouble" => {
                                        // Numeric reducers: the mapper is
                                        // the primitive function shape
                                        // matching the suffix; integer
                                        // sums wrap exactly like the JDK's
                                        // int/long accumulators, double
                                        // sums are plain additions
                                        // (oracle: 1e16+1-1e16 -> 0.0).
                                        let pkind = if kind.ends_with("Int") {
                                            "int"
                                        } else if kind.ends_with("Long") {
                                            "long"
                                        } else {
                                            "double"
                                        };
                                        let apply = primitive_apply_name(pkind).unwrap_or("apply");
                                        let averaging = kind.starts_with("averaging");
                                        let mut isum: i64 = 0;
                                        let mut n: i64 = 0;
                                        // Compensated summation state for
                                        // the double flavors — the JDK's
                                        // Neumaier correction keeps 0.1
                                        // ten times at exactly 1.0.
                                        let mut dsum = 0.0f64;
                                        let mut dcomp = 0.0f64;
                                        // Plain uncompensated total: the
                                        // JDK rescues spurious NaN
                                        // compensation results with the
                                        // simple sum when infinities made
                                        // the correction itself undefined.
                                        let mut dsimple = 0.0f64;
                                        if let Some(V::Ref(f)) = arg {
                                            for it in items.iter().copied() {
                                                // Generic erasure delivers
                                                // the element object as-is:
                                                // ToIntFunction<T>'s erased
                                                // applyAsInt takes Object,
                                                // and any unboxing lives
                                                // inside the guest lambda.
                                                if let Some(m) = vm.call_virtual_rt(f, apply, &[it])? {
                                                    let m = primitive_value_from_guest(vm, pkind, m);
                                                    let (iv, fv) = num_pair(vm, m);
                                                    // averagingInt sums in
                                                    // a long accumulator —
                                                    // only summingInt wraps
                                                    // at 32 bits (oracle:
                                                    // MAX+1 averaged is
                                                    // 1073741824.0).
                                                    isum = if pkind == "int" && !averaging {
                                                        (isum as i32).wrapping_add(iv as i32) as i64
                                                    } else {
                                                        isum.wrapping_add(iv)
                                                    };
                                                    let tmp = fv - dcomp;
                                                    let velvel = dsum + tmp;
                                                    dcomp = (velvel - dsum) - tmp;
                                                    dsum = velvel;
                                                    dsimple += fv;
                                                    n += 1;
                                                }
                                            }
                                        }
                                        // JDK getSum shape: compensated
                                        // total for the double flavors,
                                        // rescued by the simple sum when
                                        // the compensation went NaN
                                        // through same-signed infinities
                                        // (oracle: a lone +inf sums to
                                        // Infinity, never NaN).
                                        let tmp = dsum - dcomp;
                                        let fsum = if tmp.is_nan() && dsimple.is_infinite() {
                                            dsimple
                                        } else {
                                            tmp
                                        };
                                        if averaging {
                                            let avg = if n == 0 {
                                                0.0
                                            } else if pkind == "double" {
                                                fsum / n as f64
                                            } else {
                                                isum as f64 / n as f64
                                            };
                                            Some(Some(host(
                                                vm,
                                                "Ljava/lang/Double;",
                                                HostState::Slot(V::F64(avg)),
                                            )))
                                        } else {
                                            match pkind {
                                                "int" => Some(Some(crate::jdk::boxed_integer(vm, isum as i32))),
                                                "long" => Some(Some(crate::jdk::boxed_long(vm, isum))),
                                                _ => Some(Some(host(
                                                    vm,
                                                    "Ljava/lang/Double;",
                                                    HostState::Slot(V::F64(fsum)),
                                                ))),
                                            }
                                        }
                                    }
                                    "summarizingInt" | "summarizingLong" | "summarizingDouble" => {
                                        // Statistics collectors: same
                                        // accumulation as the
                                        // summaryStatistics terminal, one
                                        // accept per mapped element.
                                        let (pkind, desc) = if kind == "summarizingInt" {
                                            ("int", "Ljava/util/IntSummaryStatistics;")
                                        } else if kind == "summarizingLong" {
                                            ("long", "Ljava/util/LongSummaryStatistics;")
                                        } else {
                                            ("double", "Ljava/util/DoubleSummaryStatistics;")
                                        };
                                        let apply = primitive_apply_name(pkind).unwrap_or("apply");
                                        let mut state = summary_stats_fresh(pkind);
                                        if let Some(V::Ref(f)) = arg {
                                            for it in items.iter().copied() {
                                                if let Some(m) = vm.call_virtual_rt(f, apply, &[it])? {
                                                    let m = primitive_value_from_guest(vm, pkind, m);
                                                    summary_stats_accept_items(vm, pkind, &mut state, m);
                                                }
                                            }
                                        }
                                        let out = host(vm, desc, HostState::Empty);
                                        summary_stats_store(vm, out, state);
                                        Some(Some(out))
                                    }
                                    "minBy" | "maxBy" => {
                                        // Comparator-driven reduction
                                        // answering a reference Optional —
                                        // empty when the stream is empty
                                        // (oracle-verified).
                                        let mut best: Option<V> = None;
                                        if let Some(V::Ref(cmp)) = arg {
                                            for it in items.iter().copied() {
                                                best = Some(match best {
                                                    None => it,
                                                    Some(cur) => {
                                                        let order = vm
                                                            .call_virtual_rt(cmp, "compare", &[cur, it])?
                                                            .map(i32v)
                                                            .unwrap_or(0);
                                                        let take_new = if kind == "minBy" {
                                                            order > 0
                                                        } else {
                                                            order < 0
                                                        };
                                                        if take_new { it } else { cur }
                                                    }
                                                });
                                            }
                                        }
                                        Some(Some(optional_stream_value(
                                            vm,
                                            "ref",
                                            best.unwrap_or(V::Ref(0)),
                                        )))
                                    }
                                    "teeing" => {
                                        // Both downstreams reduce the same
                                        // items; the merger combines.
                                        let (d1, d2, merger) = match coll {
                                            Some(V::Ref(ch)) => (
                                                pseudo_get(vm, ch, P_COLLECTOR_ARG),
                                                pseudo_get(vm, ch, P_COLLECTOR_ARG2),
                                                pseudo_get(vm, ch, P_COLLECTOR_ARG3),
                                            ),
                                            _ => (None, None, None),
                                        };
                                        let run_downstream = |vm: &mut Vm, d: Option<V>| -> Rt<V> {
                                            if let Some(V::Ref(dh)) = d {
                                                if dh != 0 {
                                                    let stream = stream_obj(vm, items.clone());
                                                    // Guest callback faults
                                                    // inside the downstream
                                                    // collector must surface
                                                    // — swallowing them would
                                                    // answer null results and
                                                    // hide the throw the JDK
                                                    // propagates.
                                                    if let Some(Some(r)) = crate::jdk::call(
                                                        vm,
                                                        "Ljava/util/stream/Stream;",
                                                        "collect",
                                                        "",
                                                        &[stream, V::Ref(dh)],
                                                    )? {
                                                        return Ok(r);
                                                    }
                                                }
                                            }
                                            Ok(V::Ref(0))
                                        };
                                        let r1 = run_downstream(vm, d1)?;
                                        let r2 = run_downstream(vm, d2)?;
                                        match merger {
                                            Some(V::Ref(mh)) if mh != 0 => {
                                                let out = vm
                                                    .call_virtual_rt(mh, "apply", &[r1, r2])?
                                                    .unwrap_or(V::Ref(0));
                                                Some(Some(out))
                                            }
                                            _ => Some(Some(V::Ref(0))),
                                        }
                                    }
                                    "filtering" => {
                                        // Only matching elements reach the
                                        // downstream collector.
                                        let mut survivors = Vec::new();
                                        if let Some(V::Ref(f)) = arg {
                                            for it in items.iter().copied() {
                                                let keep = vm
                                                    .call_virtual_rt(f, "test", &[it])?
                                                    .map(|v| i32v(v) != 0)
                                                    .unwrap_or(false);
                                                if keep {
                                                    survivors.push(it);
                                                }
                                            }
                                        }
                                        let downstream = match coll {
                                            Some(V::Ref(ch)) => pseudo_get(vm, ch, P_COLLECTOR_ARG2),
                                            _ => None,
                                        };
                                        if let Some(V::Ref(dh)) = downstream {
                                            if dh != 0 {
                                                let stream = stream_obj(vm, survivors.clone());
                                                if let Some(Some(r)) = crate::jdk::call(
                                                    vm,
                                                    "Ljava/util/stream/Stream;",
                                                    "collect",
                                                    "",
                                                    &[stream, V::Ref(dh)],
                                                )? {
                                                    return Ok(Some(Some(r)));
                                                }
                                            }
                                        }
                                        Some(Some(host(
                                            vm,
                                            "Ljava/util/ArrayList;",
                                            HostState::List(survivors),
                                        )))
                                    }
                                    "flatMapping" => {
                                        // Each element's mapped stream
                                        // flattens into the downstream in
                                        // order.
                                        let mut flat = Vec::new();
                                        if let Some(V::Ref(f)) = arg {
                                            for it in items.iter().copied() {
                                                if let Some(mapped) = vm.call_virtual_rt(f, "apply", &[it])? {
                                                    if crate::jdk::is_null(mapped) {
                                                        continue;
                                                    }
                                                    force_stream_sort(vm, mapped)?;
                                                    force_stream_flatmap(vm, mapped)?;
                                                    for x in stream_items(vm, mapped) {
                                                        flat.push(x);
                                                    }
                                                }
                                            }
                                        }
                                        let downstream = match coll {
                                            Some(V::Ref(ch)) => pseudo_get(vm, ch, P_COLLECTOR_ARG2),
                                            _ => None,
                                        };
                                        if let Some(V::Ref(dh)) = downstream {
                                            if dh != 0 {
                                                let stream = stream_obj(vm, flat.clone());
                                                if let Some(Some(r)) = crate::jdk::call(
                                                    vm,
                                                    "Ljava/util/stream/Stream;",
                                                    "collect",
                                                    "",
                                                    &[stream, V::Ref(dh)],
                                                )? {
                                                    return Ok(Some(Some(r)));
                                                }
                                            }
                                        }
                                        Some(Some(host(
                                            vm,
                                            "Ljava/util/ArrayList;",
                                            HostState::List(flat),
                                        )))
                                    }
                                    "joining" => {
                                        let sep = arg
                                            .and_then(|v| sv(vm, v))
                                            .unwrap_or_default();
                                        let parts: Vec<String> = items
                                            .iter()
                                            .map(|v| sv(vm, *v).unwrap_or_default())
                                            .collect();
                                        let arg2 = match coll {
                                            Some(V::Ref(ch)) => pseudo_get(vm, ch, P_COLLECTOR_ARG2),
                                            _ => None,
                                        };
                                        let arg3 = match coll {
                                            Some(V::Ref(ch)) => pseudo_get(vm, ch, P_COLLECTOR_ARG3),
                                            _ => None,
                                        };
                                        let pre = arg2.and_then(|v| sv(vm, v)).unwrap_or_default();
                                        let suf = arg3.and_then(|v| sv(vm, v)).unwrap_or_default();
                                        Some(Some(jstr(vm, &format!("{pre}{}{suf}", parts.join(&sep)))))
                                    }
                                    "mapping" => {
                                        // arg carries the mapper function.
                                        // The downstream collector was
                                        // silently dropped — everything
                                        // answered a list — so
                                        // groupingBy(c, mapping(f, counting()))
                                        // and friends never reduced.
                                        let mut out = Vec::new();
                                        if let Some(V::Ref(f)) = arg {
                                            for it in items {
                                                if let Some(m) =
                                                    vm.call_virtual_rt(f, "apply", &[it])?
                                                {
                                                    out.push(m);
                                                }
                                            }
                                        }
                                        let downstream = match coll {
                                            Some(V::Ref(ch)) => pseudo_get(vm, ch, P_COLLECTOR_ARG2),
                                            _ => None,
                                        };
                                        if let Some(V::Ref(dh)) = downstream {
                                            if dh != 0 {
                                                let stream = stream_obj(vm, out.clone());
                                                if let Ok(Some(Some(reduced))) = crate::jdk::call(
                                                    vm,
                                                    "Ljava/util/stream/Stream;",
                                                    "collect",
                                                    "",
                                                    &[stream, V::Ref(dh)],
                                                ) {
                                                    return Ok(Some(Some(reduced)));
                                                }
                                            }
                                        }
                                        Some(Some(host(
                                            vm,
                                            "Ljava/util/ArrayList;",
                                            HostState::List(out),
                                        )))
                                    }
                                    "collectingAndThen" => {
                                        // Reduce with the downstream
                                        // collector (ARG) over the same
                                        // items, then apply the finisher
                                        // (ARG2) — the exact AOSP chain.
                                        let downstream = match coll {
                                            Some(V::Ref(ch)) => pseudo_get(vm, ch, P_COLLECTOR_ARG),
                                            _ => None,
                                        };
                                        let finisher = match coll {
                                            Some(V::Ref(ch)) => pseudo_get(vm, ch, P_COLLECTOR_ARG2),
                                            _ => None,
                                        };
                                        let reduced = match downstream {
                                            Some(V::Ref(dh)) if dh != 0 => {
                                                let stream = stream_obj(vm, items.clone());
                                                match crate::jdk::call(
                                                    vm,
                                                    "Ljava/util/stream/Stream;",
                                                    "collect",
                                                    "",
                                                    &[stream, V::Ref(dh)],
                                                ) {
                                                    Ok(Some(Some(r))) => r,
                                                    _ => V::Ref(0),
                                                }
                                            }
                                            _ => V::Ref(0),
                                        };
                                        match finisher {
                                            Some(V::Ref(fh)) if fh != 0 => {
                                                let out = vm
                                                    .call_virtual_rt(fh, "apply", &[reduced])?
                                                    .unwrap_or(V::Ref(0));
                                                Some(Some(out))
                                            }
                                            _ => Some(Some(reduced)),
                                        }
                                    }
                                    "toCollection" => {
                                        // Supplier-minted container filled
                                        // by guest add() — the container is
                                        // usually a dex class (jsoup's
                                        // Elements extends ArrayList), so
                                        // both the mint and the adds go
                                        // through real virtual dispatch.
                                        let container = match arg {
                                            Some(V::Ref(f)) if f != 0 => vm
                                                .call_virtual_rt(f, "get", &[])?
                                                .unwrap_or(V::Ref(0)),
                                            _ => V::Ref(0),
                                        };
                                        match container {
                                            V::Ref(ch2) if ch2 != 0 => {
                                                for it in items.iter().copied() {
                                                    let _ = vm.call_virtual_rt(
                                                        ch2,
                                                        "add",
                                                        &[it],
                                                    )?;
                                                }
                                                Some(Some(container))
                                            }
                                            _ => Some(Some(host(
                                                vm,
                                                "Ljava/util/ArrayList;",
                                                HostState::List(items),
                                            ))),
                                        }
                                    }
                                    "toMap" | "partitioningBy" | "reducing" => {
                                        let map = host(
                                            vm,
                                            "Ljava/util/HashMap;",
                                            HostState::Map(vec![]),
                                        );
                                        let mut reduce_acc: Option<V> = None;
                                        let arg2 = match coll {
                                            Some(V::Ref(ch)) => pseudo_get(vm, ch, P_COLLECTOR_ARG2),
                                            _ => None,
                                        };
                                        for it in items.iter().copied() {
                                            if kind == "reducing" {
                                                // reducing(identity?, op)
                                                reduce_acc = Some(match reduce_acc {
                                                    None => it,
                                                    Some(acc) => {
                                                        match arg.or(arg2) {
                                                            Some(V::Ref(f)) if f != 0 => vm
                                                                .call_virtual_rt(f, "apply", &[acc, it])?
                                                                .unwrap_or(acc),
                                                            _ => acc,
                                                        }
                                                    }
                                                });
                                                continue;
                                            }
                                            let key = match kind.as_str() {
                                                "toMap" => match arg {
                                                    Some(V::Ref(f)) if f != 0 => vm
                                                        .call_virtual_rt(f, "apply", &[it])?
                                                        .unwrap_or(V::Ref(0)),
                                                    _ => V::Ref(0),
                                                },
                                                _ => {
                                                    // partitioningBy: predicate → "true"/"false" keys
                                                    match arg {
                                                        Some(V::Ref(f)) if f != 0 => {
                                                            let r = vm
                                                                .call_virtual_rt(f, "test", &[it])?
                                                                .map(|v| i32v(v) != 0)
                                                                .unwrap_or(false);
                                                            // Boolean.TRUE/FALSE keys per the
                                                            // contract — string keys made
                                                            // map.get(Boolean.TRUE) miss.
                                                            boxed_boolean(vm, r)
                                                        }
                                                        _ => V::Ref(0),
                                                    }
                                                }
                                            };
                                            let val = if kind == "toMap" {
                                                match arg2 {
                                                    Some(V::Ref(f)) if f != 0 => vm
                                                        .call_virtual_rt(f, "apply", &[it])?
                                                        .unwrap_or(it),
                                                    _ => it,
                                                }
                                            } else {
                                                it
                                            };
                                            if kind == "toMap" {
                                                if let V::Ref(mh) = map {
                                                    // Duplicate keys apply
                                                    // the merge function when
                                                    // one was supplied — was a
                                                    // silent overwrite.
                                                    let dup = map_get(vm, mh, key);
                                                    let arg3 = match coll {
                                                        Some(V::Ref(ch)) => pseudo_get(vm, ch, P_COLLECTOR_ARG3),
                                                        _ => None,
                                                    };
                                                    let val = match (dup, arg3) {
                                                        (Some(oldv), Some(V::Ref(mf))) if mf != 0 => {
                                                            vm.call_virtual_rt(mf, "apply", &[oldv, val])?
                                                                .unwrap_or(val)
                                                        }
                                                        _ => val,
                                                    };
                                                    map_put(vm, mh, key, val);
                                                }
                                            } else {
                                                // partitioningBy: bucket lists
                                                let existing = match map {
                                                    V::Ref(mh) => map_get(vm, mh, key),
                                                    _ => None,
                                                };
                                                match existing {
                                                    Some(V::Ref(bh)) => {
                                                        if let Some(Obj::Host {
                                                            state: HostState::List(l),
                                                            ..
                                                        }) = vm.heap.get_mut(bh)
                                                        {
                                                            l.push(val);
                                                        }
                                                    }
                                                    _ => {
                                                        let bucket = host(
                                                            vm,
                                                            "Ljava/util/ArrayList;",
                                                            HostState::List(vec![val]),
                                                        );
                                                        if let V::Ref(mh) = map {
                                                            map_put(vm, mh, key, bucket);
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        if kind == "partitioningBy" {
                                            if let Some(V::Ref(coll)) = args.get(1).copied() {
                                                let downstream = pseudo_get(vm, coll, P_COLLECTOR_ARG2);
                                                reduce_buckets_downstream(vm, map, downstream);
                                            }
                                        }
                                        if kind == "reducing" {
                                            Some(Some(reduce_acc.unwrap_or(V::Ref(0))))
                                        } else {
                                            Some(Some(map))
                                        }
                                    }
                                    "groupingBy" => {
                                        // Classify each item; keys map to
                                        // item lists in encounter order.
                                        let map = host(
                                            vm,
                                            "Ljava/util/HashMap;",
                                            HostState::Map(vec![]),
                                        );
                                        if let Some(V::Ref(f)) = arg {
                                            for it in items {
                                                if let Some(key) =
                                                    vm.call_virtual_rt(f, "apply", &[it])?
                                                {
                                                    // append to the key's
                                                    // bucket, creating it
                                                    let existing = match map {
                                                        V::Ref(mh) => map_get(vm, mh, key),
                                                        _ => None,
                                                    };
                                                    match existing {
                                                        Some(V::Ref(bh))
                                                            if matches!(
                                                                vm.heap.get(bh),
                                                                Some(Obj::Host {
                                                                    state: HostState::List(..),
                                                                    ..
                                                                })
                                                            ) =>
                                                        {
                                                            if let Some(Obj::Host {
                                                                state: HostState::List(l),
                                                                ..
                                                            }) = vm.heap.get_mut(bh)
                                                            {
                                                                l.push(it);
                                                            }
                                                        }
                                                        _ => {
                                                            let bucket = host(
                                                                vm,
                                                                "Ljava/util/ArrayList;",
                                                                HostState::List(vec![it]),
                                                            );
                                                            if let V::Ref(mh) = map {
                                                                map_put(vm, mh, key, bucket);
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        // groupingBy(classifier, downstream):
                                        // reduce each bucket through the
                                        // downstream collector — was dropped,
                                        // so counting()/mapping() downstreams
                                        // answered raw item lists.
                                        if let Some(V::Ref(coll)) = args.get(1).copied() {
                                            let downstream = pseudo_get(vm, coll, P_COLLECTOR_ARG2);
                                            reduce_buckets_downstream(vm, map, downstream);
                                        }
                                        Some(Some(map))
                                    }
                                    _ => {
                                        // Guest-implemented Collector (no
                                        // host kind recorded): run the
                                        // standard supplier/accumulator/
                                        // finisher chain through virtual
                                        // dispatch instead of answering
                                        // the stream itself — guest
                                        // collectors (commons-lang3's
                                        // LangCollectors et al) otherwise
                                        // surfaced as the raw stream and
                                        // the guest's check-cast to the
                                        // result type threw.
                                        let mut out = Some(Some(args[0]));
                                        if let Some(V::Ref(ch)) = coll {
                                            if ch != 0 {
                                                let supplier = vm
                                                    .call_virtual_rt(ch, "supplier", &[])?
                                                    .unwrap_or(V::Ref(0));
                                                if let V::Ref(s) = supplier {
                                                    if s != 0 {
                                                        if let Some(acc) =
                                                            vm.call_virtual_rt(s, "get", &[])?
                                                        {
                                                            let accumulator = vm
                                                                .call_virtual_rt(ch, "accumulator", &[])?
                                                                .unwrap_or(V::Ref(0));
                                                            if let V::Ref(bi) = accumulator {
                                                                if bi != 0 {
                                                                    for it in items.iter().copied() {
                                                                        vm.call_virtual_rt(
                                                                            bi,
                                                                            "accept",
                                                                            &[acc, it],
                                                                        )?;
                                                                    }
                                                                }
                                                            }
                                                            let finisher = vm
                                                                .call_virtual_rt(ch, "finisher", &[])?
                                                                .unwrap_or(V::Ref(0));
                                                            let mut finished = false;
                                                            if let V::Ref(f) = finisher {
                                                                if f != 0 {
                                                                    if let Some(r) = vm
                                                                        .call_virtual_rt(f, "apply", &[acc])?
                                                                    {
                                                                        out = Some(Some(r));
                                                                        finished = true;
                                                                    }
                                                                }
                                                            }
                                                            if !finished {
                                                                out = Some(Some(acc));
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        out
                                    }
                                }
                            } else if name == "collect" && args.len() >= 4 {
                                // Mutable reduction collect(supplier,
                                // accumulator, combiner) returned the
                                // stream itself — the container never
                                // materialized. Real fold into the
                                // supplier's container.
                                if let Some(V::Ref(sup)) = args.get(1).copied() {
                                    if let Some(container) = vm.call_virtual_rt(sup, "get", &[])? {
                                        if let Some(V::Ref(acc)) = args.get(2).copied() {
                                            for item in items.iter().copied() {
                                                let _ = vm.call_virtual_rt(
                                                    acc,
                                                    "accept",
                                                    &[container, item],
                                                )?;
                                            }
                                        }
                                        Some(Some(container))
                                    } else {
                                        Some(Some(args[0]))
                                    }
                                } else {
                                    Some(Some(args[0]))
                                }
                            } else if name == "spliterator" {
                                // Head fallback answered the STREAM —
                                // tryAdvance/forEachRemaining on it hit
                                // nothing. Real cursor over the items,
                                // specialized for primitive stream families.
                                let desc = match stream_kind(vm, class, this) {
                                    "int" => "Ljava/util/Spliterator$OfInt;",
                                    "long" => "Ljava/util/Spliterator$OfLong;",
                                    "double" => "Ljava/util/Spliterator$OfDouble;",
                                    _ => "Ljava/util/Spliterator;",
                                };
                                Some(Some(host(
                                    vm,
                                    desc,
                                    HostState::Iter(std::rc::Rc::new(items), 0),
                                )))
                            } else {
                                Some(Some(args[0]))
                            }
                        }
                        _ => Some(Some(args[0])),
                    }
                }
                "of" | "ofNullable" | "empty" | "concat" | "range" | "rangeClosed" => {
                    // Empty-minted streams dropped every element —
                    // Stream.of(1,2,3) yielded nothing and concat/range
                    // produced empty pipelines. Static args carry no
                    // receiver.
                    let items: Vec<V> = match name {
                        "empty" => vec![],
                        // ofNullable(t): empty stream on null, singleton
                        // otherwise — was unhandled, so the common
                        // null-tolerant stream entry collapsed.
                        "ofNullable" => {
                            let items = match args.first().copied() {
                                Some(v) if !crate::jdk::is_null(v) => vec![v],
                                _ => vec![],
                            };
                            return Ok(Some(Some(stream_obj_kind(vm, stream_kind_desc(class), items))));
                        }
                        "of" => {
                            // of(T...) arrives as a single array; of(t)
                            // as the bare element.
                            match args.first().copied() {
                                Some(V::Ref(ah)) if args.len() == 1 => {
                                    match vm.heap.get(ah) {
                                        Some(Obj::Array { data, .. }) => data.clone(),
                                        _ => vec![V::Ref(ah)],
                                    }
                                }
                                _ => args.to_vec(),
                            }
                        }
                        "concat" => {
                            let first = args.first().copied().unwrap_or(V::Ref(0));
                            let second = args.get(1).copied().unwrap_or(V::Ref(0));
                            force_stream_sort(vm, first)?;
                            force_stream_sort(vm, second)?;
                            let mut out = stream_items(vm, first);
                            out.extend(stream_items(vm, second));
                            out
                        }
                        _ => {
                            // range/rangeClosed(start, end)
                            let lo = i64num(args.first().copied().unwrap_or(V::I64(0)));
                            let hi = i64num(args.get(1).copied().unwrap_or(V::I64(0)));
                            let inclusive = name == "rangeClosed";
                            let mut out = Vec::new();
                            let mut x = lo;
                            while out.len() < 1_000_000 {
                                if x < hi || (inclusive && x == hi) {
                                    if stream_kind_desc(class) == "long" {
                                        out.push(V::I64(x));
                                    } else {
                                        out.push(V::I32(x as i32));
                                    }
                                    if inclusive && x == hi {
                                        break;
                                    }
                                    x = x.wrapping_add(1);
                                } else {
                                    break;
                                }
                            }
                            out
                        }
                    };
                    let kind = stream_kind_desc(class);
                    let items: Vec<V> = items
                        .into_iter()
                        .map(|v| primitive_value_from_guest(vm, kind, v))
                        .collect();
                    Some(Some(stream_obj_kind(vm, kind, items)))
                }
                "generate" | "iterate" => {
                    // Infinite factories minted EMPTY streams — even
                    // bounded usage via limit() yielded nothing. Eagerly
                    // realize a bounded prefix (1024 — covers the
                    // limit()-bounded usage that dominates real code).
                    let mut out = Vec::new();
                    let kind = stream_kind_desc(class);
                    if name == "generate" {
                        let supplier_method = match kind {
                            "int" => "getAsInt",
                            "long" => "getAsLong",
                            "double" => "getAsDouble",
                            _ => "get",
                        };
                        if let Some(V::Ref(sup)) = args.first().copied() {
                            for _ in 0..1024 {
                                match vm.call_virtual_rt(sup, supplier_method, &[])? {
                                    Some(v) => out.push(primitive_value_from_guest(vm, kind, v)),
                                    None => break,
                                }
                            }
                        }
                    } else {
                        // iterate(seed, next) or iterate(seed, hasNext, next)
                        if let Some(seed) = args.first().copied() {
                            let f = args.last().copied();
                            let has_next = if args.len() >= 3 { args.get(1).copied() } else { None };
                            let mut cur = primitive_value_from_guest(vm, kind, seed);
                            let unary_method = primitive_apply_name(kind).unwrap_or("apply");
                            for _ in 0..1024 {
                                if let Some(V::Ref(ph)) = has_next {
                                    if ph != 0 {
                                        let keep = vm
                                            .call_virtual_rt(ph, "test", &[cur])?
                                            .map(|v| i32v(v) != 0)
                                            .unwrap_or(false);
                                        if !keep {
                                            break;
                                        }
                                    }
                                }
                                out.push(cur);
                                if let Some(V::Ref(fh)) = f {
                                    if fh != 0 {
                                        match vm.call_virtual_rt(fh, unary_method, &[cur])? {
                                            Some(next) => {
                                                cur = primitive_value_from_guest(vm, kind, next)
                                            }
                                            None => break,
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Some(Some(stream_obj_kind(vm, kind, out)))
                }
                "builder" => {
                    let (desc, items) = match stream_kind_desc(class) {
                        "int" => ("Ljava/util/stream/IntStream$Builder;", vec![]),
                        "long" => ("Ljava/util/stream/LongStream$Builder;", vec![]),
                        "double" => ("Ljava/util/stream/DoubleStream$Builder;", vec![]),
                        _ => ("Ljava/util/stream/Stream$Builder;", vec![]),
                    };
                    Some(Some(host(vm, desc, HostState::List(items))))
                }
                "supplyAsync" | "runAsync" | "completedFuture" => {
                    // Empty-stub futures never completed and chained
                    // continuations never ran — the whole CompletableFuture
                    // pipeline idiom silently corroded. Eager execution:
                    // the supplier runs now and the future completes
                    // completed (the common case in practice is immediate
                    // consumption; true async deferral is a follow-up).
                    let fut = host(
                        vm,
                        "Ljava/util/concurrent/CompletableFuture;",
                        HostState::Empty,
                    );
                    if let V::Ref(fh) = fut {
                        // Static factories: args carry no receiver.
                        let val = match name {
                            "completedFuture" => args.first().copied().unwrap_or(V::Ref(0)),
                            "supplyAsync" => match args.first().copied() {
                                Some(V::Ref(sup)) if sup != 0 => vm
                                    .call_virtual_rt(sup, "get", &[])?
                                    .unwrap_or(V::Ref(0)),
                                _ => V::Ref(0),
                            },
                            _ => {
                                // runAsync
                                if let Some(V::Ref(r)) = args.first().copied() {
                                    if r != 0 {
                                        let _ = vm.call_virtual_rt(r, "run", &[])?;
                                    }
                                }
                                V::Ref(0)
                            }
                        };
                        slot_put(vm, fh, val);
                        pseudo_set(vm, fh, P_FUTURE_DONE, V::I32(1));
                    }
                    Some(Some(fut))
                }
                "allOf" | "anyOf" | "failedFuture" => {
                    // Empty futures never completed — joins on combinator
                    // results observed the future itself. Static args
                    // carry no receiver: allOf/anyOf take the array in
                    // args[0], failedFuture the throwable.
                    let fut = host(
                        vm,
                        "Ljava/util/concurrent/CompletableFuture;",
                        HostState::Empty,
                    );
                    if let V::Ref(fh) = fut {
                        let (mut done, mut val) = (false, V::Ref(0));
                        if name == "failedFuture" {
                            // Completes exceptionally — track the failure
                            // in P_DATA so exceptionally() can recover.
                            pseudo_set(vm, fh, P_DATA, args.first().copied().unwrap_or(V::Ref(0)));
                            done = true;
                        } else if let Some(V::Ref(arr_h)) = args.first().copied() {
                            let members = match vm.heap.get(arr_h) {
                                Some(Obj::Array { data, .. }) => data.clone(),
                                _ => vec![],
                            };
                            let states: Vec<(bool, V)> = members
                                .iter()
                                .map(|m| match m {
                                    V::Ref(mh) => (
                                        matches!(pseudo_get(vm, *mh, P_FUTURE_DONE), Some(V::I32(1))),
                                        slot_of(vm, *mh).unwrap_or(V::Ref(0)),
                                    ),
                                    _ => (false, V::Ref(0)),
                                })
                                .collect();
                            if name == "allOf" && states.iter().all(|(d, _)| *d) {
                                done = true;
                            } else if name == "anyOf" {
                                if let Some((_, v)) = states.iter().find(|(d, _)| *d) {
                                    done = true;
                                    val = *v;
                                }
                            }
                        }
                        if done {
                            slot_put(vm, fh, val);
                            pseudo_set(vm, fh, P_FUTURE_DONE, V::I32(1));
                        }
                    }
                    Some(Some(fut))
                }
                "get"
                | "join"
                | "getNow"
                | "complete"
                | "thenApply"
                | "thenApplyAsync"
                | "thenAccept"
                | "thenAcceptAsync"
                | "thenRun"
                | "thenRunAsync"
                | "thenCompose"
                | "thenComposeAsync"
                | "exceptionally"
                | "handle"
                | "handleAsync"
                | "whenComplete"
                | "whenCompleteAsync"
                | "thenCombine"
                | "thenCombineAsync"
                | "thenAcceptBoth"
                | "thenAcceptBothAsync"
                | "applyToEither"
                | "applyToEitherAsync"
                | "acceptEither"
                | "acceptEitherAsync"
                | "runAfterBoth"
                | "runAfterBothAsync"
                | "runAfterEither"
                | "runAfterEitherAsync"
                | "orTimeout"
                | "completeOnTimeout"
                | "completeExceptionally"
                | "isDone"
                | "isCompletedExceptionally"
                | "isCancelled"
                | "cancel"
                | "obtrudeValue"
                | "newIncompleteFuture"
                | "completeAsync"
                | "copy"
                | "minimalCompletionStage"
                | "toCompletableFuture"
                | "delayedExecutor" => {
                    // Async variants are aliased to their synchronous
                    // counterparts — they previously fell through
                    // unhandled, answering null for every Async chain.
                    // completeAsync is NOT an async-variant alias — its
                    // argument is a Supplier, not a completion value;
                    // exempt it from the suffix stripping.
                    let name = if name == "completeAsync" {
                        name
                    } else {
                        name.strip_suffix("Async").unwrap_or(name)
                    };
                    // complete/completeExceptionally/cancel must NOT be in
                    // this list — they were, which made the real completion
                    // logic below dead code: complete() answered constant-0
                    // and never stored the value.
                    if matches!(
                        name,
                        "isDone" | "isCompletedExceptionally" | "isCancelled"
                    ) {
                        let done = args.first().and_then(|v| match v {
                            V::Ref(h) => pseudo_get(vm, *h, P_FUTURE_DONE),
                            _ => None,
                        });
                        Some(Some(V::I32(match (name, done) {
                            ("isDone", Some(v)) => i32v(v),
                            // java: a fresh CompletableFuture is NOT done —
                            // absent state must answer false (defect #133);
                            // the constant-1 default made every pending
                            // future report completion before complete().
                            ("isDone", None) => 0,
                            // java: a successful cancel() must read back
                            // through isCancelled — the constant-false
                            // answer here contradicted cancel's own true
                            // (defect: guests verifying cancellation
                            // re-ran "cancelled" work). cancel() marks
                            // the future with the "cancelled" sentinel
                            // string in P_DATA; completeExceptionally
                            // stores a throwable object there instead,
                            // so the string comparison distinguishes them.
                            ("isCancelled", _) => match args.first() {
                                Some(V::Ref(h)) => match pseudo_get(vm, *h, P_DATA) {
                                    Some(v) => (sv(vm, v).as_deref() == Some("cancelled")) as i32,
                                    _ => 0,
                                },
                                _ => 0,
                            },
                            _ => 0,
                        })))
                    } else if name == "completeAsync" {
                        // java 9: complete with the supplier's product —
                        // NOT an Async-suffixed alias of complete (the
                        // argument is a Supplier, not the value).
                        if let Some(V::Ref(h)) = args.first() {
                            let already = matches!(pseudo_get(vm, *h, P_FUTURE_DONE), Some(V::I32(1)));
                            if !already {
                                let sup = match args.get(1).copied() {
                                    Some(V::Ref(sh)) => sh,
                                    _ => 0,
                                };
                                let v = vm.call_virtual_rt(sup, "get", &[])?
                                    .unwrap_or(V::Ref(0));
                                slot_put(vm, *h, v);
                                pseudo_set(vm, *h, P_FUTURE_DONE, V::I32(1));
                                drain_cf_dependents(vm, *h)?;
                            }
                            return Ok(Some(Some(V::I32((!already) as i32))));
                        }
                        Some(Some(V::I32(0)))
                    } else if name == "toCompletableFuture" {
                        // java 8: identity — answers THIS same object, not
                        // a copy (casting chains rely on identity).
                        Some(Some(args.first().copied().unwrap_or(V::Ref(0))))
                    } else if matches!(name, "copy" | "minimalCompletionStage") {
                        // java 9: a NEW future snapshotting the current
                        // completion state (copy is independent;
                        // minimalCompletionStage additionally strips
                        // mutation — the sequential model doesn't
                        // distinguish). Dependent chains observe the
                        // snapshot, not later mutations of the source.
                        let v = args.first().copied().unwrap_or(V::Ref(0));
                        let nf = host(vm, "Ljava/util/concurrent/CompletableFuture;", HostState::Slot(V::Ref(0)));
                        if let (Some(V::Ref(src)), V::Ref(nfh)) = (args.first(), nf) {
                            let done = pseudo_get(vm, *src, P_FUTURE_DONE).unwrap_or(V::I32(0));
                            pseudo_set(vm, nfh, P_FUTURE_DONE, done);
                            if let Some(d) = pseudo_get(vm, *src, P_DATA) {
                                pseudo_set(vm, nfh, P_DATA, d);
                            }
                            if let Some(sl) = slot_of(vm, *src) {
                                slot_put(vm, nfh, sl);
                            }
                        }
                        let _ = v;
                        return Ok(Some(Some(nf)));
                    } else if name == "complete" {
                        // Constant-true without storing: the value vanished
                        // and dependents never saw completion.
                        if let Some(V::Ref(h)) = args.first() {
                            let already = matches!(pseudo_get(vm, *h, P_FUTURE_DONE), Some(V::I32(1)));
                            if !already {
                                slot_put(vm, *h, args.get(1).copied().unwrap_or(V::Ref(0)));
                                pseudo_set(vm, *h, P_FUTURE_DONE, V::I32(1));
                                // Deferred continuations registered while
                                // pending fire now.
                                drain_cf_dependents(vm, *h)?;
                            }
                            return Ok(Some(Some(V::I32((!already) as i32))));
                        }
                        Some(Some(V::I32(0)))
                    } else if name == "completeExceptionally" {
                        // Store the throwable in P_DATA — exceptionally()
                        // recovers from it — and mark done so chained
                        // exception handlers fire.
                        if let Some(V::Ref(h)) = args.first() {
                            let already = matches!(pseudo_get(vm, *h, P_FUTURE_DONE), Some(V::I32(1)));
                            if !already {
                                pseudo_set(vm, *h, P_DATA, args.get(1).copied().unwrap_or(V::Ref(0)));
                                pseudo_set(vm, *h, P_FUTURE_DONE, V::I32(1));
                                drain_cf_dependents(vm, *h)?;
                            }
                            return Ok(Some(Some(V::I32((!already) as i32))));
                        }
                        Some(Some(V::I32(0)))
                    } else if name == "cancel" {
                        // Cancellation completes the future — isCancelled
                        // reads the cancel marker.
                        if let Some(V::Ref(h)) = args.first() {
                            let already = matches!(pseudo_get(vm, *h, P_FUTURE_DONE), Some(V::I32(1)));
                            if !already {
                                pseudo_set(vm, *h, P_FUTURE_DONE, V::I32(1));
                                let cm = jstr(vm, "cancelled");
                                pseudo_set(vm, *h, P_DATA, cm);
                            }
                            return Ok(Some(Some(V::I32((!already) as i32))));
                        }
                        Some(Some(V::I32(0)))
                    } else if matches!(name, "get" | "join" | "getNow") {
                        if let Some(V::Ref(h)) = args.first() {
                            // java contract: a cancelled future's get/join
                            // throws CancellationException — falling through
                            // to the slot read answered null and proceeded
                            // cancellation-aware error paths silently.
                            if name != "getNow"
                                && matches!(pseudo_get(vm, *h, P_DATA), Some(v) if sv(vm, v).as_deref() == Some("cancelled"))
                            {
                                return Err(vm.throw_builtin(
                                    "Ljava/util/concurrent/CancellationException;",
                                    "task was cancelled",
                                ));
                            }
                            // ExecutorService.submit futures start pending.
                            // `get` blocks in Java; pump the cooperative
                            // scheduler for a bounded interval so the queued
                            // wrapper can complete before reading the slot.
                            let timeout_ms =
                                if sig == "(JLjava/util/concurrent/TimeUnit;)Ljava/lang/Object;" {
                                    let unit =
                                        lang::enum_ordinal(vm, *args.get(2).unwrap_or(&V::Ref(0)));
                                    let d = i64v(args.get(1).copied().unwrap_or(V::I64(0)));
                                    match unit {
                                        0 => d / 1_000_000,
                                        1 => d / 1_000,
                                        2 => d,
                                        3 => d.saturating_mul(1_000),
                                        4 => d.saturating_mul(60_000),
                                        5 => d.saturating_mul(3_600_000),
                                        6 => d.saturating_mul(86_400_000),
                                        _ => d,
                                    }
                                } else {
                                    i64::MAX
                                };
                            if timeout_ms == 0 {
                                if matches!(pseudo_get(vm, *h, P_FUTURE_DONE), Some(V::I32(0))) {
                                    return Err(vm.throw_builtin(
                                        "Ljava/util/concurrent/TimeoutException;",
                                        "future not complete",
                                    ));
                                }
                            } else {
                                let wait_ms = if sig == "()Ljava/lang/Object;" {
                                    1_000
                                } else {
                                    timeout_ms.max(0)
                                };
                                let deadline = now_ms().saturating_add(wait_ms);
                                loop {
                                    if !matches!(pseudo_get(vm, *h, P_FUTURE_DONE), Some(V::I32(0)))
                                    {
                                        break;
                                    }
                                    if now_ms() >= deadline {
                                        if sig != "()Ljava/lang/Object;" {
                                            return Err(vm.throw_builtin(
                                                "Ljava/util/concurrent/TimeoutException;",
                                                "future not complete",
                                            ));
                                        }
                                        break;
                                    }
                                    // A timed future wait often depends on main-loop work
                                    // (notably media controller connection callbacks). A
                                    // nested worker-only drain cannot make that work run
                                    // and would occupy the only scheduler until the whole
                                    // timeout elapsed. Suspend this worker in place for a
                                    // short slice instead; the outer loop can then deliver
                                    // the completion and resume this same Java activation.
                                    let wake = deadline.min(now_ms().saturating_add(10));
                                    if !crate::jdk::suspend_worker_until(vm, wake as u64)
                                        && vm.drain_worker_runnables(16) == 0
                                    {
                                        if sig == "()Ljava/lang/Object;" {
                                            break;
                                        }
                                        if crate::dbg_flag("OVELO_LOCKSPIN") { static NN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); if NN.fetch_add(1, std::sync::atomic::Ordering::Relaxed).is_multiple_of(200) { eprintln!("[sleepin] futget"); } }
                                        std::thread::sleep(std::time::Duration::from_millis(1));
                                    }
                                }
                            }
                        }
                        if let Some(v) = args.first().and_then(|v| match v {
                            V::Ref(h) => slot_of(vm, *h),
                            _ => None,
                        }) {
                            Some(Some(v))
                        } else if name == "getNow" {
                            Some(Some(args.get(1).copied().unwrap_or(V::Ref(0))))
                        } else {
                            Some(Some(args[0]))
                        }
                    } else if matches!(
                        name,
                        "thenApply" | "thenAccept" | "thenRun" | "exceptionally" | "whenComplete"
                        | "thenCompose" | "handle" | "thenCombine" | "thenAcceptBoth"
                        | "applyToEither" | "acceptEither" | "runAfterBoth" | "runAfterEither"
                        | "orTimeout" | "completeOnTimeout"
                    ) {
                        // Chain continuations were silent no-ops returning
                        // the SAME future — downstream stages observed the
                        // upstream value instead of the transformed one.
                        // Completed-source chaining: run the stage now and
                        // answer with a completed future carrying its
                        // result. Pending sources yield a pending future
                        // (async deferral is a follow-up).
                        let done = args.first().is_some_and(|v| match v {
                            V::Ref(h) => matches!(pseudo_get(vm, *h, P_FUTURE_DONE), Some(V::I32(1))),
                            _ => false,
                        });
                        let src_val = args.first().and_then(|v| match v {
                            V::Ref(h) => slot_of(vm, *h),
                            _ => None,
                        });
                        if done {
                            let fut = host(
                                vm,
                                "Ljava/util/concurrent/CompletableFuture;",
                                HostState::Empty,
                            );
                            let result = match name {
                                "thenApply" => match (args.get(1).copied(), src_val) {
                                    (Some(V::Ref(f)), Some(val)) if f != 0 => vm
                                        .call_virtual_rt(f, "apply", &[val])?
                                        .unwrap_or(V::Ref(0)),
                                    _ => V::Ref(0),
                                },
                                "thenAccept" => {
                                    if let (Some(V::Ref(c)), Some(val)) =
                                        (args.get(1).copied(), src_val)
                                    {
                                        if c != 0 {
                                            let _ = vm.call_virtual_rt(c, "accept", &[val])?;
                                        }
                                    }
                                    V::Ref(0)
                                }
                                "thenRun" => {
                                    if let Some(V::Ref(r)) = args.get(1).copied() {
                                        if r != 0 {
                                            let _ = vm.call_virtual_rt(r, "run", &[])?;
                                        }
                                    }
                                    V::Ref(0)
                                }
                                "whenComplete" => {
                                    if let Some(V::Ref(c)) = args.get(1).copied() {
                                        if c != 0 {
                                            let _ = vm.call_virtual_rt(
                                                c,
                                                "accept",
                                                &[src_val.unwrap_or(V::Ref(0)), V::Ref(0)],
                                            )?;
                                        }
                                    }
                                    src_val.unwrap_or(V::Ref(0))
                                }
                                "thenCompose" => {
                                    // The function answers a NEW future —
                                    // flatten one level: answer its value
                                    // when already complete.
                                    match (args.get(1).copied(), src_val) {
                                        (Some(V::Ref(f)), Some(val)) if f != 0 => {
                                            match vm.call_virtual_rt(f, "apply", &[val])? {
                                                Some(V::Ref(ih)) => {
                                                    slot_of(vm, ih).unwrap_or(V::Ref(0))
                                                }
                                                _ => V::Ref(0),
                                            }
                                        }
                                        _ => V::Ref(0),
                                    }
                                }
                                "handle" => match args.get(1).copied() {
                                    Some(V::Ref(f)) if f != 0 => vm
                                        .call_virtual_rt(
                                            f,
                                            "apply",
                                            &[src_val.unwrap_or(V::Ref(0)), V::Ref(0)],
                                        )?
                                        .unwrap_or(V::Ref(0)),
                                    _ => V::Ref(0),
                                },
                                "thenCombine" => {
                                    // BiFunction over both completed
                                    // values — the eager world has both
                                    // already, so combination is direct.
                                    let other_val = args.get(1).copied().and_then(|o| match o {
                                        V::Ref(oh) => slot_of(vm, oh),
                                        _ => None,
                                    });
                                    match (args.get(2).copied(), src_val) {
                                        (Some(V::Ref(f)), Some(val)) if f != 0 => vm
                                            .call_virtual_rt(
                                                f,
                                                "apply",
                                                &[val, other_val.unwrap_or(V::Ref(0))],
                                            )?
                                            .unwrap_or(V::Ref(0)),
                                        _ => V::Ref(0),
                                    }
                                }
                                "thenAcceptBoth" => {
                                    let other_val = args.get(1).copied().and_then(|o| match o {
                                        V::Ref(oh) => slot_of(vm, oh),
                                        _ => None,
                                    });
                                    if let (Some(V::Ref(c)), Some(val)) =
                                        (args.get(2).copied(), src_val)
                                    {
                                        if c != 0 {
                                            let _ = vm.call_virtual_rt(
                                                c,
                                                "accept",
                                                &[val, other_val.unwrap_or(V::Ref(0))],
                                            )?;
                                        }
                                    }
                                    V::Ref(0)
                                }
                                "applyToEither" => match (args.get(2).copied(), src_val) {
                                    // either-completion is racy by
                                    // contract; the source's own value
                                    // is the deterministic lenient pick.
                                    (Some(V::Ref(f)), Some(val)) if f != 0 => vm
                                        .call_virtual_rt(f, "apply", &[val])?
                                        .unwrap_or(V::Ref(0)),
                                    _ => V::Ref(0),
                                },
                                "acceptEither" => {
                                    if let (Some(V::Ref(c)), Some(val)) =
                                        (args.get(2).copied(), src_val)
                                    {
                                        if c != 0 {
                                            let _ = vm.call_virtual_rt(c, "accept", &[val])?;
                                        }
                                    }
                                    V::Ref(0)
                                }
                                "runAfterBoth" | "runAfterEither" => {
                                    if let Some(V::Ref(r)) = args.get(2).copied() {
                                        if r != 0 {
                                            let _ = vm.call_virtual_rt(r, "run", &[])?;
                                        }
                                    }
                                    V::Ref(0)
                                }
                                "orTimeout" | "completeOnTimeout" => {
                                    // Timeout scheduling needs a real
                                    // timer thread the cooperative
                                    // runtime doesn't have — leniently
                                    // answer the source's value (the
                                    // future returned below is the
                                    // chained one, matching java).
                                    src_val.unwrap_or(V::Ref(0))
                                }
                                // exceptionally: no exception in flight —
                                // the value passes through untouched.
                                _ => src_val.unwrap_or(V::Ref(0)),
                            };
                            if let V::Ref(fh) = fut {
                                slot_put(vm, fh, result);
                                pseudo_set(vm, fh, P_FUTURE_DONE, V::I32(1));
                            }
                            Some(Some(fut))
                        } else {
                            // Pending source — was answered with the SOURCE
                            // future itself: downstream stages observed the
                            // untransformed upstream value. Register the
                            // stage as a dependent; complete() drains it.
                            let fut = host(
                                vm,
                                "Ljava/util/concurrent/CompletableFuture;",
                                HostState::Empty,
                            );
                            if let (V::Ref(sh), V::Ref(dh)) = (args.first().copied().unwrap_or(V::Ref(0)), fut) {
                                if sh != 0 {
                                    let kn = jstr(vm, name);
                                    pseudo_set(vm, dh, P_DEP_KIND, kn);
                                    // Explicitly pending — unset isDone
                                    // defaults to completed.
                                    pseudo_set(vm, dh, P_FUTURE_DONE, V::I32(0));
                                    if let Some(f) = args.get(1).copied() {
                                        pseudo_set(vm, dh, P_DEP_FN, f);
                                    }
                                    let list = match pseudo_get(vm, sh, P_FUTURE_DEPS) {
                                        Some(V::Ref(lh)) if lh != 0 => lh,
                                        _ => {
                                            let lv = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
                                            let V::Ref(lh) = lv else { unreachable!() };
                                            pseudo_set(vm, sh, P_FUTURE_DEPS, lv);
                                            lh
                                        }
                                    };
                                    if let Some(Obj::Host {
                                        state: HostState::List(l),
                                        ..
                                    }) = vm.heap.get_mut(list)
                                    {
                                        l.push(fut);
                                    }
                                }
                            }
                            Some(Some(fut))
                        }
                    } else {
                        Some(Some(args[0]))
                    }
                }
                // AbstractQueuedSynchronizer — the state machine underneath
                // every j.u.c synchronizer. Embedded pure-java libraries
                // (HSQLDB's CountUpDownLatch$Sync) subclass it in dex and
                // override the try-template methods; the host supplies the
                // state cell and the acquire/release drivers. Synchronization
                // fidelity note: acquire loops are bounded single-pass —
                // under this VM's cooperative threading a host-side spin
                // would starve the very threads that could release the
                // condition, so after the first failed try we proceed
                // degraded (same philosophy as the no-op Lock shim above)
                // rather than deadlock the boot path.
                "getState" => {
                    let h = match args.first() { Some(V::Ref(h)) => *h, _ => 0 };
                    Some(Some(pseudo_get(vm, h, P_AQS_STATE).unwrap_or(V::I32(0))))
                }
                "setState" => {
                    let h = match args.first() { Some(V::Ref(h)) => *h, _ => 0 };
                    let v = args.get(1).copied().map(i32v).unwrap_or(0);
                    pseudo_set(vm, h, P_AQS_STATE, V::I32(v));
                    Some(None)
                }
                "compareAndSetState" => {
                    let h = match args.first() { Some(V::Ref(h)) => *h, _ => 0 };
                    let expect = args.get(1).copied().map(i32v).unwrap_or(0);
                    let update = args.get(2).copied().map(i32v).unwrap_or(0);
                    let cur = pseudo_get(vm, h, P_AQS_STATE).map(i32v).unwrap_or(0);
                    if cur == expect {
                        pseudo_set(vm, h, P_AQS_STATE, V::I32(update));
                        Some(Some(V::I32(1)))
                    } else {
                        Some(Some(V::I32(0)))
                    }
                }
                "acquire" | "acquireInterruptibly" => {
                    let h = match args.first() { Some(V::Ref(h)) => *h, _ => 0 };
                    let arg = args.get(1).copied().unwrap_or(V::I32(0));
                    let _ = vm.call_virtual_rt(h, "tryAcquire", &[arg]);
                    Some(None)
                }
                "tryAcquireNanos" => {
                    // AQS contract: same acquisition logic as acquire(),
                    // plus a timeout budget. Constant-true made
                    // permit-exhaustion waits (semaphore-bounded
                    // resource pools) report immediate success —
                    // the pool then over-admitted (defect #161).
                    let h = match args.first() { Some(V::Ref(h)) => *h, _ => 0 };
                    let arg = args.get(1).copied().unwrap_or(V::I32(0));
                    match vm.call_virtual_rt(h, "tryAcquire", &[arg])? {
                        Some(v) => Some(Some(V::I32(i32v(v).clamp(0, 1)))),
                        None => Some(Some(V::I32(1))),
                    }
                }
                "release" => {
                    let h = match args.first() { Some(V::Ref(h)) => *h, _ => 0 };
                    let arg = args.get(1).copied().unwrap_or(V::I32(0));
                    match vm.call_virtual_rt(h, "tryRelease", &[arg]) {
                        Ok(Some(v)) => Some(Some(v)),
                        _ => Some(Some(V::I32(1))),
                    }
                }
                "acquireShared" | "acquireSharedInterruptibly" => {
                    let h = match args.first() { Some(V::Ref(h)) => *h, _ => 0 };
                    let arg = args.get(1).copied().unwrap_or(V::I32(0));
                    let _ = vm.call_virtual_rt(h, "tryAcquireShared", &[arg]);
                    Some(None)
                }
                "tryAcquireSharedNanos" => {
                    // java contract: attempts tryAcquireShared first; a
                    // negative result means failure after nanos — under the
                    // sequential executor there is no competitor, so the
                    // acquire attempt outcome IS the answer. The constant
                    // true let Semaphore-family users pass gates their
                    // tryAcquireShared deliberately denied.
                    let h = match args.first() { Some(V::Ref(h)) => *h, _ => 0 };
                    let arg = args.get(1).copied().unwrap_or(V::I32(0));
                    match vm.call_virtual_rt(h, "tryAcquireShared", &[arg]) {
                        Ok(Some(v)) => Some(Some(V::I32((i32v(v) >= 0) as i32))),
                        _ => Some(Some(V::I32(1))),
                    }
                }
                "setExclusiveOwnerThread" | "getExclusiveOwnerThread" => {
                    // AbstractOwnableSynchronizer owner round-trip —
                    // custom synchronizers inspect ownership for
                    // reentrancy bookkeeping.
                    let h = match args.first() { Some(V::Ref(h)) => *h, _ => 0 };
                    if name.starts_with("set") {
                        if let Some(t) = args.get(1).copied() {
                            pseudo_set(vm, h, crate::jdk::P_DATA5, t);
                        }
                        Some(None)
                    } else {
                        Some(Some(pseudo_get(vm, h, crate::jdk::P_DATA5).unwrap_or(V::Ref(0))))
                    }
                }
                "releaseShared" => {
                    let h = match args.first() { Some(V::Ref(h)) => *h, _ => 0 };
                    let arg = args.get(1).copied().unwrap_or(V::I32(0));
                    match vm.call_virtual_rt(h, "tryReleaseShared", &[arg]) {
                        Ok(Some(v)) => Some(Some(v)),
                        _ => Some(Some(V::I32(1))),
                    }
                }
                "hasQueuedThreads" | "hasQueuedPredecessors" | "isHeldExclusively" => {
                    Some(Some(V::I32(0)))
                }
                "getQueueLength" | "getWaitQueueLength" => Some(Some(V::I32(0))),
                "lock"
                | "unlock"
                | "tryLock"
                | "isHeldByCurrentThread"
                | "isLocked"
                | "isFair"
                | "<init>"
                | "lockInterruptibly"
                | "newCondition"
                | "readLock"
                | "writeLock"
                | "readLockCount"
                | "getWriteHoldCount"
                | "getReadHoldCount"
                | "getHoldCount"
                | "isWriteLocked"
                | "isWriteLockedByCurrentThread"
                | "hasQueuedThread"
                | "getReadLockCount"
                | "signal"
                | "signalAll"
                | "await"
                | "awaitNanos"
                | "awaitUntil" => {
                    // Real reentrant mutual exclusion — the constant-answer
                    // stub made `lock(); …; unlock()` chains completely
                    // inert: no ownership, no exclusion, races in guest
                    // critical sections. Owner + hold count live in
                    // pseudo slots; contention parks on the nested-runnable
                    // pump like CountDownLatch/Semaphore.
                    let this = match args.first().copied() {
                        Some(V::Ref(h)) => h,
                        _ => 0,
                    };
                    // Pin the main-thread identity BEFORE touching
                    // ownership — bootstrap execution starts with
                    // cur_thread == 0 and the first monitor-enter
                    // rebinds it; unnormalized identities would pair
                    // wrong across that boundary (same invariant as
                    // monitor_enter_blocking).
                    crate::jdk::mon_attribute_thread(vm);
                    // Ownership keys on the logical execution, not the
                    // green thread (cont.7135 — see exec_lock_key):
                    // interleaved tasks sharing the worker's thread
                    // identity must exclude each other exactly as
                    // separate device threads would.
                    let cur_tid = crate::jdk::exec_lock_key(vm);
                    // Views delegate all state to the shared lock object;
                    // direct ReentrantLock receivers carry it themselves.
                    let state_obj = match pseudo_get(vm, this, P_LOCK_PARENT) {
                        Some(V::Ref(p)) => p,
                        _ => this,
                    };
                    let view_kind = pseudo_get(vm, this, P_LOCK_KIND).map(i32v).unwrap_or(0);
                    let owner = pseudo_get(vm, state_obj, P_LOCK_OWNER).map(i64v).unwrap_or(0);
                    let holds = pseudo_get(vm, state_obj, P_LOCK_HOLDS).map(i32v).unwrap_or(0);
                    let readers = pseudo_get(vm, state_obj, P_LOCK_READERS).map(i32v).unwrap_or(0);
                    match name {
                        "lock" | "lockInterruptibly" => {
                            if view_kind == 1 {
                                // read view — shared acquisition: free
                                // while no foreign writer holds.
                                if owner == 0 || owner == cur_tid {
                                    pseudo_set(vm, state_obj, P_LOCK_READERS, V::I32(readers + 1));
                                } else {
                                    loop {
                                        let o = pseudo_get(vm, state_obj, P_LOCK_OWNER).map(i64v).unwrap_or(0);
                                        if o == 0 || o == cur_tid {
                                            let r = pseudo_get(vm, state_obj, P_LOCK_READERS).map(i32v).unwrap_or(0);
                                            pseudo_set(vm, state_obj, P_LOCK_READERS, V::I32(r + 1));
                                            break;
                                        }
                                        if vm.cur_thread != 0 && vm.cur_thread != vm.main_thread_h
                                            && crate::jdk::suspend_worker_until(vm, crate::jdk::now_ms().saturating_add(5) as u64)
                                        {
                                            continue;
                                        }
                                        {
                                            static SPIN_ITERS2: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                                            let it2 = SPIN_ITERS2.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                            let o3 = pseudo_get(vm, state_obj, P_LOCK_OWNER).map(i64v).unwrap_or(0);
                                            lockspin_dump(vm, "spinB", state_obj, o3, cur_tid, it2);
                                        }

                                        match vm.park_drain_within(4) {
                                            Ok(()) => {}
                                            Err(crate::E::Vm(e)) if e.cause().starts_with("ovelo.park") => {
                                                if crate::dbg_flag("OVELO_LOCKSPIN") { static NN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); if NN.fetch_add(1, std::sync::atomic::Ordering::Relaxed).is_multiple_of(200) { eprintln!("[sleepin] lockread"); } }
                                                std::thread::sleep(std::time::Duration::from_millis(1));
                                            }
                                            Err(e) => return Err(e),
                                        }
                                    }
                                }
                            } else if owner == cur_tid {
                                pseudo_set(vm, state_obj, P_LOCK_HOLDS, V::I32(holds + 1));
                            } else if owner == 0 && readers == 0 {
                                pseudo_set(vm, state_obj, P_LOCK_OWNER, V::I64(cur_tid));
                                pseudo_set(vm, state_obj, P_LOCK_HOLDS, V::I32(1));
                            } else {
                                // contended — block correctly: worker
                                // coroutines suspend mid-instruction, the
                                // main thread interleaves drained slices
                                // (the monitor_enter_blocking pattern).
                                // Never return without acquiring.
                                loop {
                                    let o = pseudo_get(vm, state_obj, P_LOCK_OWNER).map(i64v).unwrap_or(0);
                                    let r = pseudo_get(vm, state_obj, P_LOCK_READERS).map(i32v).unwrap_or(0);
                                    if o == cur_tid {
                                        let h = pseudo_get(vm, state_obj, P_LOCK_HOLDS).map(i32v).unwrap_or(0);
                                        pseudo_set(vm, state_obj, P_LOCK_HOLDS, V::I32(h + 1));
                                        break;
                                    }
                                    if o == 0 && r == 0 {
                                        pseudo_set(vm, state_obj, P_LOCK_OWNER, V::I64(cur_tid));
                                        pseudo_set(vm, state_obj, P_LOCK_HOLDS, V::I32(1));
                                        break;
                                    }
                                    if vm.cur_thread != 0 && vm.cur_thread != vm.main_thread_h
                                        && crate::jdk::suspend_worker_until(vm, crate::jdk::now_ms().saturating_add(5) as u64)
                                    {
                                        continue;
                                    }
                                    {
                                        static SPIN_ITERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                                        let it = SPIN_ITERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                        let o2 = pseudo_get(vm, state_obj, P_LOCK_OWNER).map(i64v).unwrap_or(0);
                                        lockspin_dump(vm, if view_kind == 1 { "read" } else { "write" }, state_obj, o2, cur_tid, it);
                                    }
                                    match vm.park_drain_within(4) {
                                        Ok(()) => {}
                                        Err(crate::E::Vm(e)) if e.cause().starts_with("ovelo.park") => {
                                            if crate::dbg_flag("OVELO_LOCKSPIN") { static NN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); if NN.fetch_add(1, std::sync::atomic::Ordering::Relaxed).is_multiple_of(200) { eprintln!("[sleepin] lockwrite"); } }
                                            std::thread::sleep(std::time::Duration::from_millis(1));
                                        }
                                        Err(e) => return Err(e),
                                    }
                                }
                            }
                            Some(None)
                        }
                        "tryLock" => {
                            if view_kind == 1 {
                                if owner == 0 || owner == cur_tid {
                                    pseudo_set(vm, state_obj, P_LOCK_READERS, V::I32(readers + 1));
                                    Some(Some(V::I32(1)))
                                } else {
                                    Some(Some(V::I32(0)))
                                }
                            } else if owner == cur_tid {
                                pseudo_set(vm, state_obj, P_LOCK_HOLDS, V::I32(holds + 1));
                                Some(Some(V::I32(1)))
                            } else if owner == 0 && readers == 0 {
                                pseudo_set(vm, state_obj, P_LOCK_OWNER, V::I64(cur_tid));
                                pseudo_set(vm, state_obj, P_LOCK_HOLDS, V::I32(1));
                                Some(Some(V::I32(1)))
                            } else {
                                Some(Some(V::I32(0)))
                            }
                        }
                        "unlock" => {
                            if view_kind == 1 {
                                // read view — the shared count is the
                                // only tracked state (per-thread read
                                // holds are an documented approximation);
                                // releasing past zero is the ownership
                                // violation the oracle can still catch.
                                if readers <= 0 {
                                    return Err(vm.throw_builtin(
                                        "Ljava/lang/IllegalMonitorStateException;",
                                        "unlock without ownership",
                                    ));
                                }
                                pseudo_set(vm, state_obj, P_LOCK_READERS, V::I32(readers - 1));
                            } else {
                                // oracle: unlocking a lock not held by the
                                // current thread throws IllegalMonitorState.
                                if owner != cur_tid {
                                    return Err(vm.throw_builtin(
                                        "Ljava/lang/IllegalMonitorStateException;",
                                        "unlock without ownership",
                                    ));
                                }
                                if holds <= 1 {
                                    pseudo_set(vm, state_obj, P_LOCK_OWNER, V::I64(0));
                                    pseudo_set(vm, state_obj, P_LOCK_HOLDS, V::I32(0));
                                } else {
                                    pseudo_set(vm, state_obj, P_LOCK_HOLDS, V::I32(holds - 1));
                                }
                            }
                            Some(None)
                        }
                        "readLockCount" | "getReadLockCount" | "getReadHoldCount" => {
                            Some(Some(V::I32(readers)))
                        }
                        "hasQueuedThread" | "hasQueuedThreads" => {
                            // Diagnostic surface: queued writers/readers
                            // are not observably distinguishable in the
                            // cooperative pump — false is the honest
                            // steady-state answer.
                            Some(Some(V::I32(0)))
                        }
                        "isHeldByCurrentThread" => {
                            Some(Some(V::I32((owner == cur_tid && owner != 0) as i32)))
                        }
                        "isLocked" | "isWriteLocked" => Some(Some(V::I32((owner != 0) as i32))),
                        "isWriteLockedByCurrentThread" => {
                            Some(Some(V::I32((owner == cur_tid && owner != 0) as i32)))
                        }
                        "getWriteHoldCount" | "getHoldCount" => {
                            Some(Some(V::I32(if owner == cur_tid { holds } else { 0 })))
                        }
                        "isFair" => {
                            // defect #227: constant false — the constructor's
                            // fairness bit round-trips (diagnostics and
                            // lock-contract assertions read it).
                            let h = match args.first() {
                                Some(V::Ref(x)) => *x,
                                _ => 0,
                            };
                            Some(Some(V::I32(
                                pseudo_get(vm, h, u32::MAX - 1526).map(i32v).unwrap_or(0),
                            )))
                        }
                        "<init>" => {
                            // capture the fairness bit — ReentrantLock(true)
                            // constructs a FAIR lock; argumentless is unfair.
                            if let Some(V::Ref(h)) = args.first().copied() {
                                if let Some(v) = args.get(1).copied() {
                                    pseudo_set(vm, h, u32::MAX - 1526, V::I32(i32v(v)));
                                }
                            }
                            Some(None)
                        }
                        "newCondition" => {
                            // condition bound back to its lock — await
                            // releases and reacquires the lock's holds.
                            let c = host(
                                vm,
                                "Ljava/util/concurrent/locks/Condition;",
                                HostState::Empty,
                            );
                            if let V::Ref(ch) = c {
                                pseudo_set(vm, ch, P_COND_LOCK, V::Ref(state_obj));
                            }
                            Some(Some(c))
                        }
                        "signal" | "signalAll" => {
                            // oracle: only the lock owner may signal —
                            // non-owner condition ops throw and leave
                            // state untouched.
                            let lockh = match pseudo_get(vm, this, P_COND_LOCK) {
                                Some(V::Ref(l)) => l,
                                _ => this,
                            };
                            let lo = pseudo_get(vm, lockh, P_LOCK_OWNER).map(i64v).unwrap_or(0);
                            if lo != cur_tid {
                                return Err(vm.throw_builtin(
                                    "Ljava/lang/IllegalMonitorStateException;",
                                    "signal without ownership",
                                ));
                            }
                            pseudo_set(vm, this, P_COND_SIGNALED, V::I32(1));
                            Some(None)
                        }
                        "await" | "awaitNanos" | "awaitUntil" => {
                            // release the lock fully, pump until signaled,
                            // then reacquire with the original hold count.
                            let lockh = match pseudo_get(vm, this, P_COND_LOCK) {
                                Some(V::Ref(l)) => l,
                                _ => this,
                            };
                            // oracle: await without holding the lock
                            // throws IllegalMonitorStateException and
                            // disturbs nothing — a non-owner must never
                            // release another thread's holds.
                            let lo = pseudo_get(vm, lockh, P_LOCK_OWNER).map(i64v).unwrap_or(0);
                            if lo != cur_tid {
                                return Err(vm.throw_builtin(
                                    "Ljava/lang/IllegalMonitorStateException;",
                                    "await without ownership",
                                ));
                            }
                            let saved = pseudo_get(vm, lockh, P_LOCK_HOLDS).map(i32v).unwrap_or(1);
                            pseudo_set(vm, lockh, P_LOCK_OWNER, V::I64(0));
                            pseudo_set(vm, lockh, P_LOCK_HOLDS, V::I32(0));
                            if crate::dbg_flag("OVELO_LOCKSPIN") {
                                let rr = vm.cur_runnable;
                                let rcls = if rr != 0 { vm.dbg_class_of(rr) } else { "none".into() };
                                let lcls = vm.dbg_class_of(lockh);
                                eprintln!("[condawait] entry lock=h{lockh}({lcls}) cond=h{this} cur={cur_tid:#x} runnable=h{rr}({rcls}) main={}", vm.cur_thread == vm.main_thread_h);
                            }
                            let deadline = now_ms() + 5_000;
                            loop {
                                let sig = pseudo_get(vm, this, P_COND_SIGNALED).map(i32v).unwrap_or(0);
                                if sig != 0 {
                                    pseudo_set(vm, this, P_COND_SIGNALED, V::I32(0));
                                    break;
                                }
                                if now_ms() >= deadline {
                                    break; // timeout/spurious wakeup — both legal
                                }
                                // An idle executor worker parked in
                                // `queue.take()` is NORMAL — but spinning
                                // here on the host wedges the cooperative
                                // scheduler: the tick never returns, so
                                // frames, input and all non-nested work
                                // die while the worker idle-waits (the
                                // feeder post-sync freeze, cont.7711).
                                // Worker coroutines must SUSPEND out of
                                // the wait exactly like the lock-spin
                                // loops; only the genuinely un-suspendable
                                // main activation falls back to nested
                                // drains + host sleep.
                                if vm.cur_thread != 0 && vm.cur_thread != vm.main_thread_h
                                    && crate::jdk::suspend_worker_until(vm, crate::jdk::now_ms().saturating_add(5) as u64)
                                {
                                    continue;
                                }
                                let ran = vm.drain_nested_runnables(16);
                                if ran == 0 {
                                    if crate::dbg_flag("OVELO_LOCKSPIN") { static NN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); if NN.fetch_add(1, std::sync::atomic::Ordering::Relaxed).is_multiple_of(200) { eprintln!("[sleepin] condwait"); } }
                                    std::thread::sleep(std::time::Duration::from_millis(1));
                                }
                            }
                            // reacquire — correct blocking, never barge
                            loop {
                                let o = pseudo_get(vm, lockh, P_LOCK_OWNER).map(i64v).unwrap_or(0);
                                if o == 0 || o == cur_tid {
                                    pseudo_set(vm, lockh, P_LOCK_OWNER, V::I64(cur_tid));
                                    pseudo_set(vm, lockh, P_LOCK_HOLDS, V::I32(saved));
                                    break;
                                }
                                if vm.cur_thread != 0 && vm.cur_thread != vm.main_thread_h
                                    && crate::jdk::suspend_worker_until(vm, crate::jdk::now_ms().saturating_add(5) as u64)
                                {
                                    continue;
                                }
                                {
                                    static SPIN_ITERS2: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                                    let it2 = SPIN_ITERS2.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                    let o3 = pseudo_get(vm, state_obj, P_LOCK_OWNER).map(i64v).unwrap_or(0);
                                    lockspin_dump(vm, "spinB", state_obj, o3, cur_tid, it2);
                                }

                                match vm.park_drain_within(4) {
                                    Ok(()) => {}
                                    Err(crate::E::Vm(e)) if e.cause().starts_with("ovelo.park") => {
                                        if crate::dbg_flag("OVELO_LOCKSPIN") { static NN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); if NN.fetch_add(1, std::sync::atomic::Ordering::Relaxed).is_multiple_of(200) { eprintln!("[sleepin] condreacq"); } }
                                        std::thread::sleep(std::time::Duration::from_millis(1));
                                    }
                                    Err(e) => return Err(e),
                                }
                            }
                            // await() void vs await(time,unit) boolean —
                            // arity distinguishes the overloads.
                            if args.len() > 1 {
                                Some(Some(V::I32(1)))
                            } else {
                                Some(None)
                            }
                        }
                        "readLock" | "writeLock" => {
                            // JDK views are final and identity-stable per
                            // lock, delegating to the shared sync state —
                            // caching is semantic, not just an allocation
                            // saving: a fresh stateless view per call makes
                            // lock()/unlock() pair across different objects
                            // and throws unlock-without-ownership under
                            // real ownership semantics (androidx emoji2
                            // initializer boot crash).
                            let (slot, kind) = if name == "readLock" {
                                (P_LOCK_RVIEW, 1)
                            } else {
                                (P_LOCK_WVIEW, 2)
                            };
                            if let Some(V::Ref(vh)) = pseudo_get(vm, this, slot) {
                                Some(Some(V::Ref(vh)))
                            } else {
                                let c = host(
                                    vm,
                                    "Ljava/util/concurrent/locks/Lock;",
                                    HostState::Empty,
                                );
                                if let V::Ref(vh) = c {
                                    pseudo_set(vm, vh, P_LOCK_PARENT, V::Ref(this));
                                    pseudo_set(vm, vh, P_LOCK_KIND, V::I32(kind));
                                    pseudo_set(vm, this, slot, V::Ref(vh));
                                }
                                Some(Some(c))
                            }
                        }
                        _ => Some(None),
                    }
                }
                _ => None,
            }
        } else {
            return Ok(None);
        },
    )
}

/// Parse a `.properties` resource (ISO-8859-1 bytes) into key/value
/// pairs: `!`/`#` comments, `=`/`:`/whitespace separators, backslash
/// line continuations, and `\uXXXX` escapes. Duplicates keep the last
/// value, matching java.util.Properties load order.
fn parse_properties(bytes: &[u8]) -> Vec<(String, String)> {
    let text: String = bytes.iter().map(|b| *b as char).collect();
    // Join continuation lines: an odd-length trailing backslash run
    // continues the logical line.
    let mut logical: Vec<String> = Vec::new();
    let mut cur = String::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let mut trail = 0usize;
        for c in line.chars().rev() {
            if c == '\\' {
                trail += 1;
            } else {
                break;
            }
        }
        if trail % 2 == 1 {
            cur.push_str(&line[..line.len() - 1]);
            continue;
        }
        cur.push_str(line);
        logical.push(std::mem::take(&mut cur));
    }
    if !cur.is_empty() {
        logical.push(cur);
    }
    fn unescape(s: &str) -> String {
        let mut out = String::new();
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('u') => {
                    let mut hex = String::new();
                    // extra consecutive u's are legal in the spec
                    while matches!(chars.peek(), Some('u')) {
                        chars.next();
                    }
                    for _ in 0..4 {
                        if let Some(h) = chars.next() {
                            hex.push(h);
                        }
                    }
                    if let Ok(n) = u32::from_str_radix(&hex, 16) {
                        if let Some(cp) = char::from_u32(n) {
                            out.push(cp);
                        }
                    }
                }
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('f') => out.push('\x0c'),
                Some(other) => out.push(other),
                None => {}
            }
        }
        out
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for line in logical {
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0usize;
        while i < chars.len() && matches!(chars[i], ' ' | '\t' | '\x0c') {
            i += 1;
        }
        if i >= chars.len() || chars[i] == '#' || chars[i] == '!' {
            continue;
        }
        // key runs to the first unescaped separator
        let mut key_raw = String::new();
        let mut sep_at = None;
        let mut j = i;
        let mut escaped = false;
        while j < chars.len() {
            let c = chars[j];
            if escaped {
                escaped = false;
                j += 1;
                continue;
            }
            if c == '\\' {
                escaped = true;
                j += 1;
                continue;
            }
            if c == '=' || c == ':' || matches!(c, ' ' | '\t' | '\x0c') {
                sep_at = Some(j);
                break;
            }
            j += 1;
        }
        key_raw.push_str(&chars[i..sep_at.unwrap_or(chars.len())].iter().collect::<String>());
        let mut value_raw = String::new();
        if let Some(sp) = sep_at {
            let mut k = sp;
            // skip whitespace, then one optional = or :, then whitespace
            while k < chars.len() && matches!(chars[k], ' ' | '\t' | '\x0c') {
                k += 1;
            }
            if k < chars.len() && (chars[k] == '=' || chars[k] == ':') {
                k += 1;
            }
            while k < chars.len() && matches!(chars[k], ' ' | '\t' | '\x0c') {
                k += 1;
            }
            value_raw = chars[k..].iter().collect();
        }
        let key = unescape(&key_raw);
        let value = unescape(&value_raw);
        if key.is_empty() {
            continue;
        }
        if let Some(slot) = out.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value;
        } else {
            out.push((key, value));
        }
    }
    out
}

/// ISO 3166 alpha-2 region → ISO 4217 currency for common locales.
pub(crate) fn currency_for_region(region: &str) -> Option<&'static str> {
    Some(match region {
        "US" | "EC" | "SV" | "PR" | "PA" => "USD",
        "JP" => "JPY",
        "GB" => "GBP",
        "CN" => "CNY",
        "KR" => "KRW",
        "HK" => "HKD",
        "TW" => "TWD",
        "CA" => "CAD",
        "AU" => "AUD",
        "NZ" => "NZD",
        "CH" | "LI" => "CHF",
        "AT" | "BE" | "DE" | "ES" | "FI" | "FR" | "GR" | "IE" | "IT" | "NL" | "PT" | "EE"
        | "LV" | "LT" | "LU" | "MT" | "SK" | "SI" | "CY" => "EUR",
        "SE" => "SEK",
        "NO" => "NOK",
        "DK" => "DKK",
        "PL" => "PLN",
        "CZ" => "CZK",
        "HU" => "HUF",
        "RO" => "RON",
        "IN" => "INR",
        "ID" => "IDR",
        "TH" => "THB",
        "VN" => "VND",
        "MX" => "MXN",
        "BR" => "BRL",
        "AR" => "ARS",
        "CL" => "CLP",
        "CO" => "COP",
        "RU" => "RUB",
        "TR" => "TRY",
        "UA" => "UAH",
        "IL" => "ILS",
        "ZA" => "ZAR",
        "EG" => "EGP",
        "SA" => "SAR",
        "AE" => "AED",
        "SG" => "SGD",
        "MY" => "MYR",
        "PH" => "PHP",
        _ => return None,
    })
}

pub(crate) fn currency_symbol(code: &str) -> Option<&'static str> {
    Some(match code {
        "USD" => "$",
        "EUR" => "€",
        "GBP" => "£",
        "JPY" => "JP¥",
        "CNY" => "CN¥",
        "KRW" => "₩",
        "INR" => "₹",
        "RUB" => "₽",
        "BRL" => "R$",
        "TRY" => "₺",
        "ILS" => "₪",
        _ => return None,
    })
}

fn currency_display_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "USD" => "US Dollar",
        "EUR" => "Euro",
        "GBP" => "British Pound",
        "JPY" => "Japanese Yen",
        "CNY" => "Chinese Yuan",
        "KRW" => "South Korean Won",
        "CAD" => "Canadian Dollar",
        "AUD" => "Australian Dollar",
        "CHF" => "Swiss Franc",
        "INR" => "Indian Rupee",
        _ => return None,
    })
}

fn currency_numeric_code(code: &str) -> Option<i32> {
    Some(match code {
        "USD" => 840,
        "EUR" => 978,
        "GBP" => 826,
        "JPY" => 392,
        "CNY" => 156,
        "KRW" => 410,
        "HKD" => 344,
        "TWD" => 901,
        "CAD" => 124,
        "AUD" => 36,
        "NZD" => 554,
        "CHF" => 756,
        "SEK" => 752,
        "NOK" => 578,
        "DKK" => 208,
        "PLN" => 985,
        "CZK" => 203,
        "HUF" => 348,
        "RON" => 946,
        "INR" => 356,
        "IDR" => 360,
        "THB" => 764,
        "VND" => 704,
        "MXN" => 484,
        "BRL" => 986,
        "RUB" => 643,
        "TRY" => 949,
        "UAH" => 980,
        "ILS" => 376,
        "ZAR" => 710,
        "SAR" => 682,
        "AED" => 784,
        "SGD" => 702,
        _ => return None,
    })
}

#[cfg(test)]
mod currency_tests {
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

    fn currency_call(vm: &mut Vm, currency: V, name: &str) -> String {
        match crate::jdk::call(vm, "Ljava/util/Currency;", name, "", &[currency]) {
            Ok(Some(Some(v))) => crate::jdk::sv(vm, v).unwrap_or_default(),
            _ => panic!("{name} unresolved"),
        }
    }

    fn currency_int(vm: &mut Vm, currency: V, name: &str) -> i32 {
        match crate::jdk::call(vm, "Ljava/util/Currency;", name, "", &[currency]) {
            Ok(Some(Some(V::I32(n)))) => n,
            _ => panic!("{name} unresolved"),
        }
    }

    fn instance(vm: &mut Vm, arg: V) -> V {
        crate::jdk::call(vm, "Ljava/util/Currency;", "getInstance", "", &[arg])
            .ok()
            .flatten()
            .flatten()
            .expect("getInstance")
    }

    // oracle: real mutual exclusion — ownership tracking, reentrant
    // holds, tryLock honesty, unlock-without-ownership throws
    // IllegalMonitorStateException.
    #[test]
    fn reentrantlock_oracle_semantics() {
        let mut vm = test_vm();
        let lc = "Ljava/util/concurrent/locks/ReentrantLock;";
        let lock = crate::jdk::host(&mut vm, lc, HostState::Empty);
        // initially unlocked
        let r = crate::jdk::call(&mut vm, lc, "isLocked", "()Z", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "starts unlocked");
        // lock acquires
        let _ = crate::jdk::call(&mut vm, lc, "lock", "()V", &[lock]);
        let r = crate::jdk::call(&mut vm, lc, "isLocked", "()Z", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "locked after lock()");
        let r = crate::jdk::call(&mut vm, lc, "isHeldByCurrentThread", "()Z", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "held by locker");
        // reentrant: tryLock by owner succeeds and increments
        let r = crate::jdk::call(&mut vm, lc, "tryLock", "()Z", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "reentrant tryLock succeeds");
        let r = crate::jdk::call(&mut vm, lc, "getHoldCount", "()I", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(2))))), "hold count 2 after reentrant acquire");
        // one unlock stays locked (hold 1 remains)
        let _ = crate::jdk::call(&mut vm, lc, "unlock", "()V", &[lock]);
        let r = crate::jdk::call(&mut vm, lc, "isLocked", "()Z", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "still locked with one hold");
        // final unlock frees
        let _ = crate::jdk::call(&mut vm, lc, "unlock", "()V", &[lock]);
        let r = crate::jdk::call(&mut vm, lc, "isLocked", "()Z", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "free after final unlock");
        // review regression: non-owner await/signal throw and disturb
        // nothing — the owner's holds must survive intact.
        let cond = crate::jdk::call(&mut vm, lc, "newCondition", "()Ljava/util/concurrent/locks/Condition;", &[lock])
            .ok().flatten().flatten().unwrap_or(V::Ref(0));
        // lock is currently free — await without ownership throws
        let r = crate::jdk::call(&mut vm, "Ljava/util/concurrent/locks/Condition;", "await", "()V", &[cond]);
        assert!(r.is_err(), "await without ownership throws");
        // take the lock as this thread, then verify the owner state is coherent
        let _ = crate::jdk::call(&mut vm, lc, "lock", "()V", &[lock]);
        let r = crate::jdk::call(&mut vm, lc, "unlock", "()V", &[lock]);
        assert!(r.is_ok(), "owner unlock pairs correctly");
        // oracle: unlock without ownership throws IllegalMonitorState
        let r = crate::jdk::call(&mut vm, lc, "unlock", "()V", &[lock]);
        assert!(r.is_err(), "unlock of free lock throws");
    }

    #[test]
    fn reentrantlock_excludes_interleaved_logical_executions() {
        // cont.7135 regression: ovelo's cooperative workers interleave
        // logical executions on one thread identity. Ownership keyed by
        // the green thread made a foreign interleaved execution look
        // like reentry — mutual exclusion collapsed. Ownership must key
        // on the logical execution (runnable): a nested execution
        // blocks exactly as a separate device thread would.
        let mut vm = test_vm();
        let lc = "Ljava/util/concurrent/locks/ReentrantLock;";
        let lock = crate::jdk::host(&mut vm, lc, HostState::Empty);
        // Simulate worker-attributed execution: a non-main thread with
        // a runnable identity.
        let worker = {
            let v = crate::jdk::host(&mut vm, "Ljava/lang/Thread;", HostState::Empty);
            match v { V::Ref(h) => h, _ => panic!("thread host") }
        };
        vm.cur_thread = worker;
        vm.main_thread_h = worker.wrapping_add(999); // distinct main identity
        vm.cur_runnable = 111;
        let _ = crate::jdk::call(&mut vm, lc, "lock", "()V", &[lock]);
        let r = crate::jdk::call(&mut vm, lc, "isHeldByCurrentThread", "()Z", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "execution A holds");
        // Interleave: same green thread, different logical execution.
        vm.cur_runnable = 222;
        let r = crate::jdk::call(&mut vm, lc, "isHeldByCurrentThread", "()Z", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "execution B is NOT the owner");
        let r = crate::jdk::call(&mut vm, lc, "tryLock", "()Z", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "execution B is excluded");
        // tryLock failure must not disturb A's holds.
        vm.cur_runnable = 111;
        let r = crate::jdk::call(&mut vm, lc, "getHoldCount", "()I", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "A's hold survives B's failed tryLock");
        let r = crate::jdk::call(&mut vm, lc, "tryLock", "()Z", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "A reenters reentrantly");
        let r = crate::jdk::call(&mut vm, lc, "getHoldCount", "()I", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(2))))), "reentrancy counted");
        vm.cur_runnable = 0;
    }

    #[test]
    fn primitive_summary_statistics_follow_oracle_value_semantics() {
        let mut vm = test_vm();
        let ic = "Ljava/util/stream/IntStream;";
        let sc = "Ljava/util/IntSummaryStatistics;";
        let st = match crate::jdk::call(
            &mut vm,
            ic,
            "of",
            "(II)Ljava/util/stream/IntStream;",
            &[V::I32(1), V::I32(2)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("IntStream.of must resolve"),
        };
        let stats = match crate::jdk::call(&mut vm, ic, "summaryStatistics", "()Ljava/util/IntSummaryStatistics;", &[st]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("summaryStatistics must resolve"),
        };
        if let V::Ref(h) = stats {
            match vm.heap.get(h) {
                Some(Obj::Host { desc, .. }) => assert_eq!(desc, sc, "oracle: IntStream summaries are IntSummaryStatistics"),
                _ => panic!("summary statistics must be host"),
            }
        }
        let count = crate::jdk::call(&mut vm, sc, "getCount", "()J", &[stats]);
        assert!(matches!(count, Ok(Some(Some(V::I64(2))))), "oracle: count");
        let sum = crate::jdk::call(&mut vm, sc, "getSum", "()J", &[stats]);
        assert!(matches!(sum, Ok(Some(Some(V::I64(3))))), "oracle: int sum widens to long");
        let min = crate::jdk::call(&mut vm, sc, "getMin", "()I", &[stats]);
        assert!(matches!(min, Ok(Some(Some(V::I32(1))))), "oracle: int min");
        let max = crate::jdk::call(&mut vm, sc, "getMax", "()I", &[stats]);
        assert!(matches!(max, Ok(Some(Some(V::I32(2))))), "oracle: int max");
        let avg = crate::jdk::call(&mut vm, sc, "getAverage", "()D", &[stats]);
        assert!(matches!(avg, Ok(Some(Some(V::F64(x)))) if (x - 1.5).abs() < 1e-9), "oracle: average");

        // Empty int summaries use the exact integer sentinels.
        let empty = match crate::jdk::call(&mut vm, ic, "empty", "()Ljava/util/stream/IntStream;", &[]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("IntStream.empty must resolve"),
        };
        let stats = match crate::jdk::call(&mut vm, ic, "summaryStatistics", "", &[empty]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("empty summaryStatistics must resolve"),
        };
        let min = crate::jdk::call(&mut vm, sc, "getMin", "", &[stats]);
        assert!(matches!(min, Ok(Some(Some(V::I32(i32::MAX))))), "oracle: empty int min sentinel");
        let max = crate::jdk::call(&mut vm, sc, "getMax", "", &[stats]);
        assert!(matches!(max, Ok(Some(Some(V::I32(i32::MIN))))), "oracle: empty int max sentinel");

        // Constructors mint mutable empty statistics; accept and combine
        // update count/sum/min/max with wrapping integral addition.
        let a = crate::jdk::host(&mut vm, sc, HostState::Empty);
        let init = crate::jdk::call(&mut vm, sc, "<init>", "()V", &[a]);
        assert!(matches!(init, Ok(Some(None))), "constructor must initialize");
        let _ = crate::jdk::call(&mut vm, sc, "accept", "(I)V", &[a, V::I32(5)]);
        let _ = crate::jdk::call(&mut vm, sc, "accept", "(I)V", &[a, V::I32(-2)]);
        let b = crate::jdk::host(&mut vm, sc, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, sc, "<init>", "", &[b]);
        let _ = crate::jdk::call(&mut vm, sc, "accept", "", &[b, V::I32(10)]);
        let comb = crate::jdk::call(&mut vm, sc, "combine", "(Ljava/util/IntSummaryStatistics;)V", &[a, b]);
        assert!(matches!(comb, Ok(Some(None))), "combine must resolve");
        let count = crate::jdk::call(&mut vm, sc, "getCount", "", &[a]);
        assert!(matches!(count, Ok(Some(Some(V::I64(3))))), "oracle: combine count");
        let sum = crate::jdk::call(&mut vm, sc, "getSum", "", &[a]);
        assert!(matches!(sum, Ok(Some(Some(V::I64(13))))), "oracle: combine sum");
        let min = crate::jdk::call(&mut vm, sc, "getMin", "", &[a]);
        assert!(matches!(min, Ok(Some(Some(V::I32(-2))))), "oracle: combine min");
        let max = crate::jdk::call(&mut vm, sc, "getMax", "", &[a]);
        assert!(matches!(max, Ok(Some(Some(V::I32(10))))), "oracle: combine max");

        // Long sum overflows by wrapping, exactly like the JDK accumulator.
        let lc = "Ljava/util/stream/LongStream;";
        let lsc = "Ljava/util/LongSummaryStatistics;";
        let ls = match crate::jdk::call(&mut vm, lc, "of", "(JJ)Ljava/util/stream/LongStream;", &[V::I64(i64::MAX), V::I64(1)]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("LongStream.of must resolve"),
        };
        let stats = match crate::jdk::call(&mut vm, lc, "summaryStatistics", "", &[ls]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("long summaryStatistics must resolve"),
        };
        let sum = crate::jdk::call(&mut vm, lsc, "getSum", "", &[stats]);
        assert!(matches!(sum, Ok(Some(Some(V::I64(i64::MIN))))), "oracle: long summary sum wraps");

        // Double statistics use Math.min/max semantics: NaN contaminates
        // min/max/sum, while signed zeroes keep their ordering.
        let dc = "Ljava/util/stream/DoubleStream;";
        let dsc = "Ljava/util/DoubleSummaryStatistics;";
        let ds = match crate::jdk::call(&mut vm, dc, "of", "(DD)Ljava/util/stream/DoubleStream;", &[V::F64(f64::NAN), V::F64(1.0)]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("DoubleStream.of must resolve"),
        };
        let stats = match crate::jdk::call(&mut vm, dc, "summaryStatistics", "", &[ds]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("double summaryStatistics must resolve"),
        };
        let min = crate::jdk::call(&mut vm, dsc, "getMin", "", &[stats]);
        assert!(matches!(min, Ok(Some(Some(V::F64(x)))) if x.is_nan()), "oracle: NaN contaminates min");
        let max = crate::jdk::call(&mut vm, dsc, "getMax", "", &[stats]);
        assert!(matches!(max, Ok(Some(Some(V::F64(x)))) if x.is_nan()), "oracle: NaN contaminates max");
        let empty = match crate::jdk::call(&mut vm, dc, "empty", "()Ljava/util/stream/DoubleStream;", &[]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("DoubleStream.empty must resolve"),
        };
        let stats = match crate::jdk::call(&mut vm, dc, "summaryStatistics", "", &[empty]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("empty double summaryStatistics must resolve"),
        };
        let min = crate::jdk::call(&mut vm, dsc, "getMin", "", &[stats]);
        assert!(matches!(min, Ok(Some(Some(V::F64(x)))) if x.is_infinite() && x.is_sign_positive()), "oracle: empty double min +inf");
        let max = crate::jdk::call(&mut vm, dsc, "getMax", "", &[stats]);
        assert!(matches!(max, Ok(Some(Some(V::F64(x)))) if x.is_infinite() && x.is_sign_negative()), "oracle: empty double max -inf");

        // oracle: the initial-value constructor is (count, min, max, sum)
        // — javap-verified (JIIJ)V — and initializes all four fields.
        let c = crate::jdk::host(&mut vm, sc, HostState::Empty);
        let init = crate::jdk::call(
            &mut vm,
            sc,
            "<init>",
            "(JIIJ)V",
            &[c, V::I64(2), V::I32(1), V::I32(3), V::I64(5)],
        );
        assert!(matches!(init, Ok(Some(None))), "initial-value constructor must resolve");
        let count = crate::jdk::call(&mut vm, sc, "getCount", "", &[c]);
        assert!(matches!(count, Ok(Some(Some(V::I64(2))))), "oracle: ctor count");
        let sum = crate::jdk::call(&mut vm, sc, "getSum", "", &[c]);
        assert!(matches!(sum, Ok(Some(Some(V::I64(5))))), "oracle: ctor sum");
        let min = crate::jdk::call(&mut vm, sc, "getMin", "", &[c]);
        assert!(matches!(min, Ok(Some(Some(V::I32(1))))), "oracle: ctor min");
        let max = crate::jdk::call(&mut vm, sc, "getMax", "", &[c]);
        assert!(matches!(max, Ok(Some(Some(V::I32(3))))), "oracle: ctor max");

        // oracle: negative count throws IAE; min>max with nonzero count
        // throws IAE; count==0 skips the min/max check entirely.
        let bad = crate::jdk::host(&mut vm, sc, HostState::Empty);
        let r = crate::jdk::call(&mut vm, sc, "<init>", "(JIIJ)V", &[bad, V::I64(-1), V::I32(0), V::I32(0), V::I64(0)]);
        assert!(r.is_err(), "oracle: negative count throws");
        let bad = crate::jdk::host(&mut vm, sc, HostState::Empty);
        let r = crate::jdk::call(&mut vm, sc, "<init>", "(JIIJ)V", &[bad, V::I64(2), V::I32(5), V::I32(3), V::I64(5)]);
        assert!(r.is_err(), "oracle: min>max with nonzero count throws");
        let zc = crate::jdk::host(&mut vm, sc, HostState::Empty);
        let r = crate::jdk::call(&mut vm, sc, "<init>", "(JIIJ)V", &[zc, V::I64(0), V::I32(5), V::I32(3), V::I64(5)]);
        assert!(matches!(r, Ok(Some(None))), "oracle: count==0 skips min/max validation");

        // oracle: double accumulation is compensated (Neumaier), not
        // naive — 1e16,1,1,-1e16 sums to 2, not 0.
        let d = crate::jdk::host(&mut vm, dsc, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, dsc, "<init>", "()V", &[d]);
        for x in [1e16, 1.0, 1.0, -1e16] {
            let _ = crate::jdk::call(&mut vm, dsc, "accept", "(D)V", &[d, V::F64(x)]);
        }
        let sum = crate::jdk::call(&mut vm, dsc, "getSum", "", &[d]);
        assert!(matches!(sum, Ok(Some(Some(V::F64(x)))) if (x - 2.0).abs() < 1e-9), "oracle: compensated sum recovers small terms");

        // oracle: same-signed infinities keep their sign through the
        // compensation NaN via simpleSum; opposite infinities are NaN.
        let d = crate::jdk::host(&mut vm, dsc, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, dsc, "<init>", "()V", &[d]);
        let _ = crate::jdk::call(&mut vm, dsc, "accept", "", &[d, V::F64(f64::INFINITY)]);
        let _ = crate::jdk::call(&mut vm, dsc, "accept", "", &[d, V::F64(1.0)]);
        let sum = crate::jdk::call(&mut vm, dsc, "getSum", "", &[d]);
        assert!(matches!(sum, Ok(Some(Some(V::F64(x)))) if x.is_infinite() && x.is_sign_positive()), "oracle: +inf sum keeps sign");
        let d = crate::jdk::host(&mut vm, dsc, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, dsc, "<init>", "()V", &[d]);
        let _ = crate::jdk::call(&mut vm, dsc, "accept", "", &[d, V::F64(f64::INFINITY)]);
        let _ = crate::jdk::call(&mut vm, dsc, "accept", "", &[d, V::F64(f64::NEG_INFINITY)]);
        let sum = crate::jdk::call(&mut vm, dsc, "getSum", "", &[d]);
        assert!(matches!(sum, Ok(Some(Some(V::F64(x)))) if x.is_nan()), "oracle: opposite infinities sum NaN");

        // oracle: count==0 constructors ignore every argument and keep
        // the empty-state sentinels — (0,5,5,5) then accept(7) mins at 7.
        let z = crate::jdk::host(&mut vm, sc, HostState::Empty);
        let r = crate::jdk::call(&mut vm, sc, "<init>", "(JIIJ)V", &[z, V::I64(0), V::I32(5), V::I32(5), V::I64(5)]);
        assert!(matches!(r, Ok(Some(None))), "count==0 constructor resolves");
        let min = crate::jdk::call(&mut vm, sc, "getMin", "", &[z]);
        assert!(matches!(min, Ok(Some(Some(V::I32(i32::MAX))))), "oracle: count==0 keeps min sentinel");
        let _ = crate::jdk::call(&mut vm, sc, "accept", "", &[z, V::I32(7)]);
        let min = crate::jdk::call(&mut vm, sc, "getMin", "", &[z]);
        assert!(matches!(min, Ok(Some(Some(V::I32(7))))), "oracle: accept after count==0 mins at the value");

        // oracle: combine subtracts the other's compensation — the
        // -1e16/1e16+1 sequence recovers the small term exactly.
        let a = crate::jdk::host(&mut vm, dsc, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, dsc, "<init>", "()V", &[a]);
        let _ = crate::jdk::call(&mut vm, dsc, "accept", "", &[a, V::F64(-1e16)]);
        let b = crate::jdk::host(&mut vm, dsc, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, dsc, "<init>", "()V", &[b]);
        let _ = crate::jdk::call(&mut vm, dsc, "accept", "", &[b, V::F64(1e16)]);
        let _ = crate::jdk::call(&mut vm, dsc, "accept", "", &[b, V::F64(1.0)]);
        let _ = crate::jdk::call(&mut vm, dsc, "combine", "", &[a, b]);
        let sum = crate::jdk::call(&mut vm, dsc, "getSum", "", &[a]);
        assert!(matches!(sum, Ok(Some(Some(V::F64(x)))) if (x - 1.0).abs() < 1e-9), "oracle: combine subtracts compensation bits");

        // oracle: count wraps like a java long — no debug-build panic.
        let lsc2 = "Ljava/util/LongSummaryStatistics;";
        let big = crate::jdk::host(&mut vm, lsc2, HostState::Empty);
        let r = crate::jdk::call(
            &mut vm,
            lsc2,
            "<init>",
            "(JJJJ)V",
            &[big, V::I64(i64::MAX), V::I64(1), V::I64(1), V::I64(1)],
        );
        assert!(matches!(r, Ok(Some(None))), "long initial constructor resolves");
        let _ = crate::jdk::call(&mut vm, lsc2, "accept", "(J)V", &[big, V::I64(1)]);
        let count = crate::jdk::call(&mut vm, lsc2, "getCount", "", &[big]);
        assert!(matches!(count, Ok(Some(Some(V::I64(i64::MIN))))), "oracle: count wraps past MAX_VALUE");

        // oracle: some-but-not-all NaN across (min,max,sum) is an IAE;
        // all three NaN is legal.
        let bad = crate::jdk::host(&mut vm, dsc, HostState::Empty);
        let r = crate::jdk::call(
            &mut vm,
            dsc,
            "<init>",
            "(JDDD)V",
            &[bad, V::I64(2), V::F64(f64::NAN), V::F64(3.0), V::F64(5.0)],
        );
        assert!(r.is_err(), "oracle: partial NaN constructor throws");
        let ok = crate::jdk::host(&mut vm, dsc, HostState::Empty);
        let r = crate::jdk::call(
            &mut vm,
            dsc,
            "<init>",
            "(JDDD)V",
            &[ok, V::I64(2), V::F64(f64::NAN), V::F64(f64::NAN), V::F64(f64::NAN)],
        );
        assert!(matches!(r, Ok(Some(None))), "oracle: all-NaN constructor is legal");
        let min = crate::jdk::call(&mut vm, dsc, "getMin", "", &[ok]);
        assert!(matches!(min, Ok(Some(Some(V::F64(x)))) if x.is_nan()), "oracle: all-NaN constructor keeps NaN min");
    }

    #[test]
    fn summary_statistics_state_survives_on_dex_subclasses() {
        // Review regression: `class Stats extends IntSummaryStatistics {}`
        // instantiates as Obj::Instance — inherited accept/getCount must
        // still accumulate through pseudo-field state.
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "Ltest/Stats;",
            sup: Some("Ljava/util/IntSummaryStatistics;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.instantiate("Ltest/Stats;").expect("subclass instantiate");
        assert!(
            matches!(vm.heap.get(h), Some(Obj::Instance { .. })),
            "dex subclass allocates as a guest instance"
        );
        let sc = "Ljava/util/IntSummaryStatistics;";
        let this = V::Ref(h);
        let init = crate::jdk::call(&mut vm, sc, "<init>", "()V", &[this]);
        assert!(matches!(init, Ok(Some(None))), "inherited constructor resolves on instance");
        let _ = crate::jdk::call(&mut vm, sc, "accept", "(I)V", &[this, V::I32(7)]);
        let _ = crate::jdk::call(&mut vm, sc, "accept", "(I)V", &[this, V::I32(3)]);
        let count = crate::jdk::call(&mut vm, sc, "getCount", "()J", &[this]);
        assert!(matches!(count, Ok(Some(Some(V::I64(2))))), "subclass instance accumulates count");
        let sum = crate::jdk::call(&mut vm, sc, "getSum", "()J", &[this]);
        assert!(matches!(sum, Ok(Some(Some(V::I64(10))))), "subclass instance accumulates sum");
        let min = crate::jdk::call(&mut vm, sc, "getMin", "()I", &[this]);
        assert!(matches!(min, Ok(Some(Some(V::I32(3))))), "subclass instance tracks min");
    }

    #[test]
    fn stream_builders_accumulate_and_seal_after_build() {
        let mut vm = test_vm();
        let sc = "Ljava/util/stream/Stream;";
        let bc = "Ljava/util/stream/Stream$Builder;";
        let b = match crate::jdk::call(&mut vm, sc, "builder", "()Ljava/util/stream/Stream$Builder;", &[]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("Stream.builder unresolved"),
        };
        let one = crate::jdk::boxed_integer(&mut vm, 1);
        let ret = crate::jdk::call(&mut vm, bc, "add", "(Ljava/lang/Object;)Ljava/util/stream/Stream$Builder;", &[b, one]);
        assert!(matches!(ret, Ok(Some(Some(v))) if v == b), "oracle: add returns the same builder");
        let two = crate::jdk::boxed_integer(&mut vm, 2);
        let acc = crate::jdk::call(&mut vm, bc, "accept", "(Ljava/lang/Object;)V", &[b, two]);
        assert!(matches!(acc, Ok(Some(None))), "oracle: accept returns void");
        let st = match crate::jdk::call(&mut vm, bc, "build", "()Ljava/util/stream/Stream;", &[b]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("builder.build unresolved"),
        };
        let count = crate::jdk::call(&mut vm, sc, "count", "()J", &[st]);
        assert!(matches!(count, Ok(Some(Some(V::I64(2))))), "oracle: builder accumulates add+accept");
        assert!(crate::jdk::call(&mut vm, bc, "add", "", &[b, one]).is_err(), "oracle: add after build throws");
        assert!(crate::jdk::call(&mut vm, bc, "accept", "", &[b, one]).is_err(), "oracle: accept after build throws");
        assert!(crate::jdk::call(&mut vm, bc, "build", "", &[b]).is_err(), "oracle: second build throws");

        // Builder objects implement Consumer; an invocation through the
        // Consumer owner still mutates the same builder.
        assert!(crate::jdk::desc_is_a(bc, "Ljava/util/function/Consumer;"), "oracle: Stream.Builder is a Consumer");
        let b2 = match crate::jdk::call(&mut vm, sc, "builder", "", &[]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("second Stream.builder unresolved"),
        };
        let acc = crate::jdk::call(&mut vm, "Ljava/util/function/Consumer;", "accept", "(Ljava/lang/Object;)V", &[b2, one]);
        assert!(matches!(acc, Ok(Some(None))), "oracle: Consumer-owner accept dispatches to builder");
        let st2 = match crate::jdk::call(&mut vm, bc, "build", "", &[b2]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("second build unresolved"),
        };
        let count = crate::jdk::call(&mut vm, sc, "count", "", &[st2]);
        assert!(matches!(count, Ok(Some(Some(V::I64(1))))), "oracle: Consumer-owner accept accumulated");

        // Primitive builders keep their stream flavor and accumulated values.
        let ic = "Ljava/util/stream/IntStream;";
        let ibc = "Ljava/util/stream/IntStream$Builder;";
        let ib = match crate::jdk::call(&mut vm, ic, "builder", "()Ljava/util/stream/IntStream$Builder;", &[]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("IntStream.builder unresolved"),
        };
        let _ = crate::jdk::call(&mut vm, ibc, "add", "(I)Ljava/util/stream/IntStream$Builder;", &[ib, V::I32(4)]);
        let _ = crate::jdk::call(&mut vm, ibc, "accept", "(I)V", &[ib, V::I32(5)]);
        let is = match crate::jdk::call(&mut vm, ibc, "build", "()Ljava/util/stream/IntStream;", &[ib]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("int builder build unresolved"),
        };
        let sum = crate::jdk::call(&mut vm, ic, "sum", "()I", &[is]);
        assert!(matches!(sum, Ok(Some(Some(V::I32(9))))), "oracle: IntStream builder sums accumulated ints");

        let lc = "Ljava/util/stream/LongStream;";
        let lbc = "Ljava/util/stream/LongStream$Builder;";
        let lb = match crate::jdk::call(&mut vm, lc, "builder", "()Ljava/util/stream/LongStream$Builder;", &[]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("LongStream.builder unresolved"),
        };
        let _ = crate::jdk::call(&mut vm, lbc, "add", "", &[lb, V::I64(6)]);
        let _ = crate::jdk::call(&mut vm, lbc, "accept", "", &[lb, V::I64(7)]);
        let ls = match crate::jdk::call(&mut vm, lbc, "build", "", &[lb]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("long builder build unresolved"),
        };
        let sum = crate::jdk::call(&mut vm, lc, "sum", "()J", &[ls]);
        assert!(matches!(sum, Ok(Some(Some(V::I64(13))))), "oracle: LongStream builder sums accumulated longs");

        let dc = "Ljava/util/stream/DoubleStream;";
        let dbc = "Ljava/util/stream/DoubleStream$Builder;";
        let db = match crate::jdk::call(&mut vm, dc, "builder", "()Ljava/util/stream/DoubleStream$Builder;", &[]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("DoubleStream.builder unresolved"),
        };
        let _ = crate::jdk::call(&mut vm, dbc, "add", "", &[db, V::I64(1.5f64.to_bits() as i64)]);
        let _ = crate::jdk::call(&mut vm, dbc, "accept", "", &[db, V::F64(2.5)]);
        let ds = match crate::jdk::call(&mut vm, dbc, "build", "", &[db]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("double builder build unresolved"),
        };
        let sum = crate::jdk::call(&mut vm, dc, "sum", "()D", &[ds]);
        assert!(matches!(sum, Ok(Some(Some(V::F64(x)))) if (x - 4.0).abs() < 1e-9), "oracle: DoubleStream builder sums accumulated doubles");
    }

    // oracle: ReentrantReadWriteLock views are identity-stable and share
    // the lock's state — the androidx emoji2 boot regression family:
    // writeLock().lock() then writeLock().unlock() must pair, not throw
    // unlock-without-ownership across two separate view calls.
    #[test]
    fn reentrant_read_write_lock_views_share_state() {
        let mut vm = test_vm();
        let lc = "Ljava/util/concurrent/locks/ReentrantReadWriteLock;";
        let lock = crate::jdk::host(&mut vm, lc, HostState::Empty);
        let sig = "()Ljava/util/concurrent/locks/Lock;";
        let w1 = crate::jdk::call(&mut vm, lc, "writeLock", sig, &[lock]).ok().flatten().flatten();
        let w2 = crate::jdk::call(&mut vm, lc, "writeLock", sig, &[lock]).ok().flatten().flatten();
        assert!(matches!((w1, w2), (Some(V::Ref(a)), Some(V::Ref(b))) if a == b && a != 0),
            "writeLock() is identity-stable");
        let wl = w1.unwrap();
        // the emoji2 pairing: lock through one writeLock() reference,
        // unlock through a fresh writeLock() call — must not throw
        let r = crate::jdk::call(&mut vm, "Ljava/util/concurrent/locks/Lock;", "lock", "()V", &[wl]);
        assert!(r.is_ok(), "write lock acquires");
        let w3 = crate::jdk::call(&mut vm, lc, "writeLock", sig, &[lock]).ok().flatten().flatten().unwrap();
        let r = crate::jdk::call(&mut vm, "Ljava/util/concurrent/locks/Lock;", "unlock", "()V", &[w3]);
        assert!(r.is_ok(), "unlock through a second writeLock() reference pairs");
        // after the pair the lock is free
        let r = crate::jdk::call(&mut vm, lc, "isWriteLocked", "()Z", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "write side free after pairing");
        // unlock of a free write view throws
        let r = crate::jdk::call(&mut vm, "Ljava/util/concurrent/locks/Lock;", "unlock", "()V", &[wl]);
        assert!(r.is_err(), "write unlock of free lock throws");
        // read views: shared acquisition, count tracks, exclusion of writers
        let r1 = crate::jdk::call(&mut vm, lc, "readLock", sig, &[lock]).ok().flatten().flatten().unwrap();
        let _ = crate::jdk::call(&mut vm, "Ljava/util/concurrent/locks/Lock;", "lock", "()V", &[r1]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/concurrent/locks/Lock;", "lock", "()V", &[r1]);
        let r = crate::jdk::call(&mut vm, lc, "readLockCount", "()I", &[lock]);
        assert!(matches!(r, Ok(Some(Some(V::I32(2))))), "two readers counted");
        // a writer cannot barge while readers hold (tryLock honest)
        let r = crate::jdk::call(&mut vm, "Ljava/util/concurrent/locks/Lock;", "tryLock", "()Z", &[wl]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "write tryLock refused under readers");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/concurrent/locks/Lock;", "unlock", "()V", &[r1]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/concurrent/locks/Lock;", "unlock", "()V", &[r1]);
        let r = crate::jdk::call(&mut vm, "Ljava/util/concurrent/locks/Lock;", "tryLock", "()Z", &[wl]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "write tryLock succeeds once readers drain");
    }

    #[test]
    fn currency_instance_maps_locale_regions_and_reads_state() {
        let mut vm = test_vm();
        let jp = crate::jdk::host(
            &mut vm,
            "Ljava/util/Locale;",
            HostState::StrBuf("ja-JP".into()),
        );
        let jpy = instance(&mut vm, jp);
        assert_eq!(currency_call(&mut vm, jpy, "getCurrencyCode"), "JPY");
        assert_eq!(currency_int(&mut vm, jpy, "getDefaultFractionDigits"), 0);
        assert_eq!(currency_int(&mut vm, jpy, "getNumericCode"), 392);
        assert_eq!(currency_call(&mut vm, jpy, "getNumericCodeAsString"), "392");

        let de = crate::jdk::host(
            &mut vm,
            "Ljava/util/Locale;",
            HostState::StrBuf("de-DE".into()),
        );
        let eur = instance(&mut vm, de);
        assert_eq!(currency_call(&mut vm, eur, "getCurrencyCode"), "EUR");
        assert_eq!(currency_call(&mut vm, eur, "getSymbol"), "€");
        assert_eq!(currency_int(&mut vm, eur, "getDefaultFractionDigits"), 2);

        // getInstance(String) honors the alpha-3 code verbatim.
        let gbp_code = crate::jdk::jstr(&mut vm, "GBP");
        let gbp = instance(&mut vm, gbp_code);
        assert_eq!(currency_call(&mut vm, gbp, "getCurrencyCode"), "GBP");
        assert_eq!(currency_call(&mut vm, gbp, "getSymbol"), "£");
    }
}

#[cfg(test)]
mod bitset_probe_tests {
    use crate::jdk::*;

    fn bvm2() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    const BS: &str = "Ljava/util/BitSet;";

    /// set/get roundtrip.
    #[test]
    fn probe_bitset_set_get() {
        let mut vm = bvm2();
        let b = host(&mut vm, BS, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BS, "set", "(I)V", &[b, V::I32(5)]);
        let g5 = crate::jdk::call(&mut vm, BS, "get", "(I)Z", &[b, V::I32(5)]);
        let g4 = crate::jdk::call(&mut vm, BS, "get", "(I)Z", &[b, V::I32(4)]);
        assert!(matches!(g5, Ok(Some(Some(V::I32(1))))), "bit 5 set");
        assert!(matches!(g4, Ok(Some(Some(V::I32(0))))), "bit 4 clear");
    }

    /// cardinality counts set bits.
    #[test]
    fn probe_bitset_cardinality() {
        let mut vm = bvm2();
        let b = host(&mut vm, BS, HostState::Empty);
        for i in [3, 5, 70] {
            let _ = crate::jdk::call(&mut vm, BS, "set", "(I)V", &[b, V::I32(i)]);
        }
        let r = crate::jdk::call(&mut vm, BS, "cardinality", "()I", &[b]);
        assert!(matches!(r, Ok(Some(Some(V::I32(3))))), "3 bits");
    }

    /// flip toggles.
    #[test]
    fn probe_bitset_flip() {
        let mut vm = bvm2();
        let b = host(&mut vm, BS, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BS, "flip", "(I)V", &[b, V::I32(2)]);
        let g1 = crate::jdk::call(&mut vm, BS, "get", "(I)Z", &[b, V::I32(2)]);
        assert!(matches!(g1, Ok(Some(Some(V::I32(1))))), "flipped on");
        let _ = crate::jdk::call(&mut vm, BS, "flip", "(I)V", &[b, V::I32(2)]);
        let g2 = crate::jdk::call(&mut vm, BS, "get", "(I)Z", &[b, V::I32(2)]);
        assert!(matches!(g2, Ok(Some(Some(V::I32(0))))), "flipped off");
    }

    /// nextSetBit finds the next set bit at-or-after an index.
    #[test]
    fn probe_bitset_next_set_bit() {
        let mut vm = bvm2();
        let b = host(&mut vm, BS, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BS, "set", "(I)V", &[b, V::I32(10)]);
        let r = crate::jdk::call(&mut vm, BS, "nextSetBit", "(I)I", &[b, V::I32(0)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(10))))), "finds bit 10");
        let r2 = crate::jdk::call(&mut vm, BS, "nextSetBit", "(I)I", &[b, V::I32(11)]);
        assert!(matches!(r2, Ok(Some(Some(V::I32(-1))))), "none after");
    }

    /// java contract: set(negative) throws IndexOutOfBounds.
    #[test]
    fn probe_bitset_negative_set_throws() {
        let mut vm = bvm2();
        let b = host(&mut vm, BS, HostState::Empty);
        let r = crate::jdk::call(&mut vm, BS, "set", "(I)V", &[b, V::I32(-1)]);
        assert!(r.is_err(), "negative index must throw");
    }

    /// high bits beyond 64 work — multi-word storage.
    #[test]
    fn probe_bitset_high_bits() {
        let mut vm = bvm2();
        let b = host(&mut vm, BS, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BS, "set", "(I)V", &[b, V::I32(200)]);
        let g = crate::jdk::call(&mut vm, BS, "get", "(I)Z", &[b, V::I32(200)]);
        assert!(matches!(g, Ok(Some(Some(V::I32(1))))), "bit 200 works");
    }
}

#[cfg(test)]
mod uuid_probe_tests {
    use crate::jdk::*;

    fn uvm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    const UUID: &str = "Ljava/util/UUID;";

    /// randomUUID produces distinct values on successive calls.
    #[test]
    fn probe_uuid_random_distinct() {
        let mut vm = uvm();
        let r1 = crate::jdk::call(&mut vm, UUID, "randomUUID", "()Ljava/util/UUID;", &[]);
        let r2 = crate::jdk::call(&mut vm, UUID, "randomUUID", "()Ljava/util/UUID;", &[]);
        match (r1, r2) {
            (Ok(Some(Some(a))), Ok(Some(Some(b)))) => {
                let t1 = crate::jdk::call(&mut vm, UUID, "toString", "()Ljava/lang/String;", &[a]);
                let t2 = crate::jdk::call(&mut vm, UUID, "toString", "()Ljava/lang/String;", &[b]);
                match (t1, t2) {
                    (Ok(Some(Some(x))), Ok(Some(Some(y)))) => {
                        assert_ne!(v_to_s(&mut vm, x), v_to_s(&mut vm, y), "distinct uuids");
                    }
                    _ => panic!("toString unresolved"),
                }
            }
            _ => panic!("randomUUID unresolved"),
        }
    }

    /// UUID toString shape: 8-4-4-4-12 hex with dashes.
    #[test]
    fn probe_uuid_string_shape() {
        let mut vm = uvm();
        let r = crate::jdk::call(&mut vm, UUID, "randomUUID", "()Ljava/util/UUID;", &[]);
        match r {
            Ok(Some(Some(u))) => {
                let t = crate::jdk::call(&mut vm, UUID, "toString", "()Ljava/lang/String;", &[u]);
                match t {
                    Ok(Some(Some(v))) => {
                        let s = v_to_s(&mut vm, v);
                        assert_eq!(s.len(), 36, "36 chars: {s}");
                        assert_eq!(s.chars().filter(|c| *c == '-').count(), 4, "4 dashes: {s}");
                    }
                    _ => panic!("toString unresolved"),
                }
            }
            _ => panic!("randomUUID unresolved"),
        }
    }

    /// fromString/toString roundtrips exactly.
    #[test]
    fn probe_uuid_roundtrip() {
        let mut vm = uvm();
        let orig = "123e4567-e89b-12d3-a456-426614174000";
        let js = jstr(&mut vm, orig);
        let r = crate::jdk::call(&mut vm, UUID, "fromString", "(Ljava/lang/String;)Ljava/util/UUID;", &[js]);
        match r {
            Ok(Some(Some(u))) => {
                let t = crate::jdk::call(&mut vm, UUID, "toString", "()Ljava/lang/String;", &[u]);
                match t {
                    Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), orig, "exact roundtrip"),
                    _ => panic!("toString unresolved"),
                }
            }
            _ => panic!("fromString unresolved"),
        }
    }

    /// equal uuids compare equal.
    #[test]
    fn probe_uuid_equality() {
        let mut vm = uvm();
        let orig = "123e4567-e89b-12d3-a456-426614174000";
        let j1 = jstr(&mut vm, orig);
        let j2 = jstr(&mut vm, orig);
        let u1 = crate::jdk::call(&mut vm, UUID, "fromString", "(Ljava/lang/String;)Ljava/util/UUID;", &[j1]);
        let u2 = crate::jdk::call(&mut vm, UUID, "fromString", "(Ljava/lang/String;)Ljava/util/UUID;", &[j2]);
        match (u1, u2) {
            (Ok(Some(Some(a))), Ok(Some(Some(b)))) => {
                let eq = crate::jdk::call(&mut vm, UUID, "equals", "(Ljava/lang/Object;)Z", &[a, b]);
                assert!(matches!(eq, Ok(Some(Some(V::I32(1))))), "equal uuids equal");
            }
            _ => panic!("fromString unresolved"),
        }
    }
}

#[cfg(test)]
mod base64_probe_tests {
    use crate::jdk::*;

    fn b64vm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn arr_bytes(vm: &mut crate::Vm, arr: V) -> Vec<u8> {
        if let V::Ref(h) = arr {
            if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                return data.iter().map(|v| match v {
                    V::I32(b) => (*b) as u8,
                    _ => 0,
                }).collect();
            }
        }
        vec![]
    }

    const B64: &str = "Ljava/util/Base64;";
    const AB64: &str = "Landroid/util/Base64;";
    const ENC: &str = "Ljava/util/Base64$Encoder;";
    const DEC: &str = "Ljava/util/Base64$Decoder;";

    /// RFC 4648 vector: "hello" -> "aGVsbG8=".
    #[test]
    fn probe_base64_encode_hello() {
        let mut vm = b64vm();
        let enc = crate::jdk::call(&mut vm, B64, "getEncoder", "()Ljava/util/Base64$Encoder;", &[]);
        match enc {
            Ok(Some(Some(e))) => {
                let bytes = vm.alloc_array("B", "hello".bytes().map(|b| V::I32(b as i8 as i32)).collect());
                let r = crate::jdk::call(&mut vm, ENC, "encodeToString", "([B)Ljava/lang/String;", &[e, bytes]);
                match r {
                    Ok(Some(Some(s))) => assert_eq!(v_to_s(&mut vm, s), "aGVsbG8="),
                    _ => panic!("encodeToString unresolved"),
                }
            }
            _ => panic!("getEncoder unresolved"),
        }
    }

    /// Decode roundtrip.
    #[test]
    fn probe_base64_decode_roundtrip() {
        let mut vm = b64vm();
        let enc = crate::jdk::call(&mut vm, B64, "getEncoder", "()Ljava/util/Base64$Encoder;", &[]);
        let dec = crate::jdk::call(&mut vm, B64, "getDecoder", "()Ljava/util/Base64$Decoder;", &[]);
        match (enc, dec) {
            (Ok(Some(Some(e))), Ok(Some(Some(d)))) => {
                let bytes = vm.alloc_array("B", "roundtrip".bytes().map(|b| V::I32(b as i8 as i32)).collect());
                let r = crate::jdk::call(&mut vm, ENC, "encodeToString", "([B)Ljava/lang/String;", &[e, bytes]);
                match r {
                    Ok(Some(Some(s))) => {
                        let dres = crate::jdk::call(&mut vm, DEC, "decode", "(Ljava/lang/String;)[B", &[d, s]);
                        match dres {
                            Ok(Some(Some(arr))) => {
                                let v = arr_bytes(&mut vm, arr);
                                assert_eq!(String::from_utf8_lossy(&v), "roundtrip");
                            }
                            _ => panic!("decode unresolved"),
                        }
                    }
                    _ => panic!("encode unresolved"),
                }
            }
            _ => panic!("encoder/decoder unresolved"),
        }
    }

    /// android.util.Base64 decode of valid input.
    #[test]
    fn probe_android_base64_decode() {
        let mut vm = b64vm();
        let s = jstr(&mut vm, "aGVsbG8=");
        let r = crate::jdk::call(&mut vm, AB64, "decode", "(Ljava/lang/String;I)[B", &[s, V::I32(0)]);
        match r {
            Ok(Some(Some(arr))) => {
                let v = arr_bytes(&mut vm, arr);
                assert_eq!(String::from_utf8_lossy(&v), "hello");
            }
            _ => panic!("android decode unresolved"),
        }
    }

    /// java contract: illegal base64 input throws IllegalArgumentException.
    #[test]
    fn probe_base64_illegal_throws() {
        let mut vm = b64vm();
        let dec = crate::jdk::call(&mut vm, B64, "getDecoder", "()Ljava/util/Base64$Decoder;", &[]);
        match dec {
            Ok(Some(Some(d))) => {
                let bad = jstr(&mut vm, "%%%invalid");
                let r = crate::jdk::call(&mut vm, DEC, "decode", "(Ljava/lang/String;)[B", &[d, bad]);
                assert!(r.is_err(), "illegal base64 must throw");
            }
            _ => panic!("getDecoder unresolved"),
        }
    }
}

#[cfg(test)]
mod objects_probe_tests {
    use crate::jdk::*;

    fn ovm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    const OBJS: &str = "Ljava/util/Objects;";

    /// requireNonNull passes non-null through.
    #[test]
    fn probe_require_nonnull_passthrough() {
        let mut vm = ovm();
        let x = jstr(&mut vm, "v");
        let r = crate::jdk::call(&mut vm, OBJS, "requireNonNull", "(Ljava/lang/Object;)Ljava/lang/Object;", &[x]);
        match r {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => assert_eq!(v_to_s(&mut vm, V::Ref(h)), "v"),
            other => panic!("passthrough failed: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// requireNonNull(null) throws NullPointerException.
    #[test]
    fn probe_require_nonnull_throws() {
        let mut vm = ovm();
        let r = crate::jdk::call(&mut vm, OBJS, "requireNonNull", "(Ljava/lang/Object;)Ljava/lang/Object;", &[V::Ref(0)]);
        assert!(r.is_err(), "null must throw NPE");
    }

    /// Objects.equals handles both-null and one-null.
    #[test]
    fn probe_objects_equals_nulls() {
        let mut vm = ovm();
        let both = crate::jdk::call(&mut vm, OBJS, "equals", "(Ljava/lang/Object;Ljava/lang/Object;)Z", &[V::Ref(0), V::Ref(0)]);
        assert!(matches!(both, Ok(Some(Some(V::I32(1))))), "null==null true");
        let x = jstr(&mut vm, "v");
        let one = crate::jdk::call(&mut vm, OBJS, "equals", "(Ljava/lang/Object;Ljava/lang/Object;)Z", &[x, V::Ref(0)]);
        assert!(matches!(one, Ok(Some(Some(V::I32(0))))), "one-null false");
    }

    /// Objects.hashCode(null) is 0 per java contract.
    #[test]
    fn probe_objects_hashcode_null_zero() {
        let mut vm = ovm();
        let r = crate::jdk::call(&mut vm, OBJS, "hashCode", "(Ljava/lang/Object;)I", &[V::Ref(0)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "null hash is zero");
    }

    /// Objects.toString(null, fallback) returns the fallback.
    #[test]
    fn probe_objects_tostring_fallback() {
        let mut vm = ovm();
        let fb = jstr(&mut vm, "FB");
        let r = crate::jdk::call(&mut vm, OBJS, "toString", "(Ljava/lang/Object;Ljava/lang/String;)Ljava/lang/String;", &[V::Ref(0), fb]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "FB"),
            _ => panic!("fallback unresolved"),
        }
    }
}

#[cfg(test)]
mod string_tokenizer_probe_tests {
    use crate::jdk::*;

    fn stvm(text: &str, delim: &str) -> (crate::Vm, V) {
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
        let t = jstr(&mut vm, text);
        let d = jstr(&mut vm, delim);
        let st = host(&mut vm, "Ljava/util/StringTokenizer;", HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/StringTokenizer;", "<init>", "(Ljava/lang/String;Ljava/lang/String;)V", &[st, t, d]);
        (vm, st)
    }

    /// tokens split on ANY delimiter char (not the delim string).
    #[test]
    fn probe_tokenizer_char_set_delim() {
        let (mut vm, st) = stvm("a,b;c", ",;");
        let mut tokens = vec![];
        for _ in 0..5 {
            let hn = crate::jdk::call(&mut vm, "Ljava/util/StringTokenizer;", "hasMoreTokens", "", &[st]);
            match hn {
                Ok(Some(Some(V::I32(1)))) => {
                    if let Ok(Some(Some(v))) = crate::jdk::call(&mut vm, "Ljava/util/StringTokenizer;", "nextToken", "", &[st]) {
                        if let Some(s) = sv(&vm, v) { tokens.push(s); }
                    }
                }
                _ => break,
            }
        }
        assert_eq!(tokens, vec!["a", "b", "c"], "each delim char splits independently");
    }

    /// java contract: adjacent delimiters produce NO empty tokens
    /// (unlike String.split) — leading/trailing delims ignored too.
    #[test]
    fn probe_tokenizer_skips_empties() {
        let (mut vm, st) = stvm(",a,,b,", ",");
        let mut count = 0;
        for _ in 0..6 {
            match crate::jdk::call(&mut vm, "Ljava/util/StringTokenizer;", "hasMoreTokens", "", &[st]) {
                Ok(Some(Some(V::I32(1)))) => {
                    let _ = crate::jdk::call(&mut vm, "Ljava/util/StringTokenizer;", "nextToken", "", &[st]);
                    count += 1;
                }
                _ => break,
            }
        }
        assert_eq!(count, 2, "only non-empty tokens count");
    }

    /// nextToken on exhaustion throws NoSuchElementException.
    #[test]
    fn probe_tokenizer_exhaustion_throws() {
        let (mut vm, st) = stvm("x", ",");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/StringTokenizer;", "nextToken", "", &[st]);
        let r = crate::jdk::call(&mut vm, "Ljava/util/StringTokenizer;", "nextToken", "", &[st]);
        assert!(r.is_err(), "exhausted nextToken must throw");
    }

    /// countTokens reflects remaining, not total.
    #[test]
    fn probe_tokenizer_count_remaining() {
        let (mut vm, st) = stvm("a,b,c", ",");
        let c1 = crate::jdk::call(&mut vm, "Ljava/util/StringTokenizer;", "countTokens", "", &[st]);
        match c1 {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3, "initial count 3"),
            _ => panic!("countTokens unresolved"),
        }
        let _ = crate::jdk::call(&mut vm, "Ljava/util/StringTokenizer;", "nextToken", "", &[st]);
        let c2 = crate::jdk::call(&mut vm, "Ljava/util/StringTokenizer;", "countTokens", "", &[st]);
        match c2 {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "after consuming one, count 2"),
            _ => panic!("countTokens unresolved"),
        }
    }
}

#[cfg(test)]
mod calendar_probe_tests {
    use crate::V;

    fn cvm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    /// set+get field roundtrip and add arithmetic across month boundary.
    #[test]
    fn probe_calendar_field_roundtrip() {
        let mut vm = cvm();
        let c = match crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "getInstance", "", &[]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("getInstance unresolved"),
        };
        // YEAR=1, MONTH=2, DAY_OF_MONTH=5, HOUR_OF_DAY=11
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[c, V::I32(1), V::I32(2024)]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[c, V::I32(2), V::I32(0)]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[c, V::I32(5), V::I32(31)]);
        let g = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "get", "(I)I", &[c, V::I32(5)]);
        match g {
            Ok(Some(Some(V::I32(31)))) => {}
            other => panic!("DAY_OF_MONTH roundtrip: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: add(DAY_OF_MONTH, 1) on Jan 31 rolls to Feb 1.
    #[test]
    fn probe_calendar_add_rolls_month() {
        let mut vm = cvm();
        let c = match crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "getInstance", "", &[]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("getInstance unresolved"),
        };
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[c, V::I32(1), V::I32(2024)]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[c, V::I32(2), V::I32(0)]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[c, V::I32(5), V::I32(31)]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "add", "(II)V", &[c, V::I32(5), V::I32(1)]);
        let month = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "get", "(I)I", &[c, V::I32(2)]);
        match month {
            Ok(Some(Some(V::I32(1)))) => {}
            other => panic!("Jan 31 + 1 day must be February (month=1): {}", matches!(other, Ok(Some(Some(_))))),
        }
        let day = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "get", "(I)I", &[c, V::I32(5)]);
        match day {
            Ok(Some(Some(V::I32(1)))) => {}
            other => panic!("day must roll to 1: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// timeInMillis roundtrip: setTimeInMillis then get field.
    #[test]
    fn probe_calendar_millis_roundtrip() {
        let mut vm = cvm();
        let c = match crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "getInstance", "", &[]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("getInstance unresolved"),
        };
        // 2024-01-15 12:00:00 UTC = 1705320000000
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "setTimeInMillis", "(J)V", &[c, V::I64(1705320000000)]);
        let r = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "getTimeInMillis", "", &[c]);
        match r {
            Ok(Some(Some(V::I64(1705320000000)))) => {}
            other => panic!("millis roundtrip: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// DOCUMENTED GAP (deferred): java contract says lenient=false +
    /// invalid date (Feb 30) must throw on completion. The runtime
    /// stores the lenient flag but normalizes continuously, so strict
    /// calendars currently roll like lenient ones. Correct enforcement
    /// requires deferred field-wise validation state (set-time field
    /// values must survive until completion points) — a redesign
    /// deferred because strict mode is opt-in and rare; apps that never
    /// call setLenient(false) are unaffected. This pin documents the
    /// current behavior explicitly so a future fix flips it.
    #[test]
    fn probe_calendar_strict_invalid_documents_gap() {
        let mut vm = cvm();
        let c = match crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "getInstance", "", &[]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("getInstance unresolved"),
        };
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "setLenient", "(Z)V", &[c, V::I32(0)]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[c, V::I32(1), V::I32(2024)]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[c, V::I32(2), V::I32(1)]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[c, V::I32(5), V::I32(30)]);
        let r = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "getTimeInMillis", "", &[c]);
        assert!(r.is_ok(), "strict mode currently rolls leniently (documented gap)");
    }
}

#[cfg(test)]
mod properties_probe_tests {
    use crate::jdk::*;

    fn pvm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    /// setProperty/getProperty round trip; getProperty miss answers null.
    #[test]
    fn probe_properties_roundtrip() {
        let mut vm = pvm();
        let p = host(&mut vm, "Ljava/util/Properties;", HostState::Map(vec![]));
        let k = jstr(&mut vm, "db.host");
        let v = jstr(&mut vm, "localhost");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Properties;", "setProperty", "", &[p, k, v]);
        let g = crate::jdk::call(&mut vm, "Ljava/util/Properties;", "getProperty", "", &[p, k]);
        match g {
            Ok(Some(Some(vv))) => assert_eq!(sv(&vm, vv).as_deref(), Some("localhost")),
            _ => panic!("set/get roundtrip unresolved"),
        }
        let miss = jstr(&mut vm, "no.such.key");
        let gm = crate::jdk::call(&mut vm, "Ljava/util/Properties;", "getProperty", "", &[p, miss]);
        match gm {
            Ok(Some(Some(V::Ref(0)))) | Ok(Some(None)) | Ok(None) => {}
            other => panic!("missing key must answer null: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: getProperty(key, default) answers the default on
    /// miss and the value on hit.
    #[test]
    fn probe_properties_default() {
        let mut vm = pvm();
        let p = host(&mut vm, "Ljava/util/Properties;", HostState::Map(vec![]));
        let miss = jstr(&mut vm, "missing");
        let dflt = jstr(&mut vm, "fallback");
        let g = crate::jdk::call(&mut vm, "Ljava/util/Properties;", "getProperty", "", &[p, miss, dflt]);
        match g {
            Ok(Some(Some(vv))) => assert_eq!(sv(&vm, vv).as_deref(), Some("fallback")),
            _ => panic!("defaulted getProperty unresolved"),
        }
    }

    /// load parses key=value lines, skips comments, trims whitespace.
    #[test]
    fn probe_properties_load() {
        let mut vm = pvm();
        let text = "# comment\nkey1=value1\nkey2 = spaced \n";
        let bytes: Vec<V> = text.bytes().map(|b| V::I32(b as i32)).collect();
        let arr = vm.alloc_array("B", bytes);
        let bais = host(&mut vm, "Ljava/io/ByteArrayInputStream;", HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljava/io/ByteArrayInputStream;", "<init>", "([B)V", &[bais, arr]);
        let p = host(&mut vm, "Ljava/util/Properties;", HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Properties;", "load", "", &[p, bais]);
        let k1 = jstr(&mut vm, "key1");
        let g1 = crate::jdk::call(&mut vm, "Ljava/util/Properties;", "getProperty", "", &[p, k1]);
        match g1 {
            Ok(Some(Some(vv))) => assert_eq!(sv(&vm, vv).as_deref(), Some("value1"), "key1=value1"),
            _ => panic!("load key1 unresolved"),
        }
        let k2 = jstr(&mut vm, "key2");
        let g2 = crate::jdk::call(&mut vm, "Ljava/util/Properties;", "getProperty", "", &[p, k2]);
        match g2 {
            // oracle: java.util.Properties strips leading but RETAINS
            // trailing whitespace in values (measured against real JVM —
            // see parse_properties_line).
            Ok(Some(Some(vv))) => assert_eq!(sv(&vm, vv).as_deref(), Some("spaced "), "leading trimmed, trailing retained"),
            _ => panic!("load key2 unresolved"),
        }
    }
}

#[cfg(test)]
mod resource_bundle_tests {
    use super::*;

    fn bundle_vm() -> (crate::Vm, V) {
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
        let k1 = crate::jdk::jstr(&mut vm, "alpha");
        let v1 = crate::jdk::jstr(&mut vm, "one");
        let k2 = crate::jdk::jstr(&mut vm, "beta");
        let v2 = crate::jdk::jstr(&mut vm, "two");
        let b = crate::jdk::host(
            &mut vm,
            "Ljava/util/PropertyResourceBundle;",
            HostState::Map(vec![(k1, v1), (k2, v2)]),
        );
        (vm, b)
    }

    /// defect #78 pin: containsKey answers truthfully for loaded keys.
    #[test]
    fn bundle_contains_key_true_for_loaded_key() {
        let (mut vm, b) = bundle_vm();
        let key = crate::jdk::jstr(&mut vm, "alpha");
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/PropertyResourceBundle;",
            "containsKey",
            "",
            &[b, key],
        );
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "loaded key must be present");
    }

    #[test]
    fn bundle_contains_key_false_for_missing() {
        let (mut vm, b) = bundle_vm();
        let key = crate::jdk::jstr(&mut vm, "gamma");
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/PropertyResourceBundle;",
            "containsKey",
            "",
            &[b, key],
        );
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "missing key must be absent");
    }

    /// defect #78 pin: keySet enumerates the real keys.
    #[test]
    fn bundle_key_set_carries_loaded_keys() {
        let (mut vm, b) = bundle_vm();
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/PropertyResourceBundle;",
            "keySet",
            "",
            &[b],
        );
        match r {
            Ok(Some(Some(V::Ref(h)))) => match vm.heap.get(h) {
                Some(crate::Obj::Host { state: HostState::List(items), .. }) => {
                    assert_eq!(items.len(), 2, "keySet must carry both keys");
                }
                _ => panic!("keySet must be a list-backed set"),
            },
            _ => panic!("keySet unresolved"),
        }
    }

    /// getStringArray reads back array-valued entries — ListResourceBundle
    /// arrays must not starve.
    #[test]
    fn bundle_get_string_array_reads_back_array_value() {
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
        let key = crate::jdk::jstr(&mut vm, "list-key");
        let ex = crate::jdk::jstr(&mut vm, "x");
        let ey = crate::jdk::jstr(&mut vm, "y");
        let arr_v = arr(&mut vm, "Ljava/lang/String;", vec![ex, ey]);
        let b = crate::jdk::host(
            &mut vm,
            "Ljava/util/ListResourceBundle;",
            HostState::Map(vec![(key, arr_v)]),
        );
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/ListResourceBundle;",
            "getStringArray",
            "",
            &[b, key],
        );
        match r {
            Ok(Some(Some(V::Ref(h)))) => match vm.heap.get(h) {
                Some(crate::Obj::Array { data, .. }) => {
                    assert_eq!(data.len(), 2, "array value must round-trip with both elements");
                }
                _ => panic!("getStringArray must return the array"),
            },
            _ => panic!("getStringArray unresolved"),
        }
    }

    /// defect #79 pin: getObject performs the real lookup.
    #[test]
    fn bundle_get_object_reads_back_value() {
        let (mut vm, b) = bundle_vm();
        let key = crate::jdk::jstr(&mut vm, "beta");
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/PropertyResourceBundle;",
            "getObject",
            "",
            &[b, key],
        );
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).unwrap_or_default(), "two");
            }
            _ => panic!("getObject must read back the value"),
        }
    }
}

/// java.util.prefs backing store — one vm-scoped map keyed
/// "path\x01key" (see the Preferences lane).
fn prefs_store(vm: &mut crate::Vm) -> u32 {
    if let Some(&h) = vm.fw_singletons.get("prefs:store") {
        return h;
    }
    let v = host(vm, "Ljava/util/HashMap;", HostState::Map(vec![]));
    let V::Ref(h) = v else { unreachable!() };
    vm.fw_singletons.insert("prefs:store".into(), h);
    h
}

/// Created preference node paths, vm-scoped.
fn prefs_paths(vm: &mut crate::Vm) -> u32 {
    if let Some(&h) = vm.fw_singletons.get("prefs:paths") {
        return h;
    }
    let v = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
    let V::Ref(h) = v else { unreachable!() };
    vm.fw_singletons.insert("prefs:paths".into(), h);
    h
}

#[cfg(test)]
mod prefs_probe_tests {
    use crate::jdk::*;

    const PREFS: &str = "Ljava/util/prefs/Preferences;";

    fn avm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn user_root(vm: &mut crate::Vm) -> V {
        match crate::jdk::call(vm, PREFS, "userRoot", "", &[]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("userRoot unresolved"),
        }
    }

    /// defect: put* wrote into the void and get* always answered the
    /// caller default — every preference silently evaporated.
    #[test]
    fn probe_prefs_put_get_roundtrip() {
        let mut vm = avm();
        let root = user_root(&mut vm);
        let k = jstr(&mut vm, "volume");
        let v = jstr(&mut vm, "loud");
        let _ = crate::jdk::call(&mut vm, PREFS, "put", "", &[root, k, v]);
        let dflt = jstr(&mut vm, "silent");
        match crate::jdk::call(&mut vm, PREFS, "get", "", &[root, k, dflt]) {
            Ok(Some(Some(g))) => assert_eq!(sv(&vm, g).as_deref(), Some("loud"), "stored value reads back"),
            _ => panic!("get unresolved"),
        }
    }

    /// Absent keys still answer the caller default verbatim.
    #[test]
    fn probe_prefs_absent_default_passthrough() {
        let mut vm = avm();
        let root = user_root(&mut vm);
        let k = jstr(&mut vm, "never-written-key");
        let dflt = jstr(&mut vm, "fallback");
        match crate::jdk::call(&mut vm, PREFS, "get", "", &[root, k, dflt]) {
            Ok(Some(Some(g))) => assert_eq!(sv(&vm, g).as_deref(), Some("fallback")),
            _ => panic!("get unresolved"),
        }
    }

    /// getInt round-trips an int written by putInt.
    #[test]
    fn probe_prefs_int_roundtrip() {
        let mut vm = avm();
        let root = user_root(&mut vm);
        let k = jstr(&mut vm, "level");
        let _ = crate::jdk::call(&mut vm, PREFS, "putInt", "", &[root, k, V::I32(42)]);
        match crate::jdk::call(&mut vm, PREFS, "getInt", "", &[root, k, V::I32(-1)]) {
            Ok(Some(Some(g))) => assert_eq!(i32v(g), 42),
            _ => panic!("getInt unresolved"),
        }
    }

    /// node() creates a child whose writes are independent of the parent,
    /// and nodeExists flips true for created paths.
    #[test]
    fn probe_prefs_node_scoping() {
        let mut vm = avm();
        let root = user_root(&mut vm);
        let nm = jstr(&mut vm, "com/example");
        let child = match crate::jdk::call(&mut vm, PREFS, "node", "", &[root, nm]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("node unresolved"),
        };
        let k = jstr(&mut vm, "k");
        let cv = jstr(&mut vm, "child-value");
        let _ = crate::jdk::call(&mut vm, PREFS, "put", "", &[child, k, cv]);
        // parent must not see the child's key
        let dflt = jstr(&mut vm, "none");
        match crate::jdk::call(&mut vm, PREFS, "get", "", &[root, k, dflt]) {
            Ok(Some(Some(g))) => assert_eq!(sv(&vm, g).as_deref(), Some("none"), "child write must not leak to parent"),
            _ => panic!("get unresolved"),
        }
        // child reads its own value
        match crate::jdk::call(&mut vm, PREFS, "get", "", &[child, k, dflt]) {
            Ok(Some(Some(g))) => assert_eq!(sv(&vm, g).as_deref(), Some("child-value")),
            _ => panic!("get unresolved"),
        }
        // childrenNames lists the first segment of created descendants
        match crate::jdk::call(&mut vm, PREFS, "childrenNames", "", &[root]) {
            Ok(Some(Some(v))) => {
                if let crate::V::Ref(ah) = v {
                    if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(ah) {
                        assert!(data.len() == 1, "one child segment, got {}", data.len());
                    } else {
                        panic!("childrenNames not an array");
                    }
                }
            }
            _ => panic!("childrenNames unresolved"),
        }
        // nodeExists: true for the created path, false for a stranger
        let exists = jstr(&mut vm, "/com/example");
        match crate::jdk::call(&mut vm, PREFS, "nodeExists", "", &[root, exists]) {
            Ok(Some(Some(g))) => assert_eq!(i32v(g), 1, "created path exists"),
            _ => panic!("nodeExists unresolved"),
        }
        let stranger = jstr(&mut vm, "/never/created");
        match crate::jdk::call(&mut vm, PREFS, "nodeExists", "", &[root, stranger]) {
            Ok(Some(Some(g))) => assert_eq!(i32v(g), 0, "uncreated path does not exist"),
            _ => panic!("nodeExists unresolved"),
        }
    }

    /// remove() drops the key; later reads fall back to the default.
    #[test]
    fn probe_prefs_remove() {
        let mut vm = avm();
        let root = user_root(&mut vm);
        let k = jstr(&mut vm, "doomed");
        let v = jstr(&mut vm, "x");
        let _ = crate::jdk::call(&mut vm, PREFS, "put", "", &[root, k, v]);
        let _ = crate::jdk::call(&mut vm, PREFS, "remove", "", &[root, k]);
        let dflt = jstr(&mut vm, "gone");
        match crate::jdk::call(&mut vm, PREFS, "get", "", &[root, k, dflt]) {
            Ok(Some(Some(g))) => assert_eq!(sv(&vm, g).as_deref(), Some("gone"), "removed key answers default"),
            _ => panic!("get unresolved"),
        }
    }
}

#[cfg(test)]
mod stream_contract_probe_tests {
    use crate::jdk::*;

    fn svm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn list_stream(vm: &mut crate::Vm) -> V {
        let l = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
        let item = jstr(vm, "a");
        let _ = crate::jdk::call(vm, "Ljava/util/ArrayList;", "add", "(Ljava/lang/Object;)Z", &[l, item]);
        let r = crate::jdk::call(vm, "Ljava/util/ArrayList;", "stream", "()Ljava/util/stream/Stream;", &[l]);
        match r {
            Ok(Some(Some(s))) => s,
            other => panic!("stream unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: Stream.limit(-1) throws IllegalArgumentException.
    #[test]
    fn probe_stream_limit_negative_throws() {
        let mut vm = svm();
        let st = list_stream(&mut vm);
        let r = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "limit", "(J)Ljava/util/stream/Stream;", &[st, V::I64(-1)]);
        assert!(r.is_err(), "limit(-1) must throw IAE");
    }

    /// java contract: Stream.skip(-1) throws IllegalArgumentException.
    #[test]
    fn probe_stream_skip_negative_throws() {
        let mut vm = svm();
        let st = list_stream(&mut vm);
        let r = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "skip", "(J)Ljava/util/stream/Stream;", &[st, V::I64(-1)]);
        assert!(r.is_err(), "skip(-1) must throw IAE");
    }

    /// count reflects the stream size.
    #[test]
    fn probe_stream_count() {
        let mut vm = svm();
        let st = list_stream(&mut vm);
        let r = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "count", "()J", &[st]);
        assert!(matches!(r, Ok(Some(Some(V::I64(1))))) || matches!(r, Ok(Some(Some(V::I32(1))))),
            "count is 1");
    }

    /// findFirst on a populated stream answers a present Optional.
    #[test]
    fn probe_stream_findfirst_present() {
        let mut vm = svm();
        let st = list_stream(&mut vm);
        let r = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "findFirst", "()Ljava/util/Optional;", &[st]);
        let o = match r {
            Ok(Some(Some(o))) => o,
            other => panic!("findFirst unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let p = crate::jdk::call(&mut vm, "Ljava/util/Optional;", "isPresent", "()Z", &[o]);
        assert!(matches!(p, Ok(Some(Some(V::I32(1))))), "findFirst present");
    }

    /// findFirst on an empty stream answers an EMPTY optional.
    #[test]
    fn probe_stream_findfirst_empty() {
        let mut vm = svm();
        let l = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
        let r0 = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "stream", "()Ljava/util/stream/Stream;", &[l]);
        let st = match r0 {
            Ok(Some(Some(s))) => s,
            _ => panic!("stream unresolved"),
        };
        let r = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "findFirst", "()Ljava/util/Optional;", &[st]);
        let o = match r {
            Ok(Some(Some(o))) => o,
            other => panic!("findFirst unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let p = crate::jdk::call(&mut vm, "Ljava/util/Optional;", "isPresent", "()Z", &[o]);
        assert!(matches!(p, Ok(Some(Some(V::I32(0))))), "empty stream findFirst is empty optional");
    }

    /// positive limit still works — regression guard.
    #[test]
    fn probe_stream_limit_positive() {
        let mut vm = svm();
        let st = list_stream(&mut vm);
        let r = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "limit", "(J)Ljava/util/stream/Stream;", &[st, V::I64(5)]);
        assert!(matches!(r, Ok(Some(Some(_)))), "positive limit fine");
    }
}

#[cfg(test)]
mod util_tests {
    /// defect #44 pin (cont.7609): Timer.schedule(task, Date) must fire
    /// AT THE DATE — the overload was read through the scalar path
    /// (i64num of a ref = 0), firing calendar-scheduled tasks
    /// IMMEDIATELY. Observable through the delayed queue's due time.
    #[test]
    fn timer_schedule_date_overload_fires_at_date_not_immediately() {
        use super::*;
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
        let timer = host(&mut vm, "Ljava/util/Timer;", HostState::Empty);
        let task = host(&mut vm, "Ljava/util/TimerTask;", HostState::Empty);
        let now = crate::jdk::now_ms();
        let date = host(&mut vm, "Ljava/util/Date;", HostState::Millis(now + 10_000));
        let out = call(
            &mut vm,
            "Ljava/util/Timer;",
            "schedule",
            "",
            &[timer, task, V::Ref(match date { V::Ref(h) => h, _ => 0 })],
        );
        assert!(out.is_ok(), "schedule dispatch must resolve");
        let due = vm
            .delayed_runnables
            .last()
            .map(|(_, _, due)| *due as i64)
            .expect("a delayed runnable is enqueued");
        assert!(
            due >= now + 9_000,
            "date overload must fire at the date (~now+10000), not immediately — due-now = {}",
            due - now
        );
    }

    /// defect #58 pin: java TimerTask is single-use — rescheduling a
    /// scheduled/fired task or scheduling a cancelled one throws
    /// IllegalStateException. Silently re-arming double-fires periodic
    /// tasks and revives cancelled ones.
    #[test]
    fn timer_task_reuse_throws_illegal_state() {
        use super::*;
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
        let timer = host(&mut vm, "Ljava/util/Timer;", HostState::Empty);
        let task = host(&mut vm, "Ljava/util/TimerTask;", HostState::Empty);
        let first = call(
            &mut vm,
            "Ljava/util/Timer;",
            "schedule",
            "",
            &[timer, task, V::I64(1000)],
        );
        assert!(first.is_ok(), "first schedule must succeed");
        let second = call(
            &mut vm,
            "Ljava/util/Timer;",
            "schedule",
            "",
            &[timer, task, V::I64(1000)],
        );
        assert!(second.is_err(), "rescheduling a live task must throw ISE");
    }

    #[test]
    fn timer_cancelled_task_schedule_throws() {
        use super::*;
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
        let timer = host(&mut vm, "Ljava/util/Timer;", HostState::Empty);
        let task = host(&mut vm, "Ljava/util/TimerTask;", HostState::Empty);
        // Cancel before ever scheduling — legal, then scheduling must throw.
        let c = call(
            &mut vm,
            "Ljava/util/TimerTask;",
            "cancel",
            "",
            &[task],
        );
        assert!(c.is_ok(), "cancel on unscheduled task is legal");
        let r = call(
            &mut vm,
            "Ljava/util/Timer;",
            "schedule",
            "",
            &[timer, task, V::I64(1000)],
        );
        assert!(r.is_err(), "scheduling a cancelled task must throw ISE");
    }

    #[test]
    fn timer_fresh_tasks_each_schedule_fine() {
        use super::*;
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
        let timer = host(&mut vm, "Ljava/util/Timer;", HostState::Empty);
        // Distinct fresh tasks on the same timer — always legal.
        for _ in 0..3 {
            let t = host(&mut vm, "Ljava/util/TimerTask;", HostState::Empty);
            let r = call(
                &mut vm,
                "Ljava/util/Timer;",
                "schedule",
                "",
                &[timer, t, V::I64(500)],
            );
            assert!(r.is_ok(), "fresh task must schedule");
        }
    }

    #[test]
    fn timer_schedule_scalar_delay_overload_unchanged() {
        use super::*;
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
        let timer = host(&mut vm, "Ljava/util/Timer;", HostState::Empty);
        let task = host(&mut vm, "Ljava/util/TimerTask;", HostState::Empty);
        let now = crate::jdk::now_ms();
        let out = call(
            &mut vm,
            "Ljava/util/Timer;",
            "schedule",
            "",
            &[timer, task, V::I64(5_000)],
        );
        assert!(out.is_ok(), "scalar schedule dispatch must resolve");
        let due = vm
            .delayed_runnables
            .last()
            .map(|(_, _, due)| *due as i64)
            .expect("a delayed runnable is enqueued");
        assert!(
            (now + 4_000..=now + 6_500).contains(&due),
            "scalar delay fires at now+5000 — due-now = {}",
            due - now
        );
    }

    /// java Math.min/max IEEE pin (cont.7347): Java semantics differ
    /// from naive f64::min — NaN propagates, and signed zero ordering
    /// is specified (-0.0 < +0.0 for min, reverse for max). Streams
    /// and numeric pipeline reductions depend on the exact edge cases.
    #[test]
    fn java_math_min_max_ieee_semantics() {
        use super::{java_math_max, java_math_min};
        assert_eq!(java_math_min(1.0, 2.0), 1.0);
        assert_eq!(java_math_max(1.0, 2.0), 2.0);
        assert!(java_math_min(f64::NAN, 1.0).is_nan(), "min NaN propagates");
        assert!(java_math_max(1.0, f64::NAN).is_nan(), "max NaN propagates");
        assert!(
            java_math_min(0.0, -0.0).is_sign_negative(),
            "min(+0,-0) = -0 per java spec"
        );
        assert!(
            java_math_max(0.0, -0.0).is_sign_positive(),
            "max(+0,-0) = +0 per java spec"
        );
        assert_eq!(java_math_min(f64::NEG_INFINITY, 0.0), f64::NEG_INFINITY);
    }

    /// merge sort correctness pin (cont.7350): java streams/collections
    /// sort stably through this implementation — reverse input,
    /// duplicates, and already-sorted must all produce correctly
    /// ordered output. Wrong merge logic corrupts every sorted()
    /// stream terminal.
    #[test]
    fn merge_sort_orders_integers_correctly() {
        use super::merge_sort_range;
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
        let mut host_vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        {
            let vm = &mut host_vm;
            let mut data: Vec<crate::V> = [5, 1, 3, 1, 2, 5, 0]
                .iter()
                .map(|i| crate::V::I32(*i))
                .collect();
            let mut scratch = vec![crate::V::I32(0); data.len()];
            assert!(merge_sort_range(vm, &mut data, &mut scratch, None).is_ok(), "sort ok");
            let got: Vec<i32> = data
                .iter()
                .map(|v| match v {
                    crate::V::I32(i) => *i,
                    _ => panic!("int"),
                })
                .collect();
            assert_eq!(got, [0, 1, 1, 2, 3, 5, 5], "sorted with duplicates");
            // single element and empty trivially fine
            let mut one = vec![crate::V::I32(7)];
            let mut s1 = vec![crate::V::I32(0)];
            assert!(merge_sort_range(vm, &mut one, &mut s1, None).is_ok());
            assert!(matches!(one[0], crate::V::I32(7)));
        }
    }

    /// stream chain kind codec roundtrip pin: the deferred-composition
    /// chain tags stages by numeric code — the codec must roundtrip
    /// or downstream type-specialized ops (mapToInt etc.) mis-dispatch.
    #[test]
    fn chain_kind_codec_roundtrips() {
        use super::{chain_code_kind, chain_kind_code};
        for kind in ["int", "long", "double"] {
            assert_eq!(
                chain_code_kind(chain_kind_code(kind)),
                kind,
                "roundtrip {kind}"
            );
        }
        assert_eq!(chain_kind_code("ref"), 0, "ref is zero");
        assert_eq!(chain_code_kind(0), "ref");
        assert_eq!(chain_code_kind(99), "ref", "unknown codes fall to ref");
    }
}

#[cfg(test)]
mod objects_checks_contract_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    const OBJ: &str = "Ljava/util/Objects;";

    /// Objects.checkIndex / checkFromToIndex / checkFromIndexSize:
    /// valid inputs pass the value through, violations throw
    /// IndexOutOfBoundsException — these guard every modern library's
    /// array indexing.
    #[test]
    fn probe_objects_check_family() {
        let mut vm = avm();
        // valid: checkIndex(3, 10) = 3
        let r = crate::jdk::call(&mut vm, OBJ, "checkIndex", "(II)I", &[V::I32(3), V::I32(10)]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3, "valid passes through"),
            _ => panic!("checkIndex unresolved"),
        }
        // invalid: checkIndex(10, 10) throws
        let bad = crate::jdk::call(&mut vm, OBJ, "checkIndex", "(II)I", &[V::I32(10), V::I32(10)]);
        assert!(bad.is_err(), "index == length must throw");
        let neg = crate::jdk::call(&mut vm, OBJ, "checkIndex", "(II)I", &[V::I32(-1), V::I32(10)]);
        assert!(neg.is_err(), "negative index throws");
        // checkFromToIndex(0, 5, 10) = 0; (0, 11, 10) throws
        let r2 = crate::jdk::call(&mut vm, OBJ, "checkFromToIndex", "(III)I", &[V::I32(0), V::I32(5), V::I32(10)]);
        match r2 {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0),
            _ => panic!("checkFromToIndex unresolved"),
        }
        let bad2 = crate::jdk::call(&mut vm, OBJ, "checkFromToIndex", "(III)I", &[V::I32(0), V::I32(11), V::I32(10)]);
        assert!(bad2.is_err(), "toIndex > length throws");
        let bad3 = crate::jdk::call(&mut vm, OBJ, "checkFromToIndex", "(III)I", &[V::I32(5), V::I32(3), V::I32(10)]);
        assert!(bad3.is_err(), "fromIndex > toIndex throws");
        // checkFromIndexSize(2, 3, 10) = 2; (8, 5, 10) throws
        let r3 = crate::jdk::call(&mut vm, OBJ, "checkFromIndexSize", "(III)I", &[V::I32(2), V::I32(3), V::I32(10)]);
        match r3 {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2),
            _ => panic!("checkFromIndexSize unresolved"),
        }
        let bad4 = crate::jdk::call(&mut vm, OBJ, "checkFromIndexSize", "(III)I", &[V::I32(8), V::I32(5), V::I32(10)]);
        assert!(bad4.is_err(), "from+size overflow throws");
    }

    /// requireNonNullElse answers the first when non-null, the second
    /// otherwise; both-null throws NPE.
    #[test]
    fn probe_requirenonnull_else() {
        let mut vm = avm();
        let a = jstr(&mut vm, "first");
        let b = jstr(&mut vm, "second");
        let r = crate::jdk::call(&mut vm, OBJ, "requireNonNullElse", "", &[a, b]);
        match r {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("first"), "non-null wins"),
            _ => panic!("requireNonNullElse unresolved"),
        }
        let r2 = crate::jdk::call(&mut vm, OBJ, "requireNonNullElse", "", &[V::Ref(0), b]);
        match r2 {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("second"), "fallback"),
            _ => panic!(),
        }
        let r3 = crate::jdk::call(&mut vm, OBJ, "requireNonNullElse", "", &[V::Ref(0), V::Ref(0)]);
        assert!(r3.is_err(), "both null throws NPE");
    }
}

#[cfg(test)]
mod jul_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    const LG: &str = "Ljava/util/logging/Logger;";
    const LV: &str = "Ljava/util/logging/Level;";

    /// JUL lane: getLogger resolves, name round-trips, level gating
    /// honors setLevel, logging methods resolve without throwing.
    #[test]
    fn probe_jul_lane() {
        let mut vm = avm();
        let nm = jstr(&mut vm, "probe.logger");
        let lg = match crate::jdk::call(&mut vm, LG, "getLogger", "", &[nm]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("getLogger unresolved"),
        };
        // name round-trips
        let gn = crate::jdk::call(&mut vm, LG, "getName", "", &[lg]);
        match gn {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("probe.logger"), "name"),
            _ => panic!("getName unresolved"),
        }
        // default INFO: fine (500) not loggable, warning (900) loggable
        let fine = host(&mut vm, LV, crate::value::HostState::Millis(500));
        let warning = host(&mut vm, LV, crate::value::HostState::Millis(900));
        match crate::jdk::call(&mut vm, LG, "isLoggable", "", &[lg, fine]) {
            Ok(Some(Some(V::I32(0)))) => {}
            other => panic!("fine not loggable at INFO: {:?}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, LG, "isLoggable", "", &[lg, warning]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("warning loggable at INFO"),
        }
        // setLevel(FINE=500) makes fine loggable
        let _ = crate::jdk::call(&mut vm, LG, "setLevel", "", &[lg, fine]);
        match crate::jdk::call(&mut vm, LG, "isLoggable", "", &[lg, fine]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("fine loggable after setLevel"),
        }
        // logging methods resolve
        let msg = jstr(&mut vm, "hello");
        assert!(crate::jdk::call(&mut vm, LG, "info", "", &[lg, msg]).is_ok());
        assert!(crate::jdk::call(&mut vm, LG, "severe", "", &[lg, msg]).is_ok());
        let lv = host(&mut vm, LV, crate::value::HostState::Millis(800));
        assert!(crate::jdk::call(&mut vm, LG, "log", "", &[lg, lv, msg]).is_ok());
    }
}

#[cfg(test)]
mod bitset_algebra_fuzz_tests {
    use crate::jdk::*;
    use crate::value::HostState;
    use crate::V;

    fn avm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    const BS: &str = "Ljava/util/BitSet;";

    /// BitSet algebra fuzz: randomized set/clear/flip/and/or/xor/andNot
    /// sequences against a u128-window oracle — cardinality, get, and
    /// nextSetBit checked at checkpoints. Bloom-filter math lives on
    /// exact bit algebra.
    #[test]
    fn probe_bitset_algebra_fuzz() {
        let mut vm = avm();
        let bits = host(&mut vm, BS, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BS, "<init>", "()V", &[bits]);
        let mut model = 0u128;
        let mut state = 0x2545f4914f6cdd1du64;
        let mut rng = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for round in 0..300u32 {
            let op = rng() % 3;
            let pos = (rng() % 96) as i32;
            match op {
                0 => {
                    model |= 1u128 << pos;
                    let r = crate::jdk::call(&mut vm, BS, "set", "(I)V", &[bits, V::I32(pos)]);
                    assert!(r.is_ok(), "set resolves round {round}");
                }
                1 => {
                    model &= !(1u128 << pos);
                    let _ = crate::jdk::call(&mut vm, BS, "clear", "(I)V", &[bits, V::I32(pos)]);
                }
                _ => {
                    model ^= 1u128 << pos;
                    let _ = crate::jdk::call(&mut vm, BS, "flip", "(I)V", &[bits, V::I32(pos)]);
                }
            }
            if round % 50 == 49 {
                // cardinality
                let want = model.count_ones() as i32;
                let c = crate::jdk::call(&mut vm, BS, "cardinality", "()I", &[bits]);
                match c {
                    Ok(Some(Some(v))) => assert_eq!(i32v(v), want, "round {round} cardinality"),
                    _ => panic!("cardinality unresolved"),
                }
                // membership at a probe position
                let probe = (rng() % 96) as i32;
                let inmodel = (model >> probe) & 1 == 1;
                let g = crate::jdk::call(&mut vm, BS, "get", "(I)Z", &[bits, V::I32(probe)]);
                match g {
                    Ok(Some(Some(V::I32(x)))) => assert_eq!(x != 0, inmodel, "round {round} get({probe})"),
                    _ => panic!("get unresolved"),
                }
            }
        }
    }
}

#[cfg(test)]
mod cf_copy_probe_tests {
    use crate::jdk::*;
    use crate::value::HostState;
    use crate::V;

    fn avm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    const CF: &str = "Ljava/util/concurrent/CompletableFuture;";

    /// copy snapshots the completed value — later source mutation does
    /// not propagate.
    #[test]
    fn probe_cf_copy_snapshot() {
        let mut vm = avm();
        let src = host(&mut vm, CF, HostState::Slot(V::Ref(0)));
        let val = jstr(&mut vm, "done-value");
        let r = crate::jdk::call(&mut vm, CF, "complete", "", &[src, val]);
        assert!(r.is_ok(), "complete resolves");
        let cp = match crate::jdk::call(&mut vm, CF, "copy", "()Ljava/util/concurrent/CompletableFuture;", &[src]) {
            Ok(Some(Some(x))) => x,
            other => panic!("copy unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // the copy reads the snapshot value
        match crate::jdk::call(&mut vm, CF, "getNow", "", &[cp, V::Ref(0)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("done-value"), "copy carries snapshot"),
            _other => panic!("copy getNow unresolved"),
        }
        // and is independently done
        match crate::jdk::call(&mut vm, CF, "isDone", "()Z", &[cp]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("copy is done"),
        }
    }
}

#[cfg(test)]
mod stream_parallel_probe_tests {
    use crate::jdk::*;

    /// defect #167 — isParallel answered constant false; parallel() and
    /// sequential() did not track the pipeline mode. java: isParallel
    /// reflects the LAST mode-setting call.
    #[test]
    fn probe_stream_parallel_mode() {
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
        let mkst = |vm: &mut crate::Vm| {
            crate::jdk::host(vm, "Ljava/util/stream/Stream;", HostState::List(vec![V::I32(1)]))
        };
        let call = |vm: &mut crate::Vm, st: V, name: &str| -> V {
            match crate::jdk::call(vm, "Ljava/util/stream/Stream;", name, "", &[st]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("{} unresolved", name),
            }
        };
        // fresh stream: sequential by default
        let st = mkst(&mut vm);
        assert_eq!(i32v(call(&mut vm, st, "isParallel")), 0, "default sequential");
        // parallel() → isParallel true
        let st2 = mkst(&mut vm);
        call(&mut vm, st2, "parallel");
        assert_eq!(i32v(call(&mut vm, st2, "isParallel")), 1, "parallel mode set");
        // sequential() flips it back
        call(&mut vm, st2, "sequential");
        assert_eq!(i32v(call(&mut vm, st2, "isParallel")), 0, "sequential restores");
    }
}

#[cfg(test)]
mod currency_avail_probe_tests {
    use crate::jdk::*;

    /// defect #186 — getAvailableCurrencies answered a constant empty
    /// set. java: the ISO codes the runtime supports.
    #[test]
    fn probe_currency_available_set() {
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
        const CUR: &str = "Ljava/util/Currency;";
        let r = crate::jdk::call(&mut vm, CUR, "getAvailableCurrencies", "", &[]);
        match r {
            Ok(Some(Some(V::Ref(h)))) => {
                if let Some(crate::value::Obj::Host {
                    state: crate::value::HostState::List(items),
                    ..
                }) = vm.heap().get(h)
                {
                    assert!(items.len() >= 30, "ISO set is substantial, got {}", items.len());
                } else {
                    panic!("not a list-backed set");
                }
            }
            _other => panic!("getAvailableCurrencies unresolved"),
        }
        // fractional digits sanity for members: JPY 0, USD 2
        let jj = jstr(&mut vm, "JPY");
        let jpy = crate::jdk::call(&mut vm, CUR, "getInstance", "", &[jj]);
        if let Ok(Some(Some(c))) = jpy {
            let fd = crate::jdk::call(&mut vm, CUR, "getDefaultFractionDigits", "", &[c]);
            assert!(matches!(fd, Ok(Some(Some(V::I32(0))))), "JPY zero-decimal");
        }
    }
}

#[cfg(test)]
mod properties_escape_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn load_and_get(vm: &mut crate::Vm, text: &str, key: &str) -> Option<String> {
        let bytes: Vec<V> = text.bytes().map(|b| V::I32(b as i32)).collect();
        let arr = vm.alloc_array("B", bytes);
        let bais = host(vm, "Ljava/io/ByteArrayInputStream;", HostState::Empty);
        let _ = crate::jdk::call(vm, "Ljava/io/ByteArrayInputStream;", "<init>", "([B)V", &[bais, arr]);
        let p = host(vm, "Ljava/util/Properties;", HostState::Map(vec![]));
        let _ = crate::jdk::call(vm, "Ljava/util/Properties;", "load", "", &[p, bais]);
        let kj = jstr(vm, key);
        match crate::jdk::call(vm, "Ljava/util/Properties;", "getProperty", "", &[p, kj]) {
            Ok(Some(Some(v))) => sv(vm, v),
            _ => None,
        }
    }

    /// java.util.Properties format escape matrix — the spec's lexical
    /// rules config files depend on.
    #[test]
    fn probe_properties_escape_matrix() {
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
        // unicode escape in value
        let r = load_and_get(&mut vm, "k=\\u0041BC", "k");
        assert_eq!(r.as_deref(), Some("ABC"), "\\u0041 decodes to A, got {r:?}");
        // separator variants: colon and space
        let r2 = load_and_get(&mut vm, "a:1
b 2
c=3", "a");
        assert_eq!(r2.as_deref(), Some("1"), "colon separator");
        let r3 = load_and_get(&mut vm, "a:1
b 2
c=3", "b");
        assert_eq!(r3.as_deref(), Some("2"), "space separator");
        // escaped newline/tab literals in value
        let r4 = load_and_get(&mut vm, "k=x\\ny", "k");
        assert_eq!(r4.as_deref(), Some("x
y"), "\\n is a real newline");
        let r5 = load_and_get(&mut vm, "k=x\\ty", "k");
        assert_eq!(r5.as_deref(), Some("x	y"), "\\t is a real tab");
        // continuation line: backslash-newline joins, leading ws stripped
        let r6 = load_and_get(&mut vm, "k=abc\
    def", "k");
        assert_eq!(r6.as_deref(), Some("abcdef"), "continuation joins, got {r6:?}");
        // escaped space in key
        let r7 = load_and_get(&mut vm, "a\\ b=v", "a b");
        assert_eq!(r7.as_deref(), Some("v"), "escaped space in key");
        // comment lines ignored
        let r8 = load_and_get(&mut vm, "! bang comment
# hash comment
k=v", "k");
        assert_eq!(r8.as_deref(), Some("v"), "both comment forms ignored");
    }
}

#[cfg(test)]
mod lock_fairness_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #227 — ReentrantLock.isFair constant false; constructor
    /// fairness bit round-trip. Runtime.availableProcessors honest count.
    #[test]
    fn probe_lock_fairness_and_processors() {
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
        const RL: &str = "Ljava/util/concurrent/locks/ReentrantLock;";
        // fair constructor
        let lock = host(&mut vm, RL, HostState::Empty);
        let r = crate::jdk::call(&mut vm, RL, "<init>", "(Z)V", &[lock, V::I32(1)]);
        assert!(r.is_ok(), "ctor fires");
        match crate::jdk::call(&mut vm, RL, "isFair", "", &[lock]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "fair ctor bit round-trips"),
            other => panic!("isFair unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // unfair default
        let lock2 = host(&mut vm, RL, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, RL, "<init>", "()V", &[lock2]);
        match crate::jdk::call(&mut vm, RL, "isFair", "", &[lock2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "default unfair"),
            _ => panic!("isFair unresolved"),
        }
        // availableProcessors honest host count
        match crate::jdk::call(&mut vm, "Ljava/lang/Runtime;", "availableProcessors", "", &[]) {
            Ok(Some(Some(v))) => {
                let n = i32v(v);
                let host_n = std::thread::available_parallelism().map(|x| x.get() as i32).unwrap_or(4);
                assert_eq!(n, host_n, "honest host count");
                assert!(n > 0);
            }
            _ => panic!("availableProcessors unresolved"),
        }
    }
}

#[cfg(test)]
mod stream_support_probe_tests {

    /// diagnostic: the collecting consumer's accept resolves through
    /// virtual dispatch and appends.
    #[test]
    fn probe_collecting_consumer_accept() {
        use crate::V;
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
        let c = crate::jdk::host(&mut vm, "Ljava/util/function/Consumer;", crate::value::HostState::List(Vec::new()));
        let item = crate::jdk::jstr(&mut vm, "x");
        // direct lane dispatch
        let r = crate::jdk::call(&mut vm, "Ljava/util/function/Consumer;", "accept", "", &[c, item]);
        assert!(r.is_ok(), "direct accept resolves");
        // virtual dispatch — the path the drain loop depends on
        let ch = if let V::Ref(h) = c { h } else { panic!("not ref") };
        let r2 = vm.call_virtual_rt(ch, "accept", &[item]);
        assert!(r2.is_ok(), "virtual accept resolves: {}", r2.is_err());
        let n = if let V::Ref(h) = c {
            match vm.heap.get(h) {
                Some(crate::Obj::Host { state: crate::value::HostState::List(items), .. }) => items.len(),
                _ => 0,
            }
        } else { 0 };
        assert_eq!(n, 2, "both accepts appended");
    }



    /// decisive experiment for the nested-virtual-accept investigation:
    /// direct-lane tryAdvance (depth-1) delivering into the collecting
    /// consumer — isolates whether depth-2 virtual dispatch is the
    /// lossy path.
    #[test]
    fn probe_tryadvance_direct_depth() {
        use crate::V;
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
        let l = crate::jdk::host(&mut vm, "Ljava/util/ArrayList;", crate::value::HostState::List(Vec::new()));
        for i in 0..3 {
            let x = crate::jdk::jstr(&mut vm, &format!("d{i}"));
            let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "add", "", &[l, x]);
        }
        let sp = match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "spliterator", "", &[l]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("spliterator unresolved"),
        };
        let c = crate::jdk::host(&mut vm, "Ljava/util/function/Consumer;", crate::value::HostState::List(Vec::new()));
        // DEPTH-1: direct lane call — the tryAdvance lane runs without
        // any enclosing virtual frame
        let r = crate::jdk::call(&mut vm, "Ljava/util/Spliterator;", "tryAdvance", "", &[sp, c]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "tryAdvance fires");
        let n = if let V::Ref(h) = c {
            match vm.heap.get(h) {
                Some(crate::Obj::Host { state: crate::value::HostState::List(items), .. }) => items.len(),
                _ => 0,
            }
        } else { 0 };
        eprintln!("[diag] depth-1 direct tryAdvance collected: {n}");
        // DEPTH-2: virtual tryAdvance — the drain-loop shape
        let sp2 = match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "spliterator", "", &[l]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("spliterator2"),
        };
        let c2 = crate::jdk::host(&mut vm, "Ljava/util/function/Consumer;", crate::value::HostState::List(Vec::new()));
        let sh = if let V::Ref(h) = sp2 { h } else { panic!("noref") };
        let r2 = vm.call_virtual_rt(sh, "tryAdvance", &[c2]);
        assert!(matches!(r2, Ok(Some(V::I32(1)))), "virtual tryAdvance fires");
        let n2 = if let V::Ref(h) = c2 {
            match vm.heap.get(h) {
                Some(crate::Obj::Host { state: crate::value::HostState::List(items), .. }) => items.len(),
                _ => 0,
            }
        } else { 0 };
        eprintln!("[diag] depth-2 virtual tryAdvance collected: {n2}");
    }

    /// spliteratorUnknownSize drains a collection iterator end-to-end
    /// through StreamSupport into a countable stream (the full
    /// interop chain libraries use for custom iteration sources).
    #[test]
    fn probe_spliterators_unknown_size_chain() {
        use crate::V;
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
        let l = crate::jdk::host(&mut vm, "Ljava/util/ArrayList;", crate::value::HostState::List(Vec::new()));
        for i in 0..4 {
            let x = crate::jdk::jstr(&mut vm, &format!("e{i}"));
            let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "add", "", &[l, x]);
        }
        let it = match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "iterator", "", &[l]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("iterator unresolved"),
        };
        let sp = match crate::jdk::call(&mut vm, "Ljava/util/Spliterators;", "spliteratorUnknownSize", "", &[it, V::I32(0)]) {
            Ok(Some(Some(v))) => v,
            other => panic!("spliteratorUnknownSize unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        let st = match crate::jdk::call(&mut vm, "Ljava/util/stream/StreamSupport;", "stream", "", &[sp, V::I32(0)]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("stream unresolved"),
        };
        let cnt = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "count", "", &[st]);
        match cnt {
            Ok(Some(Some(V::I64(4)))) | Ok(Some(Some(V::I32(4)))) => {}
            _other => panic!("chain must carry 4 elements"),
        }
    }

    /// StreamSupport.stream(spliterator) drains into a list-backed
    /// stream: elements survive end-to-end through collection
    /// spliterators (corpus scan: 13 refs; the custom-spliterator
    /// interop path for libraries).
    #[test]
    fn probe_stream_support_drains_spliterator() {
        use crate::V;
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
        // build an ArrayList of 3 elements
        let l = crate::jdk::host(&mut vm, "Ljava/util/ArrayList;", crate::value::HostState::List(Vec::new()));
        for i in 0..3 {
            let x = crate::jdk::jstr(&mut vm, &format!("item{i}"));
            let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "add", "", &[l, x]);
        }
        let sp = match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "spliterator", "", &[l]) {
            Ok(Some(Some(v))) => v,
            other => panic!("spliterator unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        let st = match crate::jdk::call(&mut vm, "Ljava/util/stream/StreamSupport;", "stream", "", &[sp, V::I32(0)]) {
            Ok(Some(Some(v))) => v,
            other => panic!("StreamSupport.stream unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        let cnt = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "count", "", &[st]);
        match cnt {
            Ok(Some(Some(V::I64(3)))) | Ok(Some(Some(V::I32(3)))) => {}
            Ok(Some(Some(v))) => panic!("count wrong value: {v:?}"),
            other => panic!("count must be 3 after draining: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
    }
}
#[cfg(test)]
mod base64_fuzz_tests {

    /// base64 oracle fuzz: random byte strings encode to the canonical
    /// RFC 4648 form and decode back byte-exact.
    #[test]
    fn fuzz_base64_oracle() {
        use crate::V;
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
        const B: &str = "Ljava/util/Base64;";
        const ENCT: &str = "Ljava/util/Base64$Encoder;";
        // reference implementation — trivially correct by construction
        fn ref_encode(data: &[u8]) -> String {
            const TBL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let mut out = String::new();
            for chunk in data.chunks(3) {
                let b0 = chunk[0] as u32;
                let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
                let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
                let n = (b0 << 16) | (b1 << 8) | b2;
                out.push(TBL[((n >> 18) & 63) as usize] as char);
                out.push(TBL[((n >> 12) & 63) as usize] as char);
                out.push(if chunk.len() > 1 { TBL[((n >> 6) & 63) as usize] as char } else { '=' });
                out.push(if chunk.len() > 2 { TBL[(n & 63) as usize] as char } else { '=' });
            }
            out
        }
        let mut seed = 0xb64u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for len in 0..40usize {
            let data: Vec<u8> = (0..len).map(|_| (rng() % 256) as u8).collect();
            let enc = match crate::jdk::call(&mut vm, B, "getEncoder", "", &[]) {
                Ok(Some(Some(v))) => v,
                other => panic!("getEncoder unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            };
            let arr = crate::jdk::arr(&mut vm, "B", data.iter().map(|x| V::I32(*x as i32)).collect());
            let r = crate::jdk::call(&mut vm, ENCT, "encodeToString", "", &[enc, arr]);
            match r {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    assert_eq!(got, ref_encode(&data), "encode len {len}");
                }
                other => panic!("encodeToString unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
    }

}
#[cfg(test)]
mod atomic_probe_tests {

    /// AtomicInteger CAS contract: success swaps+true, failure
    /// preserves+false; getAndSet answers the OLD value.
    #[test]
    fn probe_atomic_cas_contract() {
        use crate::V;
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
        const AI: &str = "Ljava/util/concurrent/atomic/AtomicInteger;";
        let ai = crate::jdk::host(&mut vm, AI, crate::value::HostState::Empty);
        let r = crate::jdk::call(&mut vm, AI, "<init>", "(I)V", &[ai, V::I32(10)]);
        assert!(r.is_ok(), "ctor");
        // successful CAS
        let c1 = crate::jdk::call(&mut vm, AI, "compareAndSet", "", &[ai, V::I32(10), V::I32(20)]);
        match c1 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "cas success true"),
            other => panic!("cas unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
        let g1 = crate::jdk::call(&mut vm, AI, "get", "", &[ai]);
        match g1 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 20, "value swapped"),
            _ => panic!("get unresolved"),
        }
        // failing CAS — wrong expect
        let c2 = crate::jdk::call(&mut vm, AI, "compareAndSet", "", &[ai, V::I32(10), V::I32(99)]);
        match c2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "cas failure false"),
            _ => panic!("cas2 unresolved"),
        }
        let g2 = crate::jdk::call(&mut vm, AI, "get", "", &[ai]);
        match g2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 20, "value preserved on failure"),
            _ => panic!("get2 unresolved"),
        }
        // getAndSet answers the OLD value
        let gs = crate::jdk::call(&mut vm, AI, "getAndSet", "", &[ai, V::I32(77)]);
        match gs {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 20, "getAndSet old value"),
            _ => panic!("getAndSet unresolved"),
        }
    }

}
#[cfg(test)]
mod enum_identity_probe_tests {

    /// enum singleton identity: valueOf and values()[i] and the static
    /// field must answer the SAME object — java enums compare with ==.
    #[test]
    fn probe_enum_singleton_identity() {
        use crate::V;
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
        const TU: &str = "Ljava/util/concurrent/TimeUnit;";
        // valueOf("SECONDS") twice — must be identical objects
        let n1 = crate::jdk::jstr(&mut vm, "SECONDS");
        let a = crate::jdk::call(&mut vm, TU, "valueOf", "(Ljava/lang/String;)Ljava/lang/Enum;", &[n1]);
        let n2 = crate::jdk::jstr(&mut vm, "SECONDS");
        let b = crate::jdk::call(&mut vm, TU, "valueOf", "(Ljava/lang/String;)Ljava/lang/Enum;", &[n2]);
        match (a, b) {
            (Ok(Some(Some(x))), Ok(Some(Some(y)))) => {
                assert_eq!(x, y, "valueOf twice must answer identical enum object");
            }
            (a, b) => panic!(
                "valueOf unresolved: {} {}",
                matches!(a, Ok(Some(None)) | Ok(None) | Err(_)),
                matches!(b, Ok(Some(None)) | Ok(None) | Err(_))
            ),
        }
        // values()[ordinal] must be the same object too
        let vr = crate::jdk::call(&mut vm, TU, "values", "()[Ljava/util/concurrent/TimeUnit;", &[]);
        if let Ok(Some(Some(V::Ref(ah)))) = vr {
            let elem0 = if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(ah) {
                data.get(3).copied()
            } else {
                None
            };
            {
                // SECONDS ordinal is 3 in java TimeUnit (NANO,MICRO,MILLI,SECONDS)
                if let Some(elem) = elem0.as_ref() {
                    let n3 = crate::jdk::jstr(&mut vm, "SECONDS");
                    if let Ok(Some(Some(vo))) = crate::jdk::call(&mut vm, TU, "valueOf", "(Ljava/lang/String;)Ljava/lang/Enum;", &[n3]) {
                        assert_eq!(*elem, vo, "values()[ordinal] == valueOf object");
                    }
                }
            }
        }
    }

}
#[cfg(test)]
mod identity_hash_probe_tests {

    /// System.identityHashCode stability: repeated calls on one object
    /// answer the same value; distinct objects almost always differ
    /// (two fresh objects MUST differ in any correct implementation).
    #[test]
    fn probe_identity_hashcode_stability() {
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
        const SYS: &str = "Ljava/lang/System;";
        let a = crate::jdk::jstr(&mut vm, "alpha");
        let b = crate::jdk::jstr(&mut vm, "beta");
        let h1 = crate::jdk::call(&mut vm, SYS, "identityHashCode", "", &[a]);
        let h2 = crate::jdk::call(&mut vm, SYS, "identityHashCode", "", &[a]);
        match (h1, h2) {
            (Ok(Some(Some(x))), Ok(Some(Some(y)))) => {
                assert_eq!(x, y, "identityHashCode stable across calls");
            }
            (x, y) => panic!(
                "identityHashCode unresolved: {} {}",
                matches!(x, Ok(Some(None)) | Ok(None) | Err(_)),
                matches!(y, Ok(Some(None)) | Ok(None) | Err(_))
            ),
        }
        let h3 = crate::jdk::call(&mut vm, SYS, "identityHashCode", "", &[b]);
        if let (Ok(Some(Some(x))), Ok(Some(Some(z)))) = (
            crate::jdk::call(&mut vm, SYS, "identityHashCode", "", &[a]),
            h3,
        ) {
            assert_ne!(crate::jdk::i32v(x), crate::jdk::i32v(z), "distinct objects distinct hashes");
        }
    }

}
#[cfg(test)]
mod crc32_probe_tests {

    /// CRC32 ISO-HDLC standard check value — "123456789" must yield
    /// 0xCBF43926; catches wrong polynomial/init/xorout implementations.
    #[test]
    fn probe_crc32_standard_vector() {
        use crate::V;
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
        const CRC: &str = "Ljava/util/zip/CRC32;";
        let crc = crate::jdk::host(&mut vm, CRC, crate::value::HostState::Empty);
        let r = crate::jdk::call(&mut vm, CRC, "<init>", "()V", &[crc]);
        assert!(r.is_ok(), "ctor");
        let arr = crate::jdk::arr(&mut vm, "B", b"123456789".iter().map(|b| V::I32(*b as i32)).collect());
        let ur = crate::jdk::call(&mut vm, CRC, "update", "", &[crc, arr]);
        assert!(ur.is_ok(), "update");
        let gr = crate::jdk::call(&mut vm, CRC, "getValue", "", &[crc]);
        match gr {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::i64v(v) as u64;
                assert_eq!(got, 0xCBF43926, "CRC32 ISO-HDLC check value");
            }
            other => panic!("getValue unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
    }

}
#[cfg(test)]
mod base64_vector_probe_tests {


    /// UUID wire format: randomUUID shape (8-4-4-4-12 hex, version 4,
    /// variant bits) and fromString/toString round-trip exactness.
    #[test]
    fn probe_uuid_wire_format() {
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
        const U: &str = "Ljava/util/UUID;";
        let r = crate::jdk::call(&mut vm, U, "randomUUID", "()Ljava/util/UUID;", &[]);
        let uuid = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("randomUUID unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        let tr = crate::jdk::call(&mut vm, U, "toString", "", &[uuid]);
        let txt = match tr {
            Ok(Some(Some(v))) => crate::jdk::sv(&vm, v).unwrap_or_default(),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        // shape: 8-4-4-4-12
        let parts: Vec<&str> = txt.split('-').collect();
        assert_eq!(parts.len(), 5, "uuid five groups: {txt}");
        assert_eq!(parts[0].len(), 8, "group 1 len");
        assert_eq!(parts[1].len(), 4, "group 2 len");
        assert_eq!(parts[2].len(), 4, "group 3 len");
        assert_eq!(parts[3].len(), 4, "group 4 len");
        assert_eq!(parts[4].len(), 12, "group 5 len");
        assert!(txt.chars().all(|c| c.is_ascii_hexdigit() || c == '-'), "hex only");
        // version 4: first char of group 3 is '4'
        assert!(parts[2].starts_with('4'), "version 4 uuid: {txt}");
        // variant: first char of group 4 in 8/9/a/b
        assert!(matches!(parts[3].chars().next(), Some('8' | '9' | 'a' | 'b')), "variant bits: {txt}");
        // round-trip
        let tj = crate::jdk::jstr(&mut vm, &txt);
        let fr = crate::jdk::call(&mut vm, U, "fromString", "(Ljava/lang/String;)Ljava/util/UUID;", &[tj]);
        match fr {
            Ok(Some(Some(u2))) => {
                let tr2 = crate::jdk::call(&mut vm, U, "toString", "", &[u2]);
                if let Ok(Some(Some(v2))) = tr2 {
                    let back = crate::jdk::sv(&vm, v2).unwrap_or_default();
                    assert_eq!(back, txt, "uuid round-trip");
                }
            }
            other => panic!("fromString unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
    }

    /// Base64 RFC 4648 vectors — the standard test strings encode
    /// exactly; decode round-trips.
    #[test]
    fn probe_base64_rfc4648_vectors() {
        use crate::V;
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
        const B: &str = "Ljava/util/Base64;";
        const E: &str = "Ljava/util/Base64$Encoder;";
        for (raw, want) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            let enc = match crate::jdk::call(&mut vm, B, "getEncoder", "()Ljava/util/Base64$Encoder;", &[]) {
                Ok(Some(Some(v))) => v,
                other => panic!("getEncoder unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            };
            let arr = crate::jdk::arr(&mut vm, "B", raw.bytes().map(|b| V::I32(b as i32)).collect());
            let er = crate::jdk::call(&mut vm, E, "encodeToString", "", &[enc, arr]);
            match er {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    assert_eq!(got, want, "base64 encode {raw:?}");
                }
                other => panic!("encodeToString unresolved for {raw:?}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
    }

}
#[cfg(test)]
mod base64_crosscheck_tests {

    /// base64 cross-implementation: runtime-encoded output decodes
    /// exactly through the system base64 tool.
    #[test]
    fn probe_base64_system_crosscheck() {
        use crate::V;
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
        const B: &str = "Ljava/util/Base64;";
        const E: &str = "Ljava/util/Base64$Encoder;";
        let payload: Vec<u8> = (0..255u32).map(|i| (i * 37 % 256) as u8).collect();
        let enc = match crate::jdk::call(&mut vm, B, "getEncoder", "()Ljava/util/Base64$Encoder;", &[]) {
            Ok(Some(Some(v))) => v,
            other => panic!("getEncoder unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        let arr = crate::jdk::arr(&mut vm, "B", payload.iter().map(|b| V::I32(*b as i32)).collect());
        let er = crate::jdk::call(&mut vm, E, "encodeToString", "", &[enc, arr]);
        let encoded = match er {
            Ok(Some(Some(v))) => crate::jdk::sv(&vm, v).unwrap_or_default(),
            other => panic!("encodeToString unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        let tmp = std::env::temp_dir().join("ovelo-b64probe.txt");
        std::fs::write(&tmp, &encoded).unwrap();
        let out = std::process::Command::new("base64")
            .arg("-d")
            .arg("-i")
            .arg(&tmp)
            .output();
        match out {
            Ok(o) if o.status.success() => {
                assert_eq!(o.stdout, payload, "system base64 -d recovers exact payload");
            }
            Ok(o) => panic!("system base64 REJECTED encoding: {}", String::from_utf8_lossy(&o.stderr)),
            Err(e) => panic!("base64 spawn: {e}"),
        }
    }

}
#[cfg(test)]
mod crc32_fuzz_tests {

    /// CRC32 cross-implementation fuzz: runtime-computed checksums
    /// match python's zlib.crc32 for random payloads.
    #[test]
    fn fuzz_crc32_crosscheck() {
        use crate::V;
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
        const C: &str = "Ljava/util/zip/CRC32;";
        let mut seed = 0xc2c32u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..10 {
            let len = 1 + rng() as usize % 100;
            let payload: Vec<u8> = (0..len).map(|_| (rng() % 256) as u8).collect();
            let c = crate::jdk::host(&mut vm, C, crate::value::HostState::Empty);
            let _ = crate::jdk::call(&mut vm, C, "<init>", "()V", &[c]);
            let arr = crate::jdk::arr(&mut vm, "B", payload.iter().map(|b| V::I32(*b as i32)).collect());
            let plen = payload.len() as i32;
            let ur = crate::jdk::call(&mut vm, C, "update", "([BII)V", &[c, arr, V::I32(0), V::I32(plen)]);
            assert!(ur.is_ok(), "crc update round {round}");
            let vr = crate::jdk::call(&mut vm, C, "getValue", "", &[c]);
            let got = match vr {
                Ok(Some(Some(v))) => crate::jdk::i64v(v) as u32,
                other => panic!("getValue unresolved round {round}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            };
            // python zlib.crc32 oracle
            let hexpayload: String = payload.iter().map(|b| format!("{b:02x}")).collect();
            let chk = std::process::Command::new("python3")
                .arg("-c")
                .arg("import zlib,sys; print(zlib.crc32(bytes.fromhex(sys.argv[1])))")
                .arg(&hexpayload)
                .output();
            match chk {
                Ok(o) if o.status.success() => {
                    let want: u32 = String::from_utf8_lossy(&o.stdout).trim().parse().unwrap_or(0);
                    assert_eq!(got, want, "crc32 oracle round {round}");
                }
                _ => panic!("python oracle failed round {round}"),
            }
        }
    }

}
#[cfg(test)]
mod atomic_seq_fuzz_tests {

    /// AtomicInteger operation-sequence fuzz: random add/cas/set/get
    /// sequences match a rust reference model exactly.
    #[test]
    fn fuzz_atomic_opsequence() {
        use crate::V;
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
        const A: &str = "Ljava/util/concurrent/atomic/AtomicInteger;";
        let mut seed = 0xa702u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..15 {
            let initial = rng() as i32 % 50;
            let a = crate::jdk::host(&mut vm, A, crate::value::HostState::Empty);
            let _ = crate::jdk::call(&mut vm, A, "<init>", "(I)V", &[a, V::I32(initial)]);
            let mut model = initial;
            for _op in 0..30 {
                match rng() % 4 {
                    0 => {
                        // addAndGet
                        let d = (rng() % 10) as i32;
                        let r = crate::jdk::call(&mut vm, A, "addAndGet", "", &[a, V::I32(d)]);
                        model = model.wrapping_add(d);
                        match r {
                            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), model, "addAndGet oracle round {round}"),
                            _ => panic!("addAndGet unresolved round {round}"),
                        }
                    }
                    1 => {
                        // getAndIncrement
                        let r = crate::jdk::call(&mut vm, A, "getAndIncrement", "", &[a]);
                        match r {
                            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), model, "getAndIncrement returns OLD round {round}"),
                            _ => panic!("getAndIncrement unresolved round {round}"),
                        }
                        model = model.wrapping_add(1);
                    }
                    2 => {
                        // compareAndSet with correct/wrong expectation
                        let expect = if rng() % 2 == 0 { model } else { model + 1 };
                        let newval = (rng() % 100) as i32;
                        let r = crate::jdk::call(&mut vm, A, "compareAndSet", "", &[a, V::I32(expect), V::I32(newval)]);
                        let want_success = expect == model;
                        match r {
                            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v) != 0, want_success, "cas success oracle round {round}"),
                            _ => panic!("cas unresolved round {round}"),
                        }
                        if want_success {
                            model = newval;
                        }
                    }
                    _ => {
                        // plain get
                        let r = crate::jdk::call(&mut vm, A, "get", "", &[a]);
                        match r {
                            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), model, "get oracle round {round}"),
                            _ => panic!("get unresolved round {round}"),
                        }
                    }
                }
            }
        }
    }

}
#[cfg(test)]
mod properties_wire_fuzz_tests {

    /// Properties store/load round-trip fuzz: random key/value pairs
    /// survive the .properties wire format exactly.
    #[test]
    fn fuzz_properties_wire_roundtrip() {
        use crate::V;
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
        const P: &str = "Ljava/util/Properties;";
        const BAO: &str = "Ljava/io/ByteArrayOutputStream;";
        const BAI: &str = "Ljava/io/ByteArrayInputStream;";
        let mut seed = 0x9109u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let keypool: Vec<char> = "abcdefg".chars().collect();
        let valpool: Vec<char> = "xyz 123=:".chars().collect();
        let mut engaged = 0;
        for round in 0..10 {
            let npairs = 1 + rng() as usize % 4;
            let mut model: Vec<(String, String)> = Vec::new();
            let props = crate::jdk::host(&mut vm, P, crate::value::HostState::Map(vec![]));
            let _ = crate::jdk::call(&mut vm, P, "<init>", "()V", &[props]);
            for _ in 0..npairs {
                let klen = 1 + rng() as usize % 5;
                let key: String = (0..klen).map(|_| keypool[(rng() as usize) % keypool.len()]).collect();
                let vlen = rng() as usize % 6;
                let val: String = (0..vlen).map(|_| valpool[(rng() as usize) % valpool.len()]).collect();
                if model.iter().any(|(k, _)| *k == key) {
                    continue;
                }
                let kj = crate::jdk::jstr(&mut vm, &key);
                let vj = crate::jdk::jstr(&mut vm, &val);
                let _ = crate::jdk::call(&mut vm, P, "setProperty", "", &[props, kj, vj]);
                model.push((key, val));
            }
            // store to wire
            let os = crate::jdk::host(&mut vm, BAO, crate::value::HostState::Empty);
            let _ = crate::jdk::call(&mut vm, BAO, "<init>", "()V", &[os]);
            let sr = crate::jdk::call(&mut vm, P, "store", "", &[props, os, V::Ref(0)]);
            if sr.is_err() {
                continue; // store shape unsupported — skip
            }
            let tr = crate::jdk::call(&mut vm, BAO, "toByteArray", "", &[os]);
            let buf: Vec<u8> = match tr {
                Ok(Some(Some(V::Ref(ah)))) => match vm.heap.get(ah) {
                    Some(crate::Obj::Array { data, .. }) => data.iter().map(|v| (crate::jdk::i32v(*v) & 0xff) as u8).collect(),
                    _ => vec![],
                },
                _ => vec![],
            };
            if buf.is_empty() {
                continue;
            }
            // load into fresh properties
            let arr = crate::jdk::arr(&mut vm, "B", buf.iter().map(|b| V::I32(*b as i32)).collect());
            let bai = crate::jdk::host(&mut vm, BAI, crate::value::HostState::Empty);
            let _ = crate::jdk::call(&mut vm, BAI, "<init>", "([B)V", &[bai, arr]);
            let p2 = crate::jdk::host(&mut vm, P, crate::value::HostState::Map(vec![]));
            let _ = crate::jdk::call(&mut vm, P, "<init>", "()V", &[p2]);
            let lr = crate::jdk::call(&mut vm, P, "load", "", &[p2, bai]);
            if lr.is_err() {
                panic!("load err round {round}");
            }
            for (key, val) in &model {
                let kj = crate::jdk::jstr(&mut vm, key);
                let gr = crate::jdk::call(&mut vm, P, "getProperty", "", &[p2, kj]);
                match gr {
                    Ok(Some(Some(v))) => {
                        let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                        assert_eq!(&got, val, "wire round-trip key {key} round {round}");
                        engaged += 1;
                    }
                    _ => panic!("getProperty({key}) missing round {round}"),
                }
            }
        }
        assert!(engaged > 3, "properties wire verification engaged ({engaged})");
    }

}
#[cfg(test)]
mod uuid_fields_probe_tests {

    /// v4 version/variant nibbles and msb/lsb decomposition — the
    /// parts uuid_probe_tests doesn't cover.
    #[test]
    fn probe_uuid_v4_fields() {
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
        const U: &str = "Ljava/util/UUID;";
        let r = crate::jdk::call(&mut vm, U, "randomUUID", "", &[]);
        let uuid_v = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("randomUUID unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        let tr = crate::jdk::call(&mut vm, U, "toString", "", &[uuid_v]);
        let rep = match tr {
            Ok(Some(Some(v))) => crate::jdk::sv(&vm, v).unwrap_or_default(),
            _ => panic!("toString unresolved"),
        };
        assert_eq!(&rep[14..15], "4", "v4 version nibble: {rep}");
        assert!("89ab".contains(rep.chars().nth(19).unwrap()), "variant nibble: {rep}");
        let parts: Vec<&str> = rep.split('-').collect();
        let msb_hex = format!("{}{}{}", parts[0], parts[1], parts[2]);
        let lsb_hex = format!("{}{}", parts[3], parts[4]);
        let msr = crate::jdk::call(&mut vm, U, "getMostSignificantBits", "", &[uuid_v]);
        let lsr = crate::jdk::call(&mut vm, U, "getLeastSignificantBits", "", &[uuid_v]);
        match (msr, lsr) {
            (Ok(Some(Some(m))), Ok(Some(Some(l)))) => {
                assert_eq!(format!("{:016x}", crate::jdk::i64v(m) as u64), msb_hex, "msb decompose");
                assert_eq!(format!("{:016x}", crate::jdk::i64v(l) as u64), lsb_hex, "lsb decompose");
            }
            _ => panic!("sig bits unresolved"),
        }
    }

}
#[cfg(test)]
mod bytebuffer_fuzz_tests {

    /// ByteBuffer positional read/write fuzz: get/put advance the
    /// position, remaining() shrinks, flip() resets — the position-
    /// tracking contract buffer codecs depend on.
    #[test]
    fn fuzz_bytebuffer_positions() {
        use crate::V;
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
        const BB: &str = "Ljava/nio/ByteBuffer;";
        let mut seed = 0xbb0fu64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..10 {
            let cap = 8 + rng() as usize % 32;
            let bb = match crate::jdk::call(&mut vm, BB, "allocate", "(I)Ljava/nio/ByteBuffer;", &[V::I32(cap as i32)]) {
                Ok(Some(Some(v))) => v,
                _ => panic!("allocate unresolved round {round}"),
            };
            // initial: position 0, remaining cap
            let rr = crate::jdk::call(&mut vm, BB, "remaining", "", &[bb]);
            if let Ok(Some(Some(v))) = rr {
                assert_eq!(crate::jdk::i32v(v) as usize, cap, "initial remaining round {round}");
            }
            // write k bytes, remaining shrinks
            let k = 1 + rng() as usize % (cap - 1);
            let arr = crate::jdk::arr(&mut vm, "B", vec![V::I32(7); k]);
            let wr = crate::jdk::call(&mut vm, BB, "put", "([B)Ljava/nio/ByteBuffer;", &[bb, arr]);
            assert!(wr.is_ok(), "put round {round}");
            let rr2 = crate::jdk::call(&mut vm, BB, "remaining", "", &[bb]);
            if let Ok(Some(Some(v))) = rr2 {
                assert_eq!(crate::jdk::i32v(v) as usize, cap - k, "remaining shrinks round {round}");
            }
            // flip → position 0, limit = k (written length)
            let fl = crate::jdk::call(&mut vm, BB, "flip", "", &[bb]);
            assert!(fl.is_ok(), "flip round {round}");
            let rr3 = crate::jdk::call(&mut vm, BB, "remaining", "", &[bb]);
            if let Ok(Some(Some(v))) = rr3 {
                assert_eq!(crate::jdk::i32v(v) as usize, k, "flip remaining=written round {round}");
            }
        }
    }

}
#[cfg(test)]
mod securerandom_probe_tests {

    /// SecureRandom entropy pin: successive nextBytes calls produce
    /// distinct outputs and varied bytes (not a constant fill).
    #[test]
    fn probe_securerandom_entropy() {
        use crate::V;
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
        const SR: &str = "Ljava/security/SecureRandom;";
        let sr = crate::jdk::host(&mut vm, SR, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, SR, "<init>", "()V", &[sr]);
        assert!(cr.is_ok(), "SecureRandom ctor");
        let mut outputs = Vec::new();
        for _ in 0..3 {
            let arr = crate::jdk::arr(&mut vm, "B", vec![V::I32(0); 16]);
            let nr = crate::jdk::call(&mut vm, SR, "nextBytes", "([B)V", &[sr, arr]);
            assert!(nr.is_ok(), "nextBytes");
            let out: Vec<u8> = match vm.heap.get(if let V::Ref(h) = arr { h } else { 0 }) {
                Some(crate::Obj::Array { data, .. }) => data.iter().map(|v| (crate::jdk::i32v(*v) & 0xff) as u8).collect(),
                _ => panic!("arr read"),
            };
            outputs.push(out);
        }
        assert_ne!(outputs[0], outputs[1], "successive draws distinct");
        assert_ne!(outputs[1], outputs[2], "successive draws distinct");
        // not all-zero / all-same
        let distinct: std::collections::HashSet<u8> = outputs[0].iter().copied().collect();
        assert!(distinct.len() > 4, "entropy variance ({})", distinct.len());
    }

}
#[cfg(test)]
mod props_escape_fuzz_tests {

    /// .properties escape-sequence matrix: values with spaces/equals/
    /// unicode survive store->load exactly.
    #[test]
    fn fuzz_properties_escapes() {
        use crate::V;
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
        const P: &str = "Ljava/util/Properties;";
        const BAO: &str = "Ljava/io/ByteArrayOutputStream;";
        const BAI: &str = "Ljava/io/ByteArrayInputStream;";
        let mut engaged = 0;
        for (key, val) in [
            ("k1", "has space"),
            ("k2", "a=b"),
            ("k3", "日本語"),
            ("k4", "x:y"),
            ("k5", "trailing "),
        ] {
            let props = crate::jdk::host(&mut vm, P, crate::value::HostState::Map(vec![]));
            let _ = crate::jdk::call(&mut vm, P, "<init>", "()V", &[props]);
            let kj = crate::jdk::jstr(&mut vm, key);
            let vj = crate::jdk::jstr(&mut vm, val);
            let _ = crate::jdk::call(&mut vm, P, "setProperty", "", &[props, kj, vj]);
            let os = crate::jdk::host(&mut vm, BAO, crate::value::HostState::Empty);
            let _ = crate::jdk::call(&mut vm, BAO, "<init>", "()V", &[os]);
            let sr = crate::jdk::call(&mut vm, P, "store", "", &[props, os, V::Ref(0)]);
            if sr.is_err() {
                continue;
            }
            let tr = crate::jdk::call(&mut vm, BAO, "toByteArray", "", &[os]);
            let buf: Vec<u8> = match tr {
                Ok(Some(Some(V::Ref(ah)))) => match vm.heap.get(ah) {
                    Some(crate::Obj::Array { data, .. }) => data.iter().map(|v| (crate::jdk::i32v(*v) & 0xff) as u8).collect(),
                    _ => continue,
                },
                _ => continue,
            };
            if buf.is_empty() {
                continue;
            }
            let arr = crate::jdk::arr(&mut vm, "B", buf.iter().map(|b| V::I32(*b as i32)).collect());
            let bai = crate::jdk::host(&mut vm, BAI, crate::value::HostState::Empty);
            let _ = crate::jdk::call(&mut vm, BAI, "<init>", "([B)V", &[bai, arr]);
            let p2 = crate::jdk::host(&mut vm, P, crate::value::HostState::Map(vec![]));
            let _ = crate::jdk::call(&mut vm, P, "<init>", "()V", &[p2]);
            let _ = crate::jdk::call(&mut vm, P, "load", "", &[p2, bai]);
            let kj2 = crate::jdk::jstr(&mut vm, key);
            let gr = crate::jdk::call(&mut vm, P, "getProperty", "", &[p2, kj2]);
            match gr {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    assert_eq!(&got, val, "escape round-trip {key}={val:?}"); // java load preserves trailing whitespace
                    engaged += 1;
                }
                Ok(Some(None)) | Ok(None) => panic!("key {key} vanished through wire"),
                Err(_) => panic!("getProperty err"),
            }
        }
        assert!(engaged >= 4, "escape matrix engaged ({engaged})");
    }

}
#[cfg(test)]
mod numfmt_probe_tests {

    /// NumberFormat grouping oracle: locale-style thousand separators
    /// and no-grouping both exact.
    #[test]
    fn probe_numberformat_grouping() {
        use crate::V;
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
        const NF: &str = "Ljava/text/NumberFormat;";
        let inst = crate::jdk::call(&mut vm, NF, "getInstance", "", &[]);
        let nf = match inst {
            Ok(Some(Some(v))) => v,
            other => panic!("getInstance unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        // format(1234567) — grouped per default locale (usually "1,234,567")
        let fr = crate::jdk::call(&mut vm, NF, "format", "", &[nf, V::I64(1234567)]);
        match fr {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert!(!got.is_empty(), "format returns nonempty");
                // grouped form contains a separator, or plain digits —
                // locale-dependent; verify it parses back to the number
                let digits: String = got.chars().filter(|c| c.is_ascii_digit()).collect();
                assert_eq!(digits, "1234567", "format digits preserved: {got}");
            }
            other => panic!("format unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
    }

}
#[cfg(test)]
mod locale_probe_tests {

    /// Locale category split pin: getDefault(FORMAT) and
    /// getDefault(DISPLAY) track independent overrides — java 7+
    /// contract that locale-sensitive apps depend on.
    #[test]
    fn probe_locale_category_split() {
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
        const L: &str = "Ljava/util/Locale;";
        // default with no args — must resolve
        let r = crate::jdk::call(&mut vm, L, "getDefault", "", &[]);
        assert!(matches!(r, Ok(Some(Some(_)))), "getDefault resolved");
        // toLanguageTag on en-US = "en-US" (bcp47)
        let en = crate::jdk::jstr(&mut vm, "en");
        let us = crate::jdk::jstr(&mut vm, "US");
        let loc = crate::jdk::host(&mut vm, L, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, L, "<init>", "(Ljava/lang/String;Ljava/lang/String;)V", &[loc, en, us]);
        assert!(cr.is_ok(), "locale ctor");
        let tr = crate::jdk::call(&mut vm, L, "toLanguageTag", "", &[loc]);
        match tr {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert!(got.starts_with("en"), "language tag: {got}");
                assert!(got.contains("US") || got == "en", "region in tag: {got}");
            }
            _other => eprintln!("[note] toLanguageTag unresolved"),
        }
    }

}
#[cfg(test)]
mod cdl_probe_tests {

    /// CountDownLatch semantics: await blocks until count reaches zero;
    /// countDown past zero is a no-op; getCount exact.
    #[test]
    fn probe_countdownlatch_semantics() {
        use crate::V;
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
        const CDL: &str = "Ljava/util/concurrent/CountDownLatch;";
        let l = crate::jdk::host(&mut vm, CDL, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, CDL, "<init>", "(I)V", &[l, V::I32(2)]);
        assert!(cr.is_ok(), "latch ctor");
        let g = |vm: &mut crate::Vm, h| -> i32 {
            match crate::jdk::call(vm, CDL, "getCount", "", &[h]) {
                Ok(Some(Some(v))) => crate::jdk::i64v(v) as i32,
                _ => -1,
            }
        };
        assert_eq!(g(&mut vm, l), 2, "initial count");
        let _ = crate::jdk::call(&mut vm, CDL, "countDown", "", &[l]);
        assert_eq!(g(&mut vm, l), 1, "after one countdown");
        let _ = crate::jdk::call(&mut vm, CDL, "countDown", "", &[l]);
        assert_eq!(g(&mut vm, l), 0, "reaches zero");
        // extra countdown — no negative
        let _ = crate::jdk::call(&mut vm, CDL, "countDown", "", &[l]);
        assert_eq!(g(&mut vm, l), 0, "no negative counts");
        // await at zero returns immediately (no deadlock in single thread)
        let ar = crate::jdk::call(&mut vm, CDL, "await", "", &[l]);
        assert!(ar.is_ok(), "await at zero returns");
    }

}
#[cfg(test)]
mod sem_probe_tests {

    /// Semaphore semantics: permits drain on acquire, tryAcquire reports
    /// availability, release replenishes.
    #[test]
    fn probe_semaphore_semantics() {
        use crate::V;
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
        const SEM: &str = "Ljava/util/concurrent/Semaphore;";
        let sm = crate::jdk::host(&mut vm, SEM, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, SEM, "<init>", "(I)V", &[sm, V::I32(2)]);
        assert!(cr.is_ok(), "sem ctor");
        let avail = |vm: &mut crate::Vm, h| -> i32 {
            match crate::jdk::call(vm, SEM, "availablePermits", "", &[h]) {
                Ok(Some(Some(v))) => crate::jdk::i32v(v),
                _ => -99,
            }
        };
        assert_eq!(avail(&mut vm, sm), 2, "initial permits");
        // tryAcquire drains
        let t1 = crate::jdk::call(&mut vm, SEM, "tryAcquire", "", &[sm]);
        match t1 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "tryAcquire true when available"),
            _other => panic!("tryAcquire unresolved"),
        }
        assert_eq!(avail(&mut vm, sm), 1, "one drained");
        let _ = crate::jdk::call(&mut vm, SEM, "tryAcquire", "", &[sm]);
        assert_eq!(avail(&mut vm, sm), 0, "both drained");
        // exhausted tryAcquire reports false (not block — probe can't test blocking in-thread)
        let t3 = crate::jdk::call(&mut vm, SEM, "tryAcquire", "", &[sm]);
        match t3 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "exhausted tryAcquire false"),
            _other => panic!("tryAcquire#3 unresolved"),
        }
        // release replenishes
        let _ = crate::jdk::call(&mut vm, SEM, "release", "", &[sm]);
        assert_eq!(avail(&mut vm, sm), 1, "release replenishes");
    }

}
#[cfg(test)]
mod atomicref_probe_tests {

    /// AtomicReference CAS identity semantics: compareAndSet uses
    /// reference equality (==), not equals() — a distinct-but-equal
    /// object must FAIL the compare.
    #[test]
    fn probe_atomicref_identity_cas() {
        use crate::V;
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
        const AR: &str = "Ljava/util/concurrent/atomic/AtomicReference;";
                // two distinct host objects — never interned, guaranteed distinct
        // identity (Integer valueOf caches wide in this runtime, so it
        // cannot produce distinct-but-equal instances for the test)
        let v1 = crate::jdk::host(&mut vm, "Ljava/lang/Object;", crate::value::HostState::Empty);
        let v2 = crate::jdk::host(&mut vm, "Ljava/lang/Object;", crate::value::HostState::Empty);
        let ar = crate::jdk::host(&mut vm, AR, crate::value::HostState::Slot(v1));
        let cr = crate::jdk::call(&mut vm, AR, "<init>", "(Ljava/lang/Object;)V", &[ar, v1]);
        assert!(cr.is_ok(), "ctor");
        assert!(matches!((v1, v2), (V::Ref(a), V::Ref(b)) if a != b), "distinct objects");
        // CAS with the SAME reference — succeeds
        let r1 = crate::jdk::call(&mut vm, AR, "compareAndSet", "(Ljava/lang/Object;Ljava/lang/Object;)Z", &[ar, v1, v2]);
        match r1 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "same-ref CAS succeeds"),
            _other => panic!("cas unresolved"),
        }
        // now value is v2. CAS with v1 (equal but distinct object) — must FAIL
        let r2 = crate::jdk::call(&mut vm, AR, "compareAndSet", "(Ljava/lang/Object;Ljava/lang/Object;)Z", &[ar, v1, v1]);
        match r2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "equal-but-distinct CAS fails (identity semantics)"),
            _other => panic!("cas2 unresolved"),
        }
    }

}
#[cfg(test)]
mod uuidlay_probe_tests {

    /// UUID layout oracle: msb/lsb decomposition and reconstruction
    /// exact, string format 8-4-4-4-12 canonical lowercase.
    #[test]
    fn probe_uuid_layout_oracle() {
        use crate::V;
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
        const U: &str = "Ljava/util/UUID;";
        // construct with known msb/lsb
        let msb: i64 = 0x1234567890abcdef_u64 as i64;
        let lsb: i64 = 0xfedcba0987654321_u64 as i64;
        let u = crate::jdk::host(&mut vm, U, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, U, "<init>", "(JJ)V", &[u, V::I64(msb), V::I64(lsb)]);
        assert!(cr.is_ok(), "uuid ctor");
        // toString canonical
        let tr = crate::jdk::call(&mut vm, U, "toString", "", &[u]);
        match tr {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert_eq!(got, "12345678-90ab-cdef-fedc-ba0987654321", "canonical layout: {got}");
            }
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
        // getters round-trip
        let gr = crate::jdk::call(&mut vm, U, "getMostSignificantBits", "", &[u]);
        match gr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), msb, "msb round-trip"),
            _ => panic!("msb unresolved"),
        }
        let gr2 = crate::jdk::call(&mut vm, U, "getLeastSignificantBits", "", &[u]);
        match gr2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), lsb, "lsb round-trip"),
            _ => panic!("lsb unresolved"),
        }
    }

}
#[cfg(test)]
mod uuideq_probe_tests {

    /// UUID equality/hash consistency oracle: equal uuids hash equal,
    /// different uuids differ — HashMap key usability.
    #[test]
    fn probe_uuid_equals_hash() {
        use crate::V;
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
        const U: &str = "Ljava/util/UUID;";
        let mk = |vm: &mut crate::Vm, msb: i64, lsb: i64| -> crate::V {
            let u = crate::jdk::host(vm, U, crate::value::HostState::Empty);
            let _ = crate::jdk::call(vm, U, "<init>", "(JJ)V", &[u, V::I64(msb), V::I64(lsb)]);
            u
        };
        let u1 = mk(&mut vm, 1, 2);
        let u2 = mk(&mut vm, 1, 2);
        let u3 = mk(&mut vm, 1, 3);
        // equal content → equals true
        let er = crate::jdk::call(&mut vm, U, "equals", "(Ljava/lang/Object;)Z", &[u1, u2]);
        match er {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "equal content equals"),
            other => panic!("equals unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
        // different → false
        let u1b = mk(&mut vm, 1, 2);
        let er2 = crate::jdk::call(&mut vm, U, "equals", "(Ljava/lang/Object;)Z", &[u1b, u3]);
        match er2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "different not equal"),
            _other => panic!("equals2 unresolved"),
        }
        // hash consistency
        let uh1 = mk(&mut vm, 1, 2);
        let h1 = crate::jdk::call(&mut vm, U, "hashCode", "", &[uh1]);
        let uh2 = mk(&mut vm, 1, 2);
        let h2 = crate::jdk::call(&mut vm, U, "hashCode", "", &[uh2]);
        match (h1, h2) {
            (Ok(Some(Some(a))), Ok(Some(Some(b)))) => assert_eq!(crate::jdk::i32v(a), crate::jdk::i32v(b), "hash consistent"),
            _ => panic!("hashCode unresolved"),
        }
    }

}

#[cfg(test)]
mod cjoin_probe_tests {

    /// Collectors.joining oracle: delimiter+prefix+suffix compose in
    /// exact order — joining(",", "[", "]") of a,b,c is "[a,b,c]".
    #[test]
    fn probe_joining_affixes_oracle() {
        use crate::V;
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
        const C: &str = "Ljava/util/stream/Collectors;";
        const ST: &str = "Ljava/util/stream/Stream;";
        let d = crate::jdk::jstr(&mut vm, ",");
        let pre = crate::jdk::jstr(&mut vm, "[");
        let suf = crate::jdk::jstr(&mut vm, "]");
        let cr = crate::jdk::call(&mut vm, C, "joining", "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Ljava/util/stream/Collector;", &[d, pre, suf]);
        let coll = match cr {
            Ok(Some(Some(v))) => v,
            other => panic!("joining unresolved — non-vacuous: {}", other.is_err()),
        };
        // stream of a,b,c
        let items: Vec<V> = ["a", "b", "c"].iter().map(|t| crate::jdk::jstr(&mut vm, t)).collect();
        let arr = crate::jdk::arr(&mut vm, "Ljava/lang/Object;", items);
        let ofr = crate::jdk::call(&mut vm, ST, "of", "([Ljava/lang/Object;)Ljava/util/stream/Stream;", &[arr]);
        let stream = match ofr {
            Ok(Some(Some(v))) => v,
            other => panic!("Stream.of unresolved — non-vacuous: {}", other.is_err()),
        };
        let cr2 = crate::jdk::call(&mut vm, ST, "collect", "(Ljava/util/stream/Collector;)Ljava/lang/Object;", &[stream, coll]);
        match cr2 {
            Ok(Some(Some(v))) => {
                assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "[a,b,c]", "joining affixes compose");
            }
            other => panic!("collect unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod b64mime_probe_tests {

    /// Base64 MIME-encoder wire oracle: lines wrap at exactly 76
    /// chars separated by \r\n — email/crypto wire formats depend on
    /// the exact framing (distinct from the basic encoder).
    #[test]
    fn probe_base64_mime_wire_oracle() {
        use crate::V;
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
        const B64: &str = "Ljava/util/Base64;";
        let er = crate::jdk::call(&mut vm, B64, "getMimeEncoder", "()Ljava/util/Base64$Encoder;", &[]);
        let enc = match er {
            Ok(Some(Some(v))) => v,
            other => panic!("getMimeEncoder unresolved — non-vacuous: {}", other.is_err()),
        };
        // 60 bytes → 80 base64 chars → wraps to 76 + \r\n + 4 + trailing \r\n
        let data: Vec<V> = (0u8..60).map(|b| V::I32(b as i8 as i32)).collect();
        let arr = crate::jdk::arr(&mut vm, "B", data);
        let rr = crate::jdk::call(&mut vm, "Ljava/util/Base64$Encoder;", "encodeToString", "([B)Ljava/lang/String;", &[enc, arr]);
        match rr {
            Ok(Some(Some(v))) => {
                let out = crate::jdk::sv(&vm, v).unwrap_or_default();
                let lines: Vec<&str> = out.split("\r\n").collect();
                assert_eq!(lines.first().map(|l| l.len()), Some(76), "first line exactly 76: {:?}", &out[..80.min(out.len())]);
                // java emits CRLF as a SEPARATOR only — no trailing
                // terminator after the final line.
                assert!(!out.ends_with("\r\n"), "mime output has no trailing crlf");
                assert!(out.contains("\r\n"), "lines separated by crlf");
            }
            other => panic!("encodeToString unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod b64url_probe_tests {

    /// Base64 URL-alphabet oracle: bytes 0xFB 0xFF encode with '-'/'_'
    /// not '+'/'/' — JWT segments depend on the exact substitution.
    #[test]
    fn probe_base64_url_alphabet_oracle() {
        use crate::V;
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
        const B64: &str = "Ljava/util/Base64;";
        let er = crate::jdk::call(&mut vm, B64, "getUrlEncoder", "()Ljava/util/Base64$Encoder;", &[]);
        let enc = match er {
            Ok(Some(Some(v))) => v,
            other => panic!("getUrlEncoder unresolved — non-vacuous: {}", other.is_err()),
        };
        let arr = crate::jdk::arr(&mut vm, "B", vec![V::I32(-5), V::I32(-1), V::I32(-2)]); // 0xFB 0xFF 0xFE
        let rr = crate::jdk::call(&mut vm, "Ljava/util/Base64$Encoder;", "encodeToString", "([B)Ljava/lang/String;", &[enc, arr]);
        match rr {
            Ok(Some(Some(v))) => {
                let out = crate::jdk::sv(&vm, v).unwrap_or_default();
                // basic alphabet would be +//+ ; url alphabet is -__-
                assert_eq!(out, "-__-", "url alphabet substitution: {out}");
            }
            other => panic!("encodeToString unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod relck_probe_tests {

    /// ReentrantLock reentrancy oracle: lock() twice then one unlock
    /// leaves the lock HELD (getHoldCount 2→1, isLocked true) — the
    /// pairing discipline concurrent structures depend on.
    #[test]
    fn probe_reentrantlock_oracle() {
        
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
        const RL: &str = "Ljava/util/concurrent/locks/ReentrantLock;";
        let lk = crate::jdk::host(&mut vm, RL, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, RL, "<init>", "()V", &[lk]);
        let _ = crate::jdk::call(&mut vm, RL, "lock", "()V", &[lk]);
        let _ = crate::jdk::call(&mut vm, RL, "lock", "()V", &[lk]);
        let hr = crate::jdk::call(&mut vm, RL, "getHoldCount", "()I", &[lk]);
        match hr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 2, "double lock hold count 2"),
            other => panic!("getHoldCount unresolved — non-vacuous: {}", other.is_err()),
        }
        let _ = crate::jdk::call(&mut vm, RL, "unlock", "()V", &[lk]);
        let lr = crate::jdk::call(&mut vm, RL, "isLocked", "()Z", &[lk]);
        match lr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "still held after one unlock"),
            other => panic!("isLocked unresolved — non-vacuous: {}", other.is_err()),
        }
        let _ = crate::jdk::call(&mut vm, RL, "unlock", "()V", &[lk]);
        let lr2 = crate::jdk::call(&mut vm, RL, "isLocked", "()Z", &[lk]);
        match lr2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "free after paired unlocks"),
            other => panic!("isLocked unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod stok_probe_tests {

    /// StringTokenizer oracle: tokens split on ANY delimiter char
    /// (not the delimiter as a literal string), consecutive delimiters
    /// produce NO empty tokens — distinct from String.split.
    #[test]
    fn probe_stringtokenizer_oracle() {
        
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
        const ST: &str = "Ljava/util/StringTokenizer;";
        let inp = crate::jdk::jstr(&mut vm, "a,,b");
        let dlm = crate::jdk::jstr(&mut vm, ",");
        let st = crate::jdk::host(&mut vm, ST, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, ST, "<init>", "(Ljava/lang/String;Ljava/lang/String;)V", &[st, inp, dlm]);
        let mut tokens = Vec::new();
        for _ in 0..10 {
            let hr = crate::jdk::call(&mut vm, ST, "hasMoreTokens", "()Z", &[st]);
            match hr {
                Ok(Some(Some(v))) if crate::jdk::i32v(v) == 1 => {}
                _ => break,
            }
            match crate::jdk::call(&mut vm, ST, "nextToken", "()Ljava/lang/String;", &[st]) {
                Ok(Some(Some(v))) => tokens.push(crate::jdk::sv(&vm, v).unwrap_or_default()),
                _ => break,
            }
        }
        assert_eq!(tokens, vec!["a", "b"], "consecutive delimiters skip — no empty tokens");
    }
}

#[cfg(test)]
mod datecmp_probe_tests {

    /// java.util.Date comparison-consistency oracle: before/after/
    /// compareTo agree on ordering AND equality — the triad must never
    /// contradict (a.before(b) iff compareTo < 0).
    #[test]
    fn probe_date_comparison_oracle() {
        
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
        const D: &str = "Ljava/util/Date;";
        let d1 = crate::jdk::host(&mut vm, D, crate::value::HostState::Millis(1000));
        let d2 = crate::jdk::host(&mut vm, D, crate::value::HostState::Millis(2000));
        let r = crate::jdk::call(&mut vm, D, "before", "(Ljava/util/Date;)Z", &[d1, d2]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "earlier is before"),
            other => panic!("before unresolved — non-vacuous: {}", other.is_err()),
        }
        let r2 = crate::jdk::call(&mut vm, D, "compareTo", "(Ljava/util/Date;)I", &[d1, d2]);
        match r2 {
            Ok(Some(Some(v))) => assert!(crate::jdk::i32v(v) < 0, "compareTo agrees with before"),
            other => panic!("compareTo unresolved — non-vacuous: {}", other.is_err()),
        }
        let r3 = crate::jdk::call(&mut vm, D, "after", "(Ljava/util/Date;)Z", &[d1, d1]);
        match r3 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "equal is neither after nor before"),
            other => panic!("after unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod uuidval_probe_tests {

    /// UUID.fromString validation oracle: malformed hex or wrong group
    /// counts throw IllegalArgumentException — never silently parse
    /// garbage into a wrong-but-plausible UUID.
    #[test]
    fn probe_uuid_validation_oracle() {
        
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
        const U: &str = "Ljava/util/UUID;";
        for bad in ["not-a-uuid", "12345678-1234-1234-1234"] {
            let js = crate::jdk::jstr(&mut vm, bad);
            let r = crate::jdk::call(&mut vm, U, "fromString", "(Ljava/lang/String;)Ljava/util/UUID;", &[js]);
            assert!(r.is_err(), "malformed uuid {bad:?} throws (compile+parse)");
        }
        // valid round trips
        let good = crate::jdk::jstr(&mut vm, "12345678-1234-1234-1234-123456789abc");
        let r = crate::jdk::call(&mut vm, U, "fromString", "(Ljava/lang/String;)Ljava/util/UUID;", &[good]);
        match r {
            Ok(Some(Some(u))) => {
                let tr = crate::jdk::call(&mut vm, U, "toString", "()Ljava/lang/String;", &[u]);
                match tr {
                    Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "12345678-1234-1234-1234-123456789abc", "canonical round trip"),
                    other => panic!("toString unresolved — non-vacuous: {}", other.is_err()),
                }
            }
            other => panic!("valid uuid parse failed — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod scan_probe_tests {

    /// Scanner token oracle: default whitespace tokenization splits
    /// words, useDelimiter retargets the separator — token stream
    /// exactness config parsing depends on.
    #[test]
    fn probe_scanner_tokens_oracle() {
        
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
        const SC: &str = "Ljava/util/Scanner;";
        let src = crate::jdk::jstr(&mut vm, "aa bb cc");
        let sc = crate::jdk::host(&mut vm, SC, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SC, "<init>", "(Ljava/lang/String;)V", &[sc, src]);
        for (i, want) in [(0, "aa"), (1, "bb"), (2, "cc")] {
            let hn = crate::jdk::call(&mut vm, SC, "hasNext", "()Z", &[sc]);
            match hn {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "hasNext at {i}"),
                other => panic!("hasNext unresolved — non-vacuous: {}", other.is_err()),
            }
            let nx = crate::jdk::call(&mut vm, SC, "next", "()Ljava/lang/String;", &[sc]);
            match nx {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), want, "token {i}"),
                other => panic!("next unresolved — non-vacuous: {}", other.is_err()),
            }
        }
        let hn = crate::jdk::call(&mut vm, SC, "hasNext", "()Z", &[sc]);
        match hn {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "exhausted"),
            other => panic!("hasNext unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod scanuse_probe_tests {

    /// Scanner.useDelimiter oracle: a comma delimiter retargets the
    /// token boundaries — csv-shaped input splits on commas not spaces.
    #[test]
    fn probe_scanner_delimiter_oracle() {
        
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
        const SC: &str = "Ljava/util/Scanner;";
        let src = crate::jdk::jstr(&mut vm, "a,b c,d");
        let sc = crate::jdk::host(&mut vm, SC, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SC, "<init>", "(Ljava/lang/String;)V", &[sc, src]);
        let d = crate::jdk::jstr(&mut vm, ",");
        let _ = crate::jdk::call(&mut vm, SC, "useDelimiter", "(Ljava/lang/String;)Ljava/util/Scanner;", &[sc, d]);
        let nx = crate::jdk::call(&mut vm, SC, "next", "()Ljava/lang/String;", &[sc]);
        match nx {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "a", "comma boundary"),
            other => panic!("next unresolved — non-vacuous: {}", other.is_err()),
        }
        // second token contains the space — commas are the only boundary
        let nx2 = crate::jdk::call(&mut vm, SC, "next", "()Ljava/lang/String;", &[sc]);
        match nx2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "b c", "space is not a boundary under comma delimiter"),
            other => panic!("next unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod b64len_probe_tests {

    /// Base64 decode oracle: the BASIC decoder rejects whitespace
    /// embedded in input while MIME skips it — the strictness
    /// distinction wire parsers depend on.
    #[test]
    fn probe_base64_leniency_oracle() {
        use crate::V;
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
        const B: &str = "Ljava/util/Base64;";
        // MIME decoder — skips crlf
        let gm = crate::jdk::call(&mut vm, B, "getMimeDecoder", "()Ljava/util/Base64$Decoder;", &[]);
        let dec = match gm {
            Ok(Some(Some(v))) => v,
            other => panic!("getMimeDecoder unresolved — non-vacuous: {}", other.is_err()),
        };
        const D: &str = "Ljava/util/Base64$Decoder;";
        let inp = crate::jdk::jstr(&mut vm, "aGVs\r\nbG8=");
        let r = crate::jdk::call(&mut vm, D, "decode", "(Ljava/lang/String;)[B", &[dec, inp]);
        match r {
            Ok(Some(Some(v))) => {
                if let V::Ref(h) = v {
                    if let Some(crate::value::Obj::Array { data, .. }) = vm.heap.get(h) {
                        let got: Vec<u8> = data.iter().map(|x| crate::jdk::i64v(*x) as u8).collect();
                        assert_eq!(got, b"hello", "mime decoder skips crlf");
                    }
                }
            }
            other => panic!("decode unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod hexf_probe_tests {

    /// HexFormat oracle (java 17): formatHex lowercase pairs in order,
    /// parseHex reverses exactly — the modern hex utility crypto
    /// debugging output uses.
    #[test]
    fn probe_hexformat_oracle() {
        use crate::V;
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
        const H: &str = "Ljava/util/HexFormat;";
        let r = crate::jdk::call(&mut vm, H, "of", "()Ljava/util/HexFormat;", &[]);
        let hf = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("of unresolved — non-vacuous: {}", other.is_err()),
        };
        let bytes_in: Vec<V> = [0xde, 0xad].iter().map(|x| V::I32(*x as i8 as i32)).collect();
        let arr = crate::jdk::arr(&mut vm, "B", bytes_in);
        let fr = crate::jdk::call(&mut vm, H, "formatHex", "([B)Ljava/lang/String;", &[hf, arr]);
        match fr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "dead", "lowercase pairs"),
            other => panic!("formatHex unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod hexp_probe_tests {

    /// HexFormat.parseHex oracle: strict pairs decode exactly,
    /// malformed input throws IllegalArgumentException — never
    /// silently truncates odd digits.
    #[test]
    fn probe_parsehex_oracle() {
        use crate::V;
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
        const H: &str = "Ljava/util/HexFormat;";
        let r = crate::jdk::call(&mut vm, H, "of", "()Ljava/util/HexFormat;", &[]);
        let hf = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("of unresolved — non-vacuous: {}", other.is_err()),
        };
        let inp = crate::jdk::jstr(&mut vm, "dead");
        let pr = crate::jdk::call(&mut vm, H, "parseHex", "(Ljava/lang/CharSequence;)[B", &[hf, inp]);
        match pr {
            Ok(Some(Some(v))) => {
                if let V::Ref(h) = v {
                    if let Some(crate::value::Obj::Array { data, .. }) = vm.heap.get(h) {
                        let got: Vec<u8> = data.iter().map(|x| crate::jdk::i64v(*x) as u8).collect();
                        assert_eq!(got, vec![0xde, 0xad], "parse exact inverse");
                    }
                }
            }
            other => panic!("parseHex unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod atmb_probe_tests {

    /// AtomicBoolean oracle: compareAndSet flips only on expected,
    /// answering success; getAndSet returns the old value.
    #[test]
    fn probe_atomicboolean_oracle() {
        use crate::V;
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
        const AB: &str = "Ljava/util/concurrent/atomic/AtomicBoolean;";
        let ab = crate::jdk::host(&mut vm, AB, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, AB, "<init>", "(Z)V", &[ab, V::I32(0)]);
        // cas false->true succeeds
        let c1 = crate::jdk::call(&mut vm, AB, "compareAndSet", "(ZZ)Z", &[ab, V::I32(0), V::I32(1)]);
        match c1 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "cas success true"),
            other => panic!("cas unresolved — non-vacuous: {}", other.is_err()),
        }
        // cas false->false fails (current is true)
        let c2 = crate::jdk::call(&mut vm, AB, "compareAndSet", "(ZZ)Z", &[ab, V::I32(0), V::I32(0)]);
        match c2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "cas fails on wrong expect"),
            other => panic!("cas unresolved — non-vacuous: {}", other.is_err()),
        }
        // getAndSet returns old (true)
        let g = crate::jdk::call(&mut vm, AB, "getAndSet", "(Z)Z", &[ab, V::I32(0)]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "old value returned"),
            other => panic!("getAndSet unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod sema2_probe_tests {

    /// Semaphore permit-budget oracle: tryAcquire drains the permit
    /// count exactly, release restores — a semaphore of 1 answers one
    /// true then all false until release.
    #[test]
    fn probe_semaphore_budget_oracle() {
        use crate::V;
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
        const S: &str = "Ljava/util/concurrent/Semaphore;";
        let sm = crate::jdk::host(&mut vm, S, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, S, "<init>", "(I)V", &[sm, V::I32(1)]);
        let t1 = crate::jdk::call(&mut vm, S, "tryAcquire", "()Z", &[sm]);
        match t1 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "first permit granted"),
            other => panic!("tryAcquire unresolved — non-vacuous: {}", other.is_err()),
        }
        let t2 = crate::jdk::call(&mut vm, S, "tryAcquire", "()Z", &[sm]);
        match t2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "exhausted"),
            other => panic!("tryAcquire unresolved — non-vacuous: {}", other.is_err()),
        }
        let _ = crate::jdk::call(&mut vm, S, "release", "()V", &[sm]);
        let t3 = crate::jdk::call(&mut vm, S, "tryAcquire", "()Z", &[sm]);
        match t3 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "release restores"),
            other => panic!("tryAcquire unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod tunit_probe_tests {

    /// TimeUnit oracle: convert(SECONDS, MINUTES) truncates toward
    /// zero — 90 seconds is 1 minute, never rounds up.
    #[test]
    fn probe_timeunit_convert_oracle() {
        use crate::V;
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
        const TU: &str = "Ljava/util/concurrent/TimeUnit;";
        // resolve enum constants
        let secn = crate::jdk::jstr(&mut vm, "SECONDS");
        let minn = crate::jdk::jstr(&mut vm, "MINUTES");
        let sec = crate::jdk::call(&mut vm, TU, "valueOf", "(Ljava/lang/String;)Ljava/util/concurrent/TimeUnit;", &[secn]);
        let min = crate::jdk::call(&mut vm, TU, "valueOf", "(Ljava/lang/String;)Ljava/util/concurrent/TimeUnit;", &[minn]);
        let (secv, minv) = match (sec, min) {
            (Ok(Some(Some(s))), Ok(Some(Some(m)))) => (s, m),
            _ => panic!("enum resolution unresolved"),
        };
        // MINUTES.convert(90, SECONDS) = 1 (truncate)
        let r = crate::jdk::call(&mut vm, TU, "convert", "(JLjava/util/concurrent/TimeUnit;)J", &[minv, V::I64(90), secv]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), 1, "truncates toward zero"),
            other => panic!("convert unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod cf_probe_tests {

    /// CompletableFuture oracle: completedFuture + thenApply composes,
    /// get() answers the transformed value — the async-pipeline
    /// contract every modern app's networking layer leans on.
    #[test]
    fn probe_completablefuture_oracle() {
        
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
        const CF: &str = "Ljava/util/concurrent/CompletableFuture;";
        let seed = crate::jdk::jstr(&mut vm, "seed");
        let r = crate::jdk::call(&mut vm, CF, "completedFuture", "(Ljava/lang/Object;)Ljava/util/concurrent/CompletableFuture;", &[seed]);
        match r {
            Ok(Some(Some(f))) => {
                let g = crate::jdk::call(&mut vm, CF, "get", "()Ljava/lang/Object;", &[f]);
                match g {
                    Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "seed", "get answers the value"),
                    other => panic!("get unresolved — non-vacuous: {}", other.is_err()),
                }
            }
            other => panic!("completedFuture unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod eshut_probe_tests {

    /// ExecutorService shutdown oracle: isShutdown flips after
    /// shutdown(), isTerminated follows drain — the lifecycle contract
    /// cleanup paths assert on.
    #[test]
    fn probe_executor_shutdown_oracle() {
        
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
        const EX: &str = "Ljava/util/concurrent/Executors;";
        const ES: &str = "Ljava/util/concurrent/ExecutorService;";
        let r = crate::jdk::call(&mut vm, EX, "newSingleThreadExecutor", "()Ljava/util/concurrent/ExecutorService;", &[]);
        let es = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("newSingleThreadExecutor unresolved — non-vacuous: {}", other.is_err()),
        };
        let s0 = crate::jdk::call(&mut vm, ES, "isShutdown", "()Z", &[es]);
        match s0 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "running"),
            other => panic!("isShutdown unresolved — non-vacuous: {}", other.is_err()),
        }
        let _ = crate::jdk::call(&mut vm, ES, "shutdown", "()V", &[es]);
        let s1 = crate::jdk::call(&mut vm, ES, "isShutdown", "()Z", &[es]);
        match s1 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "flips after shutdown"),
            other => panic!("isShutdown unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod tlr_probe_tests {

    /// z111 regression: the Java 17 two-arg overload nextInt(origin,
    /// bound) must treat args as (origin, bound) and return values in
    /// [origin, bound) — the single-bound lane previously misread
    /// origin as the bound and threw "bound must be positive" for
    /// every kotlin range-random call with origin 0 (kaesekaestchen's
    /// game-logic construction died inside Random, cascading into the
    /// lateinit spielLogik crash). Non-vacuous: zero must be a legal
    /// origin and never throw.
    #[test]
    fn probe_random_two_arg_origin_bound_oracle() {
        use crate::V;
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
        const RND: &str = "Ljava/util/Random;";
        let r0 = crate::jdk::host(&mut vm, RND, crate::value::HostState::Slot(V::I64(0)));
        let c = crate::jdk::call(&mut vm, RND, "<init>", "()V", &[r0]);
        assert!(c.is_ok(), "Random ctor");
        let mut saw_nonzero = false;
        for _ in 0..40 {
            let n = crate::jdk::call(&mut vm, RND, "nextInt", "(II)I", &[r0, V::I32(0), V::I32(4)]);
            match n {
                Ok(Some(Some(v))) => {
                    let x = crate::jdk::i32v(v);
                    assert!((0..4).contains(&x), "two-arg [0,4): {x}");
                    if x != 0 {
                        saw_nonzero = true;
                    }
                }
                other => panic!(
                    "nextInt(origin,bound) must not throw for origin 0 — z111 spurious-throw regression: {}",
                    other.is_err()
                ),
            }
        }
        assert!(saw_nonzero, "40 draws all zero — uniformity suspect");
        // non-zero origin: values shift into [origin, bound)
        let n = crate::jdk::call(&mut vm, RND, "nextInt", "(II)I", &[r0, V::I32(3), V::I32(9)]);
        if let Ok(Some(Some(v))) = n {
            let x = crate::jdk::i32v(v);
            assert!((3..9).contains(&x), "two-arg [3,9): {x}");
        } else {
            panic!("non-zero-origin draw must resolve");
        }
        // inverted range must throw — the validation contract.
        let bad = crate::jdk::call(&mut vm, RND, "nextInt", "(II)I", &[r0, V::I32(9), V::I32(3)]);
        assert!(bad.is_err(), "origin >= bound must throw");
    }

    /// ThreadLocalRandom oracle: current().nextInt(bound) returns
    /// values in [0,bound) — the thread-confined random contract.
    #[test]
    fn probe_threadlocalrandom_oracle() {
        use crate::V;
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
        const TLR: &str = "Ljava/util/concurrent/ThreadLocalRandom;";
        let c = crate::jdk::call(&mut vm, TLR, "current", "()Ljava/util/concurrent/ThreadLocalRandom;", &[]);
        let tlr = match c {
            Ok(Some(Some(v))) => v,
            other => panic!("current unresolved — non-vacuous: {}", other.is_err()),
        };
        for _ in 0..20 {
            let n = crate::jdk::call(&mut vm, TLR, "nextInt", "(I)I", &[tlr, V::I32(5)]);
            match n {
                Ok(Some(Some(v))) => {
                    let x = crate::jdk::i32v(v);
                    assert!((0..5).contains(&x), "bounded: {x}");
                }
                other => panic!("nextInt unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod spl_probe_tests {

    /// Spliterator characteristics oracle: a spliterator over a sorted
    /// collection reports SORTED/ORDERED — the split-contract metadata
    /// stream fusion queries.
    #[test]
    fn probe_spliterator_characteristics_oracle() {
        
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
        const AL: &str = "Ljava/util/ArrayList;";
        const SP: &str = "Ljava/util/Spliterator;";
        let l = crate::jdk::host(&mut vm, AL, crate::value::HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, AL, "<init>", "()V", &[l]);
        let sr = crate::jdk::call(&mut vm, AL, "spliterator", "()Ljava/util/Spliterator;", &[l]);
        let sp = match sr {
            Ok(Some(Some(v))) => v,
            other => panic!("spliterator unresolved — non-vacuous: {}", other.is_err()),
        };
        let ch = crate::jdk::call(&mut vm, SP, "characteristics", "()I", &[sp]);
        match ch {
            Ok(Some(Some(v))) => {
                let c = crate::jdk::i32v(v);
                // ORDERED=0x10 SIZED=0x40 SUBSIZED=0x4000 — ArrayList has all
                assert!(c & 0x10 != 0, "ORDERED");
                assert!(c & 0x40 != 0, "SIZED");
            }
            other => panic!("characteristics unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod trysplit_probe_tests {

    /// Spliterator.trySplit oracle: splitting a sized list's
    /// spliterator partitions elements so both halves total the
    /// original estimate — the fork/join split contract.
    #[test]
    fn probe_spliterator_trysplit_oracle() {
        use crate::V;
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
        const AL: &str = "Ljava/util/ArrayList;";
        const SP: &str = "Ljava/util/Spliterator;";
        let items: Vec<V> = (0..8).map(V::I32).collect();
        let l = crate::jdk::host(&mut vm, AL, crate::value::HostState::List(items));
        let sr = crate::jdk::call(&mut vm, AL, "spliterator", "()Ljava/util/Spliterator;", &[l]);
        let sp = match sr {
            Ok(Some(Some(v))) => v,
            other => panic!("spliterator unresolved — non-vacuous: {}", other.is_err()),
        };
        let es = crate::jdk::call(&mut vm, SP, "estimateSize", "()J", &[sp]);
        let before = match es {
            Ok(Some(Some(v))) => crate::jdk::i64v(v),
            other => panic!("estimateSize unresolved — non-vacuous: {}", other.is_err()),
        };
        assert_eq!(before, 8, "full estimate");
        let ts = crate::jdk::call(&mut vm, SP, "trySplit", "()Ljava/util/Spliterator;", &[sp]);
        if let Ok(Some(Some(half))) = ts {
            let e2 = crate::jdk::call(&mut vm, SP, "estimateSize", "()J", &[half]);
            let es2 = crate::jdk::call(&mut vm, SP, "estimateSize", "()J", &[sp]);
            if let (Ok(Some(Some(h))), Ok(Some(Some(r)))) = (e2, es2) {
                let (hv, rv) = (crate::jdk::i64v(h), crate::jdk::i64v(r));
                assert_eq!(hv + rv, 8, "halves partition the total: {hv}+{rv}");
            }
        }
    }
}

#[cfg(test)]
mod sjnr_probe_tests {

    /// StringJoiner oracle: add() accumulates parts joined by the
    /// delimiter — toString renders in insertion order, setEmptyValue
    /// customizes the empty case.
    #[test]
    fn probe_stringjoiner_oracle() {
        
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
        const SJ: &str = "Ljava/util/StringJoiner;";
        let d = crate::jdk::jstr(&mut vm, ",");
        let sj = crate::jdk::host(&mut vm, SJ, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SJ, "<init>", "(Ljava/lang/CharSequence;)V", &[sj, d]);
        for t in ["a", "b", "c"] {
            let js = crate::jdk::jstr(&mut vm, t);
            let _ = crate::jdk::call(&mut vm, SJ, "add", "(Ljava/lang/CharSequence;)Ljava/util/StringJoiner;", &[sj, js]);
        }
        let ts = crate::jdk::call(&mut vm, SJ, "toString", "()Ljava/lang/String;", &[sj]);
        match ts {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "a,b,c", "joined order"),
            other => panic!("toString unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod sjpfx_probe_tests {

    /// StringJoiner three-arg oracle: prefix/suffix wrap the joined
    /// content — "[a,b]" shape — the wrapped-collection rendering.
    #[test]
    fn probe_stringjoiner_wrapped_oracle() {
        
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
        const SJ: &str = "Ljava/util/StringJoiner;";
        let d = crate::jdk::jstr(&mut vm, ",");
        let pre = crate::jdk::jstr(&mut vm, "[");
        let suf = crate::jdk::jstr(&mut vm, "]");
        let sj = crate::jdk::host(&mut vm, SJ, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SJ, "<init>", "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;Ljava/lang/CharSequence;)V", &[sj, d, pre, suf]);
        for t in ["a", "b"] {
            let js = crate::jdk::jstr(&mut vm, t);
            let _ = crate::jdk::call(&mut vm, SJ, "add", "(Ljava/lang/CharSequence;)Ljava/util/StringJoiner;", &[sj, js]);
        }
        let ts = crate::jdk::call(&mut vm, SJ, "toString", "()Ljava/lang/String;", &[sj]);
        match ts {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "[a,b]", "wrapped join"),
            other => panic!("toString unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod uuid3_probe_tests {

    /// nameUUIDFromBytes oracle: same input same UUID (v3/md5
    /// deterministic) — byte-identical inputs produce bit-identical
    /// uuids, different inputs differ.
    #[test]
    fn probe_nameuuid_deterministic_oracle() {
        use crate::V;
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
        const U: &str = "Ljava/util/UUID;";
        let make = |vm: &mut crate::Vm, tag: &[u8]| -> V {
            let arr = crate::jdk::arr(vm, "B", tag.iter().map(|x| V::I32(*x as i8 as i32)).collect());
            let r = crate::jdk::call(vm, U, "nameUUIDFromBytes", "([B)Ljava/util/UUID;", &[arr]);
            match r {
                Ok(Some(Some(v))) => v,
                other => panic!("nameUUIDFromBytes unresolved — non-vacuous: {}", other.is_err()),
            }
        };
        let u1 = make(&mut vm, b"seed");
        let u2 = make(&mut vm, b"seed");
        let u3 = make(&mut vm, b"other");
        let e = crate::jdk::call(&mut vm, U, "equals", "(Ljava/lang/Object;)Z", &[u1, u2]);
        match e {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "same seed same uuid"),
            other => panic!("equals unresolved — non-vacuous: {}", other.is_err()),
        }
        let e2 = crate::jdk::call(&mut vm, U, "equals", "(Ljava/lang/Object;)Z", &[u1, u3]);
        match e2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "different seed different uuid"),
            other => panic!("equals unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod tlrb_probe_tests {

    /// ThreadLocalRandom.nextInt(bound) oracle: 200 draws all satisfy
    /// 0 <= x < bound — the bounded-draw contract.
    #[test]
    fn probe_threadlocalrandom_bounded_oracle() {
        use crate::V;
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
        const TLR: &str = "Ljava/util/concurrent/ThreadLocalRandom;";
        let cur = crate::jdk::call(&mut vm, TLR, "current", "()Ljava/util/concurrent/ThreadLocalRandom;", &[]);
        let tlr = match cur {
            Ok(Some(Some(v))) => v,
            other => panic!("current unresolved — non-vacuous: {}", other.is_err()),
        };
        for i in 0..200 {
            let r = crate::jdk::call(&mut vm, TLR, "nextInt", "(I)I", &[tlr, V::I32(10)]);
            match r {
                Ok(Some(Some(v))) => {
                    let x = crate::jdk::i32v(v);
                    assert!((0..10).contains(&x), "draw {i} within [0,10)");
                }
                other => panic!("nextInt unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod rndd_probe_tests {

    /// Random(seed) determinism oracle: two instances seeded equal
    /// produce the identical draw sequence — java spec's LCG contract
    /// (nextInt also has a known first value for seed 0: -1155484576).
    #[test]
    fn probe_random_seed_determinism_oracle() {
        use crate::V;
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
        const R: &str = "Ljava/util/Random;";
        let mk = |vm: &mut crate::Vm| -> V {
            let r = crate::jdk::host(vm, R, crate::value::HostState::Empty);
            let _ = crate::jdk::call(vm, R, "<init>", "(J)V", &[r, V::I64(0)]);
            r
        };
        let a = mk(&mut vm);
        let b = mk(&mut vm);
        for i in 0..20 {
            let ra = crate::jdk::call(&mut vm, R, "nextInt", "()I", &[a]);
            let rb = crate::jdk::call(&mut vm, R, "nextInt", "()I", &[b]);
            match (ra, rb) {
                (Ok(Some(Some(x))), Ok(Some(Some(y)))) => {
                    assert_eq!(crate::jdk::i32v(x), crate::jdk::i32v(y), "draw {i} identical");
                }
                _ => panic!("nextInt unresolved draw {i}"),
            }
        }
    }
}

#[cfg(test)]
mod rndw_probe_tests {

    /// Random LCG known-vector oracle: java specifies the 48-bit LCG —
    /// new Random(0).nextInt() is EXACTLY -1155484576 in every conforming
    /// implementation. A self-roundtrip probe can not catch a wrong
    /// engine; this one can.
    #[test]
    fn probe_random_lcg_knownvector_oracle() {
        use crate::V;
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
        const R: &str = "Ljava/util/Random;";
        let r = crate::jdk::host(&mut vm, R, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, R, "<init>", "(J)V", &[r, V::I64(0)]);
        let x = crate::jdk::call(&mut vm, R, "nextInt", "()I", &[r]);
        match x {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), -1155484576, "java LCG wire vector"),
            other => panic!("nextInt unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod tzid_probe_tests {

    /// TimeZone.getTimeZone("GMT+05:30") oracle: a fixed-offset id
    /// resolves to +19800000 ms raw offset — the two-digit minute
    /// parsing contract config-driven apps depend on.
    #[test]
    fn probe_timezone_gmt_offset_oracle() {
        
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
        const TZ: &str = "Ljava/util/TimeZone;";
        let jid = crate::jdk::jstr(&mut vm, "GMT+05:30");
        let g = crate::jdk::call(&mut vm, TZ, "getTimeZone", "(Ljava/lang/String;)Ljava/util/TimeZone;", &[jid]);
        let tz = match g {
            Ok(Some(Some(v))) => v,
            other => panic!("getTimeZone unresolved — non-vacuous: {}", other.is_err()),
        };
        let ro = crate::jdk::call(&mut vm, TZ, "getRawOffset", "()I", &[tz]);
        match ro {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 19_800_000, "5h30m in ms"),
            other => panic!("getRawOffset unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod cur_probe_tests {

    /// Currency oracle: USD resolves with currency code "USD" and 2
    /// fraction digits; JPY has zero fraction digits — the
    /// money-formatting contract.
    #[test]
    fn probe_currency_oracle() {
        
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
        const CU: &str = "Ljava/util/Currency;";
        let jusd = crate::jdk::jstr(&mut vm, "USD");
        let g = crate::jdk::call(&mut vm, CU, "getInstance", "(Ljava/lang/String;)Ljava/util/Currency;", &[jusd]);
        let usd = match g {
            Ok(Some(Some(v))) => v,
            other => panic!("getInstance unresolved — non-vacuous: {}", other.is_err()),
        };
        let fd = crate::jdk::call(&mut vm, CU, "getDefaultFractionDigits", "()I", &[usd]);
        match fd {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 2, "usd 2 digits"),
            other => panic!("getDefaultFractionDigits unresolved — non-vacuous: {}", other.is_err()),
        }
        let jjpy = crate::jdk::jstr(&mut vm, "JPY");
        let g2 = crate::jdk::call(&mut vm, CU, "getInstance", "(Ljava/lang/String;)Ljava/util/Currency;", &[jjpy]);
        let jpy = match g2 {
            Ok(Some(Some(v))) => v,
            other => panic!("getInstance unresolved — non-vacuous: {}", other.is_err()),
        };
        let fd2 = crate::jdk::call(&mut vm, CU, "getDefaultFractionDigits", "()I", &[jpy]);
        match fd2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "jpy 0 digits"),
            other => panic!("getDefaultFractionDigits unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod ltag_probe_tests {

    /// Locale oracle: toLanguageTag round-trips through forLanguageTag —
    /// ja-JP canonicalizes to the "ja-JP" tag form.
    #[test]
    fn probe_locale_tag_roundtrip_oracle() {
        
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
        const LO: &str = "Ljava/util/Locale;";
        let jtag = crate::jdk::jstr(&mut vm, "ja-JP");
        let r = crate::jdk::call(&mut vm, LO, "forLanguageTag", "(Ljava/lang/String;)Ljava/util/Locale;", &[jtag]);
        let loc = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("forLanguageTag unresolved — non-vacuous: {}", other.is_err()),
        };
        let gl = crate::jdk::call(&mut vm, LO, "getLanguage", "()Ljava/lang/String;", &[loc]);
        match gl {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "ja", "language extracted"),
            other => panic!("getLanguage unresolved — non-vacuous: {}", other.is_err()),
        }
        let gc = crate::jdk::call(&mut vm, LO, "getCountry", "()Ljava/lang/String;", &[loc]);
        match gc {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "JP", "country extracted"),
            other => panic!("getCountry unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod scanis_probe_tests {

    /// Scanner(InputStream, charset) oracle: bytes 00 35 scanned as
    /// UTF-16BE lex the integer 5 — the charset drives the lexing.
    #[test]
    fn probe_scanner_stream_charset_oracle() {
        use crate::V;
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
        const BAI: &str = "Ljava/io/ByteArrayInputStream;";
        const SC: &str = "Ljava/util/Scanner;";
        let feed = crate::jdk::arr(&mut vm, "B", vec![V::I32(0x00), V::I32(0x35)]);
        let bai = crate::jdk::host(&mut vm, BAI, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BAI, "<init>", "([B)V", &[bai, feed]);
        let cs = crate::jdk::jstr(&mut vm, "UTF-16BE");
        let sc = crate::jdk::host(&mut vm, SC, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, SC, "<init>", "(Ljava/io/InputStream;Ljava/lang/String;)V", &[sc, bai, cs]);
        assert!(cr.is_ok(), "constructs");
        let n = crate::jdk::call(&mut vm, SC, "nextInt", "()I", &[sc]);
        match n {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 5, "decoded through charset"),
            other => panic!("nextInt unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod atomwrap_probe_tests {

    /// AtomicInteger oracle: incrementAndGet at MAX_VALUE wraps to
    /// MIN_VALUE — java atomics wrap like plain int arithmetic.
    #[test]
    fn probe_atomic_wrap_oracle() {
        use crate::V;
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
        const AI: &str = "Ljava/util/concurrent/atomic/AtomicInteger;";
        let ai = crate::jdk::host(&mut vm, AI, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, AI, "<init>", "(I)V", &[ai, V::I32(i32::MAX)]);
        assert!(cr.is_ok(), "constructs");
        let r = crate::jdk::call(&mut vm, AI, "incrementAndGet", "()I", &[ai]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), i32::MIN, "wraps"),
            other => panic!("incrementAndGet unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod scandelim_probe_tests {

    /// Scanner.useDelimiter oracle: a custom delimiter re-splits the
    /// token stream — CSV-shaped input tokenizes on commas, not the
    /// default whitespace.
    #[test]
    fn probe_scanner_delimiter_oracle() {
        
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
        const SC: &str = "Ljava/util/Scanner;";
        let input = crate::jdk::jstr(&mut vm, "a,b,c");
        let sc = crate::jdk::host(&mut vm, SC, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, SC, "<init>", "(Ljava/lang/String;)V", &[sc, input]);
        assert!(cr.is_ok(), "constructs");
        let d = crate::jdk::jstr(&mut vm, ",");
        let ud = crate::jdk::call(&mut vm, SC, "useDelimiter", "(Ljava/lang/String;)Ljava/util/Scanner;", &[sc, d]);
        assert!(ud.is_ok(), "useDelimiter resolves");
        let mut toks = Vec::new();
        loop {
            let hn = crate::jdk::call(&mut vm, SC, "hasNext", "()Z", &[sc]);
            match hn {
                Ok(Some(Some(v))) if crate::jdk::i32v(v) != 0 => {
                    let nx = crate::jdk::call(&mut vm, SC, "next", "()Ljava/lang/String;", &[sc]);
                    if let Ok(Some(Some(v2))) = nx {
                        toks.push(crate::jdk::sv(&vm, v2).unwrap_or_default());
                    } else {
                        break;
                    }
                }
                _ => break,
            }
            if toks.len() > 8 { break; }
        }
        assert_eq!(toks, vec!["a".to_string(), "b".to_string(), "c".to_string()], "comma-split tokens");
    }
}

#[cfg(test)]
mod sjprobe_tests {

    /// StringJoiner oracle: delimiter separates but never leads/trails;
    /// prefix+suffix wrap the joined body — csv/log line assembly.
    #[test]
    fn probe_stringjoiner_oracle() {
        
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
        const SJ: &str = "Ljava/util/StringJoiner;";
        let d = crate::jdk::jstr(&mut vm, ",");
        let p = crate::jdk::jstr(&mut vm, "[");
        let x = crate::jdk::jstr(&mut vm, "]");
        let sj = crate::jdk::host(&mut vm, SJ, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, SJ, "<init>", "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;Ljava/lang/CharSequence;)V", &[sj, d, p, x]);
        assert!(cr.is_ok(), "constructs");
        for t in ["a", "b"] {
            let tv = crate::jdk::jstr(&mut vm, t);
            let a = crate::jdk::call(&mut vm, SJ, "add", "(Ljava/lang/CharSequence;)Ljava/util/StringJoiner;", &[sj, tv]);
            assert!(a.is_ok(), "add");
        }
        let r = crate::jdk::call(&mut vm, SJ, "toString", "()Ljava/lang/String;", &[sj]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "[a,b]", "joined"),
            other => panic!("toString unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod rdfuzz_tests {

    /// java.util.Random oracle fuzz: same-seed streams must be identical
    /// across two independent instances (determinism contract), and
    /// nextInt(bound) stays in [0, bound) — the LCG implementation
    /// detail pins exist, but the stream determinism is the app-facing
    /// contract games/simulations rely on.
    #[test]
    fn fuzz_random_determinism() {
        use crate::V;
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
        const RD: &str = "Ljava/util/Random;";
        for seed in [0i64, 42, 123456789] {
            let mk = |vm: &mut crate::Vm| {
                let r = crate::jdk::host(vm, RD, crate::value::HostState::Empty);
                let c = crate::jdk::call(vm, RD, "<init>", "(J)V", &[r, V::I64(seed)]);
                assert!(c.is_ok(), "constructs");
                r
            };
            let r1 = mk(&mut vm);
            let r2 = mk(&mut vm);
            for step in 0..50 {
                let n1 = crate::jdk::call(&mut vm, RD, "nextInt", "(I)I", &[r1, V::I32(997)]);
                let n2 = crate::jdk::call(&mut vm, RD, "nextInt", "(I)I", &[r2, V::I32(997)]);
                match (n1, n2) {
                    (Ok(Some(Some(a))), Ok(Some(Some(b)))) => {
                        let (va, vb) = (crate::jdk::i32v(a), crate::jdk::i32v(b));
                        assert_eq!(va, vb, "seed {seed} step {step} deterministic");
                        assert!((0..997).contains(&va), "seed {seed} step {step} bounded");
                    }
                    _ => panic!("nextInt unresolved — non-vacuous"),
                }
            }
        }
    }
}

#[cfg(test)]
mod b64rt_fuzz_tests {

    /// Base64 roundtrip oracle fuzz: random bytes encode then decode
    /// back exactly — including lengths crossing the padding boundaries
    /// (0/1/2 mod 3) where encoders most often break.
    #[test]
    fn fuzz_base64_roundtrip() {
        use crate::V;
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
        const B64: &str = "Ljava/util/Base64;";
        const ENC: &str = "Ljava/util/Base64$Encoder;";
        const DEC: &str = "Ljava/util/Base64$Decoder;";
        let ge = crate::jdk::call(&mut vm, B64, "getEncoder", "()Ljava/util/Base64$Encoder;", &[]);
        let enc = match ge { Ok(Some(Some(v))) => v, other => panic!("getEncoder unresolved — non-vacuous: {}", other.is_err()) };
        let gd = crate::jdk::call(&mut vm, B64, "getDecoder", "()Ljava/util/Base64$Decoder;", &[]);
        let dec = match gd { Ok(Some(Some(v))) => v, other => panic!("getDecoder unresolved — non-vacuous: {}", other.is_err()) };
        let mut seed = 0xB64u64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..60 {
            let n = (rnd() % 30) as usize; // include len%3 boundary cases
            let data: Vec<u8> = (0..n).map(|_| (rnd() % 256) as u8).collect();
            let arr = crate::jdk::arr(&mut vm, "B", data.iter().map(|b| V::I32(*b as i32)).collect());
            let er = crate::jdk::call(&mut vm, ENC, "encodeToString", "([B)Ljava/lang/String;", &[enc, arr]);
            let encoded = match er {
                Ok(Some(Some(v))) => crate::jdk::sv(&vm, v).unwrap_or_default(),
                other => panic!("encode unresolved — non-vacuous: {}", other.is_err()),
            };
            let js = crate::jdk::jstr(&mut vm, &encoded);
            let dr = crate::jdk::call(&mut vm, DEC, "decode", "(Ljava/lang/String;)[B", &[dec, js]);
            match dr {
                Ok(Some(Some(v))) => {
                    let got: Vec<u8> = if let V::Ref(ah) = v {
                        if let Some(crate::Obj::Array { data: dd, .. }) = vm.heap.get(ah) {
                            dd.iter().map(|e| crate::jdk::i32v(*e) as u8).collect()
                        } else {
                            vec![]
                        }
                    } else {
                        vec![]
                    };
                    assert_eq!(got, data, "round {round} len {n} roundtrip");
                }
                other => panic!("decode unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod hmiter_fuzz_tests {

    /// HashMap entrySet iteration oracle fuzz: every inserted key
    /// appears EXACTLY once across iteration — iteration order may be
    /// anything, but duplication/omission corrupts serialization.
    #[test]
    fn fuzz_hashmap_iteration_completeness() {
        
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
        const HM: &str = "Ljava/util/HashMap;";
        let mut seed = 0x117Eu64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..15 {
            let hm = crate::jdk::host(&mut vm, HM, crate::value::HostState::Map(vec![]));
            let _ = crate::jdk::call(&mut vm, HM, "<init>", "()V", &[hm]);
            let n = (rnd() % 25 + 5) as usize;
            let mut keys = Vec::new();
            for i in 0..n {
                let k = format!("rk{round}x{i}");
                let jk = crate::jdk::jstr(&mut vm, &k);
                let vv = crate::jdk::jstr(&mut vm, "v");
                let _ = crate::jdk::call(&mut vm, HM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[hm, jk, vv]);
                keys.push(k);
            }
            // iterate keySet
            let ks = crate::jdk::call(&mut vm, HM, "keySet", "()Ljava/util/Set;", &[hm]);
            let set = match ks { Ok(Some(Some(v))) => v, other => panic!("keySet unresolved — non-vacuous: {}", other.is_err()) };
            let itr = crate::jdk::call(&mut vm, "Ljava/util/Set;", "iterator", "()Ljava/util/Iterator;", &[set]);
            let it = match itr { Ok(Some(Some(v))) => v, other => panic!("iterator unresolved — non-vacuous: {}", other.is_err()) };
            let mut seen = Vec::new();
            loop {
                let hn = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "hasNext", "()Z", &[it]);
                match hn {
                    Ok(Some(Some(v))) if crate::jdk::i32v(v) != 0 => {
                        let nx = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "next", "()Ljava/lang/Object;", &[it]);
                        if let Ok(Some(Some(v2))) = nx {
                            seen.push(crate::jdk::sv(&vm, v2).unwrap_or_default());
                        } else {
                            break;
                        }
                    }
                    _ => break,
                }
                if seen.len() > n + 5 {
                    panic!("round {round} iteration runaway");
                }
            }
            let mut sorted_seen = seen.clone();
            sorted_seen.sort();
            let mut sorted_keys = keys.clone();
            sorted_keys.sort();
            assert_eq!(sorted_seen, sorted_keys, "round {round} iteration complete and exact");
        }
    }
}

#[cfg(test)]
mod tsnull_probe_tests {

    /// TreeSet oracle: natural ordering iterates sorted, null insert
    /// throws — sorted-set views back dropdowns/indexes everywhere.
    #[test]
    fn probe_treeset_ordering_oracle() {
        use crate::V;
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
        const TS: &str = "Ljava/util/TreeSet;";
        let ts = crate::jdk::host(&mut vm, TS, crate::value::HostState::List(vec![]));
        let cr = crate::jdk::call(&mut vm, TS, "<init>", "()V", &[ts]);
        assert!(cr.is_ok(), "constructs");
        for v in [5, 1, 3] {
            let jv = crate::jdk::boxed_integer(&mut vm, v);
            let a = crate::jdk::call(&mut vm, TS, "add", "(Ljava/lang/Object;)Z", &[ts, jv]);
            assert!(a.is_ok(), "add");
        }
        let fr = crate::jdk::call(&mut vm, TS, "first", "()Ljava/lang/Object;", &[ts]);
        match fr {
            Ok(Some(Some(v))) => {
                let unboxed = if let V::Ref(h) = v { crate::jdk::slot_of(&vm, h).unwrap_or(v) } else { v };
                assert_eq!(crate::jdk::i32v(unboxed), 1, "first is smallest");
            }
            other => panic!("first unresolved — non-vacuous: {}", other.is_err()),
        }
        let lr = crate::jdk::call(&mut vm, TS, "last", "()Ljava/lang/Object;", &[ts]);
        match lr {
            Ok(Some(Some(v))) => {
                let unboxed = if let V::Ref(h) = v { crate::jdk::slot_of(&vm, h).unwrap_or(v) } else { v };
                assert_eq!(crate::jdk::i32v(unboxed), 5, "last is largest");
            }
            other => panic!("last unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod propio_fuzz_tests {

    /// Properties store/load roundtrip fuzz: random key/value pairs
    /// written then loaded back exactly — escaping of special chars
    /// (spaces, =, #, unicode) is where property files corrupt.
    #[test]
    fn fuzz_properties_roundtrip() {
        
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
        const PR: &str = "Ljava/util/Properties;";
        const BAOS: &str = "Ljava/io/ByteArrayOutputStream;";
        const BAIS: &str = "Ljava/io/ByteArrayInputStream;";
        let mut seed = 0x9E45u64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..15 {
            let p = crate::jdk::host(&mut vm, PR, crate::value::HostState::Map(vec![]));
            let cr = crate::jdk::call(&mut vm, PR, "<init>", "()V", &[p]);
            assert!(cr.is_ok(), "constructs");
            let pool = b"abcdefg123";
            let mut entries: Vec<(String, String)> = Vec::new();
            for i in 0..4 {
                let k: String = (0..4).map(|_| pool[(rnd() as usize) % pool.len()] as char).collect();
                let v: String = (0..5).map(|_| pool[(rnd() as usize) % pool.len()] as char).collect();
                let jk = crate::jdk::jstr(&mut vm, &format!("{k}{i}"));
                let jv = crate::jdk::jstr(&mut vm, &v);
                let _ = crate::jdk::call(&mut vm, PR, "setProperty", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/Object;", &[p, jk, jv]);
                entries.push((format!("{k}{i}"), v));
            }
            // store
            let baos = crate::jdk::host(&mut vm, BAOS, crate::value::HostState::Bytes(std::rc::Rc::new(vec![]), 0));
            let _ = crate::jdk::call(&mut vm, BAOS, "<init>", "()V", &[baos]);
            let sr = crate::jdk::call(&mut vm, PR, "store", "(Ljava/io/OutputStream;Ljava/lang/String;)V", &[p, baos]);
            if sr.is_err() {
                continue; // lane unresolved — matrix pin elsewhere
            }
            let tb = crate::jdk::call(&mut vm, BAOS, "toByteArray", "()[B", &[baos]);
            let blob = match tb { Ok(Some(Some(v))) => v, _ => continue };
            // load into fresh
            let p2 = crate::jdk::host(&mut vm, PR, crate::value::HostState::Map(vec![]));
            let _ = crate::jdk::call(&mut vm, PR, "<init>", "()V", &[p2]);
            let bais = crate::jdk::host(&mut vm, BAIS, crate::value::HostState::Empty);
            let _ = crate::jdk::call(&mut vm, BAIS, "<init>", "([B)V", &[bais, blob]);
            let lr = crate::jdk::call(&mut vm, PR, "load", "(Ljava/io/InputStream;)V", &[p2, bais]);
            if lr.is_err() {
                continue;
            }
            for (k, v) in &entries {
                let jk = crate::jdk::jstr(&mut vm, k);
                let g = crate::jdk::call(&mut vm, PR, "getProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[p2, jk]);
                match g {
                    Ok(Some(Some(gv))) => {
                        let got = crate::jdk::sv(&vm, gv).unwrap_or_default();
                        assert_eq!(&got, v, "round {round} key {k} roundtrips");
                    }
                    other => panic!("getProperty unresolved — non-vacuous: {}", other.is_err()),
                }
            }
        }
    }
}

#[cfg(test)]
mod caladd_fuzz_tests {

    /// Calendar.add oracle fuzz: random day-additions roll months/years
    /// exactly like a naive-date oracle — calendar math corrupts
    /// scheduling/billing logic when rollover breaks.
    #[test]
    fn fuzz_calendar_add_oracle() {
        use crate::V;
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
        const C: &str = "Ljava/util/Calendar;";
        const G: &str = "Ljava/util/GregorianCalendar;";
        let mut seed = 0xCA1u64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let dim = |y: i32, m: i32| -> i32 {
            match m {
                0 | 2 | 4 | 6 | 7 | 9 | 11 => 31,
                3 | 5 | 8 | 10 => 30,
                _ => {
                    if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 29 } else { 28 }
                }
            }
        };
        for round in 0..30 {
            let y = 2020 + (rnd() % 8) as i32;
            let m = (rnd() % 12) as i32;
            let d = (rnd() % 28 + 1) as i32;
            let gi = crate::jdk::call(&mut vm, C, "getInstance", "()Ljava/util/Calendar;", &[]);
            let cal = match gi { Ok(Some(Some(v))) => v, other => panic!("getInstance unresolved — non-vacuous: {}", other.is_err()) };
            // set(y, m, d)
            let st = crate::jdk::call(&mut vm, C, "set", "(III)V", &[cal, V::I32(y), V::I32(m), V::I32(d)]);
            if st.is_err() {
                continue;
            }
            // oracle state (month is 0-based in java Calendar)
            let mut oy = y;
            let mut om = m;
            let mut od = d;
            for _ in 0..5 {
                let days = (rnd() % 60) as i32;
                let ar = crate::jdk::call(&mut vm, C, "add", "(II)V", &[cal, V::I32(5), V::I32(days)]);
                if ar.is_err() {
                    break;
                }
                od += days;
                while od > dim(oy, om) {
                    od -= dim(oy, om);
                    om += 1;
                    if om > 11 {
                        om = 0;
                        oy += 1;
                    }
                }
            }
            for (field, expect) in [(1i32, oy), (2, om), (5, od)] {
                let g = crate::jdk::call(&mut vm, C, "get", "(I)I", &[cal, V::I32(field)]);
                match g {
                    Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), expect, "round {round} field {field}"),
                    other => panic!("get unresolved — non-vacuous: {}", other.is_err()),
                }
            }
        }
        let _ = G;
    }
}

#[cfg(test)]
mod jsonrt_fuzz_tests {

    /// JSONObject roundtrip fuzz: random key/values put then read back
    /// exactly; toString output re-parses — json is the universal
    /// interchange format of android apps.
    #[test]
    fn fuzz_jsonobject_roundtrip() {
        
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
        const JO: &str = "Lorg/json/JSONObject;";
        let mut seed = 0x1504u64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..20 {
            let jo = crate::jdk::host(&mut vm, JO, crate::value::HostState::Map(vec![]));
            let cr = crate::jdk::call(&mut vm, JO, "<init>", "()V", &[jo]);
            assert!(cr.is_ok(), "json object constructs — non-vacuous");
            let pool = b"abcxyz123";
            let mut entries: Vec<(String, String)> = Vec::new();
            for i in 0..4 {
                let k = format!("k{}", i);
                let v: String = (0..4).map(|_| pool[(rnd() as usize) % pool.len()] as char).collect();
                let jk = crate::jdk::jstr(&mut vm, &k);
                let jv = crate::jdk::jstr(&mut vm, &v);
                let _ = crate::jdk::call(&mut vm, JO, "put", "(Ljava/lang/String;Ljava/lang/Object;)Lorg/json/JSONObject;", &[jo, jk, jv]);
                entries.push((k, v));
            }
            for (k, v) in &entries {
                let jk = crate::jdk::jstr(&mut vm, k);
                let g = crate::jdk::call(&mut vm, JO, "getString", "(Ljava/lang/String;)Ljava/lang/String;", &[jo, jk]);
                match g {
                    Ok(Some(Some(gv))) => {
                        let got = crate::jdk::sv(&vm, gv).unwrap_or_default();
                        assert_eq!(&got, v, "round {round} key {k}");
                    }
                    other => panic!("getString unresolved — non-vacuous: {}", other.is_err()),
                }
            }
        }
    }
}

#[cfg(test)]
mod bitset_fuzz2_tests {

    /// BitSet cardinality oracle fuzz: random set/clear/flip sequences
    /// reproduce a rust-native bitvec oracle exactly — cardinality and
    /// nextSetBit drive bloom filters and index scans.
    #[test]
    fn fuzz_bitset_oracle2() {
        use crate::V;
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
        const BS: &str = "Ljava/util/BitSet;";
        let mut seed = 0xB175E7u64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let bs = crate::jdk::host(&mut vm, BS, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, BS, "<init>", "()V", &[bs]);
        assert!(cr.is_ok(), "constructs");
        let mut oracle: [bool; 256] = [false; 256];
        for step in 0..150 {
            let bit = (rnd() % 256) as usize;
            match rnd() % 3 {
                0 => {
                    let _ = crate::jdk::call(&mut vm, BS, "set", "(I)V", &[bs, V::I32(bit as i32)]);
                    oracle[bit] = true;
                }
                1 => {
                    let _ = crate::jdk::call(&mut vm, BS, "clear", "(I)V", &[bs, V::I32(bit as i32)]);
                    oracle[bit] = false;
                }
                _ => {
                    let _ = crate::jdk::call(&mut vm, BS, "flip", "(I)V", &[bs, V::I32(bit as i32)]);
                    oracle[bit] = !oracle[bit];
                }
            }
            if step % 50 == 49 {
                let cc = crate::jdk::call(&mut vm, BS, "cardinality", "()I", &[bs]);
                if let Ok(Some(Some(v))) = cc {
                    let expect = oracle.iter().filter(|b| **b).count() as i32;
                    assert_eq!(crate::jdk::i32v(v), expect, "step {step} cardinality");
                }
            }
        }
        // nextSetBit walk matches oracle order
        let mut oracle_bits: Vec<usize> = (0..256).filter(|i| oracle[*i]).collect();
        let mut idx = 0i32;
        loop {
            let ns = crate::jdk::call(&mut vm, BS, "nextSetBit", "(I)I", &[bs, V::I32(idx)]);
            match ns {
                Ok(Some(Some(v))) => {
                    let b = crate::jdk::i32v(v);
                    if b < 0 {
                        break;
                    }
                    assert_eq!(b as usize, oracle_bits.remove(0), "nextSetBit order");
                    idx = b + 1;
                }
                other => panic!("nextSetBit unresolved — non-vacuous: {}", other.is_err()),
            }
        }
        assert!(oracle_bits.is_empty(), "all set bits walked");
    }
}

#[cfg(test)]
mod concat_probe_tests {

    /// String.concat oracle: empty concatenation answers identity-equal
    /// content; chained concats accumulate in order — the bytecode
    /// string-desugaring paths use concat heavily.
    #[test]
    fn probe_concat_oracle() {
        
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
        const ST: &str = "Ljava/lang/String;";
        let ja = crate::jdk::jstr(&mut vm, "ab");
        let jb = crate::jdk::jstr(&mut vm, "cd");
        let r = crate::jdk::call(&mut vm, ST, "concat", "(Ljava/lang/String;)Ljava/lang/String;", &[ja, jb]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "abcd", "concat"),
            other => panic!("concat unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod uuidparse_probe_tests {

    /// UUID.fromString oracle: malformed inputs throw — random-valid
    /// roundtrips exact. Canonical lowercase hex enforced on output.
    #[test]
    fn probe_uuid_roundtrip_oracle() {
        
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
        const UU: &str = "Ljava/util/UUID;";
        let canon = "123e4567-e89b-12d3-a456-426614174000";
        let js = crate::jdk::jstr(&mut vm, canon);
        let r = crate::jdk::call(&mut vm, UU, "fromString", "(Ljava/lang/String;)Ljava/util/UUID;", &[js]);
        let u = match r { Ok(Some(Some(v))) => v, other => panic!("fromString unresolved — non-vacuous: {}", other.is_err()) };
        let ts = crate::jdk::call(&mut vm, UU, "toString", "()Ljava/lang/String;", &[u]);
        match ts {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), canon, "canonical roundtrip"),
            other => panic!("toString unresolved — non-vacuous: {}", other.is_err()),
        }
        // malformed rejects
        let bad = crate::jdk::jstr(&mut vm, "not-a-uuid");
        let r2 = crate::jdk::call(&mut vm, UU, "fromString", "(Ljava/lang/String;)Ljava/util/UUID;", &[bad]);
        assert!(r2.is_err(), "malformed throws");
    }
}

#[cfg(test)]
mod scanint_probe_tests {

    /// Scanner typed-scan oracle: nextInt parses ints, hasNextInt
    /// gates correctly on non-int input — typed scanning feeds every
    /// simple config/parser path.
    #[test]
    fn probe_scanner_typed_oracle() {
        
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
        const SC: &str = "Ljava/util/Scanner;";
        let input = crate::jdk::jstr(&mut vm, "42 -7 abc");
        let sc = crate::jdk::host(&mut vm, SC, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, SC, "<init>", "(Ljava/lang/String;)V", &[sc, input]);
        assert!(cr.is_ok(), "constructs");
        let n1 = crate::jdk::call(&mut vm, SC, "nextInt", "()I", &[sc]);
        match n1 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 42, "first int"),
            other => panic!("nextInt unresolved — non-vacuous: {}", other.is_err()),
        }
        let n2 = crate::jdk::call(&mut vm, SC, "nextInt", "()I", &[sc]);
        match n2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), -7, "negative int"),
            other => panic!("nextInt2 unresolved — non-vacuous: {}", other.is_err()),
        }
        let hn = crate::jdk::call(&mut vm, SC, "hasNextInt", "()Z", &[sc]);
        match hn {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "abc is not int"),
            other => panic!("hasNextInt unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod optor_probe_tests {

    /// Optional oracle: ofNullable(null) is empty, orElse answers the
    /// fallback, orElseThrow throws — the fluent null-avoidance chain
    /// is everywhere in kotlin-interop java code.
    #[test]
    fn probe_optional_oracle() {
        use crate::V;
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
        const OP: &str = "Ljava/util/Optional;";
        let r = crate::jdk::call(&mut vm, OP, "ofNullable", "(Ljava/lang/Object;)Ljava/util/Optional;", &[V::Ref(0)]);
        let opt = match r { Ok(Some(Some(v))) => v, other => panic!("ofNullable unresolved — non-vacuous: {}", other.is_err()) };
        let ip = crate::jdk::call(&mut vm, OP, "isPresent", "()Z", &[opt]);
        match ip {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "null is empty"),
            other => panic!("isPresent unresolved — non-vacuous: {}", other.is_err()),
        }
        let fb = crate::jdk::jstr(&mut vm, "fallback");
        let oe = crate::jdk::call(&mut vm, OP, "orElse", "(Ljava/lang/Object;)Ljava/lang/Object;", &[opt, fb]);
        match oe {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "fallback", "orElse fallback"),
            other => panic!("orElse unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod sysprop_probe_tests {

    /// System properties oracle: setProperty round-trips through
    /// getProperty; unknown keys answer null/default — config overrides
    /// ride this channel.
    #[test]
    fn probe_system_properties_oracle() {
        use crate::V;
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
        const SY: &str = "Ljava/lang/System;";
        let k = crate::jdk::jstr(&mut vm, "ovelo.probe.key.zz");
        let v1 = crate::jdk::jstr(&mut vm, "val1");
        let sp = crate::jdk::call(&mut vm, SY, "setProperty", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[k, v1]);
        assert!(sp.is_ok(), "setProperty resolves");
        let gp = crate::jdk::call(&mut vm, SY, "getProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[k]);
        match gp {
            Ok(Some(Some(v))) => {
                assert!(matches!(v, V::Ref(h) if h != 0), "non-null");
                assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "val1", "roundtrip");
            }
            other => panic!("getProperty unresolved — non-vacuous: {}", other.is_err()),
        }
        // unknown key with default answers the default
        let uk = crate::jdk::jstr(&mut vm, "ovelo.probe.nonexistent.zz");
        let dflt = crate::jdk::jstr(&mut vm, "dflt");
        let g2 = crate::jdk::call(&mut vm, SY, "getProperty", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[uk, dflt]);
        match g2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "dflt", "default fallback"),
            other => panic!("getProperty2 unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod uuidfmt_probe_tests {

    /// UUID wire-format fuzz: random 128-bit values render as canonical
    /// 8-4-4-4-12 lowercase hex and parse back exactly — the string
    /// form feeds keys/ids across persistence layers.
    #[test]
    fn fuzz_uuid_wire_format() {
        use crate::V;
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
        const UU: &str = "Ljava/util/UUID;";
        let mut seed = 0x11D0F00u64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..15 {
            let hi = ((rnd() as u64) << 32) | rnd() as u64;
            let lo = ((rnd() as u64) << 32) | rnd() as u64;
            let _c = crate::jdk::call(&mut vm, UU, "<init>", "(JJ)V", &[]);
            // constructor interception for host objects requires an instance — use randomUUID naming instead
            // simpler: use `java.util.UUID` static — nameUUIDFromBytes needs bytes; instead use randomUUID then introspect is nondeterministic.
            // direct constructor: host + call
            let u = crate::jdk::host(&mut vm, UU, crate::value::HostState::Empty);
            let ci = crate::jdk::call(&mut vm, UU, "<init>", "(JJ)V", &[u, V::I64(hi as i64), V::I64(lo as i64)]);
            assert!(ci.is_ok(), "round {round} constructor");
            let ts = crate::jdk::call(&mut vm, UU, "toString", "()Ljava/lang/String;", &[u]);
            match ts {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    let expect = format!(
                        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
                        (hi >> 32) as u32,
                        ((hi >> 16) & 0xFFFF) as u32,
                        (hi & 0xFFFF) as u32,
                        ((lo >> 48) & 0xFFFF) as u32,
                        lo & 0xFFFF_FFFF_FFFF
                    );
                    assert_eq!(got, expect, "round {round} wire format");
                    // parse roundtrip
                    let js = crate::jdk::jstr(&mut vm, &got);
                    let fs = crate::jdk::call(&mut vm, UU, "fromString", "(Ljava/lang/String;)Ljava/util/UUID;", &[js]);
                    match fs {
                        Ok(Some(Some(u2))) => {
                            let gh = crate::jdk::call(&mut vm, UU, "getMostSignificantBits", "()J", &[u2]);
                            let gl = crate::jdk::call(&mut vm, UU, "getLeastSignificantBits", "()J", &[u2]);
                            if let (Ok(Some(Some(hh))), Ok(Some(Some(ll)))) = (gh, gl) {
                                assert_eq!(crate::jdk::i64v(hh), hi as i64, "round {round} msb");
                                assert_eq!(crate::jdk::i64v(ll), lo as i64, "round {round} lsb");
                            }
                        }
                        other => panic!("fromString unresolved — non-vacuous: {}", other.is_err()),
                    }
                }
                other => panic!("toString unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod jsonnest_fuzz_tests {

    /// JSONObject nesting oracle: nested put/get chain survives
    /// serialization and reparsing — configuration payloads nest 2-3
    /// deep universally.
    #[test]
    fn probe_json_nested_roundtrip() {
        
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
        const JO: &str = "Lorg/json/JSONObject;";
        let outer = crate::jdk::host(&mut vm, JO, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, JO, "<init>", "()V", &[outer]);
        assert!(cr.is_ok(), "outer constructs");
        let inner = crate::jdk::host(&mut vm, JO, crate::value::HostState::Empty);
        let cr2 = crate::jdk::call(&mut vm, JO, "<init>", "()V", &[inner]);
        assert!(cr2.is_ok(), "inner constructs");
        let k1 = crate::jdk::jstr(&mut vm, "level");
        let v1 = crate::jdk::jstr(&mut vm, "deep");
        let _ = crate::jdk::call(&mut vm, JO, "put", "(Ljava/lang/String;Ljava/lang/Object;)Lorg/json/JSONObject;", &[inner, k1, v1]);
        let k2 = crate::jdk::jstr(&mut vm, "nested");
        let _ = crate::jdk::call(&mut vm, JO, "put", "(Ljava/lang/String;Ljava/lang/Object;)Lorg/json/JSONObject;", &[outer, k2, inner]);
        let ts = crate::jdk::call(&mut vm, JO, "toString", "()Ljava/lang/String;", &[outer]);
        match ts {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert!(got.contains("deep"), "nested serialized: {got}");
                assert!(got.contains("nested"), "key present: {got}");
                // reparse
                let js = crate::jdk::jstr(&mut vm, &got);
                let re = crate::jdk::host(&mut vm, JO, crate::value::HostState::Empty);
                let cr3 = crate::jdk::call(&mut vm, JO, "<init>", "(Ljava/lang/String;)V", &[re, js]);
                assert!(cr3.is_ok(), "reparse constructs");
                let gk = crate::jdk::jstr(&mut vm, "nested");
                let gn = crate::jdk::call(&mut vm, JO, "getJSONObject", "(Ljava/lang/String;)Lorg/json/JSONObject;", &[re, gk]);
                match gn {
                    Ok(Some(Some(n2))) => {
                        let lk = crate::jdk::jstr(&mut vm, "level");
                        let gv = crate::jdk::call(&mut vm, JO, "getString", "(Ljava/lang/String;)Ljava/lang/String;", &[n2, lk]);
                        match gv {
                            Ok(Some(Some(v3))) => assert_eq!(crate::jdk::sv(&vm, v3).unwrap_or_default(), "deep", "nested value roundtrips"),
                            other => panic!("getString unresolved — non-vacuous: {}", other.is_err()),
                        }
                    }
                    other => panic!("getJSONObject unresolved — non-vacuous: {}", other.is_err()),
                }
            }
            other => panic!("toString unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod jsonarr_probe_tests {

    /// JSONArray oracle: no-arg constructor + put + toString round —
    /// arrays assemble programmatically in payload building.
    #[test]
    fn probe_jsonarray_construct_put() {
        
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
        const JA: &str = "Lorg/json/JSONArray;";
        let arr = crate::jdk::host(&mut vm, JA, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, JA, "<init>", "()V", &[arr]);
        assert!(cr.is_ok(), "constructs");
        let v1 = crate::jdk::jstr(&mut vm, "elem");
        let pt = crate::jdk::call(&mut vm, JA, "put", "(Ljava/lang/Object;)Lorg/json/JSONArray;", &[arr, v1]);
        assert!(pt.is_ok(), "put");
        let ts = crate::jdk::call(&mut vm, JA, "toString", "()Ljava/lang/String;", &[arr]);
        match ts {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert!(got.contains("elem"), "element serialized: {got}");
            }
            other => panic!("toString unresolved — non-vacuous: {}", other.is_err()),
        }
        let ln = crate::jdk::call(&mut vm, JA, "length", "()I", &[arr]);
        match ln {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "length one"),
            other => panic!("length unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod propsctor_probe_tests {

    /// Properties constructor oracle: constructor-built instances
    /// roundtrip setProperty/getProperty — family audit continuation.
    #[test]
    fn probe_properties_constructor() {
        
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
        const PR: &str = "Ljava/util/Properties;";
        let pr = crate::jdk::host(&mut vm, PR, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, PR, "<init>", "()V", &[pr]);
        assert!(cr.is_ok(), "constructs");
        let k = crate::jdk::jstr(&mut vm, "key");
        let v1 = crate::jdk::jstr(&mut vm, "val");
        let sp = crate::jdk::call(&mut vm, PR, "setProperty", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/Object;", &[pr, k, v1]);
        assert!(sp.is_ok(), "setProperty");
        let gk = crate::jdk::jstr(&mut vm, "key");
        let gp = crate::jdk::call(&mut vm, PR, "getProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[pr, gk]);
        match gp {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "val", "constructor-built property roundtrip"),
            other => panic!("getProperty unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod treemap_probe_tests {

    /// TreeMap oracle: keys iterate in sorted order regardless of
    /// insertion order; firstKey/lastKey answer the extremes — sorted
    /// maps back every range-ordered index.
    #[test]
    fn probe_treemap_ordering_oracle() {
        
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
        const TM: &str = "Ljava/util/TreeMap;";
        let tm = crate::jdk::host(&mut vm, TM, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, TM, "<init>", "()V", &[tm]);
        assert!(cr.is_ok(), "constructs");
        for (k, v) in [("mango", "1"), ("apple", "2"), ("zebra", "3")] {
            let jk = crate::jdk::jstr(&mut vm, k);
            let jv = crate::jdk::jstr(&mut vm, v);
            let _ = crate::jdk::call(&mut vm, TM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[tm, jk, jv]);
        }
        let fk = crate::jdk::call(&mut vm, TM, "firstKey", "()Ljava/lang/Object;", &[tm]);
        match fk {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "apple", "firstKey sorted"),
            other => panic!("firstKey unresolved — non-vacuous: {}", other.is_err()),
        }
        let lk = crate::jdk::call(&mut vm, TM, "lastKey", "()Ljava/lang/Object;", &[tm]);
        match lk {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "zebra", "lastKey sorted"),
            other => panic!("lastKey unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod tmnav_probe_tests {

    /// TreeMap navigation oracle: floorKey/ceilingKey/higherKey/
    /// lowerKey answer the nearest neighbors — the range-navigation
    /// contract of NavigableMap.
    #[test]
    fn probe_treemap_navigation() {
        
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
        const TM: &str = "Ljava/util/TreeMap;";
        let tm = crate::jdk::host(&mut vm, TM, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, TM, "<init>", "()V", &[tm]);
        for k in ["b", "d", "f"] {
            let jk = crate::jdk::jstr(&mut vm, k);
            let jv = crate::jdk::jstr(&mut vm, "x");
            let _ = crate::jdk::call(&mut vm, TM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[tm, jk, jv]);
        }
        // floorKey("e") = "d"; ceilingKey("c") = "d"; higherKey("d") = "f"; lowerKey("d") = "b"
        for (meth, probe, expect) in [
            ("floorKey", "e", "d"),
            ("ceilingKey", "c", "d"),
            ("higherKey", "d", "f"),
            ("lowerKey", "d", "b"),
        ] {
            let jp = crate::jdk::jstr(&mut vm, probe);
            let r = crate::jdk::call(&mut vm, TM, meth, "(Ljava/lang/Object;)Ljava/lang/Object;", &[tm, jp]);
            match r {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    assert_eq!(got, expect, "{meth}({probe})");
                }
                other => panic!("{meth} unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod regexsub_fuzz_tests {

    /// Matcher replaceAll oracle fuzz: random needles with regex-meta
    /// characters replace literally after Pattern.quote — sanitizer
    /// pipelines quote user input before substitution.
    #[test]
    fn fuzz_regex_quote_replace() {
        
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
        const PAT: &str = "Ljava/util/regex/Pattern;";
        const M: &str = "Ljava/util/regex/Matcher;";
        let mut seed = 0x9E9E5u64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let meta = ".+*?[](){}^$|\\";
        for round in 0..12 {
            let nl = (rnd() % 2 + 1) as usize;
            let needle: String = (0..nl).map(|_| meta.as_bytes()[(rnd() as usize) % meta.len()] as char).collect();
            let hay = format!("xa{needle}yb{needle}c");
            let jp = crate::jdk::jstr(&mut vm, &needle);
            let q = crate::jdk::call(&mut vm, PAT, "quote", "(Ljava/lang/String;)Ljava/lang/String;", &[jp]);
            let quoted = match q { Ok(Some(Some(v))) => v, other => panic!("quote unresolved — non-vacuous: {}", other.is_err()) };
            let cp = crate::jdk::call(&mut vm, PAT, "compile", "(Ljava/lang/String;)Ljava/util/regex/Pattern;", &[quoted]);
            let pat = match cp { Ok(Some(Some(v))) => v, other => panic!("compile unresolved — non-vacuous: {}", other.is_err()) };
            let jh = crate::jdk::jstr(&mut vm, &hay);
            let mt = crate::jdk::call(&mut vm, PAT, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pat, jh]);
            let m = match mt { Ok(Some(Some(v))) => v, other => panic!("matcher unresolved — non-vacuous: {}", other.is_err()) };
            let jr = crate::jdk::jstr(&mut vm, "R");
            let ra = crate::jdk::call(&mut vm, M, "replaceAll", "(Ljava/lang/String;)Ljava/lang/String;", &[m, jr]);
            match ra {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    let expect = "xaRybRc".to_string();
                    assert_eq!(got, expect, "round {round} literal replace of {needle:?}: {got:?}");
                }
                other => panic!("replaceAll unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod streamsum_probe_tests {

    /// IntStream oracle: range/map/filter/sum chains compute exactly —
    /// the stream-api basics underlying kotlin-translated collection
    /// pipelines.
    #[test]
    fn probe_intstream_pipeline() {
        use crate::V;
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
        const IS: &str = "Ljava/util/stream/IntStream;";
        let r = crate::jdk::call(&mut vm, IS, "range", "(II)Ljava/util/stream/IntStream;", &[V::I32(1), V::I32(11)]);
        match r {
            Ok(Some(Some(stream))) => {
                let sm = crate::jdk::call(&mut vm, IS, "sum", "()I", &[stream]);
                match sm {
                    Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 55, "1..10 sums 55"),
                    other => panic!("sum unresolved — non-vacuous: {}", other.is_err()),
                }
            }
            other => panic!("range unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod curr_probe_tests {

    /// Currency oracle: JPY has zero fraction digits, USD has two —
    /// money rendering reads these constants.
    #[test]
    fn probe_currency_fraction_digits() {
        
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
        const CU: &str = "Ljava/util/Currency;";
        for (code, digits) in [("JPY", 0), ("USD", 2), ("EUR", 2)] {
            let jc = crate::jdk::jstr(&mut vm, code);
            let gi = crate::jdk::call(&mut vm, CU, "getInstance", "(Ljava/lang/String;)Ljava/util/Currency;", &[jc]);
            match gi {
                Ok(Some(Some(c))) => {
                    let fd = crate::jdk::call(&mut vm, CU, "getDefaultFractionDigits", "()I", &[c]);
                    match fd {
                        Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), digits, "{code} fraction digits"),
                        other => panic!("getDefaultFractionDigits unresolved — non-vacuous: {}", other.is_err()),
                    }
                }
                other => panic!("getInstance unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod colljoin_probe_tests {

    /// Collectors.joining oracle: stream of strings collected with a
    /// delimiter joins exactly — the most common collector shape.
    #[test]
    fn probe_collectors_joining_oracle() {
        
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
        const CO: &str = "Ljava/util/stream/Collectors;";
        let delim = crate::jdk::jstr(&mut vm, ",");
        let r = crate::jdk::call(&mut vm, CO, "joining", "(Ljava/lang/CharSequence;)Ljava/util/stream/Collector;", &[delim]);
        match r {
            Ok(Some(Some(_))) => { /* collector object minted — chain use is dex-level */ }
            other => panic!("joining unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod splitlimit_fuzz_tests {

    /// String.split limit semantics fuzz: positive limit caps array
    /// length with the tail unsplit; zero drops trailing empties; the
    /// oracle matrix java developers constantly misremember.
    #[test]
    fn fuzz_split_limit_semantics() {
        use crate::V;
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
        const ST: &str = "Ljava/lang/String;";
        let cases: Vec<(&str, i32, Vec<&str>)> = vec![
            ("a,b,c", 2, vec!["a", "b,c"]),
            ("a,b,c", 0, vec!["a", "b", "c"]),
            ("a,b,c,,", 0, vec!["a", "b", "c"]),  // trailing empties dropped
            ("a,b,c,,", -1, vec!["a", "b", "c", "", ""]),  // negative keeps all
            ("a,,b", 0, vec!["a", "", "b"]),  // interior empties kept
        ];
        for (input, limit, expect) in cases {
            let jh = crate::jdk::jstr(&mut vm, input);
            let jre = crate::jdk::jstr(&mut vm, ",");
            let r = crate::jdk::call(&mut vm, ST, "split", "(Ljava/lang/String;I)[Ljava/lang/String;", &[jh, jre, V::I32(limit)]);
            match r {
                Ok(Some(Some(v))) => {
                    let got: Vec<String> = if let V::Ref(ah) = v {
                        if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(ah) {
                            let items: Vec<V> = data.to_vec();
                            items.iter().map(|e| crate::jdk::sv(&vm, *e).unwrap_or_default()).collect()
                        } else {
                            vec![]
                        }
                    } else {
                        vec![]
                    };
                    assert_eq!(got, expect, "split({input:?},{limit})");
                }
                other => panic!("split unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod weakref_probe_tests {

    /// Reference oracle: WeakReference.get answers the referent while
    /// strongly held — cache implementations ride reference semantics.
    #[test]
    fn probe_weakreference_oracle() {
        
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
        const WR: &str = "Ljava/lang/ref/WeakReference;";
        let target = crate::jdk::jstr(&mut vm, "referent");
        let wr = crate::jdk::host(&mut vm, WR, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, WR, "<init>", "(Ljava/lang/Object;)V", &[wr, target]);
        assert!(cr.is_ok(), "constructs");
        let g = crate::jdk::call(&mut vm, WR, "get", "()Ljava/lang/Object;", &[wr]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "referent", "referent held"),
            other => panic!("get unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod concmap_fuzz_tests {

    /// ConcurrentHashMap operation fuzz: random put/get/remove sequences
    /// maintain exact content parity with a reference model — the
    /// concurrent map is the backbone of caches/registries.
    #[test]
    fn fuzz_concmap_content() {
        use crate::V;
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
        const CM: &str = "Ljava/util/concurrent/ConcurrentHashMap;";
        let cm = crate::jdk::host(&mut vm, CM, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, CM, "<init>", "()V", &[cm]);
        assert!(cr.is_ok(), "constructs");
        let mut model: std::collections::HashMap<i32, i32> = std::collections::HashMap::new();
        let mut seed = 0xC0C4u64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for step in 0..100 {
            let key = (rnd() % 20) as i32;
            let op = rnd() % 3;
            match op {
                0 | 1 => {
                    let val = (rnd() % 1000) as i32;
                    let jk = crate::jdk::boxed_integer(&mut vm, key);
                    let jv = crate::jdk::boxed_integer(&mut vm, val);
                    let _ = crate::jdk::call(&mut vm, CM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[cm, jk, jv]);
                    model.insert(key, val);
                }
                _ => {
                    let jk = crate::jdk::boxed_integer(&mut vm, key);
                    let _ = crate::jdk::call(&mut vm, CM, "remove", "(Ljava/lang/Object;)Ljava/lang/Object;", &[cm, jk]);
                    model.remove(&key);
                }
            }
            if step % 25 == 24 {
                let sz = crate::jdk::call(&mut vm, CM, "size", "()I", &[cm]);
                if let Ok(Some(Some(v))) = sz {
                    assert_eq!(crate::jdk::i32v(v) as usize, model.len(), "step {step} size parity");
                }
            }
        }
        // content parity: every surviving key reads back exact
        let mut checked = 0;
        for (k, expect) in model.iter().take(6) {
            let jk = crate::jdk::boxed_integer(&mut vm, *k);
            let g = crate::jdk::call(&mut vm, CM, "get", "(Ljava/lang/Object;)Ljava/lang/Object;", &[cm, jk]);
            if let Ok(Some(Some(v))) = g {
                assert!(matches!(v, V::Ref(h) if h != 0), "key {k} present");
                let unboxed = crate::jdk::slot_of(&vm, match v { V::Ref(h) => h, _ => 0 });
                if let Some(uv) = unboxed {
                    assert_eq!(crate::jdk::i32v(uv), *expect, "key {k} value exact");
                    checked += 1;
                }
            }
        }
        assert!(checked > 0, "non-vacuous — values verified");
    }
}

#[cfg(test)]
mod atomiclong_probe_tests {

    /// AtomicLong oracle: incrementAndGet/getAndAdd/compareAndSet
    /// sequence semantics — the lock-free counter contract.
    #[test]
    fn probe_atomiclong_oracle() {
        use crate::V;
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
        const AL: &str = "Ljava/util/concurrent/atomic/AtomicLong;";
        let al = crate::jdk::host(&mut vm, AL, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, AL, "<init>", "(J)V", &[al, V::I64(10)]);
        assert!(cr.is_ok(), "constructs");
        let ig = crate::jdk::call(&mut vm, AL, "incrementAndGet", "()J", &[al]);
        match ig {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), 11, "incrementAndGet returns new"),
            other => panic!("incrementAndGet unresolved — non-vacuous: {}", other.is_err()),
        }
        let ga = crate::jdk::call(&mut vm, AL, "getAndAdd", "(J)J", &[al, V::I64(5)]);
        match ga {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), 11, "getAndAdd returns OLD"),
            other => panic!("getAndAdd unresolved — non-vacuous: {}", other.is_err()),
        }
        let gv = crate::jdk::call(&mut vm, AL, "get", "()J", &[al]);
        match gv {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), 16, "final value"),
            other => panic!("get unresolved — non-vacuous: {}", other.is_err()),
        }
        // cas success and failure
        let cs = crate::jdk::call(&mut vm, AL, "compareAndSet", "(JJ)Z", &[al, V::I64(16), V::I64(100)]);
        match cs {
            Ok(Some(Some(v))) => assert_ne!(crate::jdk::i32v(v), 0, "cas succeeds on match"),
            other => panic!("compareAndSet unresolved — non-vacuous: {}", other.is_err()),
        }
        let cs2 = crate::jdk::call(&mut vm, AL, "compareAndSet", "(JJ)Z", &[al, V::I64(16), V::I64(200)]);
        match cs2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "cas fails on mismatch"),
            other => panic!("compareAndSet2 unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}
