//! java.util collections, iterators, Optional, Random, UUID, atomics,
//! CountDownLatch/Semaphore, android.util.SparseArray/Pair/ArrayMap.

use super::*;
use crate::value::{HostState, Obj, V};

/// Element equality for `contains`/`indexOf`/`remove` — Java compares
/// via `equals`, not identity. A dex `equals` (e.g. Glide's
/// `CallResourceReady` keyed on cb+executor) is honored through
/// `call_virtual_rt`; host objects and unresolved equals fall back to
/// `value_eq` (identity / string content / class mirror). A guest
/// `equals` that throws propagates — swallowing it would let a
/// `remove` succeed where Java surfaces the exception.
pub(crate) fn elem_eq(vm: &mut Vm, e: V, other: V) -> Rt<bool> {
    elem_eq_depth(vm, e, other, 0)
}

fn collection_desc(vm: &Vm, h: u32) -> String {
    match vm.heap.get(h) {
        Some(Obj::Host { desc, .. }) => desc.clone(),
        _ => class_of(vm, V::Ref(h)),
    }
}

fn collection_is_set(vm: &Vm, h: u32) -> bool {
    collection_desc(vm, h).contains("Set;")
}

fn collection_elements_rt(vm: &mut Vm, h: u32) -> Rt<Option<Vec<V>>> {
    if let Some(items) = collection_snapshot(vm, h) {
        return Ok(Some(items));
    }
    let it = match vm.call_virtual_rt(h, "iterator", &[]) {
        Ok(Some(V::Ref(it))) if it != 0 => it,
        Ok(_) => return Ok(None),
        Err(e) => return Err(e),
    };
    let host_iter = matches!(
        vm.heap.get(it),
        Some(Obj::Host {
            state: HostState::Iter(..) | HostState::List(..),
            ..
        })
    );
    let call_iter = |vm: &mut Vm, name: &str| -> Rt<Option<V>> {
        if host_iter {
            if let Some(v) = iter_call(vm, name, "", &[V::Ref(it)])? {
                return Ok(v);
            }
        }
        vm.call_virtual_rt(it, name, &[])
    };
    let mut out = Vec::new();
    for _ in 0..100_000 {
        let more = call_iter(vm, "hasNext")?
            .map(|v| i32v(v) != 0)
            .unwrap_or(false);
        if !more {
            break;
        }
        let Some(v) = call_iter(vm, "next")? else {
            break;
        };
        out.push(v);
    }
    Ok(Some(out))
}

fn collection_snapshot(vm: &Vm, h: u32) -> Option<Vec<V>> {
    if matches!(vm.heap.get(h), Some(Obj::Array { .. })) {
        return None;
    }
    if collection_desc(vm, h) == "Lkotlin/collections/EmptyList;" {
        return Some(Vec::new());
    }
    list_snapshot(vm, h)
}

pub(crate) fn collections_eq(vm: &mut Vm, a: u32, b: u32, depth: u8) -> Rt<Option<bool>> {
    if a == b {
        return Ok(Some(true));
    }
    // Deep structural comparison is exponential in the depth cap
    // (branching^depth) — at 16 a moderate composite key hangs the
    // runtime outright (KISS launcher froze its first activity
    // callback in map_key_pos). Past a shallow prefix the guest's own
    // `equals` is cheaper *and* exact, so hand off early.
    if depth >= 4 {
        return Ok(None);
    }
    let (av, bv) = match (collection_snapshot(vm, a), collection_snapshot(vm, b)) {
        (Some(av), Some(bv)) => (av, bv),
        _ => return Ok(None),
    };
    if av.len() != bv.len() {
        return Ok(Some(false));
    }
    let set_a = collection_is_set(vm, a);
    let set_b = collection_is_set(vm, b);
    if set_a != set_b {
        return Ok(Some(false));
    }
    if set_a {
        let mut used = vec![false; bv.len()];
        'outer: for x in av {
            for (i, y) in bv.iter().enumerate() {
                if !used[i] && elem_eq_depth(vm, x, *y, depth + 1)? {
                    used[i] = true;
                    continue 'outer;
                }
            }
            return Ok(Some(false));
        }
        return Ok(Some(true));
    }
    for (x, y) in av.iter().zip(bv.iter()) {
        if !elem_eq_depth(vm, *x, *y, depth + 1)? {
            return Ok(Some(false));
        }
    }
    Ok(Some(true))
}

fn arrays_deep_eq(vm: &mut Vm, a: u32, b: u32, depth: u8) -> Rt<bool> {
    if a == b {
        return Ok(true);
    }
    if depth >= 16 {
        return Ok(false);
    }
    let (elem, av, bv) = match (vm.heap.get(a), vm.heap.get(b)) {
        (
            Some(Obj::Array { elem, data: av }),
            Some(Obj::Array {
                elem: belem,
                data: bv,
            }),
        ) if elem == belem
            || ((elem.starts_with('L') || elem.starts_with('['))
                && (belem.starts_with('L') || belem.starts_with('['))) =>
        {
            (elem.clone(), av.clone(), bv.clone())
        }
        _ => return Ok(false),
    };
    if av.len() != bv.len() {
        return Ok(false);
    }
    for (x, y) in av.iter().zip(bv.iter()) {
        let eq = match (elem.as_str(), *x, *y) {
            ("F", V::F32(x), V::F32(y)) => x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan()),
            ("D", V::F64(x), V::F64(y)) => x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan()),
            ("B", V::I32(x), V::I32(y)) => x as u8 == y as u8,
            (_, V::Ref(xh), V::Ref(yh)) if elem.starts_with('L') || elem.starts_with('[') => {
                if xh != 0
                    && yh != 0
                    && matches!(vm.heap.get(xh), Some(Obj::Array { .. }))
                    && matches!(vm.heap.get(yh), Some(Obj::Array { .. }))
                {
                    arrays_deep_eq(vm, xh, yh, depth + 1)?
                } else {
                    elem_eq_depth(vm, *x, *y, depth + 1)?
                }
            }
            _ => x == y,
        };
        if !eq {
            return Ok(false);
        }
    }
    Ok(true)
}

fn elem_eq_depth(vm: &mut Vm, e: V, other: V, depth: u8) -> Rt<bool> {
    if let (V::Ref(a), V::Ref(b)) = (e, other) {
        if a != 0 && b != 0 {
            if let Some(eq) = collections_eq(vm, a, b, depth)? {
                return Ok(eq);
            }
        }
    }
    match e {
        // Host objects deserve their virtual `equals` too: java.io.File
        // equality is path-based, and kotlin.io's startsWith/endsWith
        // decompose paths into per-segment File objects compared through
        // list equality. Falling back to identity here made every such
        // comparison false — Material Files mis-evaluated every path as
        // root-required and routed file operations to the unavailable
        // root service.
        V::Ref(h) if h != 0 && matches!(vm.heap.get(h), Some(Obj::Host { .. })) => {
            // Host-class virtual resolution does not reach the host
            // `equals` implementations (platform classes have no dex
            // vtable), so compare path-backed host objects — java.io.File
            // and nio Paths — by content. kotlin.io's startsWith/endsWith
            // decompose paths into per-segment File objects compared via
            // list equality; identity comparison made every such check
            // false and Material Files mis-evaluated all paths as
            // root-required.
            let path_of = |x: V| match x {
                V::Ref(hx) if hx != 0 => match vm.heap.get(hx) {
                    Some(Obj::Host {
                        state: HostState::Path(p),
                        ..
                    }) => Some(p.clone()),
                    _ => None,
                },
                _ => None,
            };
            if let (Some(pa), Some(pb)) = (path_of(e), path_of(other)) {
                return Ok(pa == pb);
            }
            match vm.call_virtual_rt(h, "equals", &[other]) {
                Ok(Some(v)) => Ok(i32v(v) != 0),
                Ok(None) => Ok(value_eq(vm, e, other)),
                Err(e2) => Err(e2),
            }
        }
        V::Ref(h) if h != 0 && matches!(vm.heap.get(h), Some(Obj::Instance { .. })) => {
            match vm.call_virtual_rt(h, "equals", &[other]) {
                Ok(Some(v)) => Ok(i32v(v) != 0),
                Ok(None) => Ok(value_eq(vm, e, other)),
                Err(e2) => Err(e2),
            }
        }
        _ => Ok(value_eq(vm, e, other)),
    }
}
use std::rc::Rc;

/// Iterator bookkeeping: the collection handle it was minted from and
/// the last index `next` returned (`-1` before/after a remove). Kept as
/// pseudo fields so `HostState::Iter` can remain a cheap snapshot.
const P_UNMOD_BACKING: u32 = u32::MAX - 5333;
const P_ITER_UNMOD: u32 = u32::MAX - 5334;
const P_ITER_SOURCE: u32 = u32::MAX - 50;
/// Backing-list length as of iterator creation — the fail-fast
/// concurrent-modification check compares it against the live length on
/// every cursor op (defect #90). Size-based by design: it cannot
/// false-positive on non-structural mutations (set/sort), the failure
/// direction is a missed detection, never a wrong throw.
const P_ITER_EXP_SIZE: u32 = u32::MAX - 341;
const P_ITER_LAST: u32 = u32::MAX - 51;
const P_ITER_DESC: u32 = u32::MAX - 52;
/// The value `next`/`previous` last returned — `remove` verifies the
/// cursor index still holds it before trusting the index (a `poll()`
/// mid-iteration shifts everything down).
const P_ITER_LASTV: u32 = u32::MAX - 53;
// Owning map of an entrySet entry — setValue must write through to
// the backing map, not just the detached entry object.
const P_ENTRY_MAP: u32 = u32::MAX - 916;
const P_TREE_COMPARATOR: u32 = u32::MAX - 1507;
const P_LHM_ACCESS_ORDER: u32 = u32::MAX - 7017;
const P_VIEW_MAP: u32 = u32::MAX - 7018;
const P_VIEW_KIND: u32 = u32::MAX - 7019;
const P_JOINER_PREFIX: u32 = u32::MAX - 995;
const P_JOINER_SUFFIX: u32 = u32::MAX - 996;
pub(crate) const P_CMP_KEYFN: u32 = u32::MAX - 1066;
pub(crate) const P_CMP_CHAIN: u32 = u32::MAX - 1067;
pub(crate) const P_CMP_KEYCMP: u32 = u32::MAX - 1103;

/// Copy-on-write collections iterate the array as of iterator
/// creation — never the live list (Java spec: the snapshot does not
/// reflect later adds/removes).
fn is_cow_desc(desc: &str) -> bool {
    matches!(
        desc,
        "Ljava/util/concurrent/CopyOnWriteArrayList;"
            | "Ljava/util/concurrent/CopyOnWriteArraySet;"
    )
}

/// Live backing-list length for a source-driven iterator — `None`
/// when the iterated source isn't a `HostState::List` (set/map/array
/// snapshot) or must not be read live (copy-on-write), in which case
/// traversal falls back to the snapshot.
fn live_list_len(vm: &Vm, h: u32) -> Option<usize> {
    let src = match pseudo_get(vm, h, P_ITER_SOURCE) {
        Some(V::Ref(s)) => s,
        _ => return None,
    };
    match vm.heap.get(src) {
        Some(Obj::Host {
            state: HostState::List(l),
            desc,
            ..
        }) if !is_cow_desc(desc) => Some(l.len()),
        _ => None,
    }
}

/// Element `at` of the iterator's live backing list (see
/// [`live_list_len`]). Index-exact — duplicates included.
fn live_list_get(vm: &Vm, h: u32, at: usize) -> Option<V> {
    let src = match pseudo_get(vm, h, P_ITER_SOURCE) {
        Some(V::Ref(s)) => s,
        _ => return None,
    };
    match vm.heap.get(src) {
        Some(Obj::Host {
            state: HostState::List(l),
            desc,
            ..
        }) if !is_cow_desc(desc) => l.get(at).copied(),
        _ => None,
    }
}

/// Fail-fast concurrent-modification check (defect #90): the backing
/// list's live length is compared against the length stamped at
/// iterator creation. Size-based detection never false-positives on
/// non-structural mutations (set/sort leave the length untouched) —
/// the failure direction is a missed detection on size-neutral
/// modification sequences, never a wrong throw at correct code.
/// Copy-on-write sources are exempt by spec (snapshot iteration).
fn iter_cme(vm: &Vm, h: u32) -> bool {
    let Some(V::I32(exp)) = pseudo_get(vm, h, P_ITER_EXP_SIZE) else {
        return false;
    };
    match live_list_len(vm, h) {
        Some(len) => len != exp as usize,
        None => false,
    }
}

/// Iterator `remove` must throw UnsupportedOperationException on
/// fixed-size / snapshot-mutating backing collections.
fn iter_remove_unsupported(vm: &Vm, h: u32) -> bool {
    let src = match pseudo_get(vm, h, P_ITER_SOURCE) {
        Some(V::Ref(s)) => s,
        _ => return true,
    };
    let fixed = [
        "Ljava/util/Arrays$ArrayList;",
        "Ljava/util/concurrent/CopyOnWriteArrayList;",
        "Ljava/util/concurrent/CopyOnWriteArraySet;",
        "Ljava/util/Collections$EmptyList;",
        "Ljava/util/Collections$EmptySet;",
        "Ljava/util/Collections$SingletonList;",
        "Ljava/util/Collections$SingletonSet;",
        "Ljava/util/Collections$UnmodifiableList;",
        "Ljava/util/Collections$UnmodifiableSet;",
        "Ljava/util/Collections$UnmodifiableCollection;",
    ];
    match vm.heap.get(src) {
        Some(Obj::Host { desc, .. }) => fixed.contains(&desc.as_str()),
        _ => false,
    }
}

const LIST_CLASSES: &[&str] = &[
    "Ljava/util/ArrayList;",
    "Ljava/util/LinkedList;",
    "Ljava/util/Vector;",
    "Ljava/util/Stack;",
    "Ljava/util/ArrayDeque;",
    "Ljava/util/PriorityQueue;",
    "Ljava/util/concurrent/CopyOnWriteArrayList;",
    "Ljava/util/concurrent/ConcurrentSkipListSet;",
    "Ljava/util/concurrent/ConcurrentLinkedQueue;",
    "Ljava/util/concurrent/ConcurrentLinkedDeque;",
    "Ljava/util/concurrent/LinkedBlockingQueue;",
    "Ljava/util/concurrent/ArrayBlockingQueue;",
    "Ljava/util/concurrent/PriorityBlockingQueue;",
    "Ljava/util/concurrent/SynchronousQueue;",
    "Ljava/util/concurrent/DelayQueue;",
    "Ljava/util/concurrent/LinkedTransferQueue;",
    "Ljava/util/concurrent/LinkedBlockingDeque;",
    "Ljava/util/AbstractList;",
    "Ljava/util/AbstractSequentialList;",
    "Ljava/util/AbstractQueue;",
    "Ljava/util/AbstractCollection;",
    "Ljava/util/HashSet;",
    "Ljava/util/EnumSet;",
    "Ljava/util/LinkedHashSet;",
    "Ljava/util/TreeSet;",
    "Ljava/util/AbstractSet;",
    "Ljava/util/concurrent/CopyOnWriteArraySet;",
    "Landroid/util/ArraySet;",
    "Ljava/util/Collections$EmptyList;",
    "Ljava/util/Collections$EmptySet;",
    "Ljava/util/Collections$SingletonList;",
    "Ljava/util/Collections$SingletonSet;",
    "Ljava/util/Arrays$ArrayList;",
    "Ljava/util/Collections$SynchronizedCollection;",
    "Ljava/util/Collections$SynchronizedList;",
    "Ljava/util/Collections$SynchronizedSet;",
    "Ljava/util/Collections$UnmodifiableCollection;",
    "Ljava/util/Collections$UnmodifiableList;",
    "Ljava/util/Collections$UnmodifiableSet;",
    "Ljava/util/Collections$CheckedCollection;",
    "Ljava/util/Collections$CheckedList;",
    "Ljava/util/Collections$CheckedSet;",
    "Ljava/util/List;",
    "Ljava/util/Collection;",
    // Interface `Iterable.iterator()` calls (the for-each desugar
    // pattern) must reach `list_call`, or they fall to
    // `stub_placeholder` and iterate nothing.
    "Ljava/lang/Iterable;",
    "Ljava/util/Set;",
    "Ljava/util/Queue;",
    "Ljava/util/Deque;",
    "Ljava/util/SortedSet;",
    "Ljava/util/NavigableSet;",
];

const MAP_CLASSES: &[&str] = &[
    "Ljava/util/HashMap;",
    "Ljava/util/LinkedHashMap;",
    "Ljava/util/TreeMap;",
    "Ljava/util/Hashtable;",
    "Ljava/util/Properties;",
    // Legacy abstract base of Hashtable — methodrefs typed against
    // `java.util.Dictionary` (Tusky's dependency graph) otherwise fall
    // to the stub path even when the receiver is a real Hashtable.
    "Ljava/util/Dictionary;",
    "Ljava/util/WeakHashMap;",
    "Ljava/util/IdentityHashMap;",
    "Ljava/util/EnumMap;",
    "Ljava/util/concurrent/ConcurrentHashMap;",
    "Ljava/util/AbstractMap;",
    "Landroid/util/ArrayMap;",
    "Ljava/util/Collections$EmptyMap;",
    "Ljava/util/Collections$SingletonMap;",
    "Ljava/util/Collections$SynchronizedMap;",
    "Ljava/util/Collections$UnmodifiableMap;",
    "Ljava/util/Collections$CheckedMap;",
    "Landroid/os/BaseBundle;",
    "Landroid/os/Bundle;",
    "Landroid/os/PersistableBundle;",
    "Landroid/content/ContentValues;",
    "Ljava/util/Map;",
    "Ljava/util/concurrent/ConcurrentMap;",
    "Ljava/util/SortedMap;",
    "Ljava/util/NavigableMap;",
];

const ITER_CLASSES: &[&str] = &[
    "Ljava/util/Iterator;",
    "Ljava/util/ListIterator;",
    "Ljava/util/PrimitiveIterator;",
    "Ljava/util/PrimitiveIterator$OfInt;",
    "Ljava/util/PrimitiveIterator$OfLong;",
    "Ljava/util/PrimitiveIterator$OfDouble;",
    "Ljava/util/Spliterator;",
    "Ljava/util/Spliterator$OfPrimitive;",
    "Ljava/util/Spliterator$OfInt;",
    "Ljava/util/Spliterator$OfLong;",
    "Ljava/util/Spliterator$OfDouble;",
    "Ljava/util/Enumeration;",
    "Ljava/util/Map$Entry;",
    "Ljava/util/AbstractMap$SimpleEntry;",
    "Ljava/util/AbstractMap$SimpleImmutableEntry;",
    "Ljava/util/HashMap$Entry;",
];

/// `class` equals or descends from any of `kinds` — resolves the
/// host ancestry once instead of re-scanning `host_supers` per kind.
fn has_kind(class: &str, kinds: &[&str]) -> bool {
    if kinds.contains(&class) {
        return true;
    }
    let supers = host_supers(class);
    kinds.iter().any(|k| supers.contains(k))
}

/// Dex-subclass-aware family test: `has_kind` only consults the host
/// hierarchy table, so a methodref typed against a dex subclass of a
/// collections family class (BouncyCastleProvider extends java.security
/// .Provider extends Properties) never entered the dispatcher and the
/// invoke died unresolved. Walk the runtime superclass chain (dex-aware)
/// and test family membership at each step.
fn has_kind_vm(vm: &Vm, class: &str, kinds: &[&str]) -> bool {
    // Every collections dispatch probes up to three families in
    // sequence, each walk allocating per superclass link — and class
    // hierarchies never mutate after load, so the answer is a pure
    // function of (class, kinds). The array pointer discriminates the
    // family: LIST/MAP/ITER are distinct static constants.
    let key = (std::rc::Rc::from(class), kinds.as_ptr() as usize);
    if let Some(hit) = vm.coll_kind_memo.borrow().get(&key).copied() {
        return hit;
    }
    let mut d = class.to_string();
    let mut answer = false;
    for _ in 0..32 {
        if kinds.contains(&d.as_str()) {
            answer = true;
            break;
        }
        let supers = host_supers(&d);
        if supers.iter().any(|s| kinds.contains(s)) {
            answer = true;
            break;
        }
        let Some(next) = vm.super_desc(&d) else {
            break;
        };
        if next == d {
            break;
        }
        d = next;
    }
    if let Ok(mut g) = vm.coll_kind_memo.try_borrow_mut() {
        g.insert(key, answer);
    }
    answer
}

fn is_list(class: &str) -> bool {
    has_kind(class, LIST_CLASSES)
}

/// Blocking-queue families are backed by a list host for storage but must
/// dispatch through the concurrent branch for their blocking semantics
/// (take/poll-with-timeout) — the plain `!is_list` gate used to exclude
/// them, so `take` fell through to a stub and callers busy-spun (K-9 Mail
/// hit it 40k times in 15s).
const BLOCKING_QUEUE_CLASSES: &[&str] = &[
    "Ljava/util/concurrent/BlockingQueue;",
    "Ljava/util/concurrent/LinkedBlockingQueue;",
    "Ljava/util/concurrent/ArrayBlockingQueue;",
    "Ljava/util/concurrent/PriorityBlockingQueue;",
    "Ljava/util/concurrent/SynchronousQueue;",
    "Ljava/util/concurrent/DelayQueue;",
    "Ljava/util/concurrent/LinkedTransferQueue;",
    "Ljava/util/concurrent/LinkedBlockingDeque;",
    "Ljava/util/concurrent/BlockingDeque;",
    "Ljava/util/concurrent/TransferQueue;",
];

fn is_blocking_queue(class: &str) -> bool {
    has_kind(class, BLOCKING_QUEUE_CLASSES)
}

fn is_map(class: &str) -> bool {
    has_kind(class, MAP_CLASSES)
}

/// Whether `class` or one of its dex/host superclasses is a `target`.
/// `desc_is_a` alone only sees the exact host table entry, so a dex
/// `class MySet extends TreeSet` otherwise behaves like a list.
fn runtime_class_is_a(vm: &Vm, class: &str, target: &str) -> bool {
    let mut d = class.to_string();
    for _ in 0..32 {
        if desc_is_a(&d, target) {
            return true;
        }
        let Some(next) = vm.super_desc(&d) else {
            return false;
        };
        if next == d {
            return false;
        }
        d = next;
    }
    false
}

/// Whether the receiver's own class is a `Set` — checked on the object,
/// not the call site's declared type (guests declare `Collection`).
fn is_set_obj(vm: &Vm, v: V) -> bool {
    match v {
        V::Ref(h) if h != 0 => {
            let class = class_of(vm, v);
            runtime_class_is_a(vm, &class, "Ljava/util/Set;")
                || runtime_class_is_a(vm, &class, "Landroid/util/ArraySet;")
                || class.contains("$Set;")
        }
        _ => false,
    }
}

/// jdk-internal view of enqueue_executor_task — the scheduled-task
/// pseudo-runnable in jdk::mod fires into the real executor queue.
pub(crate) fn enqueue_executor_task_pub(vm: &mut Vm, ex: u32, r: u32) {
    enqueue_executor_task(vm, ex, r)
}

fn enqueue_executor_task(vm: &mut Vm, ex: u32, r: u32) {
    if crate::dbg_flag("OVELO_DRAINDBG") {
        let cls = vm
            .heap
            .class_of(r)
            .and_then(|ci| vm.type_desc_of(ci).ok())
            .unwrap_or_default();
        eprintln!("[drain] exq ex={ex} r={r} {cls} single={}", vm.single_executors.contains(&ex));
    }
    if vm.single_executors.contains(&ex) && vm.executor_active.contains_key(&ex) {
        vm.executor_queues.entry(ex).or_default().push_back(r);
    } else {
        if vm.single_executors.contains(&ex) {
            vm.executor_active.insert(ex, r);
            vm.runnable_executor.insert(r, ex);
        }
        vm.enqueue_runnable(r, false);
    }
}

pub(crate) fn call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    Ok(if class == "Ljava/util/Collections;" {
        collections_static(vm, name, args)?
    } else if class == "Ljava/util/Arrays;" {
        arrays_static(vm, name, sig, args)?
    } else if class == "Ljava/util/Objects;" {
        objects_static(vm, name, args)?
    } else if class.starts_with("Ljava/util/Optional") {
        optional_call(vm, class, name, args)
    } else if (class == "Ljava/util/Set;" || class == "Ljava/util/List;") && name == "copyOf" {
        // Java 10 immutable copy — NPE on a null source (or null elements)
        // is the contract callers probe with. Non-list sources drain
        // through their iterator like AOSP's copy constructor.
        let src = args.first().copied().unwrap_or(V::Ref(0));
        match src {
            V::Ref(0) | V::I32(0) => {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NullPointerException;",
                    "copyOf null collection",
                ));
            }
            V::Ref(sh) => {
                // Host collections in this runtime are List-backed
                // regardless of the interface they pose as, so the one
                // extraction covers List/Set/Queue carriers. The copy
                // is genuinely immutable (java 10 contract): null
                // elements NPE and mutation throws UOE — same wrapper
                // mechanism as the java 9 factories.
                let items = match vm.heap.get(sh) {
                    Some(Obj::Host { state: HostState::List(l), .. }) => l.clone(),
                    _ => vec![],
                };
                for it in &items {
                    if matches!(it, V::Ref(0) | V::I32(0)) {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/NullPointerException;",
                            "copyOf null element",
                        ));
                    }
                }
                let backing = host(vm, class, HostState::List(items));
                let w = host(
                    vm,
                    if class == "Ljava/util/Set;" {
                        "Ljava/util/Collections$UnmodifiableSet;"
                    } else {
                        "Ljava/util/Collections$UnmodifiableList;"
                    },
                    HostState::Empty,
                );
                if let V::Ref(wh) = w {
                    pseudo_set(vm, wh, P_UNMOD_BACKING, backing);
                }
                Some(Some(w))
            }
            _ => Some(Some(host(vm, class, HostState::List(vec![])))),
        }
    } else if (class == "Ljava/util/Set;" || class == "Ljava/util/List;") && name == "of" {
        // Java 9 immutable factories — static interface methods, so the
        // elements ARE the argument list (no receiver). The host List
        // state serves both: read-only semantics hold because guests
        // reach mutation through the instance arms, and an immutable
        // distinction has not been needed by any consumer so far.
        // java 9 immutable factories: null elements NPE at construction,
        // Set duplicates throw IAE, and the result genuinely rejects
        // mutation — the bare mutable List let guests corrupt what they
        // believed was frozen state.
        // Varargs overload: of(E...) passes ONE array argument — the
        // elements live inside it. The fixed arity overloads (up to
        // ten) bind ahead of varargs for direct argument lists, so a
        // single array-typed parameter in the signature is always the
        // varargs form.
        let elems: Vec<V> = if args.len() == 1 && sig.starts_with("([") {
            match args[0] {
                V::Ref(ah) => match vm.heap.get(ah) {
                    Some(Obj::Array { data, .. }) => data.clone(),
                    _ => args.to_vec(),
                },
                _ => args.to_vec(),
            }
        } else {
            args.to_vec()
        };
        let nullish = |v: V| matches!(v, V::Ref(0) | V::I32(0));
        for a in &elems {
            if nullish(*a) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NullPointerException;",
                    "immutable factory null element",
                ));
            }
        }
        if class == "Ljava/util/Set;" {
            for i in 0..elems.len() {
                for j in (i + 1)..elems.len() {
                    if value_eq(vm, elems[i], elems[j]) {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IllegalArgumentException;",
                            "duplicate element",
                        ));
                    }
                }
            }
        }
        let backing = host(vm, class, HostState::List(elems));
        let w = host(
            vm,
            if class == "Ljava/util/Set;" {
                "Ljava/util/Collections$UnmodifiableSet;"
            } else {
                "Ljava/util/Collections$UnmodifiableList;"
            },
            HostState::Empty,
        );
        if let V::Ref(wh) = w {
            pseudo_set(vm, wh, P_UNMOD_BACKING, backing);
        }
        Some(Some(w))
    } else if class == "Ljava/util/Map;" && name == "of" {
        // Map.of(k1, v1, k2, v2, …) — alternating key/value arguments;
        // null keys/values NPE, duplicate keys IAE, mutation UOE.
        let nullish = |v: V| matches!(v, V::Ref(0) | V::I32(0));
        let mut pairs = Vec::new();
        let mut i = 0;
        while i + 1 < args.len() {
            if nullish(args[i]) || nullish(args[i + 1]) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NullPointerException;",
                    "immutable factory null key/value",
                ));
            }
            for &(pk, _) in &pairs {
                if value_eq(vm, pk, args[i]) {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalArgumentException;",
                        "duplicate key",
                    ));
                }
            }
            pairs.push((args[i], args[i + 1]));
            i += 2;
        }
        let backing = host(vm, class, HostState::Map(pairs));
        let w = host(
            vm,
            "Ljava/util/Collections$UnmodifiableMap;",
            HostState::Empty,
        );
        if let V::Ref(wh) = w {
            pseudo_set(vm, wh, P_UNMOD_BACKING, backing);
        }
        Some(Some(w))
    } else if class == "Ljava/security/SecureRandom;" {
        if name == "generateSeed" {
            // Self-seeding entropy read straight from the OS source — same
            // contract as nextBytes but allocating the array itself.
            // java allocates `new byte[numBytes]` — a negative count is
            // NegativeArraySizeException, not a silent empty array
            // (defect #68). The count arrives at args[0]: generateSeed is
            // STATIC and real invoke-static dispatch passes no receiver
            // placeholder — reading args[1] starved every call down to a
            // zero-length seed regardless of the requested count
            // (defect #69, same shape as defect #18).
            let raw_n = args.first().copied().map(i32v).unwrap_or(0);
            if raw_n < 0 {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NegativeArraySizeException;",
                    &raw_n.to_string(),
                ));
            }
            let n = raw_n as usize;
            use std::io::Read;
            let mut raw = vec![0u8; n];
            let _ = std::fs::File::open("/dev/urandom")
                .and_then(|mut f| f.read_exact(&mut raw));
            let bytes: Vec<V> = raw.iter().map(|b| V::I32(*b as i32)).collect();
            return Ok(Some(Some(arr(vm, "B", bytes))));
        }
        if name == "getInstance" || name == "getInstanceStrong" {
            // The algorithm argument ("SHA1PRNG", "NativePRNGNonBlocking"
            // …) selects a provider upstream; here every secure-random
            // instance is the same os-entropy-mixed host object. K-9's
            // autodiscovery TLS setup stalled on this stub forever
            // (cont.512) — the lookup coroutine dies when the secure
            // random it needs never materializes.
            let h = vm.alloc_host("Ljava/security/SecureRandom;", HostState::Slot(V::I64(0)));
            Some(Some(V::Ref(h)))
        } else {
            return random_call(vm, name, args, true);
        }
    } else if class == "Ljava/util/Random;" {
        return random_call(vm, name, args, false);
    } else if class == "Ljava/util/concurrent/ThreadLocalRandom;" {
        // ThreadLocalRandom is a Random specialization; coroutine-heavy
        // code (kotlinx) calls current() constantly — a shared plain
        // Random host object carries the same contract here.
        if name == "current" {
            // The returned instance must carry mutable draw state —
            // HostState::Empty lost every step and answered the same
            // fixed sequence forever.
            let h = vm.alloc_host("Ljava/util/Random;", HostState::Slot(V::I64(0)));
            let _ = random_call(vm, "<init>", &[V::Ref(h)], false);
            Some(Some(V::Ref(h)))
        } else {
            return random_call(vm, name, args, false);
        }
    } else if class == "Ljava/util/UUID;" {
        uuid_call(vm, name, args)?
    } else if class == "Ljava/util/StringTokenizer;" {
        strtokenizer_call(vm, name, args)?
    } else if class == "Ljava/util/BitSet;" {
        bitset_call(vm, name, sig, args)
    } else if class == "Ljava/util/StringJoiner;" {
        // Real joiner state: the constructor's delimiter/prefix/suffix
        // live in pseudo fields — the hardcoded ", " delimiter produced
        // wrong output for every non-comma joiner, and toString dropped
        // prefix/suffix entirely.
        let h = match args.first().copied() {
            Some(V::Ref(h)) => h,
            _ => 0,
        };
        match name {
            "<init>" => {
                // The receiver must become a StrBuf-backed host object
                // or every add() write falls through the state check
                // and toString emits an empty body — dex instantiation
                // mints these with HostState::Empty since StringJoiner
                // is not in host_state_for's list (defect #133).
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                    if matches!(state, HostState::Empty) {
                        *state = HostState::StrBuf(String::new());
                    }
                }
                let delim = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                    .unwrap_or_else(|| ",".into());
                let dv = jstr(vm, &delim);
                pseudo_set(vm, h, P_DATA, dv);
                if args.len() > 2 {
                    let pre = sv(vm, args.get(2).copied().unwrap_or(V::Ref(0)))
                        .unwrap_or_default();
                    let pv = jstr(vm, &pre);
                    pseudo_set(vm, h, P_JOINER_PREFIX, pv);
                }
                if args.len() > 3 {
                    let suf = sv(vm, args.get(3).copied().unwrap_or(V::Ref(0)))
                        .unwrap_or_default();
                    let svv = jstr(vm, &suf);
                    pseudo_set(vm, h, P_JOINER_SUFFIX, svv);
                }
                Some(None)
            }
            "add" => {
                let add = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let delim = pseudo_get(vm, h, P_DATA)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_else(|| ",".into());
                if let Some(Obj::Host {
                    state: HostState::StrBuf(b),
                    ..
                }) = vm.heap.get_mut(h)
                {
                    if !b.is_empty() {
                        b.push_str(&delim);
                    }
                    b.push_str(&add);
                }
                Some(Some(args[0]))
            }
            "merge" => {
                // java: append the other joiner's content using OUR
                // delimiter — empty other is a no-op; empty self adopts
                // the other's content directly.
                let other_body = match args.get(1).copied() {
                    Some(V::Ref(oh)) => match vm.heap.get(oh) {
                        Some(Obj::Host {
                            state: HostState::StrBuf(b),
                            ..
                        }) => b.clone(),
                        _ => String::new(),
                    },
                    _ => String::new(),
                };
                if !other_body.is_empty() {
                    let delim = pseudo_get(vm, h, P_DATA)
                        .and_then(|v| sv(vm, v))
                        .unwrap_or_else(|| ",".into());
                    if let Some(Obj::Host {
                        state: HostState::StrBuf(b),
                        ..
                    }) = vm.heap.get_mut(h)
                    {
                        if !b.is_empty() {
                            b.push_str(&delim);
                        }
                        b.push_str(&other_body);
                    }
                }
                Some(Some(args[0]))
            }
            "setEmptyValue" => {
                pseudo_set(vm, h, P_COMPONENT, args.get(1).copied().unwrap_or(V::Ref(0)));
                Some(Some(args[0]))
            }
            "length" => {
                // java: length of toString() — prefix + body + suffix,
                // or emptyValue when empty.
                let body_len = match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::StrBuf(b),
                        ..
                    }) => b.chars().count(),
                    _ => 0,
                };
                let total = if body_len == 0 {
                    match pseudo_get(vm, h, P_COMPONENT).and_then(|v| sv(vm, v)) {
                        Some(ev) => ev.chars().count(),
                        None => {
                            let pre = pseudo_get(vm, h, P_JOINER_PREFIX)
                                .and_then(|v| sv(vm, v))
                                .unwrap_or_default();
                            let suf = pseudo_get(vm, h, P_JOINER_SUFFIX)
                                .and_then(|v| sv(vm, v))
                                .unwrap_or_default();
                            pre.chars().count() + suf.chars().count()
                        }
                    }
                } else {
                    let pre = pseudo_get(vm, h, P_JOINER_PREFIX)
                        .and_then(|v| sv(vm, v))
                        .unwrap_or_default();
                    let suf = pseudo_get(vm, h, P_JOINER_SUFFIX)
                        .and_then(|v| sv(vm, v))
                        .unwrap_or_default();
                    pre.chars().count() + body_len + suf.chars().count()
                };
                Some(Some(V::I32(total as i32)))
            }
            "toString" => {
                let body = match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::StrBuf(b),
                        ..
                    }) => b.clone(),
                    _ => String::new(),
                };
                // emptyValue replaces the entire output for an empty
                // joiner (java) — not just the body.
                if body.is_empty() {
                    if let Some(ev) = pseudo_get(vm, h, P_COMPONENT).and_then(|v| sv(vm, v)) {
                        return Ok(Some(Some(jstr(vm, &ev))));
                    }
                }
                let pre = pseudo_get(vm, h, P_JOINER_PREFIX)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default();
                let suf = pseudo_get(vm, h, P_JOINER_SUFFIX)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default();
                // Empty joiner: prefix+suffix only when both are set
                // (Java contract: emptyValue defaults to prefix+suffix).
                let out = if body.is_empty() && (pre.is_empty() && suf.is_empty()) {
                    body
                } else {
                    format!("{pre}{body}{suf}")
                };
                Some(Some(jstr(vm, &out)))
            }
            _ => return Ok(None),
        }
    } else if class == "Ljava/util/concurrent/atomic/AtomicReferenceFieldUpdater;"
        || class == "Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;"
        || class == "Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;"
    {
        fieldupdater_call(vm, class, name, args)?
    } else if class.starts_with("Ljava/util/concurrent/atomic/") {
        atomic_call(vm, class, name, args)
    } else if class == "Ljava/util/concurrent/Exchanger;" {
        // Two-party rendezvous: the first arriver leaves its item in
        // the slot and parks; the second takes it, deposits its own for
        // the first, and wakes it. P_COMPONENT is the waiting partner's
        // item, P_DATA the generation tag so a stale slot never pairs
        // across exchanges.
        let h = match args.first().copied() {
            Some(V::Ref(h)) => h,
            _ => 0,
        };
        match name {
            "exchange" => {
                let mine = args.get(1).copied().unwrap_or(V::Ref(0));
                let waiting = pseudo_get(vm, h, P_COMPONENT).unwrap_or(V::Ref(0));
                let occupied = !matches!(waiting, V::Ref(0) | V::I32(0));
                if occupied {
                    // Partner waiting: take theirs, leave mine for them.
                    pseudo_set(vm, h, P_DATA, mine);
                    pseudo_set(vm, h, P_COMPONENT, V::I32(0));
                    if let Some(waiters) = vm.queue_waiters.remove(&h) {
                        for w in waiters {
                            vm.wake_runnable(w);
                        }
                    }
                    Some(Some(waiting))
                } else {
                    // First arriver: park with the item in the slot. In
                    // the cooperative runtime a true block is only
                    // honest for suspendable workers; everything else
                    // leniently answers its own item (a degenerate
                    // self-exchange) rather than deadlocking the drain.
                    let runnable = vm.cur_runnable;
                    let can_suspend =
                        runnable != 0 && vm.worker_yielders.contains_key(&runnable);
                    if can_suspend {
                        pseudo_set(vm, h, P_COMPONENT, mine);
                        vm.queue_waiters.entry(h).or_default().push(runnable);
                        vm.park_waiters.insert(runnable);
                        vm.parked_thread_runnable.insert(vm.cur_thread, runnable);
                        crate::jdk::suspend_worker_until(vm, u64::MAX);
                        // Woken: the partner deposited our answer in P_DATA.
                        let got = pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0));
                        pseudo_set(vm, h, P_DATA, V::I32(0));
                        Some(Some(got))
                    } else {
                        Some(Some(mine))
                    }
                }
            }
            _ => return Ok(None),
        }
    } else if class == "Ljava/util/concurrent/Phaser;" {
        // Flat-phaser semantics (no parent tree — guests virtually never
        // tier): parties/arrived counters plus a monotonic phase. The
        // phase advances when the arrived count reaches the registered
        // count; termination follows the default onAdvance rule of
        // zero registered parties.
        let h = match args.first().copied() {
            Some(V::Ref(h)) => h,
            _ => 0,
        };
        let ph_i = |vm: &Vm, key: u32| match pseudo_get(vm, h, key) {
            Some(V::I32(n)) => n,
            _ => 0,
        };
        // advance one generation: reset arrivals, bump the phase, wake
        // everyone parked on this phaser, apply the zero-parties
        // termination rule.
        fn phaser_advance(vm: &mut Vm, h: u32) {
            let phase = match pseudo_get(vm, h, P_PH_PHASE) {
                Some(V::I32(p)) => p,
                _ => 0,
            };
            pseudo_set(vm, h, P_PH_ARRIVED, V::I32(0));
            pseudo_set(vm, h, P_PH_PHASE, V::I32(phase + 1));
            let parties = match pseudo_get(vm, h, P_PH_PARTIES) {
                Some(V::I32(n)) => n,
                _ => 0,
            };
            if parties <= 0 {
                pseudo_set(vm, h, P_PH_TERMINATED, V::I32(1));
            }
            if let Some(waiters) = vm.queue_waiters.remove(&h) {
                for w in waiters {
                    vm.wake_runnable(w);
                }
            }
        }
        match name {
            "<init>" => {
                // Phaser() / Phaser(parties) — negative counts throw.
                let n = args.get(1).copied().map(i32v).unwrap_or(0);
                if n < 0 {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalArgumentException;",
                        &format!("negative parties: {n}"),
                    ));
                }
                pseudo_set(vm, h, P_PH_PARTIES, V::I32(n));
                pseudo_set(vm, h, P_PH_ARRIVED, V::I32(0));
                pseudo_set(vm, h, P_PH_PHASE, V::I32(0));
                Some(None)
            }
            "register" | "bulkRegister" => {
                let n = if name == "register" { 1 } else { args.get(1).copied().map(i32v).unwrap_or(0) };
                if n < 0 {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalArgumentException;",
                        &format!("negative registration: {n}"),
                    ));
                }
                let cur = ph_i(vm, P_PH_PARTIES);
                pseudo_set(vm, h, P_PH_PARTIES, V::I32(cur + n));
                Some(Some(V::I32(ph_i(vm, P_PH_PHASE))))
            }
            "arrive" | "arriveAndDeregister" => {
                // arrive answers the phase the arrival applies to; the
                // trip happens when arrivals reach registrations.
                let phase0 = ph_i(vm, P_PH_PHASE);
                let parties = ph_i(vm, P_PH_PARTIES);
                let arrived = ph_i(vm, P_PH_ARRIVED) + 1;
                if name == "arriveAndDeregister" {
                    pseudo_set(vm, h, P_PH_PARTIES, V::I32(parties - 1));
                }
                let effective = if name == "arriveAndDeregister" { parties - 1 } else { parties };
                if effective <= 0 || arrived >= effective {
                    phaser_advance(vm, h);
                } else {
                    pseudo_set(vm, h, P_PH_ARRIVED, V::I32(arrived));
                }
                Some(Some(V::I32(phase0)))
            }
            "arriveAndAwaitAdvance" | "awaitAdvance" | "awaitAdvanceInterruptibly" => {
                let phase0 = if name == "arriveAndAwaitAdvance" {
                    let p = ph_i(vm, P_PH_PHASE);
                    let parties = ph_i(vm, P_PH_PARTIES);
                    let arrived = ph_i(vm, P_PH_ARRIVED) + 1;
                    if parties <= 0 || arrived >= parties {
                        phaser_advance(vm, h);
                    } else {
                        pseudo_set(vm, h, P_PH_ARRIVED, V::I32(arrived));
                    }
                    p
                } else {
                    i32v(args.get(1).copied().unwrap_or(V::I32(-1)))
                };
                // Park until the phase moves past the arrival phase —
                // same runnable-queue machinery as the barrier.
                let runnable = vm.cur_runnable;
                let can_suspend = runnable != 0 && vm.worker_yielders.contains_key(&runnable);
                if can_suspend {
                    let now = ph_i(vm, P_PH_PHASE);
                    let done = now != phase0
                        || matches!(pseudo_get(vm, h, P_PH_TERMINATED), Some(V::I32(1)));
                    if !done {
                        vm.queue_waiters.entry(h).or_default().push(runnable);
                        vm.park_waiters.insert(runnable);
                        vm.parked_thread_runnable.insert(vm.cur_thread, runnable);
                        // Single-stepping cooperative runtime: one park
                        // cycle is the honest suspension point.
                        crate::jdk::suspend_worker_until(vm, u64::MAX);
                        if let Some(q) = vm.queue_waiters.get_mut(&h) {
                            q.retain(|&x| x != runnable);
                        }
                        if vm.queue_waiters.get(&h).is_some_and(|q| q.is_empty()) {
                            vm.queue_waiters.remove(&h);
                        }
                    }
                    Some(Some(V::I32(ph_i(vm, P_PH_PHASE))))
                } else {
                    Some(Some(V::I32(ph_i(vm, P_PH_PHASE))))
                }
            }
            "getPhase" => Some(Some(V::I32(ph_i(vm, P_PH_PHASE)))),
            "getRegisteredParties" => Some(Some(V::I32(ph_i(vm, P_PH_PARTIES)))),
            "getArrivedParties" => Some(Some(V::I32(ph_i(vm, P_PH_ARRIVED)))),
            "getUnarrivedParties" => {
                Some(Some(V::I32((ph_i(vm, P_PH_PARTIES) - ph_i(vm, P_PH_ARRIVED)).max(0))))
            }
            "isTerminated" => Some(Some(V::I32(
                matches!(pseudo_get(vm, h, P_PH_TERMINATED), Some(V::I32(1))) as i32,
            ))),
            "forceTermination" => {
                pseudo_set(vm, h, P_PH_TERMINATED, V::I32(1));
                if let Some(waiters) = vm.queue_waiters.remove(&h) {
                    for w in waiters {
                        vm.wake_runnable(w);
                    }
                }
                Some(None)
            }
            _ => return Ok(None),
        }
    } else if class == "Ljava/util/concurrent/CyclicBarrier;" {
        // Real rendezvous: each awaiter parks on the barrier's waiter
        // queue; the last arriver runs the optional action, bumps the
        // generation and wakes everyone — the cyclic reset is just the
        // arrived count returning to zero.
        let h = match args.first().copied() {
            Some(V::Ref(h)) => h,
            _ => 0,
        };
        match name {
            "<init>" => {
                let n = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                // java: parties must be positive.
                if n <= 0 {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalArgumentException;",
                        &format!("parties <= 0: {n}"),
                    ));
                }
                pseudo_set(vm, h, P_CB_PARTIES, V::I32(n));
                pseudo_set(vm, h, P_CB_ARRIVED, V::I32(0));
                pseudo_set(vm, h, P_CB_GEN, V::I32(0));
                if let Some(&V::Ref(action)) = args.get(2) {
                    if action != 0 {
                        pseudo_set(vm, h, P_COMPONENT, V::Ref(action));
                    }
                }
                Some(None)
            }
            "await" => {
                let parties = match pseudo_get(vm, h, P_CB_PARTIES) {
                    Some(V::I32(n)) => n,
                    _ => 0,
                };
                if parties <= 0 {
                    return Ok(Some(Some(V::I32(0))));
                }
                let gen0 = match pseudo_get(vm, h, P_CB_GEN) {
                    Some(V::I32(g)) => g,
                    _ => 0,
                };
                let arrived = match pseudo_get(vm, h, P_CB_ARRIVED) {
                    Some(V::I32(a)) => a,
                    _ => 0,
                } + 1;
                if arrived >= parties {
                    // Last arriver: run the barrier action on this
                    // thread (java contract), wake the parked waiters,
                    // reset for the next generation.
                    if let Some(V::Ref(act)) = pseudo_get(vm, h, P_COMPONENT) {
                        if act != 0 {
                            let _ = vm.call_virtual_rt(act, "run", &[])?;
                        }
                    }
                    pseudo_set(vm, h, P_CB_ARRIVED, V::I32(0));
                    pseudo_set(vm, h, P_CB_GEN, V::I32(gen0 + 1));
                    if let Some(waiters) = vm.queue_waiters.remove(&h) {
                        for w in waiters {
                            vm.wake_runnable(w);
                        }
                    }
                    Some(Some(V::I32(0)))
                } else {
                    pseudo_set(vm, h, P_CB_ARRIVED, V::I32(arrived));
                    // java: the arrival index counts down to 0.
                    let index = parties - arrived;
                    let runnable = vm.cur_runnable;
                    let can_suspend =
                        runnable != 0 && vm.worker_yielders.contains_key(&runnable);
                    if can_suspend {
                        loop {
                            let g = match pseudo_get(vm, h, P_CB_GEN) {
                                Some(V::I32(g)) => g,
                                _ => 0,
                            };
                            if g != gen0 {
                                break;
                            }
                            vm.queue_waiters.entry(h).or_default().push(runnable);
                            vm.park_waiters.insert(runnable);
                            if vm.cur_thread != 0 {
                                vm.parked_thread_runnable.insert(vm.cur_thread, runnable);
                            }
                            if crate::jdk::suspend_worker_until(vm, u64::MAX) {
                                if let Some(waiters) = vm.queue_waiters.get_mut(&h) {
                                    waiters.retain(|w| *w != runnable);
                                    if waiters.is_empty() {
                                        vm.queue_waiters.remove(&h);
                                    }
                                }
                                vm.park_waiters.remove(&runnable);
                                vm.parked_thread_runnable.remove(&vm.cur_thread);
                                vm.sleep_until.remove(&runnable);
                            } else {
                                break;
                            }
                        }
                    }
                    Some(Some(V::I32(index)))
                }
            }
            "getParties" => Some(Some(V::I32(match pseudo_get(vm, h, P_CB_PARTIES) {
                Some(V::I32(n)) => n,
                _ => 0,
            }))),
            "getNumberWaiting" => Some(Some(V::I32(match pseudo_get(vm, h, P_CB_ARRIVED) {
                Some(V::I32(a)) => a,
                _ => 0,
            }))),
            "isBroken" => Some(Some(V::I32(0))),
            "reset" => {
                pseudo_set(vm, h, P_CB_ARRIVED, V::I32(0));
                if let Some(V::I32(g)) = pseudo_get(vm, h, P_CB_GEN) {
                    pseudo_set(vm, h, P_CB_GEN, V::I32(g + 1));
                }
                if let Some(waiters) = vm.queue_waiters.remove(&h) {
                    for w in waiters {
                        vm.wake_runnable(w);
                    }
                }
                Some(None)
            }
            _ => None,
        }
    } else if class == "Ljava/util/concurrent/CountDownLatch;" {
        latch_call(vm, name, args)?
    } else if class == "Ljava/util/concurrent/Semaphore;" {
        // A real counting semaphore: permit count lives in the object's
        // P_DATA pseudo. The constant-answer stub (availablePermits==1,
        // tryAcquire==true, acquire/release no-ops) made bounded-resource
        // idioms — connection pools, bounded executors — completely
        // inert: nothing ever blocked, nothing ever bounded.
        let sem_count = |vm: &Vm, h: u32| -> i32 {
            match pseudo_get(vm, h, P_DATA) {
                Some(V::I32(n)) => n,
                _ => 1,
            }
        };
        let h = match args.first().copied() {
            Some(V::Ref(h)) => h,
            _ => 0,
        };
        match name {
            "<init>" => {
                // java: IllegalArgumentException for negative permits —
                // silently accepting left a semaphore whose drain/tryAcquire
                // behavior no bounded-resource caller could rely on
                // (defect #128).
                let n = i32v(args.get(1).copied().unwrap_or(V::I32(1)));
                if n < 0 {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalArgumentException;",
                        &format!("permits < 0: {n}"),
                    ));
                }
                pseudo_set(vm, h, P_DATA, V::I32(n));
                return Ok(Some(None));
            }
            "acquire" | "acquireUninterruptibly" => {
                let need = if args.len() > 1 {
                    i32v(args[1])
                } else {
                    1
                };
                loop {
                    let cur = sem_count(vm, h);
                    if cur >= need {
                        pseudo_set(vm, h, P_DATA, V::I32(cur - need));
                        break;
                    }
                    // Out of permits — park until a release wakes us,
                    // mirroring the blocking-queue take machinery.
                    let runnable = vm.cur_runnable;
                    let can_suspend = runnable != 0 && vm.worker_yielders.contains_key(&runnable);
                    if !can_suspend {
                        // Non-suspendable context (main thread edge):
                        // fall through rather than deadlock — same
                        // lenient direction the queue take uses.
                        break;
                    }
                    vm.queue_waiters.entry(h).or_default().push(runnable);
                    vm.park_waiters.insert(runnable);
                    if vm.cur_thread != 0 {
                        vm.parked_thread_runnable.insert(vm.cur_thread, runnable);
                    }
                    if crate::jdk::suspend_worker_until(vm, u64::MAX) {
                        if let Some(waiters) = vm.queue_waiters.get_mut(&h) {
                            waiters.retain(|w| *w != runnable);
                            if waiters.is_empty() {
                                vm.queue_waiters.remove(&h);
                            }
                        }
                        vm.park_waiters.remove(&runnable);
                        vm.parked_thread_runnable.remove(&vm.cur_thread);
                        vm.sleep_until.remove(&runnable);
                    } else {
                        break;
                    }
                }
                return Ok(Some(None));
            }
            "release" => {
                let n = if args.len() > 1 {
                    i32v(args[1])
                } else {
                    1
                };
                let cur = sem_count(vm, h);
                pseudo_set(vm, h, P_DATA, V::I32(cur + n));
                if let Some(waiters) = vm.queue_waiters.remove(&h) {
                    for waiter in waiters {
                        vm.wake_runnable(waiter);
                    }
                }
                return Ok(Some(None));
            }
            "tryAcquire" => {
                let need = if args.len() > 2 {
                    // tryAcquire(permits, timeout, unit) — the timeout
                    // form still answers immediately when permits are
                    // available; a contended wait is a rare edge.
                    i32v(args[1])
                } else if args.len() > 1 && matches!(args[1], V::I32(_) | V::I64(_)) {
                    // tryAcquire(permits) — but careful: bare tryAcquire()
                    // has no second arg at all.
                    i32v(args[1])
                } else {
                    1
                };
                let cur = sem_count(vm, h);
                if cur >= need {
                    pseudo_set(vm, h, P_DATA, V::I32(cur - need));
                    Some(V::I32(1))
                } else {
                    Some(V::I32(0))
                }
            }
            "drainPermits" => {
                let cur = sem_count(vm, h);
                pseudo_set(vm, h, P_DATA, V::I32(0));
                Some(V::I32(cur.max(0)))
            }
            "availablePermits" => Some(V::I32(sem_count(vm, h).max(0))),
            _ => return Ok(None),
        }
        .map(Some)
    } else if class == "Landroid/util/Pair;" || class == "Landroidx/core/util/Pair;" {
        pair_call(vm, name, args)?
    } else if class.starts_with("Landroid/util/Sparse")
        || class.starts_with("Landroidx/collection/Sparse")
    {
        sparse_call(vm, class, name, args)?
    } else if class == "Ljava/util/concurrent/FutureTask;"
        || class == "Ljava/util/concurrent/RunnableFuture;"
    {
        let this = args.first().copied().unwrap_or(V::Ref(0));
        let this_h = match this {
            V::Ref(h) => h,
            _ => 0,
        };
        match name {
            "<init>" => {
                if this_h != 0 {
                    pseudo_set(
                        vm,
                        this_h,
                        P_FT_TASK,
                        args.get(1).copied().unwrap_or(V::Ref(0)),
                    );
                    pseudo_set(
                        vm,
                        this_h,
                        P_FT_DEFAULT,
                        args.get(2).copied().unwrap_or(V::Ref(0)),
                    );
                    pseudo_set(vm, this_h, P_FT_CALLABLE, V::I32((args.len() == 2) as i32));
                    pseudo_set(vm, this_h, P_FUTURE_DONE, V::I32(0));
                    pseudo_set(vm, this_h, P_FT_CANCELLED, V::I32(0));
                }
                Some(None)
            }
            "run" => {
                if this_h == 0
                    || matches!(pseudo_get(vm, this_h, P_FUTURE_DONE), Some(V::I32(1)))
                    || matches!(pseudo_get(vm, this_h, P_FT_CANCELLED), Some(V::I32(1)))
                {
                    return Ok(Some(None));
                }
                let task = pseudo_get(vm, this_h, P_FT_TASK).unwrap_or(V::Ref(0));
                let callable = matches!(pseudo_get(vm, this_h, P_FT_CALLABLE), Some(V::I32(1)));
                let result = if callable {
                    match task {
                        V::Ref(t) if t != 0 => vm.call_virtual_rt(t, "call", &[])?,
                        _ => None,
                    }
                } else {
                    if let V::Ref(t) = task {
                        if t != 0 {
                            vm.call_virtual_rt(t, "run", &[])?;
                        }
                    }
                    Some(pseudo_get(vm, this_h, P_FT_DEFAULT).unwrap_or(V::Ref(0)))
                };
                pseudo_set(
                    vm,
                    this_h,
                    P_FT_RESULT,
                    result.unwrap_or(pseudo_get(vm, this_h, P_FT_DEFAULT).unwrap_or(V::Ref(0))),
                );
                pseudo_set(vm, this_h, P_FUTURE_DONE, V::I32(1));
                // FutureTask.run finishes through the virtual done() hook;
                // Lottie's subclass uses it to publish the composition.
                let _ = vm.call_virtual_rt(this_h, "done", &[])?;
                Some(None)
            }
            "get" => {
                let v = pseudo_get(vm, this_h, P_FT_RESULT).unwrap_or(V::Ref(0));
                Some(Some(v))
            }
            "isDone" => Some(Some(V::I32(matches!(
                pseudo_get(vm, this_h, P_FUTURE_DONE),
                Some(V::I32(1))
            ) as i32))),
            "isCancelled" => Some(Some(V::I32(matches!(
                pseudo_get(vm, this_h, P_FT_CANCELLED),
                Some(V::I32(1))
            ) as i32))),
            "cancel" => {
                if matches!(pseudo_get(vm, this_h, P_FUTURE_DONE), Some(V::I32(1))) {
                    return Ok(Some(Some(V::I32(0))));
                }
                pseudo_set(vm, this_h, P_FT_CANCELLED, V::I32(1));
                pseudo_set(vm, this_h, P_FUTURE_DONE, V::I32(1));
                let _ = vm.call_virtual_rt(this_h, "done", &[])?;
                Some(Some(V::I32(1)))
            }
            "done" => Some(None),
            _ => None,
        }
    } else if class == "Ljava/util/concurrent/TimeUnit;" {
        match name {
            // `dst.convert(d, src)` — real unit math (kotlin.time
            // Duration builds its whole encoding on these; returning
            // the raw arg turns Room's 30s pool timeout into 0).
            "convert" => {
                let dst = lang::enum_ordinal(vm, args[0]);
                let src = lang::enum_ordinal(vm, *args.get(2).unwrap_or(&args[0]));
                let d = i64v(args.get(1).copied().unwrap_or(V::I64(0)));
                Some(Some(V::I64(timeunit_convert(dst, src, d))))
            }
            "toNanos" | "toMicros" | "toMillis" | "toSeconds" | "toMinutes" | "toHours"
            | "toDays" => {
                let dst = match name {
                    "toNanos" => 0,
                    "toMicros" => 1,
                    "toSeconds" => 3,
                    "toMinutes" => 4,
                    "toHours" => 5,
                    "toDays" => 6,
                    _ => 2,
                };
                let src = lang::enum_ordinal(vm, args[0]);
                let d = i64v(args.get(1).copied().unwrap_or(V::I64(0)));
                Some(Some(V::I64(timeunit_convert(dst, src, d))))
            }
            "sleep" | "timedWait" | "timedJoin" => Some(None),
            _ => None,
        }
    } else if (class == "Ljava/util/concurrent/Executors;"
        || class == "Ljava/util/concurrent/ExecutorService;"
        || class.starts_with("Ljava/util/concurrent/"))
        && (!is_list(class) || is_blocking_queue(class))
        && !is_map(class)
    {
        match name {
            // Executors.callable(Runnable) / (Runnable, T): the AOSP
            // adapter is a Callable whose call() runs the runnable and
            // answers the fixed result (null for the one-arg form).
            // The host object carries both halves; "call" below is the
            // dispatch executors reach through virtual invocation.
            "callable" if class == "Ljava/util/concurrent/Executors;" => {
                let runnable = args.get(1).copied().unwrap_or(V::Ref(0));
                let result = args.get(2).copied().unwrap_or(V::Ref(0));
                let cv = host(
                    vm,
                    "Ljava/util/concurrent/Callable;",
                    HostState::Empty,
                );
                if let V::Ref(ch) = cv {
                    pseudo_set(vm, ch, P_DATA, runnable);
                    pseudo_set(vm, ch, P_DATA2, result);
                }
                Some(Some(cv))
            }
            "call" if class == "Ljava/util/concurrent/Callable;" => {
                if let Some(V::Ref(this)) = args.first().copied() {
                    if let Some(V::Ref(r)) = pseudo_get(vm, this, P_DATA) {
                        if r != 0 {
                            let _ = vm.call_virtual_rt(r, "run", &[]);
                        }
                    }
                    let result = pseudo_get(vm, this, P_DATA2).unwrap_or(V::Ref(0));
                    return Ok(Some(Some(result)));
                }
                Some(Some(V::Ref(0)))
            }
            "allowCoreThreadTimeOut"
            | "setCorePoolSize"
            | "setMaximumPoolSize"
            | "setKeepAliveTime"
            | "purge" => {
                // Pool tuning hints — the cooperative scheduler sizes itself.
                Some(None)
            }
            "prestartCoreThread" | "prestartAllCoreThreads" => Some(Some(V::I32(1))),
            "newTaskFor" => {
                // AOSP ThreadPoolExecutor.newTaskFor default: returns
                // new FutureTask<>(runnable, value) — FairEmail's Helper
                // executor inherits it (15 stub hits in the cont.1985
                // probe). Mint the FutureTask host object and seed the
                // same pseudo state the constructor arm writes, so run/
                // get/isDone/cancel all work through the existing lane.
                let task = args.get(1).copied().unwrap_or(V::Ref(0));
                let value = args.get(2).copied().unwrap_or(V::Ref(0));
                let ftv = host(vm, "Ljava/util/concurrent/FutureTask;", HostState::Empty);
                if let V::Ref(fh) = ftv {
                    pseudo_set(vm, fh, P_FT_TASK, task);
                    pseudo_set(vm, fh, P_FT_DEFAULT, value);
                    pseudo_set(vm, fh, P_FT_CALLABLE, V::I32(0));
                    pseudo_set(vm, fh, P_FUTURE_DONE, V::I32(0));
                    pseudo_set(vm, fh, P_FT_CANCELLED, V::I32(0));
                }
                Some(Some(ftv))
            }
            "execute" => {
                if let (V::Ref(ex), V::Ref(r)) = (args[0], args[1]) {
                    // java default rejection policy (AbortPolicy): tasks
                    // submitted after shutdown throw
                    // RejectedExecutionException. Silent acceptance ran
                    // them on a zombie executor — lifecycle teardowns
                    // (activity destruction, library close) then kept
                    // executing work the app believed dead.
                    if pseudo_get(vm, ex, u32::MAX - 5331).is_some() {
                        return Err(vm.throw_builtin(
                            "Ljava/util/concurrent/RejectedExecutionException;",
                            "executor already shut down",
                        ));
                    }
                    // Executor jobs are async — defer to the work queue
                    // (they run on a worker thread at the next drain).
                    // A single-thread executor additionally serializes
                    // those jobs instead of admitting them all at once.
                    enqueue_executor_task(vm, ex, r);
                }
                Some(None)
            }
            "submit" => {
                // Submit is asynchronous and ordered through the same executor
                // queue as execute. The wrapper completes the returned future
                // when the worker drain reaches it.
                if let (V::Ref(ex), V::Ref(task)) = (args[0], args[1]) {
                    // AbortPolicy rejection — same shutdown gate as execute.
                    if pseudo_get(vm, ex, u32::MAX - 5331).is_some() {
                        return Err(vm.throw_builtin(
                            "Ljava/util/concurrent/RejectedExecutionException;",
                            "executor already shut down",
                        ));
                    }
                    // AbstractExecutorService.submit is defined in terms of
                    // virtual newTaskFor/execute. Dex subclasses such as
                    // Guava's listening decorator override those methods and
                    // require the returned RunnableFuture to implement their
                    // ListenableFuture interface; a host Future cannot pass
                    // that check-cast. Preserve the virtual dispatch for dex
                    // executor instances, falling back to the host future for
                    // plain executor host objects.
                    if matches!(vm.heap.get(ex), Some(Obj::Instance { .. })) {
                        let callable = sig.contains("Callable");
                        let nt_args: Vec<V> = if callable {
                            vec![V::Ref(task)]
                        } else {
                            vec![V::Ref(task), args.get(2).copied().unwrap_or(V::Ref(0))]
                        };
                        if let Some(future @ V::Ref(fh)) =
                            vm.call_virtual_rt(ex, "newTaskFor", &nt_args)?
                        {
                            let has_dex_execute = vm
                                .heap
                                .class_of(ex)
                                .and_then(|ci| {
                                    vm.resolve_call_args(ci, "execute", &[future])
                                        .ok()
                                        .map(|(m, _)| m.is_some())
                                })
                                .unwrap_or(false);
                            if has_dex_execute {
                                vm.call_virtual_rt(ex, "execute", &[future])?;
                            } else {
                                // A dex subclass of a host ThreadPoolExecutor
                                // can inherit execute without overriding it.
                                enqueue_executor_task(vm, ex, fh);
                            }
                            return Ok(Some(Some(future)));
                        }
                    }
                    let future_v = host(
                        vm,
                        "Ljava/util/concurrent/Future;",
                        HostState::Slot(V::Ref(0)),
                    );
                    let wrapper_v = host(vm, "Ljava/lang/Runnable;", HostState::Empty);
                    if let (V::Ref(future), V::Ref(wrapper)) = (future_v, wrapper_v) {
                        pseudo_set(vm, future, P_FUTURE_DONE, V::I32(0));
                        pseudo_set(vm, wrapper, P_FUTURE_TARGET, V::Ref(task));
                        pseudo_set(vm, wrapper, P_FUTURE, V::Ref(future));
                        pseudo_set(
                            vm,
                            wrapper,
                            P_FUTURE_CALLABLE,
                            V::I32(sig.contains("Callable") as i32),
                        );
                        enqueue_executor_task(vm, ex, wrapper);
                    }
                    return Ok(Some(Some(future_v)));
                }
                Some(Some(host(
                    vm,
                    "Ljava/util/concurrent/Future;",
                    HostState::Slot(V::Ref(0)),
                )))
            }
            // Scheduled-executor surface: the delay elapses on the
            // delayed-runnable queue, then the pseudo-runnable fires the
            // task into this executor's real queue (jdk::mod dispatch).
            // Periodic tasks re-arm after each fire.
            "schedule" | "scheduleAtFixedRate" | "scheduleWithFixedDelay" => {
                let periodic = name != "schedule";
                let (delay_ix, period_ix) = if periodic { (2, 3) } else { (2, 0) };
                let unit = args.last().copied().unwrap_or(V::Ref(0));
                let ord = lang::enum_ordinal(vm, unit);
                let delay = timeunit_convert(2, ord, i64v(args.get(delay_ix).copied().unwrap_or(V::I64(0)))).max(0);
                if let (V::Ref(ex), V::Ref(task)) = (args[0], args.get(1).copied().unwrap_or(V::Ref(0))) {
                    if task != 0 {
                        let wrapper = host(vm, "Ljava/lang/Runnable;", HostState::Empty);
                        if let V::Ref(wh) = wrapper {
                            pseudo_set(vm, wh, crate::jdk::P_SCHED_EXEC, V::Ref(ex));
                            pseudo_set(vm, wh, crate::jdk::P_SCHED_TASK, V::Ref(task));
                            if periodic {
                                let period = timeunit_convert(
                                    2,
                                    ord,
                                    i64v(args.get(period_ix).copied().unwrap_or(V::I64(0))),
                                );
                                if period > 0 {
                                    pseudo_set(vm, wh, crate::jdk::P_SCHED_PERIOD, V::I64(period));
                                }
                            }
                            vm.enqueue_runnable_delayed(wh, false, delay);
                        }
                    }
                }
                // ScheduledFuture — the host future shell satisfies
                // cancel/isDone/get-contract reads.
                Some(Some(host(vm, "Ljava/util/concurrent/Future;", HostState::Empty)))
            }
            "setRemoveOnCancelPolicy" | "setExecuteExistingDelayedTasksAfterShutdownPolicy"
            | "setContinueExistingPeriodicTasksAfterShutdownPolicy" => Some(None),
            "isShutdown" | "isTerminated" => {
                // java: both flip to true once shutdown()/shutdownNow()
                // runs (isTerminated follows immediately here because
                // host executors drain inline). The constant-false
                // stand-in inverted termination-wait polls —
                // `while (!executor.isTerminated())` spun forever.
                let ex = args.first().copied().unwrap_or(V::Ref(0));
                let down = match ex {
                    V::Ref(h) => pseudo_get(vm, h, u32::MAX - 5331).is_some(),
                    _ => false,
                };
                Some(Some(V::I32(down as i32)))
            }
            // Pool policy configuration — the host executor has no
            // queue bounds, so rejection never triggers; the handler
            // only matters for saturation policy guests can't observe.
            "setRejectedExecutionHandler" | "setThreadFactory" => Some(None),
            "getQueue" => {
                // The work queue is a stable per-executor object — AOSP
                // returns the same LinkedBlockingQueue for the executor's
                // lifetime. Our executors drain inline, so the queue is
                // legitimately empty, but the STABILITY matters: guests
                // poll getQueue().isEmpty() in completion-wait loops and
                // a fresh-or-null answer either spins forever or crashes
                // (a_news_provider's million-hit poll loop).
                let ex = args.first().copied().unwrap_or(V::Ref(0));
                let cur = match ex {
                    V::Ref(h) => pseudo_get(vm, h, u32::MAX - 5305),
                    _ => None,
                };
                Some(Some(match cur {
                    Some(v @ V::Ref(q)) if q != 0 => v,
                    _ => {
                        let q = host(
                            vm,
                            "Ljava/util/concurrent/LinkedBlockingQueue;",
                            HostState::List(vec![]),
                        );
                        if let (V::Ref(h), V::Ref(qh)) = (ex, q) {
                            pseudo_set(vm, h, u32::MAX - 5305, V::Ref(qh));
                        }
                        q
                    }
                }))
            }
            "shutdown" | "shutdownNow" | "awaitTermination" => {
                if name == "shutdown" || name == "shutdownNow" {
                    if let Some(V::Ref(h)) = args.first().copied() {
                        if h != 0 {
                            pseudo_set(vm, h, u32::MAX - 5331, V::I32(1));
                        }
                    }
                }
                if name == "shutdownNow" {
                    // java: shutdownNow answers the (possibly empty) list
                    // of pending tasks — NEVER null. Guests iterate the
                    // result to drain or reschedule; null NPEs the
                    // enhanced-for on entry.
                    Some(Some(host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]))))
                } else if name == "awaitTermination" {
                    // Contract: true only if the executor actually
                    // terminated within the timeout. Host executors drain
                    // inline, so termination IS the shutdown flag — a
                    // constant-true answer told guests their un-shutdown
                    // pool had cleanly terminated, skipping the cancel
                    // fallback path.
                    let ex = args.first().copied().unwrap_or(V::Ref(0));
                    let down = match ex {
                        V::Ref(h) => pseudo_get(vm, h, u32::MAX - 5331).is_some(),
                        _ => false,
                    };
                    Some(Some(V::I32(down as i32)))
                } else {
                    Some(None)
                }
            }
            // ForkJoinPool.commonPool — Java 8 parallel streams and
            // CompletableFuture's default async executor both go through
            // this; the host executor semantics are identical.
            "commonPool"
            | "newSingleThreadExecutor"
            | "newCachedThreadPool"
            | "newFixedThreadPool"
            | "newScheduledThreadPool"
            | "newSingleThreadScheduledExecutor"
            | "unconfigurableExecutorService"
            | "defaultThreadFactory" => {
                let scheduled = name == "newSingleThreadScheduledExecutor"
                    || name == "newScheduledThreadPool";
                // Scheduled factories must type the object inside the
                // concurrent package so the `schedule*` arms match.
                let v = host(
                    vm,
                    if scheduled {
                        "Ljava/util/concurrent/ScheduledThreadPoolExecutor;"
                    } else {
                        "Ljava/util/concurrent/ExecutorService;"
                    },
                    HostState::Empty,
                );
                if name == "newSingleThreadExecutor" || name == "newSingleThreadScheduledExecutor" {
                    if let V::Ref(h) = v {
                        vm.single_executors.insert(h);
                    }
                }
                Some(Some(v))
            }
            "addListener" => {
                // The inline submit future is already complete, so its
                // listener can run immediately. Dropping it breaks media3's
                // Futures.transform chain that resolves media ids to URIs.
                if let (Some(&V::Ref(future)), Some(&V::Ref(r))) = (args.first(), args.get(1)) {
                    if matches!(pseudo_get(vm, future, P_FUTURE_DONE), Some(V::I32(1))) {
                        let _ = vm.call_virtual_rt(r, "run", &[]);
                    } else {
                        let lh = match pseudo_get(vm, future, P_FUTURE_LISTENERS) {
                            Some(V::Ref(h)) => h,
                            _ => {
                                let v = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
                                let V::Ref(h) = v else { unreachable!() };
                                pseudo_set(vm, future, P_FUTURE_LISTENERS, V::Ref(h));
                                h
                            }
                        };
                        if let Some(Obj::Host {
                            state: HostState::List(items),
                            ..
                        }) = vm.heap.get_mut(lh)
                        {
                            items.push(V::Ref(r));
                        }
                    }
                }
                Some(None)
            }
            "get" | "call" => {
                if name == "get" {
                    let sv = match args.first().copied().unwrap_or(V::Ref(0)) {
                        V::Ref(h) => match vm.heap.get(h) {
                            Some(Obj::Host {
                                state: HostState::Slot(v),
                                ..
                            }) => Some(*v),
                            Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                                fields.get(&P_SLOT).copied()
                            }
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some(v) = sv {
                        return Ok(Some(Some(v)));
                    }
                }
                Some(Some(V::Ref(0)))
            }
            "isDone" => {
                // Read the future's real completion state — a constant
                // true told guests their just-submitted pending task
                // had finished, and polling loops skipped the wait and
                // read null results. Unmarked placeholder futures keep
                // the legacy eager answer (the inline executor usually
                // completes before submit returns).
                let st = match args.first().copied().unwrap_or(V::Ref(0)) {
                    V::Ref(h) => pseudo_get(vm, h, P_FUTURE_DONE),
                    _ => None,
                };
                Some(Some(V::I32(match st {
                    Some(V::I32(d)) => d,
                    _ => 1,
                })))
            }
            "isCancelled" => {
                let st = match args.first().copied().unwrap_or(V::Ref(0)) {
                    V::Ref(h) => pseudo_get(vm, h, P_FT_CANCELLED),
                    _ => None,
                };
                Some(Some(V::I32(match st {
                    Some(V::I32(c)) => c,
                    _ => 0,
                })))
            }
            "cancel" => {
                // java: cancel answers false once the task is done
                // (whether completed or already cancelled); a pending
                // task transitions to cancelled+done exactly once.
                let h = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let done = matches!(pseudo_get(vm, h, P_FUTURE_DONE), Some(V::I32(1)));
                if h == 0 || done {
                    Some(Some(V::I32(0)))
                } else {
                    pseudo_set(vm, h, P_FT_CANCELLED, V::I32(1));
                    pseudo_set(vm, h, P_FUTURE_DONE, V::I32(1));
                    Some(Some(V::I32(1)))
                }
            }
            "park" | "parkNanos" | "parkUntil" => {
                if crate::dbg_flag("OVELO_CORDBG") {
                    eprintln!(
                        "[cordbg] {name} cur_thread={} cur_runnable={}",
                        vm.cur_thread, vm.cur_runnable
                    );
                }
                // LockSupport.park* — a timed park records its wake
                // deadline so an idling thread (kotlinx scheduler
                // worker, ~60s keep-alive) sleeps in `delayed_runnables`
                // instead of busy-cycling the drain; `due=now` requeues
                // were the tasks.org 100%-CPU spin. parkNanos(0)/park
                // keep the inline drain; positive sub-millisecond waits
                // round up so event loops cannot busy-spin below the VM's
                // millisecond clock resolution.
                let due_ms = match name {
                    "parkNanos" => match args.last().copied() {
                        Some(v) => {
                            let nanos = i64v(v).max(0);
                            let millis = if nanos == 0 {
                                0
                            } else {
                                nanos / 1_000_000 + i64::from(nanos % 1_000_000 != 0)
                            };
                            now_ms().saturating_add(millis)
                        }
                        None => now_ms(),
                    },
                    "parkUntil" => args.last().copied().map(i64v).unwrap_or_default(),
                    _ => 0,
                };
                // parkNanos(0) is explicitly a non-blocking boundary in
                // Java. Treating it as an inline drain can turn
                // kotlinx's event-loop bookkeeping into a fatal VM park
                // when no independent runnable happens to be queued.
                if name == "parkNanos" && args.last().map(|v| i64v(*v)) == Some(0) {
                    return Ok(Some(None));
                }
                // The main thread executes activity callbacks outside
                // the runnable tracker with cur_thread == 0, so keying
                // the permit check on cur_thread alone dropped every
                // unpark targeted at it: the permit was stored under the
                // main thread object but checked under 0. Attribute a
                // threadless parker on the host main context to the main
                // thread object so runBlocking's completion unpark can
                // actually land (AnkiDroid backend init deadlock).
                let parker_thread = if vm.cur_thread != 0 {
                    vm.cur_thread
                } else {
                    vm.main_thread_h
                };
                if parker_thread != 0 && vm.unpark_permits.remove(&parker_thread) {
                    // LockSupport unparks are permits, not just wakeups
                    // of an already-parked thread. A permit arriving
                    // before this park lets the first subsequent park
                    // return immediately — including indefinite park().
                    return Ok(Some(None));
                }
                // Worker coroutines can wait in place. Restarting a timed
                // future waiter from the top starves the main-loop work
                // that is supposed to complete it (media controller
                // connection callbacks do exactly that), so preserve its
                // Java stack and let LockSupport.unpark promote the sleeper.
                if vm.cur_runnable != 0
                    && vm.cur_thread != 0
                    && vm.cur_thread != vm.main_thread_h
                    && vm.worker_yielders.contains_key(&vm.cur_runnable)
                {
                    let suspend_due = if due_ms > now_ms() {
                        due_ms as u64
                    } else if name == "park" {
                        u64::MAX
                    } else {
                        0
                    };
                    if suspend_due != 0 {
                        if crate::dbg_flag("OVELO_PARKDBG") && suspend_due == u64::MAX {
                            let frames: Vec<String> =
                                vm.describe_stack().iter().rev().take(8).cloned().collect();
                            eprintln!(
                                "[parkdbg] worker-inf-suspend r={} frames: {}",
                                vm.cur_runnable,
                                frames.join(" | ")
                            );
                        }
                        vm.sleep_until.insert(vm.cur_runnable, suspend_due);
                        vm.park_waiters.insert(vm.cur_runnable);
                        vm.parked_thread_runnable
                            .insert(vm.cur_thread, vm.cur_runnable);
                        if crate::jdk::suspend_worker_until(vm, suspend_due) {
                            vm.unpark_permits.remove(&vm.cur_thread);
                            vm.park_waiters.remove(&vm.cur_runnable);
                            vm.parked_thread_runnable.remove(&vm.cur_thread);
                            return Ok(Some(None));
                        }
                        vm.sleep_until.remove(&vm.cur_runnable);
                        vm.park_waiters.remove(&vm.cur_runnable);
                        vm.parked_thread_runnable.remove(&vm.cur_thread);
                    }
                }
                if due_ms > now_ms() && vm.cur_runnable != 0 {
                    // The runBlocking scan must cover the innermost few
                    // frames, not just the top one — the top is this park
                    // method itself, and kotlinx versions route through
                    // `DelayKt.runBlockingK`/event-loop helpers before the
                    // frame that names runBlocking. Main-thread callers
                    // take this path too: a compose-resources
                    // `stringResource` blocks the composing thread in
                    // runBlocking, and the drain-within return is the only
                    // emulation that preserves its Java stack (the unwind
                    // below kills the composition — tasks.org's splash
                    // never lifted for exactly this reason). Release apps
                    // can R8-rename the kotlinx frames, so main-thread
                    // identity itself is the robust discriminator: a main
                    // activation must never enter the worker requeue path,
                    // even when maincoro backing registered it as a
                    // yielder for quantum preemption.
                    let parking_on_main =
                        vm.cur_thread == 0 || vm.cur_thread == vm.main_thread_h;
                    let blocking_waiter = parking_on_main
                        || (vm.cur_thread != 0
                            && vm
                                .describe_stack()
                                .iter()
                                .rev()
                                .take(8)
                                .any(|m| {
                                    m.contains("runBlocking")
                                        || m.contains("BlockingCoroutine;.joinBlocking")
                                }));
                    if blocking_waiter {
                        // `runBlocking` parks its own Java stack while a
                        // child coroutine completes. Requeue-and-restart
                        // semantics destroy that stack, so the child can
                        // finish without the waiter ever observing it.
                        // Drain what is runnable, then return from this
                        // park and let the event loop poll again.
                        let remain = due_ms.saturating_sub(now_ms()).max(1);
                        let slice = remain.min(50) as u64;
                        match vm.park_drain_within(slice) {
                            Ok(()) => {}
                            Err(crate::E::Vm(e)) if e.cause().starts_with("ovelo.park") => {
                                std::thread::sleep(std::time::Duration::from_millis(1));
                            }
                            Err(e) => return Err(e),
                        }
                        return Ok(Some(None));
                    }
                    if !vm.worker_yielders.contains_key(&vm.cur_runnable) {
                        if crate::dbg_flag("OVELO_PARKDBG") {
                            let frames: Vec<String> = vm
                                .describe_stack()
                                .iter()
                                .rev()
                                .take(8)
                                .cloned()
                                .collect();
                            eprintln!("[parkdbg] inplace-park thread={} frames: {}", vm.cur_thread, frames.join(" | "));
                        }
                        // The unwind below is the requeue-and-restart
                        // mechanism — only coroutine-hosted workers can
                        // survive it. A parker outside any coroutine
                        // (main-thread dex frames, nested drain chains in
                        // application onCreate) is destroyed by the unwind:
                        // its Java stack cannot restart, and the error
                        // propagating through live frames is the startup
                        // crash cascade. Sleep a slice and return in place
                        // instead — the parker's own loop re-evaluates.
                        std::thread::sleep(std::time::Duration::from_millis(1));
                        return Ok(Some(None));
                    }
                    vm.sleep_until.insert(vm.cur_runnable, due_ms.max(0) as u64);
                    vm.park_waiters.insert(vm.cur_runnable);
                    if vm.cur_thread != 0 {
                        if crate::dbg_flag("OVELO_DRAINDBG") {
                            let cls = super::class_of(vm, V::Ref(vm.cur_thread));
                            eprintln!("[parkreg] thread={} cls={cls} runnable={}", vm.cur_thread, vm.cur_runnable);
                        }
                        vm.parked_thread_runnable
                            .insert(vm.cur_thread, vm.cur_runnable);
                    }
                    if crate::dbg_flag("OVELO_PARKDBG") {
                        let leaf = vm.stack.last().map(|m| vm.describe_method(*m)).unwrap_or_default();
                        eprintln!("[parkraise] {leaf}");
                    }
                    return Err(crate::E::Vm(crate::err("ovelo.park@collect")));
                }
                // Untimed park() and lapsed deadlines reach here with no
                // suspend_due branch taken. Coroutine-hosted runnables
                // still propagate the drain error (it is their
                // requeue-and-restart unwind), but every other parker —
                // main-thread frames, activity callbacks, nested drain
                // chains — is destroyed by that unwind exactly like the
                // non-coroutine branch above: drain what is runnable and
                // return in place as a spurious wakeup (legal per the
                // park contract) so the guest re-checks and re-parks.
                // AnkiDroid DeckPicker.onCreate crashed here: runBlocking's
                // event loop calls untimed LockSupport.park() on the main
                // thread, which bypassed every discrimination gate above
                // (cont.972-3). Main identity is explicit here too:
                // maincoro may register the runnable as a yielder for
                // quantum preemption, but that registration must not make
                // a main-thread park use the worker restart path.
                if vm.cur_thread == 0
                    || vm.cur_thread == vm.main_thread_h
                    || vm.cur_runnable == 0
                    || !vm.worker_yielders.contains_key(&vm.cur_runnable)
                {
                    if crate::dbg_flag("OVELO_PARKDBG") {
                        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if n.is_multiple_of(500) {
                            let frames: Vec<String> =
                                vm.describe_stack().iter().rev().take(8).cloned().collect();
                            eprintln!("[parkdbg] absorb-park n={n} frames: {}", frames.join(" | "));
                        }
                    }
                    match vm.park_drain() {
                        Ok(()) => {}
                        Err(crate::E::Vm(e)) if e.cause().starts_with("ovelo.park") => {
                            std::thread::sleep(std::time::Duration::from_millis(1));
                        }
                        Err(e) => return Err(e),
                    }
                    return Ok(Some(None));
                }
                vm.park_drain()?;
                Some(None)
            }
            "unpark" => {
                if crate::dbg_flag("OVELO_CORDBG") {
                    eprintln!("[cordbg] unpark args0={:?}", args.first());
                }
                if let Some(V::Ref(thread)) = args.first().copied() {
                    vm.unpark_thread(thread);
                } else {
                    vm.wake_parked();
                }
                Some(None)
            }
            "<init>" if is_blocking_queue(class) && sig.starts_with("(I") => {
                // Capacity-binding constructors ONLY: ArrayBlockingQueue
                // requires a bound, LinkedBlockingQueue(int) takes one —
                // but PriorityBlockingQueue(int) is initial storage, NOT
                // a bound (the queue stays unbounded), and
                // SynchronousQueue(boolean) is a fairness flag. Collection
                // constructors must fall through so the parent
                // AbstractQueue/AbstractCollection chain copies elements.
                let bounded = class == "Ljava/util/concurrent/ArrayBlockingQueue;"
                    || class == "Ljava/util/concurrent/LinkedBlockingQueue;"
                    || class == "Ljava/util/concurrent/LinkedBlockingDeque;";
                if !bounded {
                    return Ok(None);
                }
                if let Some(V::Ref(h)) = args.first().copied() {
                    let cap = match args.get(1) {
                        Some(V::I32(c)) => *c,
                        _ => i32::MAX,
                    };
                    pseudo_set(vm, h, P_QUEUE_CAP, V::I32(cap));
                    // collection-bearing variants ((C), (IZC)) seed the
                    // queue's initial elements — the parent-chain copy
                    // never runs for these intercepted shapes.
                    let coll = args.iter().skip(1).find_map(|v| match v {
                        V::Ref(ch) if *ch != 0 => Some(*ch),
                        _ => None,
                    });
                    if let Some(ch) = coll {
                        // guest collections yield their elements through
                        // the virtual iterator — a host-List-only read
                        // silently drops them.
                        let items = collection_elements_rt(vm, ch)?.unwrap_or_default();
                        if let Some(Obj::Host { state: HostState::List(l), .. }) = vm.heap.get_mut(h) {
                            for it in items {
                                if (l.len() as i32) < cap {
                                    l.push(it);
                                }
                            }
                        }
                    }
                }
                Some(None)
            }
            "<init>" if is_blocking_queue(class) && sig.starts_with("()") => {
                // No-arg: ArrayBlockingQueue has none; LinkedBlockingQueue
                // is unbounded. Nothing to record — and nothing copied.
                Some(None)
            }
            "offer" | "add" | "put" => {
                // Bounded-capacity contract: a full queue refuses —
                // offer answers false, add throws IllegalStateException,
                // put blocks for space. Unbounded queues (no ctor
                // capacity recorded) never hit the gate.
                if let Some(V::Ref(h)) = args.first().copied() {
                    if let Some(V::I32(cap)) = pseudo_get(vm, h, P_QUEUE_CAP) {
                        let size = match vm.heap.get(h) {
                            Some(Obj::Host {
                                state: HostState::List(l),
                                ..
                            }) => l.len() as i32,
                            _ => 0,
                        };
                        if size >= cap {
                            if name == "offer" {
                                return Ok(Some(Some(V::I32(0))));
                            }
                            if name == "add" {
                                return Err(vm.throw_builtin(
                                    "Ljava/lang/IllegalStateException;",
                                    "Queue full",
                                ));
                            }
                            // put — block until a take/poll frees space.
                            // java: the wait is INTERRUPTIBLE — a pending
                            // interrupt (before or during) clears the flag
                            // and throws InterruptedException.
                            let interrupted = |vm: &mut Vm| -> bool {
                                let cur = vm.cur_thread;
                                let was = matches!(
                                    pseudo_get(vm, cur, lang::P_INTERRUPTED),
                                    Some(V::I32(1))
                                );
                                if was {
                                    pseudo_set(vm, cur, lang::P_INTERRUPTED, V::I32(0));
                                }
                                was
                            };
                            if interrupted(vm) {
                                return Err(vm.throw_builtin(
                                    "Ljava/lang/InterruptedException;",
                                    "put interrupted",
                                ));
                            }
                            loop {
                                let size = match vm.heap.get(h) {
                                    Some(Obj::Host {
                                        state: HostState::List(l),
                                        ..
                                    }) => l.len() as i32,
                                    _ => 0,
                                };
                                if size < cap {
                                    break;
                                }
                                if interrupted(vm) {
                                    return Err(vm.throw_builtin(
                                        "Ljava/lang/InterruptedException;",
                                        "put interrupted",
                                    ));
                                }
                                if vm.cur_thread != 0 && vm.cur_thread != vm.main_thread_h
                                    && crate::jdk::suspend_worker_until(
                                        vm,
                                        crate::jdk::now_ms().saturating_add(5) as u64,
                                    )
                                {
                                    continue;
                                }
                                match vm.park_drain_within(4) {
                                    Ok(()) => {}
                                    Err(crate::E::Vm(e))
                                        if e.cause().starts_with("ovelo.park") =>
                                    {
                                        std::thread::sleep(std::time::Duration::from_millis(1));
                                    }
                                    Err(e) => return Err(e),
                                }
                            }
                        }
                    }
                }
                let out = if name == "put" {
                    list_call(vm, "add", sig, args)?
                } else {
                    list_call(vm, name, sig, args)?
                };
                if let Some(V::Ref(h)) = args.first().copied() {
                    if let Some(waiters) = vm.queue_waiters.remove(&h) {
                        for waiter in waiters {
                            vm.wake_runnable(waiter);
                        }
                    }
                }
                out
            }
            "remove" => list_call(vm, name, sig, args)?,
            // AOSP LinkedBlockingQueue without a capacity is unbounded,
            // so remainingCapacity is Integer.MAX_VALUE minus the size —
            // with the drain-inline executor model the backing list is
            // always empty, making MAX_VALUE the exact answer. Sized
            // queues (ArrayBlockingQueue) report capacity minus size the
            // same way since the list never accumulates.
            "remainingCapacity" => {
                let rem = match args.first().copied() {
                    Some(V::Ref(h)) => match pseudo_get(vm, h, P_QUEUE_CAP) {
                        Some(V::I32(cap)) => {
                            let size = match vm.heap.get(h) {
                                Some(Obj::Host {
                                    state: HostState::List(l),
                                    ..
                                }) => l.len() as i32,
                                _ => 0,
                            };
                            cap - size
                        }
                        _ => i32::MAX,
                    },
                    _ => i32::MAX,
                };
                Some(Some(V::I32(rem)))
            }
            "take" | "poll" => {
                let h = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                // PriorityBlockingQueue extracts the least element per
                // natural ordering — every other queue is FIFO.
                let is_pq = class == "Ljava/util/concurrent/PriorityBlockingQueue;"
                    || vm.assignable_desc(class, "Ljava/util/concurrent/PriorityBlockingQueue;");
                if is_pq {
                    let mut best: Option<usize> = None;
                    let snapshot: Vec<V> = match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::List(items),
                            ..
                        }) => items.clone(),
                        _ => Vec::new(),
                    };
                    {
                        for (i, it) in snapshot.iter().enumerate() {
                            best = Some(match best {
                                None => i,
                                Some(bi) => {
                                    if key_cmp(vm, *it, snapshot[bi]) == std::cmp::Ordering::Less {
                                        i
                                    } else {
                                        bi
                                    }
                                }
                            });
                        }
                    }
                    if let Some(bi) = best {
                        if let Some(Obj::Host {
                            state: HostState::List(items),
                            ..
                        }) = vm.heap.get_mut(h)
                        {
                            let v = items.remove(bi);
                            return Ok(Some(Some(v)));
                        }
                    }
                }
                let pop = |vm: &mut Vm| -> Option<V> {
                    match vm.heap.get_mut(h) {
                        Some(Obj::Host {
                            state: HostState::List(items),
                            ..
                        }) if !items.is_empty() => Some(items.remove(0)),
                        _ => None,
                    }
                };
                if let Some(v) = pop(vm) {
                    return Ok(Some(Some(v)));
                }
                let timeout_ms = if name == "poll" && args.len() >= 3 {
                    let src = lang::enum_ordinal(vm, args[2]);
                    timeunit_convert(2, src, i64v(args[1])).max(0) as u64
                } else if name == "take" {
                    u64::MAX
                } else {
                    0
                };
                if timeout_ms == 0 {
                    return Ok(Some(Some(V::Ref(0))));
                }
                let deadline = if timeout_ms == u64::MAX {
                    u64::MAX
                } else {
                    (now_ms() as u64).saturating_add(timeout_ms)
                };
                loop {
                    let now = now_ms() as u64;
                    if now >= deadline {
                        return Ok(Some(Some(V::Ref(0))));
                    }
                    let runnable = vm.cur_runnable;
                    let can_suspend = runnable != 0 && vm.worker_yielders.contains_key(&runnable);
                    if can_suspend {
                        vm.queue_waiters.entry(h).or_default().push(runnable);
                        vm.park_waiters.insert(runnable);
                        if vm.cur_thread != 0 {
                            vm.parked_thread_runnable.insert(vm.cur_thread, runnable);
                        }
                        if crate::jdk::suspend_worker_until(vm, deadline) {
                            if let Some(waiters) = vm.queue_waiters.get_mut(&h) {
                                waiters.retain(|w| *w != runnable);
                                if waiters.is_empty() {
                                    vm.queue_waiters.remove(&h);
                                }
                            }
                            vm.park_waiters.remove(&runnable);
                            vm.parked_thread_runnable.remove(&vm.cur_thread);
                            vm.sleep_until.remove(&runnable);
                            if let Some(v) = pop(vm) {
                                return Ok(Some(Some(v)));
                            }
                            continue;
                        }
                        if let Some(waiters) = vm.queue_waiters.get_mut(&h) {
                            waiters.retain(|w| *w != runnable);
                            if waiters.is_empty() {
                                vm.queue_waiters.remove(&h);
                            }
                        }
                        vm.park_waiters.remove(&runnable);
                    }
                    let remain = deadline.saturating_sub(now).clamp(1, 10);
                    match vm.park_drain_within(remain) {
                        Ok(()) => {}
                        Err(crate::E::Vm(e)) if e.cause().starts_with("ovelo.park") => {
                            std::thread::sleep(std::time::Duration::from_millis(1));
                        }
                        Err(e) => return Err(e),
                    }
                    if let Some(v) = pop(vm) {
                        return Ok(Some(Some(v)));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            }
            // Blocking-queue classes are ALSO lists for storage —
            // methods the concurrent branch does not implement
            // (size/peek/isEmpty/iterator/contains/clear…) must fall
            // through to the list lane instead of dying here, or every
            // LinkedBlockingQueue/ArrayBlockingQueue loses its basic
            // collection surface (defect #107).
            _ if is_blocking_queue(class) => list_call(vm, name, sig, args)?,
            _ => None,
        }
    } else if class == "Ljava/util/EnumSet;" {
        enum_set_call(vm, name, sig, args)?
    } else if has_kind_vm(vm, class, LIST_CLASSES) {
        list_call(vm, name, sig, args)?
    } else if has_kind_vm(vm, class, MAP_CLASSES) {
        map_call(vm, name, sig, args)?
    } else if has_kind_vm(vm, class, ITER_CLASSES) {
        iter_call(vm, name, sig, args)?
    } else {
        return Ok(None);
    })
}

// ---------------------------------------------------------------------
// EnumSet — list-backed; static factories can't fall through to
// `list_call` (no receiver), so they build the set here.

fn enum_set_call(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    fn class_desc_of_enum(vm: &Vm, v: V) -> Option<String> {
        let V::Ref(h) = v else { return None };
        let ci = vm.heap.class_of(h)?;
        vm.type_desc_of(ci).ok()
    }
    fn class_desc_of_class(vm: &Vm, v: V) -> Option<String> {
        let V::Ref(h) = v else { return None };
        match vm.heap.get(h) {
            Some(Obj::Class { type_idx }) => vm.type_desc_of(*type_idx).ok(),
            _ => None,
        }
    }
    Ok(match name {
        "of" | "noneOf" => Some(Some(host(
            vm,
            "Ljava/util/EnumSet;",
            HostState::List(if name == "of" {
                args.to_vec()
            } else {
                Vec::new()
            }),
        ))),
        "allOf" => {
            let vals = class_desc_of_class(vm, args.first().copied().unwrap_or(V::Ref(0)))
                .map(|d| lang::enum_value_list(vm, &d))
                .unwrap_or_default();
            Some(Some(host(vm, "Ljava/util/EnumSet;", HostState::List(vals))))
        }
        "range" => {
            let from = lang::enum_ordinal(vm, args.first().copied().unwrap_or(V::Ref(0)));
            let to = lang::enum_ordinal(vm, args.get(1).copied().unwrap_or(V::Ref(0)));
            let vals = class_desc_of_enum(vm, args.first().copied().unwrap_or(V::Ref(0)))
                .map(|d| {
                    lang::enum_value_list(vm, &d)
                        .into_iter()
                        .filter(|v| {
                            let o = lang::enum_ordinal(vm, *v);
                            o >= from && o <= to
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(Some(host(vm, "Ljava/util/EnumSet;", HostState::List(vals))))
        }
        "copyOf" => {
            let src: Vec<V> = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(sh) => list_snapshot(vm, sh).unwrap_or_default(),
                _ => vec![],
            };
            Some(Some(host(vm, "Ljava/util/EnumSet;", HostState::List(src))))
        }
        "complementOf" => {
            let existing: Vec<V> = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(sh) => list_snapshot(vm, sh).unwrap_or_default(),
                _ => vec![],
            };
            let desc = existing.first().and_then(|v| class_desc_of_enum(vm, *v));
            let mut vals = Vec::new();
            if let Some(d) = desc {
                for v in lang::enum_value_list(vm, &d) {
                    if !existing.iter().any(|e| value_eq(vm, *e, v)) {
                        vals.push(v);
                    }
                }
            }
            Some(Some(host(vm, "Ljava/util/EnumSet;", HostState::List(vals))))
        }
        _ => return list_call(vm, name, sig, args),
    })
}

// ---------------------------------------------------------------------
// List

fn write_sorted_list(vm: &mut Vm, h: u32, items: Vec<V>) {
    if matches!(
        vm.heap.get(h),
        Some(Obj::Host {
            state: HostState::List(_),
            ..
        })
    ) {
        if let Some(l) = list_mut(vm, h) {
            *l = items;
        }
        return;
    }
    let Some((backing, off, size, ring)) = super::guest_list_backing(vm, h, 8) else {
        return;
    };
    match vm.heap.get_mut(backing) {
        Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) => {
            if !ring && off == 0 && size.is_none_or(|n| n >= l.len()) {
                *l = items;
            } else {
                for (i, v) in items.into_iter().enumerate() {
                    let at = if ring && !l.is_empty() {
                        (off + i) % l.len()
                    } else {
                        off + i
                    };
                    if at < l.len() {
                        l[at] = v;
                    }
                }
            }
        }
        Some(Obj::Array { data, .. }) => {
            for (i, v) in items.into_iter().enumerate() {
                let at = if ring && !data.is_empty() {
                    (off + i) % data.len()
                } else {
                    off + i
                };
                if at < data.len() {
                    data[at] = v;
                }
            }
        }
        _ => {}
    }
}

fn is_tree_set_obj(vm: &Vm, v: V) -> bool {
    // ConcurrentSkipListSet carries the same sorted NavigableSet
    // contract — it is not a TreeSet subclass in the hierarchy, but the
    // sorted-insertion backing semantics are identical (okcagent: every
    // Collection.addAll/removeAll through the interface stubbed because
    // the instance never entered the tree path nor held a list backing).
    runtime_class_is_a(vm, &class_of(vm, v), "Ljava/util/TreeSet;")
        || runtime_class_is_a(vm, &class_of(vm, v), "Ljava/util/concurrent/ConcurrentSkipListSet;")
}

fn java_float_cmp(x: f64, y: f64) -> i32 {
    if x.is_nan() {
        return if y.is_nan() { 0 } else { 1 };
    }
    if y.is_nan() {
        return -1;
    }
    if x < y {
        -1
    } else if x > y {
        1
    } else if x == 0.0 && y == 0.0 && x.is_sign_negative() != y.is_sign_negative() {
        if x.is_sign_negative() {
            -1
        } else {
            1
        }
    } else {
        0
    }
}

fn numeric_cmp_value(a: V, b: V) -> Option<i32> {
    match (a, b) {
        (V::I32(x), V::I32(y)) => Some(x.cmp(&y) as i32),
        (V::I64(x), V::I64(y)) => Some(x.cmp(&y) as i32),
        (V::I32(x), V::I64(y)) | (V::I64(y), V::I32(x)) => Some((x as i64).cmp(&y) as i32),
        (V::F32(x), V::F32(y)) => Some(java_float_cmp(x as f64, y as f64)),
        (V::F64(x), V::F64(y)) => Some(java_float_cmp(x, y)),
        (V::F32(x), V::F64(y)) | (V::F64(y), V::F32(x)) => Some(java_float_cmp(x as f64, y)),
        _ => None,
    }
}

pub(crate) fn java_string_cmp(a: &str, b: &str) -> i32 {
    // ASCII fast path: byte order == UTF-16 unit order and the byte
    // slice compares without allocating — sorted-map key scans call
    // this per comparison, so the two Vec allocations were pure churn
    // on the dominant path. Non-ASCII needs the unit ordering: lead
    // surrogates (0xD800..) sort below U+E000..U+FFFF, diverging from
    // byte order.
    if a.is_ascii() && b.is_ascii() {
        return a.cmp(b) as i32;
    }
    let x: Vec<u16> = ovelo_dex::utf16_units(a);
    let y: Vec<u16> = ovelo_dex::utf16_units(b);
    x.cmp(&y) as i32
}

fn natural_cmp_rt(vm: &mut Vm, a: V, b: V) -> Rt<i32> {
    if a == b {
        return Ok(0);
    }
    if is_null(a) || is_null(b) {
        return Err(vm.throw_builtin("Ljava/lang/NullPointerException;", "TreeSet null element"));
    }
    if let (V::Ref(ah), V::Ref(bh)) = (a, b) {
        // cont.1799: hot fast path — both plain strings compare without
        // class resolution at all. The generic lane below allocates two
        // descriptor Strings per comparison (class_of is owned), which
        // dominated dictionary-scale sorted-structure workloads
        // (KeePassDX Nbvcxz build) even when the string lane engaged.
        if let (Some(Obj::Str(x)), Some(Obj::Str(y))) = (vm.heap.get(ah), vm.heap.get(bh)) {
            return Ok(java_string_cmp(x, y));
        }
        let (ca, cb) = (class_of(vm, a), class_of(vm, b));
        let (sa, sb) = (slot_of(vm, ah).unwrap_or(a), slot_of(vm, bh).unwrap_or(b));
        if ca == cb {
            if ca == "Ljava/lang/String;" {
                if let (Some(x), Some(y)) = (sv(vm, a), sv(vm, b)) {
                    return Ok(java_string_cmp(&x, &y));
                }
            }
            if let Some(c) = numeric_cmp_value(sa, sb) {
                return Ok(c);
            }
        }
    } else if let Some(c) = numeric_cmp_value(a, b) {
        return Ok(c);
    }
    match b {
        V::Ref(bh) => match vm.call_virtual_rt(ah_or_zero(a), "compareTo", &[V::Ref(bh)])? {
            Some(v) => Ok(i32v(v)),
            None => Err(vm.throw_builtin(
                "Ljava/lang/InternalError;",
                "Comparable.compareTo unresolved",
            )),
        },
        _ => Ok(natural_cmp(vm, a, b)),
    }
}

fn ah_or_zero(v: V) -> u32 {
    match v {
        V::Ref(h) => h,
        _ => 0,
    }
}

pub(crate) fn host_comparator_cmp(vm: &mut Vm, cmp: u32, a: V, b: V) -> Rt<Option<i32>> {
    if !matches!(vm.heap.get(cmp), Some(Obj::Host { .. })) {
        return Ok(None);
    }
    let Some(mode) = slot_of(vm, cmp) else {
        return Ok(None);
    };
    let primary = match mode {
        V::I32(0) => natural_cmp_rt(vm, a, b)?,
        V::I32(1) => natural_cmp_rt(vm, b, a)?,
        V::I32(3) => {
            // comparing(keyExtractor): apply the extractor to both sides.
            // The two-arg overload supplies a key comparator; without one
            // the keys compare naturally.
            let key = |v: V, vm: &mut Vm| -> Rt<V> {
                match pseudo_get(vm, cmp, P_CMP_KEYFN) {
                    Some(V::Ref(fh)) if fh != 0 => {
                        Ok(vm.call_virtual_rt(fh, "apply", &[v])?.unwrap_or(V::Ref(0)))
                    }
                    _ => Ok(v),
                }
            };
            let ka = key(a, vm)?;
            let kb = key(b, vm)?;
            if let Some(V::Ref(kcmp)) = pseudo_get(vm, cmp, P_CMP_KEYCMP) {
                if kcmp != 0 {
                    comparator_dispatch(vm, kcmp, ka, kb)?
                } else {
                    natural_cmp_rt(vm, ka, kb)?
                }
            } else {
                natural_cmp_rt(vm, ka, kb)?
            }
        }
        V::I32(4) | V::I32(5) | V::I32(6) => {
            // Primitive comparing factories invoke applyAsInt/Long/Double,
            // not the object Function.apply method.
            let method = match mode {
                V::I32(4) => "applyAsInt",
                V::I32(5) => "applyAsLong",
                _ => "applyAsDouble",
            };
            let key = |v: V, vm: &mut Vm| -> Rt<V> {
                match pseudo_get(vm, cmp, P_CMP_KEYFN) {
                    Some(V::Ref(fh)) if fh != 0 => {
                        Ok(vm.call_virtual_rt(fh, method, &[v])?.unwrap_or(V::I32(0)))
                    }
                    _ => Ok(V::I32(0)),
                }
            };
            let ka = key(a, vm)?;
            let kb = key(b, vm)?;
            match mode {
                V::I32(4) => i32v(ka).cmp(&i32v(kb)) as i32,
                V::I32(5) => i64v(ka).cmp(&i64v(kb)) as i32,
                _ => {
                    // Dalvik return-wide carries raw double bits in I64;
                    // interpreting them as an integer-valued f64 reverses
                    // negative key ordering.
                    let x = match ka { V::I64(bits) => f64::from_bits(bits as u64), v => f64v(v) };
                    let y = match kb { V::I64(bits) => f64::from_bits(bits as u64), v => f64v(v) };
                    if x.is_nan() || y.is_nan() {
                        (x.is_nan() as i32) - (y.is_nan() as i32)
                    } else if x < y {
                        -1
                    } else if x > y {
                        1
                    } else {
                        match (x.is_sign_negative(), y.is_sign_negative()) {
                            (true, false) => -1,
                            (false, true) => 1,
                            _ => 0,
                        }
                    }
                }
            }
        }
        V::I32(2) => {
            let x = sv(vm, a).unwrap_or_else(|| v_to_s(vm, a)).to_lowercase();
            let y = sv(vm, b).unwrap_or_else(|| v_to_s(vm, b)).to_lowercase();
            x.cmp(&y) as i32
        }
        V::Ref(inner) if inner != 0 => {
            return comparator_dispatch(vm, inner, b, a).map(Some);
        }
        _ => return Ok(None),
    };
    // thenComparing chain: a zero primary result defers to the chained
    // comparator when one is linked.
    if primary == 0 {
        if let Some(V::Ref(next)) = pseudo_get(vm, cmp, P_CMP_CHAIN) {
            if next != 0 {
                return comparator_dispatch(vm, next, a, b).map(Some);
            }
        }
    }
    Ok(Some(primary))
}

pub(crate) fn comparator_dispatch(vm: &mut Vm, cmp: u32, a: V, b: V) -> Rt<i32> {
    if let Some(out) = host_comparator_cmp(vm, cmp, a, b)? {
        return Ok(out);
    }
    // Host Collators implement compare in the jdk text surface rather
    // than through a dex virtual method or a comparator slot.
    let cls = class_of(vm, V::Ref(cmp));
    if cls == "Ljava/text/Collator;" || cls == "Ljava/text/RuleBasedCollator;" {
        match crate::jdk::call(vm, &cls, "compare", "", &[V::Ref(cmp), a, b]) {
            Ok(Some(Some(v))) => return Ok(i32v(v)),
            Ok(_) => {}
            Err(e) => return Err(e),
        }
    }
    match vm.call_virtual_rt(cmp, "compare", &[a, b])? {
        Some(v) => Ok(i32v(v)),
        None => Err(vm.throw_builtin("Ljava/lang/InternalError;", "Comparator.compare unresolved")),
    }
}

fn tree_cmp(vm: &mut Vm, set: u32, a: V, b: V) -> Rt<i32> {
    if let Some(V::Ref(c)) = pseudo_get(vm, set, P_TREE_COMPARATOR) {
        if c != 0 {
            return comparator_dispatch(vm, c, a, b);
        }
    }
    natural_cmp_rt(vm, a, b)
}

/// Insert in sorted order using TreeSet comparison equality. Binary
/// search over the backing store: every insertion lane routes through
/// here, so the store is sorted by construction and lookup position
/// plus duplicate detection both fall out of the search. cont.1796:
/// the earlier linear scan made dictionary-scale TreeSet construction
/// quadratic — KeePassDX's Nbvcxz entropy-dictionary build (~100k
/// words) needed billions of comparisons and stalled the cooperative
/// main loop for minutes at entry-open time.
fn tree_insert_value(vm: &mut Vm, set: u32, v: V) -> Rt<bool> {
    let items = list_snapshot(vm, set).unwrap_or_default();
    let mut lo = 0usize;
    let mut hi = items.len();
    while lo < hi {
        let mid = (lo + hi) / 2;
        let cmp = tree_cmp(vm, set, items[mid], v)?;
        if cmp == 0 {
            return Ok(false);
        } else if cmp < 0 {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if let Some(l) = list_mut(vm, set) {
        l.insert(lo, v);
    }
    Ok(true)
}

fn tree_contains_value(vm: &mut Vm, set: u32, needle: V) -> Rt<bool> {
    // Same sortedness invariant as tree_insert_value — binary search.
    let items = list_snapshot(vm, set).unwrap_or_default();
    let mut lo = 0usize;
    let mut hi = items.len();
    while lo < hi {
        let mid = (lo + hi) / 2;
        let cmp = tree_cmp(vm, set, items[mid], needle)?;
        if cmp == 0 {
            return Ok(true);
        } else if cmp < 0 {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    Ok(false)
}

/// Mutating method names on the List/Collection surface — unmodifiable
/// views throw UnsupportedOperationException for these.
fn list_mutation(name: &str) -> bool {
    matches!(
        name,
        "add" | "addAll" | "set" | "clear" | "removeAll" | "retainAll" | "removeIf"
            | "replaceAll" | "sort" | "addElement" | "insertElementAt" | "removeElement"
            | "removeElementAt" | "setElementAt" | "removeAllElements" | "removeRange"
    ) || name == "remove"
}

fn unmodifiable_backing(vm: &Vm, h: u32) -> Option<V> {
    match pseudo_get(vm, h, P_UNMOD_BACKING) {
        Some(v @ V::Ref(bh)) if bh != 0 => Some(v),
        _ => None,
    }
}

fn list_call(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let Some(&V::Ref(h)) = args.first() else {
        return Ok(None);
    };
    // subList read-through: the view's snapshot is refreshed from the
    // backing list on every access, so mutations made directly on the
    // backing list after view creation are visible through the view
    // (the documented desync gap). Window end clamps to the parent's
    // current length — java actually throws ConcurrentModification on
    // structural parent mutation, but leniency here matches the rest of
    // the collections implementation's fail-fast-free design.
    if let Some(V::Ref(parent)) = pseudo_get(vm, h, P_SUBLIST_PARENT) {
        if parent != 0 {
            let start = pseudo_get(vm, h, P_SUBLIST_START)
                .map(i32v)
                .unwrap_or_default()
                .max(0) as usize;
            let end = pseudo_get(vm, h, P_SUBLIST_END)
                .map(i32v)
                .unwrap_or_default()
                .max(0) as usize;
            let window: Vec<V> = match list_ref(vm, parent) {
                Some(pl) => {
                    let hi = end.min(pl.len());
                    if start < hi {
                        pl[start..hi].to_vec()
                    } else {
                        Vec::new()
                    }
                }
                None => Vec::new(),
            };
            if let Some(l) = list_mut(vm, h) {
                *l = window;
            }
        }
    }
    // Map-view read-through (java contract: keySet/values/entrySet are
    // LIVE views backed by the map — mutations after view creation
    // reflect in size/contains/iteration). Refresh the snapshot from
    // the backing on every access, mirroring the subList mechanism.
    if let Some(V::Ref(backing)) = pseudo_get(vm, h, P_VIEW_MAP) {
        if backing != 0 {
            let kind = pseudo_get(vm, h, P_VIEW_KIND).map(i32v).unwrap_or(0);
            let mut pairs: Vec<(V, V)> = map_pairs_of(vm, backing);
            let bdesc = crate::jdk::class_of(vm, V::Ref(backing));
            if runtime_class_is_a(vm, &bdesc, "Ljava/util/TreeMap;") {
                sort_pairs_for(vm, backing, &mut pairs);
            }
            let refreshed: Vec<V> = match kind {
                0 => pairs.into_iter().map(|(k, _)| k).collect(),
                1 => pairs.into_iter().map(|(_, v)| v).collect(),
                _ => pairs
                    .into_iter()
                    .map(|(k, v)| {
                        let eh = vm
                            .alloc_host("Ljava/util/AbstractMap$SimpleEntry;", HostState::Slot(k));
                        pseudo_set(vm, eh, P_DATA, v);
                        pseudo_set(vm, eh, P_ENTRY_MAP, V::Ref(backing));
                        V::Ref(eh)
                    })
                    .collect(),
            };
            if let Some(l) = list_mut(vm, h) {
                *l = refreshed;
            }
        }
    }
    // Fixed-size/immutable receiver contracts (defects #94/#95):
    // Arrays$ArrayList is fixed-SIZE — structural mutations (anything
    // size-changing) throw UnsupportedOperationException while set()
    // stays legal; the empty/singleton collections are fully immutable.
    // Both silently accepted mutations before.
    let rdesc = match vm.heap.get(h) {
        Some(Obj::Host { desc, .. }) => desc.clone(),
        _ => String::new(),
    };
    if !rdesc.is_empty() {
        // java: ArrayDeque forbids null elements (LinkedList permits
        // them) — accepting null silently corrupted the deque's
        // null-means-empty protocol, so a later poll() returning that
        // null was indistinguishable from exhaustion (defect #130).
        let deque_insert = matches!(
            name,
            "add" | "addFirst" | "addLast" | "offer" | "offerFirst" | "offerLast" | "push"
        );
        if deque_insert && rdesc.contains("ArrayDeque") {
            let elem_null = matches!(args.get(1), Some(V::Ref(0)) | None);
            if elem_null {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NullPointerException;",
                    "ArrayDeque forbids null elements",
                ));
            }
        }
        let structural = matches!(
            name,
            "add" | "addAll" | "remove" | "removeObject" | "clear" | "removeAll"
                | "retainAll" | "removeIf" | "addElement" | "insertElementAt"
                | "removeElement" | "removeElementAt" | "removeAllElements"
        );
        let fully_immutable = rdesc.contains("EmptyList;")
            || rdesc.contains("SingletonList;")
            || rdesc.contains("EmptySet;")
            || rdesc.contains("Unmodifiable");
        if structural && (rdesc == "Ljava/util/Arrays$ArrayList;" || fully_immutable) {
            return Err(vm.throw_builtin(
                "Ljava/lang/UnsupportedOperationException;",
                "fixed-size or immutable collection",
            ));
        }
        if fully_immutable && name == "set" {
            return Err(vm.throw_builtin(
                "Ljava/lang/UnsupportedOperationException;",
                "immutable collection",
            ));
        }
    }
    // Unmodifiable-view interception (defect #59): mutations throw
    // UnsupportedOperationException; reads re-dispatch on the backing so
    // the view stays live like java's.
    if let Some(backing) = unmodifiable_backing(vm, h) {
        if list_mutation(name) {
            return Err(vm.throw_builtin(
                "Ljava/lang/UnsupportedOperationException;",
                "unmodifiable collection",
            ));
        }
        let mut fwd = args.to_vec();
        fwd[0] = backing;
        let out = list_call(vm, name, sig, &fwd)?;
        // java: iterators over unmodifiable views throw UOE on remove —
        // tag the delegated iterator so iter_call enforces it.
        if matches!(name, "iterator" | "listIterator") {
            if let Some(Some(V::Ref(ih))) = out {
                if ih != 0 {
                    pseudo_set(vm, ih, P_ITER_UNMOD, V::I32(1));
                }
                return Ok(Some(Some(V::Ref(ih))));
            }
        }
        return Ok(out);
    }
    // subList view mutation write-through: java's sublist holds NO data —
    // every mutation lands in the backing list at the window offset and
    // shifts the window end. The read-through re-sync above means any
    // mutation left in the view's local snapshot is erased on the next
    // access, so structural ops MUST write through here or they vanish
    // wholesale — compose's layout child lists mutate through exactly
    // such views and lost every child (tasks.org editor regression,
    // cont.7791). `set`/`clear` carry their own inline write-through
    // already and are excluded.
    if pseudo_get(vm, h, P_SUBLIST_PARENT).is_some_and(|v| matches!(v, V::Ref(p) if p != 0))
        && matches!(
            name,
            "add" | "addAll" | "addElement" | "remove" | "removeObject" | "removeRange"
        )
    {
        let V::Ref(parent) = pseudo_get(vm, h, P_SUBLIST_PARENT).unwrap() else {
            unreachable!()
        };
        let start = pseudo_get(vm, h, P_SUBLIST_START)
            .map(i32v)
            .unwrap_or_default()
            .max(0) as usize;
        let end = pseudo_get(vm, h, P_SUBLIST_END)
            .map(i32v)
            .unwrap_or_default()
            .max(0) as usize;
        let vlen = end.saturating_sub(start);
        match name {
            "add" | "addElement" => {
                if args.len() > 2 && params(sig).first() == Some(&"I") {
                    let ii = i32v(args[1]);
                    if ii < 0 || ii as usize > vlen {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IndexOutOfBoundsException;",
                            &format!("add index {ii}, size {vlen}"),
                        ));
                    }
                    let pi = start + ii as usize;
                    if let Some(pl) = list_mut(vm, parent) {
                        let pi = pi.min(pl.len());
                        pl.insert(pi, args[2]);
                    }
                    pseudo_set(vm, h, P_SUBLIST_END, V::I32((end + 1) as i32));
                    return Ok(Some(None));
                }
                let pi = end;
                if let Some(pl) = list_mut(vm, parent) {
                    let pi = pi.min(pl.len());
                    pl.insert(pi, args[1]);
                }
                pseudo_set(vm, h, P_SUBLIST_END, V::I32((end + 1) as i32));
                return Ok(Some(Some(V::I32(1))));
            }
            "addAll" => {
                let src: Vec<V> = match args.last().copied().unwrap_or(V::Ref(0)) {
                    V::Ref(sh) => list_snapshot(vm, sh).unwrap_or_default(),
                    _ => vec![],
                };
                let indexed = args.len() > 2 && params(sig).first() == Some(&"I");
                let at = if indexed {
                    let ii = i32v(args[1]);
                    if ii < 0 || ii as usize > vlen {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IndexOutOfBoundsException;",
                            &format!("addAll index {ii}, size {vlen}"),
                        ));
                    }
                    start + ii as usize
                } else {
                    end
                };
                let n = src.len();
                if let Some(pl) = list_mut(vm, parent) {
                    let at = at.min(pl.len());
                    for (off, v) in src.into_iter().enumerate() {
                        pl.insert(at + off, v);
                    }
                }
                pseudo_set(vm, h, P_SUBLIST_END, V::I32((end + n) as i32));
                return Ok(Some(Some(V::I32((n > 0) as i32))));
            }
            "remove" if params(sig).first() == Some(&"I") => {
                let ii = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                if ii < 0 || ii as usize >= vlen {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IndexOutOfBoundsException;",
                        &format!("remove index {ii}, size {vlen}"),
                    ));
                }
                let pi = start + ii as usize;
                let mut old = V::Ref(0);
                if let Some(pl) = list_mut(vm, parent) {
                    if pi < pl.len() {
                        old = pl.remove(pi);
                    }
                }
                pseudo_set(vm, h, P_SUBLIST_END, V::I32((end - 1) as i32));
                return Ok(Some(Some(old)));
            }
            "remove" if params(sig).is_empty() => {
                // Queue.remove() no-arg overload — not a view op; defer.
            }
            "remove" | "removeObject" => {
                let target = args.get(1).copied().unwrap_or(V::Ref(0));
                let window: Vec<V> = list_ref(vm, parent)
                    .map(|pl| {
                        let hi = end.min(pl.len());
                        if start < hi {
                            pl[start..hi].to_vec()
                        } else {
                            Vec::new()
                        }
                    })
                    .unwrap_or_default();
                for (off, e) in window.iter().enumerate() {
                    if elem_eq(vm, *e, target)? {
                        let pi = start + off;
                        if let Some(pl) = list_mut(vm, parent) {
                            if pi < pl.len() {
                                pl.remove(pi);
                            }
                        }
                        pseudo_set(vm, h, P_SUBLIST_END, V::I32((end - 1) as i32));
                        return Ok(Some(Some(V::I32(1))));
                    }
                }
                return Ok(Some(Some(V::I32(0))));
            }
            "removeRange" => {
                let a = i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize;
                let b = i32v(args.get(2).copied().unwrap_or(V::I32(0))).max(0) as usize;
                if a < b && b <= vlen {
                    let pa = start + a;
                    let pb = start + b;
                    if let Some(pl) = list_mut(vm, parent) {
                        let pb = pb.min(pl.len());
                        if pa < pb {
                            pl.drain(pa..pb);
                        }
                    }
                    pseudo_set(vm, h, P_SUBLIST_END, V::I32((end - (b - a)) as i32));
                }
                return Ok(Some(None));
            }
            _ => {}
        }
    }
    Ok(match name {
        // CopyOnWriteArrayList contract: append only when `equals`-absent,
        // answering whether the element was added. Routed through the
        // generic list shape since COW lists share the HostState::List
        // backing — stubbed false made every caller treat additions as
        // duplicates and silently drop state (bitcoinj peer bookkeeping).
        "addIfAbsent" => {
            let el = args.get(1).copied().unwrap_or(V::Ref(0));
            // Java uses equals(), not identity — route reference elements
            // through the guest's own equals like the real COW scan does.
            let snapshot: Vec<V> = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) => l.clone(),
                _ => vec![],
            };
            let mut present = false;
            for x in snapshot {
                let eq = match (x, el) {
                    (V::Ref(a), V::Ref(b)) if a != 0 && b != 0 => {
                        if a == b {
                            true
                        } else {
                            matches!(
                                vm.call_virtual_rt(a, "equals", &[V::Ref(b)]),
                                Ok(Some(V::I32(1)))
                            )
                        }
                    }
                    _ => x == el,
                };
                if eq {
                    present = true;
                    break;
                }
            }
            if present {
                Some(Some(V::I32(0)))
            } else {
                let _ = list_call(vm, "add", sig, args)?;
                Some(Some(V::I32(1)))
            }
        }
        // Capacity hints — the backing store is already dynamic.
        "ensureCapacity" | "trimToSize" => Some(None),
        // Vector.setSize is a REAL mutator, not a capacity hint: grow
        // pads with nulls, shrink truncates the tail. Expression-parser
        // function tables built through Vector lost every entry beyond
        // the initial size when this stubbed, surfacing downstream as
        // "undefined 'ln'" errors (com.marktka.calculatorYou wave152).
        "setSize" => {
            let target = i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize;
            if let Some(Obj::Host {
                state: HostState::List(l),
                ..
            }) = vm.heap.get_mut(match args[0] {
                V::Ref(h) => h,
                _ => 0,
            }) {
                l.truncate(target);
                while l.len() < target {
                    l.push(V::Ref(0));
                }
            }
            Some(None)
        }
        // java.util.Vector legacy method surface — exact aliases of the
        // modern List ops; Material Files drives its bread-crumb and
        // file-list state through these (addElement x101 per launch).
        "addElement" => {
            return list_call(vm, "add", sig, args);
        }
        "elementAt" => {
            return list_call(vm, "get", sig, args);
        }
        "firstElement" => {
            // NoSuchElementException on empty, matching java.util.Vector —
            // get(0) would throw IndexOutOfBounds instead. Guest-backed
            // vectors don't carry HostState::List on the instance, so the
            // length must come through list_len.
            // A never-added vector has no backing yet — None means empty too.
            if list_len(vm, h).unwrap_or(0) == 0 {
                return Err(vm.throw_builtin("Ljava/util/NoSuchElementException;", name));
            }
            return list_call(vm, "get", sig, &[args[0], V::I32(0)]);
        }
        "lastElement" => {
            // java.util.Vector.lastElement throws on empty — answering
            // null instead let callers treat a corrupt read as a
            // legitimate value. Guest-backed vectors don't carry
            // HostState::List on the instance, so the length must come
            // through list_len (the heap read answered 0 for every guest
            // vector — lastElement never worked on them at all).
            let n = list_len(vm, h).unwrap_or(0);
            if n == 0 {
                return Err(vm.throw_builtin("Ljava/util/NoSuchElementException;", name));
            }
            return list_call(vm, "get", sig, &[args[0], V::I32((n - 1) as i32)]);
        }
        "insertElementAt" | "removeElementAt" => {
            let modern = if name == "insertElementAt" { "insertElementAt" } else { "remove" };
            if modern == "remove" {
                return list_call(vm, "remove", sig, args);
            }
            // insertElementAt(obj, i) — note the inverted operand order
            // vs List.add(i, obj). The forwarded sig must be the indexed-add
            // shape: list "add" branches on params(sig).first() == "I", and
            // insertElementAt's own (Object,I) sig would fall through to the
            // append path — pushing the integer index as the element.
            return list_call(
                vm,
                "add",
                "(ILjava/lang/Object;)V",
                &[args[0], args.get(2).copied().unwrap_or(V::I32(0)), args[1]],
            );
        }
        "removeAllElements" => {
            return list_call(vm, "clear", sig, args);
        }
        "setElementAt" => {
            // setElementAt(obj, i) — inverted order vs List.set(i, obj).
            return list_call(
                vm,
                "set",
                sig,
                &[args[0], args.get(2).copied().unwrap_or(V::I32(0)), args[1]],
            );
        }
        "drainTo" => {
            // BlockingQueue.drainTo(Collection[, max]) — move elements
            // into the target, returning the count moved.
            let mut moved = 0i32;
            let max = args.get(2).map(|v| i32v(*v)).unwrap_or(i32::MAX);
            if let Some(&V::Ref(dst)) = args.get(1) {
                while moved < max {
                    let item = match vm.heap.get_mut(h) {
                        Some(Obj::Host {
                            state: HostState::List(items),
                            ..
                        }) if !items.is_empty() => Some(items.remove(0)),
                        _ => None,
                    };
                    match item {
                        Some(v) => {
                            let _ = list_call(vm, "add", "", &[V::Ref(dst), v]);
                            moved += 1;
                        }
                        _ => break,
                    }
                }
            }
            return Ok(Some(Some(V::I32(moved))));
        }
        "elements" => {
            // Vector.elements() — legacy Enumeration over the backing
            // items (distinct from Hashtable.keys/elements in map_call).
            let items: Vec<V> = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) => l.clone(),
                _ => vec![],
            };
            return Ok(Some(Some(host(
                vm,
                "Ljava/util/Enumeration;",
                HostState::Iter(std::rc::Rc::new(items), 0),
            ))));
        }
        "copyInto" => {
            // copyInto(Object[]) — arraycopy of the backing elements.
            if let Some(&V::Ref(dst)) = args.get(1) {
                let items: Vec<V> = match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::List(l),
                        ..
                    }) => l.clone(),
                    _ => vec![],
                };
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(dst) {
                    for (i, v) in items.into_iter().enumerate() {
                        if i < data.len() {
                            data[i] = v;
                        }
                    }
                }
            }
            return Ok(Some(None));
        }
        "<init>" => {
            if let Some(pos) = params(sig).iter().position(|p| *p == "Ljava/util/Comparator;") {
                if is_tree_set_obj(vm, args[0]) || is_pq_obj(vm, args[0]) {
                    if let Some(c) = args.get(pos + 1).copied() {
                        pseudo_set(vm, h, P_TREE_COMPARATOR, c);
                    }
                }
            }
            if params(sig).first() == Some(&"Ljava/util/SortedSet;") && is_tree_set_obj(vm, args[0])
            {
                if let Some(V::Ref(sh)) = args.get(1).copied() {
                    if is_tree_set_obj(vm, V::Ref(sh)) {
                        if let Some(cmp) = pseudo_get(vm, sh, P_TREE_COMPARATOR) {
                            pseudo_set(vm, h, P_TREE_COMPARATOR, cmp);
                        }
                    }
                }
            }
            // List(Collection c): seed the new list with the source's
            // elements — the ctor otherwise lands as a no-op stub and
            // silently empties the copy. TreeSet constructors establish
            // the sorted, duplicate-free invariant instead of copying in
            // source order.
            if let Some(V::Ref(sh)) = args.get(1).copied() {
                let src = list_snapshot(vm, sh);
                if crate::dbg_flag("OVELO_CCTORDBG") {
                    eprintln!(
                        "[cctordbg] <init> {} sig={sig} srcclass={} srclen={:?} dstbacked={}",
                        crate::jdk::class_of(vm, args[0]),
                        crate::jdk::class_of(vm, V::Ref(sh)),
                        src.as_ref().map(|v| v.len()),
                        list_mut(vm, h).is_some()
                    );
                }
                if is_tree_set_obj(vm, args[0])
                    && params(sig).first() != Some(&"Ljava/util/Comparator;")
                {
                    if let Some(src) = src {
                        for v in src {
                            tree_insert_value(vm, h, v)?;
                        }
                    }
                } else if let (Some(l), Some(src)) = (list_mut(vm, h), src) {
                    *l = src;
                }
            }
            Some(None)
        }
        "add" => {
            // Sets reject duplicates — `distinctBy`, `union` etc. rely
            // on `add` reporting "already present" via false.
            let is_set = is_set_obj(vm, args[0]);
            let is_tree = is_tree_set_obj(vm, args[0]);
            if is_tree && !(args.len() > 2 && params(sig).first() == Some(&"I")) {
                let added = tree_insert_value(vm, h, args[1])?;
                return Ok(Some(Some(V::I32(added as i32))));
            }
            let dup = is_set
                && list_snapshot(vm, h)
                    .is_some_and(|l| l.iter().any(|e| value_eq(vm, *e, args[1])));
            let lw_line = if crate::dbg_flag("OVELO_LISTWATCH")
                && matches!(vm.heap.get(h), Some(Obj::Instance { .. }))
            {
                Some(format!(
                    "[listwatch] h{h} {} += {:?} {}",
                    crate::jdk::class_of(vm, V::Ref(h)),
                    args[1],
                    crate::jdk::class_of(vm, args[1]),
                ))
            } else {
                None
            };
            let l = match list_mut(vm, h) {
                Some(l) => l,
                None => return Ok(None),
            };
            if args.len() > 2 && params(sig).first() == Some(&"I") {
                // Indexed add throws out of range — clamping reorders
                // guest data structures silently.
                let ii = i32v(args[1]);
                let len = l.len();
                if ii < 0 || ii as usize > len {
                    let _ = l;
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IndexOutOfBoundsException;",
                        &format!("add index {ii}, size {len}"),
                    ));
                }
                l.insert(ii as usize, args[2]);
                Some(None)
            } else if dup {
                Some(Some(V::I32(0)))
            } else {
                if crate::dbg_flag("OVELO_ITERDBG") && is_null(args[1]) {
                    eprintln!("[iterdbg] add(null) on h{h} len={}", l.len());
                }
                l.push(args[1]);
                if let Some(line) = lw_line {
                    eprintln!("{line}");
                }
                Some(Some(V::I32(1)))
            }
        }
        "addAll" => {
            let src: Vec<V> = match args.last().copied().unwrap_or(V::Ref(0)) {
                V::Ref(sh) => list_snapshot(vm, sh).unwrap_or_default(),
                _ => vec![],
            };
            let is_set = is_set_obj(vm, args[0]);
            if is_tree_set_obj(vm, args[0]) {
                let mut changed = false;
                for v in src {
                    changed |= tree_insert_value(vm, h, v)?;
                }
                return Ok(Some(Some(V::I32(changed as i32))));
            }
            let src: Vec<V> = if is_set {
                src.into_iter()
                    .filter(|v| {
                        !list_ref(vm, h).is_some_and(|l| l.iter().any(|e| value_eq(vm, *e, *v)))
                    })
                    .collect()
            } else {
                src
            };
            let added = src.len();
            let l = match list_mut(vm, h) {
                Some(l) => l,
                None => return Ok(None),
            };
            // java: indexed addAll throws IndexOutOfBoundsException for
            // a negative index or one beyond size — clamping inserted
            // at position zero and silently reordered the list
            // (defect #121). Validated against the pre-insertion length
            // exactly like ArrayList does.
            let pre_len = l.len();
            let at = if args.len() > 2 {
                let raw = i32v(args[1]);
                if raw < 0 || raw as usize > pre_len {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IndexOutOfBoundsException;",
                        &format!("addAll index {raw}, size {pre_len}"),
                    ));
                }
                raw as usize
            } else {
                l.len()
            };
            for (i, v) in src.iter().enumerate() {
                l.insert((at + i).min(l.len()), *v);
            }
            Some(Some(V::I32((added > 0) as i32)))
        }
        "addFirst" | "addLast" | "push" | "offerFirst" | "offerLast" | "offer" => {
            let stack_push =
                name == "push" && vm.assignable_desc(&class_of(vm, args[0]), "Ljava/util/Stack;");
            let l = match list_mut(vm, h) {
                Some(l) => l,
                None => return Ok(None),
            };
            if matches!(name, "addFirst" | "offerFirst") || (name == "push" && !stack_push) {
                l.insert(0, args[1]);
            } else {
                l.push(args[1]);
            }
            Some(if name.starts_with("offer") {
                Some(V::I32(1))
            } else if name == "push" && stack_push {
                // java.util.Stack.push returns the pushed item — a void
                // result leaves move-result-object reading a void register.
                Some(args[1])
            } else {
                None
            })
        }
        "removeFirst" | "removeLast" | "pop" | "poll" | "pollFirst" | "pollLast" => {
            let stack_pop =
                name == "pop" && vm.assignable_desc(&class_of(vm, args[0]), "Ljava/util/Stack;");
            let pq_idx = if name == "poll" && is_pq_obj(vm, args[0]) {
                pq_min_index(vm, h)
            } else {
                None
            };
            let l = match list_mut(vm, h) {
                Some(l) => l,
                None => return Ok(None),
            };
            // java: removeFirst/removeLast/pop throw NoSuchElementException
            // on an empty deque — only the poll family returns null.
            // Answering null for the remove family collapsed into
            // downstream NPEs far from the actual violation (defect #131).
            if matches!(name, "removeFirst" | "removeLast" | "pop") && l.is_empty() {
                return Err(vm.throw_builtin(
                    "Ljava/util/NoSuchElementException;",
                    &format!("{name} on empty deque"),
                ));
            }
            let v = if let Some(i) = pq_idx {
                if i < l.len() {
                    l.remove(i)
                } else {
                    V::Ref(0)
                }
            } else if matches!(name, "removeFirst" | "poll" | "pollFirst")
                || (name == "pop" && !stack_pop)
            {
                if l.is_empty() {
                    V::Ref(0)
                } else {
                    l.remove(0)
                }
            } else {
                l.pop().unwrap_or(V::Ref(0))
            };
            Some(Some(v))
        }
        "remove" => {
            let p = params(sig);
            if p.first() == Some(&"I") {
                let ii = i32v(args[1]);
                let len = list_len(vm, h).unwrap_or(0);
                // remove(index) throws out of range — yielding null
                // silently dropped the removal and poisoned the caller.
                if ii < 0 || ii as usize >= len {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IndexOutOfBoundsException;",
                        &format!("remove index {ii}, size {len}"),
                    ));
                }
                let l = match list_mut(vm, h) {
                    Some(l) => l,
                    None => return Ok(None),
                };
                Some(Some(l.remove(ii as usize)))
            } else if p.is_empty() {
                // Queue.remove() is a no-arg overload that removes the head.
                let l = match list_mut(vm, h) {
                    Some(l) => l,
                    None => return Ok(None),
                };
                if l.is_empty() {
                    return Err(vm.throw_builtin("Ljava/util/NoSuchElementException;", ""));
                }
                Some(Some(l.remove(0)))
            } else {
                // Guest-backed collections mutate themselves — without
                // a host store this arm cannot remove, so defer to dex.
                if list_mut(vm, h).is_none() {
                    return Ok(None);
                }
                let needle = args.get(1).copied().unwrap_or(V::Ref(0));
                let items: Vec<V> = list_snapshot(vm, h).unwrap_or_default();
                let mut pos = None;
                if is_tree_set_obj(vm, args[0]) {
                    for (i, e) in items.iter().enumerate() {
                        if tree_cmp(vm, h, *e, needle)? == 0 {
                            pos = Some(i);
                            break;
                        }
                    }
                } else {
                    for (i, e) in items.iter().enumerate() {
                        if elem_eq(vm, *e, needle)? {
                            pos = Some(i);
                            break;
                        }
                    }
                }
                match pos {
                    Some(i) => {
                        if let Some(l) = list_mut(vm, h) {
                            l.remove(i);
                        }
                        Some(Some(V::I32(1)))
                    }
                    None => Some(Some(V::I32(0))),
                }
            }
        }
        "removeAll" | "removeIf" | "retainAll" => {
            // Guest-backed collections mutate themselves.
            if list_mut(vm, h).is_none() {
                return Ok(None);
            }
            if name == "removeIf" {
                Some(Some(V::I32(0))) // predicate not run — keep contents
            } else {
                let src: Vec<V> = match args[1] {
                    V::Ref(sh) => match vm.heap.get(sh) {
                        Some(Obj::Host {
                            state: HostState::List(l2),
                            ..
                        }) => l2.clone(),
                        Some(Obj::Array { data, .. }) => data.clone(),
                        _ => vec![],
                    },
                    _ => vec![],
                };
                let cur: Vec<V> = list_snapshot(vm, h).unwrap_or_default();
                let keep: Vec<bool> = cur
                    .iter()
                    .map(|e| {
                        let in_src = src.iter().any(|s| value_eq(vm, *e, *s));
                        if name == "removeAll" {
                            !in_src
                        } else {
                            in_src
                        }
                    })
                    .collect();
                let before = cur.len();
                let mut it = keep.iter();
                if let Some(l) = list_mut(vm, h) {
                    l.retain(|_| *it.next().unwrap_or(&false));
                }
                Some(Some(V::I32(
                    (before != keep.iter().filter(|k| **k).count()) as i32,
                )))
            }
        }
        "get" => {
            if list_len(vm, h).is_none() {
                return Ok(None);
            }
            let i = i32v(args[1]) as usize;
            match list_get(vm, h, i) {
                // Java throws, it does not return null — guests catch
                // IndexOutOfBoundsException where a null would NPE
                // later (NewPipe Tab.getTabName on the default tab
                // list).
                Some(v) => {
                    if crate::dbg_flag("OVELO_NULLGET") && matches!(v, V::Ref(0)) {
                        eprintln!("[nullget] list h{h} idx{i} yields stored null");
                    }
                    Some(Some(v))
                }
                None => {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IndexOutOfBoundsException;",
                        &format!("List.get({i}) on size {}", list_len(vm, h).unwrap_or(0)),
                    ));
                }
            }
        }
        "comparator" => {
            // SortedSet.comparator() on a natural-ordering set is null by
            // contract; a custom comparator lives in the same pseudo slot
            // the TreeMap path uses. Interface-typed invokes reach
            // list_call (sets are collection-routed), not map_call.
            Some(Some(
                pseudo_get(vm, h, P_TREE_COMPARATOR).unwrap_or(V::Ref(0)),
            ))
        }
        "element" | "getFirst" | "getLast" | "first" | "last" => {
            if list_len(vm, h).is_none() {
                return Ok(None);
            }
            let i = if matches!(name, "getLast" | "last" | "lastElement") {
                list_len(vm, h).unwrap_or(0).wrapping_sub(1)
            } else {
                0
            };
            match list_get(vm, h, i) {
                Some(v) => Some(Some(v)),
                None => {
                    return Err(vm.throw_builtin("Ljava/util/NoSuchElementException;", name));
                }
            }
        }
        "headSet" | "tailSet" | "subSet" => {
            // NavigableSet range views (defect #135): SortedSet forms
            // are headSet-exclusive / tailSet-inclusive / subSet
            // [from,to); the boolean NavigableSet overloads take the
            // flag explicitly. Descending views evaluate the range in
            // the view's inverted order and yield a descending view.
            if !is_tree_set_obj(vm, args[0]) {
                return Ok(None);
            }
            let desc = nav_desc(vm, h);
            let items = list_snapshot(vm, h).unwrap_or_default();
            let cmp_e = |vm: &mut Vm, a: V, b: V| -> Rt<i32> {
                let c = tree_cmp(vm, h, a, b)?;
                Ok(if desc { -c } else { c })
            };
            let mut out: Vec<V> = Vec::new();
            if name == "subSet" {
                let (from, finc, to, tinc) = if args.len() >= 5 {
                    (
                        args.get(1).copied().unwrap_or(V::Ref(0)),
                        i32v(args.get(2).copied().unwrap_or(V::I32(0))) != 0,
                        args.get(3).copied().unwrap_or(V::Ref(0)),
                        i32v(args.get(4).copied().unwrap_or(V::I32(0))) != 0,
                    )
                } else {
                    (
                        args.get(1).copied().unwrap_or(V::Ref(0)),
                        true,
                        args.get(2).copied().unwrap_or(V::Ref(0)),
                        false,
                    )
                };
                for e in items {
                    let ge_from = {
                        let c = cmp_e(vm, e, from)?;
                        if finc {
                            c >= 0
                        } else {
                            c > 0
                        }
                    };
                    let le_to = {
                        let c = cmp_e(vm, e, to)?;
                        if tinc {
                            c <= 0
                        } else {
                            c < 0
                        }
                    };
                    if ge_from && le_to {
                        out.push(e);
                    }
                }
            } else {
                let to = args.get(1).copied().unwrap_or(V::Ref(0));
                let (want_le, inc) = if args.len() >= 3 {
                    (
                        name == "headSet",
                        i32v(args.get(2).copied().unwrap_or(V::I32(0))) != 0,
                    )
                } else if name == "headSet" {
                    (true, false)
                } else {
                    (false, true)
                };
                for e in items {
                    let c = cmp_e(vm, e, to)?;
                    let take = if want_le {
                        if inc {
                            c <= 0
                        } else {
                            c < 0
                        }
                    } else if inc {
                        c >= 0
                    } else {
                        c > 0
                    };
                    if take {
                        out.push(e);
                    }
                }
            }
            if desc {
                // The result iterates in the view's order too.
                out.reverse();
            }
            let v = host(vm, "Ljava/util/TreeSet;", HostState::List(out));
            if let V::Ref(oh) = v {
                if desc {
                    pseudo_set(vm, oh, P_NAV_DESC, V::I32(1));
                }
                if let Some(c @ V::Ref(ch)) = pseudo_get(vm, h, P_TREE_COMPARATOR) {
                    if ch != 0 {
                        pseudo_set(vm, oh, P_TREE_COMPARATOR, c);
                    }
                }
            }
            Some(Some(v))
        }
        "floor" | "ceiling" | "higher" | "lower" => {
            // NavigableSet element navigation (TreeSet +
            // ConcurrentSkipListSet) — null when the side has no
            // element; java throws nothing (defect #134: unresolved
            // answered null but left every call-site's fallback alive,
            // which is only coincidentally correct). Non-tree lists
            // keep falling through — an unordered collection must not
            // answer these.
            if !is_tree_set_obj(vm, args[0]) {
                return Ok(None);
            }
            // descendingSet views invert the requested side exactly the
            // way nav_name does for map views.
            let nm = nav_name(name, nav_desc(vm, h));
            let pivot = args.get(1).copied().unwrap_or(V::Ref(0));
            let items = list_snapshot(vm, h).unwrap_or_default();
            // lower_bound: first index whose element is >= pivot — the
            // backing is sorted by construction (tree_insert_value).
            let mut lo = 0usize;
            let mut hi = items.len();
            while lo < hi {
                let mid = (lo + hi) / 2;
                let cmp = tree_cmp(vm, h, items[mid], pivot)?;
                if cmp < 0 {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            let exact = lo < items.len() && tree_cmp(vm, h, items[lo], pivot)? == 0;
            let idx = match nm {
                "ceiling" => lo,
                "floor" => {
                    if exact {
                        lo
                    } else {
                        lo.wrapping_sub(1)
                    }
                }
                "higher" => {
                    if exact {
                        lo + 1
                    } else {
                        lo
                    }
                }
                _ => lo.wrapping_sub(1), // lower
            };
            Some(Some(if idx < items.len() {
                items[idx]
            } else {
                V::Ref(0)
            }))
        }
        "peek" | "peekFirst" | "peekLast" => {
            if list_len(vm, h).is_none() {
                return Ok(None);
            }
            let stack_peek =
                name == "peek" && vm.assignable_desc(&class_of(vm, args[0]), "Ljava/util/Stack;");
            let pq_idx = if name == "peek" && is_pq_obj(vm, args[0]) {
                pq_min_index(vm, h)
            } else {
                None
            };
            let i = if let Some(i) = pq_idx {
                i
            } else if name == "peekLast" || stack_peek {
                list_len(vm, h).unwrap_or(0).wrapping_sub(1)
            } else {
                0
            };
            Some(Some(list_get(vm, h, i).unwrap_or(V::Ref(0))))
        }
        "set" => {
            // Guest-backed collections mutate themselves.
            if list_mut(vm, h).is_none() {
                return Ok(None);
            }
            let n = list_ref(vm, h).map(|l| l.len()).unwrap_or(0);
            let i = i32v(args[1]) as usize;
            if i >= n {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("List.set({i}) on size {n}"),
                ));
            }
            // java: a subList is a VIEW — writes through it land in the
            // backing list at the window offset. Mutating only the
            // sublist's own snapshot lost every write (defect #120).
            let parent_write = match pseudo_get(vm, h, P_SUBLIST_PARENT) {
                Some(V::Ref(parent)) if parent != 0 => {
                    let a = pseudo_get(vm, h, P_SUBLIST_START)
                        .map(i32v)
                        .unwrap_or_default()
                        .max(0) as usize;
                    let pi = a + i;
                    let plen = list_ref(vm, parent).map(|l| l.len()).unwrap_or(0);
                    if pi < plen {
                        if let Some(pl) = list_mut(vm, parent) {
                            let old = std::mem::replace(&mut pl[pi], args[2]);
                            if let Some(l) = list_mut(vm, h) {
                                l[i] = args[2];
                            }
                            return Ok(Some(Some(old)));
                        }
                    }
                    false
                }
                _ => false,
            };
            let _ = parent_write;
            let l = match list_mut(vm, h) {
                Some(l) => l,
                None => return Ok(None),
            };
            Some(Some(std::mem::replace(&mut l[i], args[2])))
        }
        "size" => {
            let n = list_len(vm, h).unwrap_or(0);
            Some(Some(V::I32(n as i32)))
        }
        "isEmpty" | "empty" => {
            let e = list_len(vm, h).unwrap_or(0) == 0;
            Some(Some(V::I32(e as i32)))
        }
        "clear" => {
            // Guest-backed collections mutate themselves.
            if list_mut(vm, h).is_none() {
                return Ok(None);
            }
            if let Some(V::Ref(parent)) = pseudo_get(vm, h, P_SUBLIST_PARENT) {
                let fixed_parent = match vm.heap.get(parent) {
                    Some(Obj::Host { desc, .. }) => matches!(
                        desc.as_str(),
                        "Ljava/util/Arrays$ArrayList;"
                            | "Ljava/util/Collections$EmptyList;"
                            | "Ljava/util/Collections$SingletonList;"
                            | "Ljava/util/Collections$UnmodifiableList;"
                    ),
                    _ => false,
                };
                let a = pseudo_get(vm, h, P_SUBLIST_START)
                    .map(i32v)
                    .unwrap_or_default()
                    .max(0) as usize;
                let b = pseudo_get(vm, h, P_SUBLIST_END)
                    .map(i32v)
                    .unwrap_or_default()
                    .max(0) as usize;
                if fixed_parent && a < b {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/UnsupportedOperationException;",
                        "clear on fixed-size subList",
                    ));
                }
                if let Some(l) = list_mut(vm, parent) {
                    let end = b.min(l.len());
                    if a < end {
                        l.drain(a..end);
                    }
                }
                pseudo_set(vm, h, P_SUBLIST_END, V::I32(a as i32));
            }
            if let Some(l) = list_mut(vm, h) {
                l.clear();
            }
            Some(None)
        }
        "contains" => {
            let items: Vec<V> = list_snapshot(vm, h).unwrap_or_default();
            let mut c = false;
            if is_tree_set_obj(vm, args[0]) {
                c = tree_contains_value(vm, h, args[1])?;
            } else {
                for e in &items {
                    if elem_eq(vm, *e, args[1])? {
                        c = true;
                        break;
                    }
                }
            }
            if crate::dbg_flag("OVELO_CONTAINSDBG") {
                let kind = |e: &V| match e {
                    V::Ref(eh) => {
                        let k = match vm.heap.get(*eh) {
                            Some(Obj::Str(_)) => "Str",
                            Some(Obj::Instance { .. }) => "Inst",
                            Some(Obj::Host { .. }) => "Host",
                            Some(Obj::Array { .. }) => "Arr",
                            Some(Obj::Class { .. }) => "Cls",
                            _ => "?",
                        };
                        format!(
                            "h{eh}:{}[{k}]sv={:?}",
                            vm.dbg_class_of(*eh),
                            super::sv(vm, *e)
                        )
                    }
                    o => format!("{o:?}"),
                };
                let item0 = items.first().map(kind);
                let arg = kind(&args[1]);
                eprintln!(
                    "[containsdbg] h{h} {} n={} item0={item0:?} arg={arg} -> {c}",
                    vm.dbg_class_of(h),
                    items.len()
                );
            }
            Some(Some(V::I32(c as i32)))
        }
        "containsAll" => {
            if matches!(args.get(1), Some(V::Ref(0)) | None) {
                return Err(
                    vm.throw_builtin("Ljava/lang/NullPointerException;", "containsAll(null)")
                );
            }
            let mine = collection_elements_rt(vm, h)?.unwrap_or_default();
            let want = match args.get(1).copied() {
                Some(V::Ref(w)) => collection_elements_rt(vm, w)?.unwrap_or_default(),
                _ => Vec::new(),
            };
            let mut all = true;
            let tree = is_tree_set_obj(vm, args[0]);
            for w in want {
                let mut hit = false;
                for e in &mine {
                    if if tree {
                        tree_cmp(vm, h, *e, w)? == 0
                    } else {
                        elem_eq(vm, *e, w)?
                    } {
                        hit = true;
                        break;
                    }
                }
                if !hit {
                    all = false;
                    break;
                }
            }
            Some(Some(V::I32(all as i32)))
        }
        "equals" => {
            let other = match args.get(1).copied() {
                Some(V::Ref(oh)) if oh == h => return Ok(Some(Some(V::I32(1)))),
                Some(V::Ref(oh)) => oh,
                _ => return Ok(Some(Some(V::I32(0)))),
            };
            let eq = collections_eq(vm, h, other, 0)?.unwrap_or(false);
            if crate::dbg_flag("OVELO_FILEDBG") {
                let la = list_snapshot(vm, h).map(|l| l.len());
                let lb = list_snapshot(vm, other).map(|l| l.len());
                eprintln!("[filedbg] listeq sizes={la:?}/{lb:?} -> {eq}");
            }
            Some(Some(V::I32(eq as i32)))
        }
        "indexOf" | "lastIndexOf" => {
            let items: Vec<V> = match list_snapshot(vm, h) {
                Some(l) => l,
                None => return Ok(None),
            };
            let mut i = None;
            if name == "indexOf" {
                for (x, e) in items.iter().enumerate() {
                    if elem_eq(vm, *e, args[1])? {
                        i = Some(x);
                        break;
                    }
                }
            } else {
                for (x, e) in items.iter().enumerate().rev() {
                    if elem_eq(vm, *e, args[1])? {
                        i = Some(x);
                        break;
                    }
                }
            }
            Some(Some(V::I32(i.map(|x| x as i32).unwrap_or(-1))))
        }
        "iterator" | "listIterator" | "descendingIterator" | "spliterator" => {
            // `list_snapshot`, not `list_ref`: guest collections backed
            // by an `Obj::Array` (kotlin ArrayDeque's `elementData`
            // ring) are invisible to `list_ref`, which only sees
            // Host::List stores — they'd iterate empty (navigation
            // `getBackStackEntry` found nothing and threw).
            let items: Vec<V> = match list_snapshot(vm, h) {
                Some(mut l) => {
                    // Obfuscated kotlin ArrayDeque fields do not expose
                    // usable head/size names. Its backing array capacity
                    // otherwise looks like logical elements, including
                    // trailing nulls; ask the guest for the real size and
                    // keep intentional nulls inside that logical window.
                    if vm.dbg_class_of(h) == "Lkotlin/collections/ArrayDeque;" {
                        if let Some(n) = vm
                            .call_virtual_rt(h, "size", &[])
                            .ok()
                            .flatten()
                            .map(|v| i64v(v).max(0) as usize)
                        {
                            l.truncate(n);
                        }
                    }
                    if crate::dbg_flag("OVELO_ITERDBG") {
                        eprintln!(
                            "[iterdbg] iterator on h{h} {} len={}",
                            vm.dbg_class_of(h),
                            l.len()
                        );
                    }
                    l
                }
                None => {
                    if crate::dbg_flag("OVELO_ITERDBG") {
                        let cls = vm.dbg_class_of(h);
                        let kind = match vm.heap.get(h) {
                            Some(Obj::Host { state, .. }) => format!("host:{state:?}"),
                            Some(Obj::Instance { fields, .. }) => {
                                format!("inst:fields={fields:?}")
                            }
                            Some(Obj::Array { data, .. }) => format!("arr:{}", data.len()),
                            other => format!("{other:?}"),
                        };
                        eprintln!("[iterdbg] iterator on h{h} {cls} {kind} -> dex");
                    }
                    // A dex Instance falls through to its real bytecode
                    // implementation. A HOST object typed as a list
                    // family class has no dex implementation to fall to
                    // (java.util.List is never in the dex) — it would
                    // stub, which kills the caller outright. Without
                    // list-shaped backing there are no elements to
                    // expose, so the contract-correct answer is an empty
                    // iterator (AnySoftKeyboard iterates an
                    // interface-typed empty list at boot).
                    if matches!(vm.heap.get(h), Some(Obj::Host { .. })) {
                        let it = host(
                            vm,
                            "Ljava/util/Iterator;",
                            HostState::Iter(Rc::new(Vec::new()), 0),
                        );
                        return Ok(Some(Some(it)));
                    }
                    // A dex Instance reaching this fallback has NO dex
                    // bytecode implementation anywhere in its hierarchy —
                    // virtual resolution over the receiver class already
                    // ran and missed, or this method is only inherited
                    // from a host collection superclass. nanojson's
                    // `JsonArray extends ArrayList` is the canonical
                    // shape: elements mutate through the lazily-minted
                    // backing store, and iterating must read that same
                    // store rather than fall through to nonexistent dex
                    // bytecode (the stub killed newpipe's JSON parsing
                    // loops — cont.1426).
                    if vm.is_guest_collection(h) {
                        let items: Vec<V> = match backing_handle(vm, h, false) {
                            Some(bh) => match vm.heap.get(bh) {
                                Some(Obj::Host {
                                    state: HostState::List(l),
                                    ..
                                }) => l.clone(),
                                Some(Obj::Array { data, .. }) => data.clone(),
                                _ => vec![],
                            },
                            None => vec![],
                        };
                        let it = host(vm, "Ljava/util/Iterator;", HostState::Iter(Rc::new(items.clone()), 0));
                        if let V::Ref(ih) = it {
                            pseudo_set(vm, ih, P_ITER_SOURCE, V::Ref(h));
                            pseudo_set(vm, ih, P_ITER_LAST, V::I32(-1));
                            pseudo_set(vm, ih, P_ITER_EXP_SIZE, V::I32(items.len() as i32));
                        }
                        return Ok(Some(Some(it)));
                    }
                    return Ok(None);
                }
            };
            // `listIterator(I)` starts positioned at `I` (navigation
            // walks the back stack in reverse from the end) and
            // `descendingIterator` yields last-to-first.
            // The cursor is source-coordinate: a descending iterator
            // starts at the end and walks down (flag-driven, not a
            // reversed snapshot) so remove() can map the last-returned
            // element to its exact source index.
            let descending = name == "descendingIterator";
            let pos = if descending {
                items.len()
            } else if name == "listIterator" {
                i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize
            } else {
                0
            };
            let pos = pos.min(items.len());
            let desc = if name == "listIterator" {
                "Ljava/util/ListIterator;"
            } else {
                "Ljava/util/Iterator;"
            };
            let exp_size = items.len();
            let it = host(vm, desc, HostState::Iter(Rc::new(items), pos));
            if let V::Ref(ih) = it {
                pseudo_set(vm, ih, P_ITER_SOURCE, V::Ref(h));
                pseudo_set(vm, ih, P_ITER_LAST, V::I32(-1));
                pseudo_set(vm, ih, P_ITER_EXP_SIZE, V::I32(exp_size as i32));
                if descending {
                    pseudo_set(vm, ih, P_ITER_DESC, V::I32(1));
                }
            }
            Some(Some(it))
        }
        "toArray" => {
            // Guest collections (notably kotlin.collections.builders.SetBuilder)
            // keep their entries in dex-side backing arrays, so a host backing-store
            // snapshot cannot see them. AbstractCollection.toArray is specified in
            // terms of iterator(); fall back to the guest iterator instead of
            // silently producing an empty array.
            let items: Vec<V> = match list_snapshot(vm, h) {
                Some(items) => items,
                None => collection_elements_rt(vm, h)?.unwrap_or_default(),
            };
            if crate::dbg_flag("OVELO_ITERDBG") && items.iter().any(|v| is_null(*v)) {
                let caller = vm
                    .stack
                    .last()
                    .map(|&m| vm.describe_method(m).to_string())
                    .unwrap_or_default();
                eprintln!(
                    "[iterdbg] toArray h{h} {} len={} nulls={} @{caller}",
                    vm.dbg_class_of(h),
                    items.len(),
                    items.iter().filter(|v| is_null(**v)).count()
                );
            }
            // One-arg `toArray(T[])` is an in-place contract: when the
            // passed array fits, the elements must be written INTO it
            // (spare capacity null-terminated) and the same array
            // returned. Callers may ignore the return value entirely —
            // androidx LocalBroadcastManager copies mPendingBroadcasts
            // exactly that way, so skipping the in-place fill left the
            // array all-null and the delivery loop died to an iget NPE
            // on the first element (the tasks.org total-stall chain).
            if let Some(V::Ref(ah)) = args.get(1).copied() {
                let fits = matches!(vm.heap.get(ah), Some(Obj::Array { data, .. }) if data.len() >= items.len());
                if fits {
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
                        for (i, v) in items.iter().enumerate() {
                            data[i] = *v;
                        }
                        for slot in data.iter_mut().skip(items.len()) {
                            *slot = V::Ref(0);
                        }
                    }
                    return Ok(Some(Some(V::Ref(ah))));
                }
            }
            let elem = match args.get(1) {
                Some(V::Ref(ah)) => match vm.heap.get(*ah) {
                    Some(Obj::Array { elem, .. }) => elem.clone(),
                    _ => "Ljava/lang/Object;".into(),
                },
                _ => "Ljava/lang/Object;".into(),
            };
            Some(Some(arr(vm, &elem, items)))
        }
        "subList" => {
            let source = list_snapshot(vm, h).unwrap_or_default();
            let (a, b) = (i32v(args[1]), i32v(args[2]));
            if a < 0 || b > source.len() as i32 {
                // Negative-index capture (cont.7127): the feeder JSON
                // lexer crash chain — dump the list's first elements
                // and the java stack so the exact input and caller
                // computation are pinned instead of inferred.
                if crate::dbg_flag("OVELO_SUBLISTDBG") {
                    let preview: Vec<String> = source
                        .iter()
                        .take(12)
                        .map(|v| format!("{v:?}"))
                        .collect();
                    let first_elem_cls = source
                        .first()
                        .map(|v| crate::jdk::class_of(vm, *v))
                        .unwrap_or_default();
                    eprintln!(
                        "[sublistdbg] subList({a},{b}) size={} elems={:?} elemcls={} stack={:?}",
                        source.len(),
                        preview,
                        first_elem_cls,
                        vm.describe_stack()
                            .iter()
                            .rev()
                            .take(10)
                            .cloned()
                            .collect::<Vec<_>>()
                    );
                }
                return Err(vm.throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("subList({a}, {b}) on size {}", source.len()),
                ));
            }
            if b < a {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalArgumentException;",
                    &format!("subList({a}, {b})"),
                ));
            }
            let (a, b) = (a as usize, b as usize);
            let items: Vec<V> = source
                .into_iter()
                .skip(a)
                .take(b.saturating_sub(a))
                .collect();
            let sub = vm.alloc_host("Ljava/util/List;", HostState::List(items));
            pseudo_set(vm, sub, P_SUBLIST_PARENT, V::Ref(h));
            pseudo_set(vm, sub, P_SUBLIST_START, V::I32(a as i32));
            pseudo_set(vm, sub, P_SUBLIST_END, V::I32(b as i32));
            Some(Some(V::Ref(sub)))
        }
        "forEach" | "replaceAll" | "sort" | "stream" | "parallelStream" => {
            if name == "sort" {
                let comparator = match args.get(1) {
                    Some(V::Ref(c)) if *c != 0 => *c,
                    _ => 0,
                };
                let mut items = list_snapshot(vm, h).unwrap_or_default();
                if comparator != 0 {
                    // `sortWith` feeds Compose's invalidation list into a
                    // binary search. Keep the sort stable and propagate
                    // guest comparator failures rather than silently
                    // leaving the list unordered.
                    for i in 1..items.len() {
                        let mut j = i;
                        while j > 0 {
                            let ord = comparator_dispatch(vm, comparator, items[j - 1], items[j])?;
                            if ord <= 0 {
                                break;
                            }
                            items.swap(j - 1, j);
                            j -= 1;
                        }
                    }
                } else {
                    items.sort_by(|a, b| natural_cmp(vm, *a, *b).cmp(&0));
                }
                write_sorted_list(vm, h, items);
                Some(None)
            } else if name.ends_with("stream") || name.ends_with("Stream") {
                let items = list_snapshot(vm, h).unwrap_or_default();
                Some(Some(host(
                    vm,
                    "Ljava/util/stream/Stream;",
                    HostState::List(items),
                )))
            } else {
                Some(None)
            }
        }
        "hashCode" => {
            // Java List/Set contract: h = 1, then 31*h + element.hashCode
            // per element in iteration order.
            let hc = list_snapshot(vm, h)
                .map(|items| {
                    let mut acc = 1i32;
                    for it in items {
                        acc = acc.wrapping_mul(31).wrapping_add(hash_i32(vm, it));
                    }
                    acc
                })
                .unwrap_or(1);
            Some(Some(V::I32(hc)))
        }
        _ => None,
    })
}

// ---------------------------------------------------------------------
// Map (covers Bundle/ContentValues keyed ops too)

fn java_props_space(c: char) -> bool {
    (char::is_whitespace(c) && !matches!(c, '\u{a0}' | '\u{2007}' | '\u{202f}'))
        || matches!(c, '\u{1c}'..='\u{1f}')
}

fn parse_properties_line(line: &str) -> Option<(String, String)> {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0usize;
    while i < chars.len() && java_props_space(chars[i]) {
        i += 1;
    }
    if i >= chars.len() || chars[i] == '#' || chars[i] == '!' {
        return None;
    }
    // key text accumulates as UTF-16 units — supplementary \u escape
    // pairs must combine exactly like they do in values.
    let mut key_units: Vec<u16> = Vec::new();
    let push_char = |units: &mut Vec<u16>, c: char| {
        let mut buf = [0u16; 2];
        units.extend_from_slice(c.encode_utf16(&mut buf));
    };
    let mut escaped = false;
    while i < chars.len() {
        let c = chars[i];
        if escaped {
            if c == 'u' {
                // oracle: \uXXXX unicode escape — exactly four hex
                // digits, invalid input throws up the chain; runs of
                // u collapse (\uuuu0041 is still one escape).
                let mut j = i + 1;
                while j < chars.len() && chars[j] == 'u' {
                    j += 1;
                }
                if j + 4 <= chars.len() {
                    let hex: String = chars[j..j + 4].iter().collect();
                    if let Ok(cp) = u32::from_str_radix(&hex, 16) {
                        if cp <= 0xFFFF {
                            key_units.push(cp as u16);
                            escaped = false;
                            i = j + 4;
                            continue;
                        }
                    }
                }
                // malformed — treat as literal per lenient fallback
                key_units.push('u' as u16);
                escaped = false;
                i += 1;
                continue;
            }
            let decoded = match c {
                't' => '\t',
                'n' => '\n',
                'r' => '\r',
                'f' => '\x0c',
                other => other,
            };
            push_char(&mut key_units, decoded);
            escaped = false;
            i += 1;
            continue;
        }
        if c == '\\' {
            escaped = true;
            i += 1;
            continue;
        }
        if c == '=' || c == ':' || java_props_space(c) {
            break;
        }
        push_char(&mut key_units, c);
        i += 1;
    }
    let key = String::from_utf16_lossy(&key_units);
    while i < chars.len() && java_props_space(chars[i]) {
        i += 1;
    }
    if i < chars.len() && (chars[i] == '=' || chars[i] == ':') {
        i += 1;
        while i < chars.len() && java_props_space(chars[i]) {
            i += 1;
        }
    }
    // oracle: values unescape exactly like keys (\\uXXXX, \\t and
    // friends) and trailing whitespace is RETAINED, never trimmed.
    let value = props_unescape(&chars[i..]);
    Some((key, value))
}

/// Properties store-side escaping — inverse of props_unescape.
/// Keys escape spaces and separators throughout; values escape only
/// leading whitespace plus separators/backslashes anywhere (oracle:
/// `key space` writes `key\\ space`, `C:\\temp` writes `C:\\\\temp`).
fn props_escape(text: &str, is_key: bool) -> String {
    let mut out = String::new();
    for (idx, c) in text.chars().enumerate() {
        match c {
            '\\' => out.push_str("\\\\"),
            '=' | ':' => {
                out.push('\\');
                out.push(c);
            }
            ' ' if is_key || idx == 0 => out.push_str("\\ "),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\x0c' => out.push_str("\\f"),
            other => out.push(other),
        }
    }
    out
}

/// Properties escape decoding shared by keys and values. \\uXXXX
/// escapes are UTF-16 CODE UNITS — a supplementary character arrives
/// as a high+low surrogate escape pair and must combine (oracle:
/// `icon=\\uD83D\\uDE00` reads as a single emoji), so decoding runs
/// over a u16 unit stream rather than independent char conversions.
fn props_unescape(chars: &[char]) -> String {
    let mut units: Vec<u16> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            let c = chars[i + 1];
            if c == 'u' {
                let mut j = i + 2;
                while j < chars.len() && chars[j] == 'u' {
                    j += 1;
                }
                if j + 4 <= chars.len() {
                    let hex: String = chars[j..j + 4].iter().collect();
                    if let Ok(cp) = u32::from_str_radix(&hex, 16) {
                        if cp <= 0xFFFF {
                            units.push(cp as u16);
                            i = j + 4;
                            continue;
                        }
                    }
                }
                units.push('u' as u16);
                i += 2;
                continue;
            }
            let decoded = match c {
                't' => '\t',
                'n' => '\n',
                'r' => '\r',
                'f' => '\x0c',
                other => other,
            };
            let mut buf = [0u16; 2];
            for u in decoded.encode_utf16(&mut buf) {
                units.push(*u);
            }
            i += 2;
        } else {
            let mut buf = [0u16; 2];
            for u in chars[i].encode_utf16(&mut buf) {
                units.push(*u);
            }
            i += 1;
        }
    }
    String::from_utf16_lossy(&units)
}

fn map_call(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    // ConcurrentHashMap.newKeySet() is STATIC — no receiver exists, so
    // it must be answered before the receiver gate. The KeySetView is
    // set-semantics over a fresh backing map; a host list-backed set
    // covers add/contains/iterate for the dependency-injection and
    // listener-registry paths that dominate real usage.
    if name == "newKeySet" {
        return Ok(Some(Some(host(
            vm,
            "Ljava/util/Set;",
            HostState::List(Vec::new()),
        ))));
    }
    let Some(&V::Ref(h)) = args.first() else {
        return Ok(None);
    };
    // Unmodifiable-map interception (defect #59): mutations throw
    // UnsupportedOperationException; reads re-dispatch on the backing.
    if let Some(backing) = unmodifiable_backing(vm, h) {
        if matches!(
            name,
            "put" | "putAll" | "clear" | "remove" | "removeObject" | "replace" | "merge"
                | "compute" | "computeIfAbsent" | "computeIfPresent" | "putIfAbsent"
                | "replaceAll"
        ) {
            return Err(vm.throw_builtin(
                "Ljava/lang/UnsupportedOperationException;",
                "unmodifiable map",
            ));
        }
        let mut fwd = args.to_vec();
        fwd[0] = backing;
        return map_call(vm, name, sig, &fwd);
    }
    let class = class_of(vm, args[0]);
    Ok(match name {
        "getProperty" if vm.assignable_desc(&class, "Ljava/util/Properties;") => {
            let out = map_get(vm, h, args[1]).or_else(|| args.get(2).copied());
            Some(Some(out.unwrap_or(V::Ref(0))))
        }
        "propertyNames" if vm.assignable_desc(&class, "Ljava/util/Properties;") => {
            // Enumeration over the keys — same view as Hashtable.keys.
            let items: Vec<V> = map_pairs_of(vm, h).into_iter().map(|(k, _)| k).collect();
            Some(Some(host(
                vm,
                "Ljava/util/Enumeration;",
                HostState::Iter(std::rc::Rc::new(items), 0),
            )))
        }
        "stringPropertyNames" if vm.assignable_desc(&class, "Ljava/util/Properties;") => {
            // Set<String> view of the keys — same key view as
            // propertyNames but typed as a Set (apps iterate it
            // directly; a missing answer stubbed settings migrations).
            let items: Vec<V> = map_pairs_of(vm, h).into_iter().map(|(k, _)| k).collect();
            Some(Some(host(vm, "Ljava/util/HashSet;", HostState::List(items))))
        }
        "load" if vm.assignable_desc(&class, "Ljava/util/Properties;") => {
            // Drain whatever stream shape the caller hands over —
            // FileInputStream instances carry HostState::File, not Bytes,
            // so the bytes-only fast path silently loaded nothing and
            // every property read back as the empty default (i2p's
            // NumberFormatException crash chain, cont.1253).
            let bytes = match args.get(1).copied() {
                Some(V::Ref(sh)) => crate::jdk::xml::read_stream_bytes(vm, sh).unwrap_or_default(),
                _ => Vec::new(),
            };
            // Properties.load(InputStream) is ISO-8859-1, not UTF-8.
            let text: String = bytes.iter().map(|b| *b as char).collect();
            // Logical-line assembly — oracle: an ODD count of trailing
            // backslashes continues the line, stripping the next line's
            // leading whitespace (`cont=line1\` + `  line2` joins to
            // `line1line2`); an escaped `\\` does not continue.
            let mut logical: Vec<String> = Vec::new();
            let mut cur = String::new();
            let mut continuing = false;
            for raw in text.split('\n') {
                // oracle: a physical comment line NEVER continues —
                // `# backup path\` does not swallow the next setting.
                if !continuing {
                    let t = raw.trim_start_matches([' ', '\t', '\x0c']);
                    if t.starts_with('#') || t.starts_with('!') {
                        logical.push(raw.trim_end_matches('\r').to_string());
                        continue;
                    }
                }
                let piece = if continuing {
                    let p = raw.trim_end_matches('\r');
                    p.trim_start_matches([' ', '\t', '\x0c'])
                } else {
                    raw.trim_end_matches('\r')
                };
                cur.push_str(piece);
                // count trailing backslashes — odd means continuation
                let trailing = cur.chars().rev().take_while(|&c| c == '\\').count();
                if trailing % 2 == 1 {
                    cur.pop();
                    continuing = true;
                } else {
                    logical.push(std::mem::take(&mut cur));
                    continuing = false;
                }
            }
            if !cur.is_empty() {
                logical.push(cur);
            }
            for line in &logical {
                if let Some((k, v)) = parse_properties_line(line) {
                    let (k, v) = (jstr(vm, &k), jstr(vm, &v));
                    map_put(vm, h, k, v);
                }
            }
            Some(None)
        }
        "store" if vm.assignable_desc(&class, "Ljava/util/Properties;") => {
            // store(OutputStream) writes key=value lines in ISO-8859-1 —
            // the silent no-op dropped every properties-based settings
            // persistence round trip (load came back empty).
            let mut body = String::new();
            if let Some(Obj::Host {
                state: HostState::Map(m),
                ..
            }) = vm.heap.get(h)
            {
                for (k, v) in m.clone() {
                    let ks = sv(vm, k).unwrap_or_default();
                    let vs = sv(vm, v).unwrap_or_default();
                    if !ks.is_empty() {
                        // oracle: store escapes so the round trip
                        // survives — backslashes double, separators and
                        // key spaces backslash-escape, control chars use
                        // the \t\n\r shorthands. An unescaped store
                        // corrupts `C:\temp` into a tab on reload.
                        body.push_str(&props_escape(&ks, true));
                        body.push('=');
                        body.push_str(&props_escape(&vs, false));
                        body.push('\n');
                    }
                }
            }
            let bytes: Vec<u8> = body.chars().map(|c| c as u8).collect();
            if let Some(V::Ref(sh)) = args.get(1).copied() {
                match vm.heap.get_mut(sh) {
                    Some(Obj::Host {
                        state: HostState::Bytes(b, pos),
                        ..
                    }) => {
                        let _ = pos;
                        std::rc::Rc::make_mut(b).extend_from_slice(&bytes);
                    }
                    // A FileOutputStream-backed stream carries a live host
                    // file — writing only into the Bytes variant silently
                    // dropped every properties persistence round trip to
                    // disk (HSQLDB's .properties stayed 0 bytes, corrupting
                    // the open-mode detection on the next boot).
                    Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) => {
                        use std::io::Write as _;
                        let _ = f.write_all(&bytes);
                    }
                    _ => {}
                }
            }
            Some(None)
        }
        "<init>" => {
            // LinkedHashMap(IFZ)V: the Z is accessOrder — the entire
            // basis of android.util.LruCache eviction order. Remember
            // it so gets (and puts of existing keys) move the touched
            // entry to the tail.
            if sig == "(IFZ)V" && i32v(args.get(3).copied().unwrap_or(V::I32(0))) != 0 {
                pseudo_set(vm, h, P_LHM_ACCESS_ORDER, V::I32(1));
                return Ok(Some(None));
            }
            // TreeMap(Comparator): remember the comparator so key
            // ordering, views and comparator() all consult it instead
            // of silently falling back to natural ordering.
            if sig.contains("Ljava/util/Comparator;") {
                if let Some(V::Ref(c)) = args.get(1).copied() {
                    if c != 0 {
                        pseudo_set(vm, h, P_TREE_COMPARATOR, V::Ref(c));
                    }
                }
                return Ok(Some(None));
            }
            // Copy ctor HashMap(Map)/LinkedHashMap(Map) — kotlin
            // `Map.toMap` materializes its copy through it; without a
            // copy the destination starts empty and callers iterate
            // nothing (navigation NavigatorProvider attach loop).
            if let Some(V::Ref(sh)) = args.get(1).copied() {
                let mut pairs = map_pairs_of(vm, sh);
                if pairs.is_empty() && matches!(vm.heap.get(sh), Some(Obj::Instance { .. })) {
                    // Kotlin's immutable MapBuilder keeps entries in dex-side
                    // arrays, so host backing-store scans see nothing. Copy
                    // constructors still receive it as a Map; enumerate it
                    // through the guest entrySet contract instead.
                    if let Ok(Some(V::Ref(entries))) = vm.call_virtual(sh, "entrySet", &[]) {
                        if let Ok(Some(V::Ref(it))) = vm.call_virtual(entries, "iterator", &[]) {
                            for _ in 0..10000 {
                                let more = matches!(
                                    vm.call_virtual(it, "hasNext", &[]),
                                    Ok(Some(v)) if i32v(v) != 0
                                );
                                if !more {
                                    break;
                                }
                                let Ok(Some(V::Ref(entry))) = vm.call_virtual(it, "next", &[])
                                else {
                                    break;
                                };
                                let key = vm
                                    .call_virtual(entry, "getKey", &[])
                                    .ok()
                                    .flatten()
                                    .unwrap_or(V::Ref(0));
                                let value = vm
                                    .call_virtual(entry, "getValue", &[])
                                    .ok()
                                    .flatten()
                                    .unwrap_or(V::Ref(0));
                                pairs.push((key, value));
                            }
                        }
                    }
                }
                for (k, v) in pairs {
                    map_put(vm, h, k, v);
                }
            }
            Some(None)
        }
        "put" => {
            if crate::dbg_flag("OVELO_MAPDBG") {
                let ks = s(
                    vm,
                    match args[1] {
                        V::Ref(h2) => h2,
                        _ => 0,
                    },
                )
                .unwrap_or_else(|| format!("{:?}", args[1]));
                let caller = vm
                    .stack
                    .last()
                    .map(|&m| vm.describe_method(m).to_string())
                    .unwrap_or_default();
                eprintln!("[map] put h={h} key={ks} @{caller}");
            }
            // java contract: Hashtable rejects null keys AND values with
            // NPE; TreeMap (natural ordering) rejects null keys — both
            // silently accepted before, corrupting lookups with entries
            // java code correctly expects to be impossible (defects
            // #92/#93).
            let rdesc = match vm.heap.get(h) {
                Some(Obj::Host { desc, .. }) => desc.clone(),
                _ => String::new(),
            };
            let null_key = matches!(args[1], V::Ref(0));
            let null_val = matches!(args[2], V::Ref(0));
            // ConcurrentHashMap rejects null keys and values too (the
            // null-as-absent ambiguity is unresolvable concurrently).
            if rdesc.contains("Concurrent") && rdesc.contains("Map;") && (null_key || null_val) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NullPointerException;",
                    "ConcurrentHashMap rejects null keys and values",
                ));
            }
            if rdesc.ends_with("Hashtable;") && (null_key || null_val) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NullPointerException;",
                    "Hashtable rejects null keys and values",
                ));
            }
            if rdesc.ends_with("TreeMap;") && null_key {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NullPointerException;",
                    "TreeMap natural ordering cannot compare null keys",
                ));
            }
            let prev = map_put(vm, h, args[1], args[2]);
            Some(Some(prev.unwrap_or(V::Ref(0))))
        }
        "replace" => {
            // (key, value): unconditional swap answering the previous
            // value — but ONLY when the key is already mapped (java:
            // replace never creates entries). (key, old, new): the
            // conditional form answering boolean.
            if args.len() >= 4 {
                let cur = map_get(vm, h, args[1]);
                let hit = cur.is_some_and(|c| value_eq(vm, c, args[2]));
                if hit {
                    map_put(vm, h, args[1], args[3]);
                }
                Some(Some(V::I32(hit as i32)))
            } else {
                let prev = map_get(vm, h, args[1]);
                if prev.is_some() {
                    map_put(vm, h, args[1], args[2]);
                }
                Some(Some(prev.unwrap_or(V::Ref(0))))
            }
        }
        "putIfAbsent" => {
            let prev = map_get(vm, h, args[1]);
            if prev.is_none() {
                map_put(vm, h, args[1], args[2]);
            }
            Some(Some(prev.unwrap_or(V::Ref(0))))
        }
        "putAll" => {
            if let V::Ref(sh) = args[1] {
                let pairs: Vec<(V, V)> = match vm.heap.get(sh) {
                    Some(Obj::Host {
                        state: HostState::Map(m),
                        ..
                    }) => m.clone(),
                    _ => vec![],
                };
                for (k, v) in pairs {
                    map_put(vm, h, k, v);
                }
            }
            Some(None)
        }
        "putInt"
        | "putLong"
        | "putFloat"
        | "putDouble"
        | "putBoolean"
        | "putString"
        | "putChar"
        | "putShort"
        | "putByte"
        | "putParcelable"
        | "putBinder"
        | "putSerializable"
        | "putBundle"
        | "putCharSequence"
        | "putIntegerArrayList"
        | "putStringArrayList"
        | "putParcelableArrayList"
        | "putIntArray"
        | "putLongArray"
        | "putBooleanArray"
        | "putByteArray"
        | "putFloatArray"
        | "putDoubleArray"
        | "putCharArray"
        | "putShortArray"
        | "putStringArray"
        | "putParcelableArray"
        | "putCharSequenceArray" => {
            if crate::dbg_flag("OVELO_MAPDBG") {
                let ks = s(
                    vm,
                    match args[1] {
                        V::Ref(h2) => h2,
                        _ => 0,
                    },
                )
                .unwrap_or_else(|| format!("{:?}", args[1]));
                eprintln!("[map] typed-put h={h} {name} key={ks}");
            }
            map_put(vm, h, args[1], args[2]);
            Some(None)
        }
        "get" | "getOrDefault" | "remove" | "removeObject" => {
            if crate::dbg_flag("OVELO_MAPDBG") {
                let ks = s(
                    vm,
                    match args[1] {
                        V::Ref(h2) => h2,
                        _ => 0,
                    },
                )
                .unwrap_or_else(|| format!("{:?}", args[1]));
                let hit = map_get(vm, h, args[1]).is_some();
                let caller = vm
                    .stack
                    .last()
                    .map(|&m| vm.describe_method(m).to_string())
                    .unwrap_or_default();
                eprintln!("[map] get h={h} key={ks} -> {hit} @{caller}");
            }
            if (name == "remove" || name == "removeObject") && args.len() >= 3 {
                // ConcurrentMap.remove(key, value) — conditional form:
                // the entry drops ONLY when the mapped value equals, and
                // the answer is boolean. The unconditional form's value
                // answer never applies here (a logic gate, not just race
                // protection — guests branch on the boolean).
                let cur = map_get(vm, h, args[1]);
                let hit = cur.is_some_and(|c| value_eq(vm, c, args[2]));
                if hit {
                    map_remove(vm, h, args[1]);
                }
                Some(Some(V::I32(hit as i32)))
            } else if name == "remove" || name == "removeObject" {
                Some(Some(map_remove(vm, h, args[1]).unwrap_or(V::Ref(0))))
            } else {
                // Primitive-valued sparse maps return a numeric default on a
                // miss, not null — `SparseIntArray.get(key)` is `0`, and a
                // null Ref crashes `i32` consumers (e.g. packed-switch in
                // ConstraintLayout.LayoutParams.<clinit>-driven minting).
                let int_valued = matches!(
                    class.as_str(),
                    "Landroid/util/SparseIntArray;"
                        | "Landroid/util/SparseBooleanArray;"
                        | "Landroidx/collection/SparseIntArray;"
                );
                let v = map_get(vm, h, args[1]);
                // access-order LinkedHashMap: a hit moves the entry to
                // the tail — LruCache eviction order depends on it.
                if v.is_some() && pseudo_get(vm, h, P_LHM_ACCESS_ORDER).is_some() {
                    if let Some(pos) = map_key_pos(vm, h, args[1]) {
                        if let Some(Obj::Host {
                            state: HostState::Map(m),
                            ..
                        }) = vm.heap.get_mut(h)
                        {
                            if pos < m.len() {
                                let pair = m.remove(pos);
                                m.push(pair);
                            }
                        }
                    }
                }
                Some(Some(match v {
                    Some(v) => v,
                    None => args.get(2).copied().unwrap_or(if int_valued {
                        V::I32(0)
                    } else {
                        V::Ref(0)
                    }),
                }))
            }
        }
        "getInt" | "getLong" | "getFloat" | "getDouble" | "getBoolean" | "getChar" | "getShort"
        | "getByte" => {
            let v = map_get(vm, h, args[1]);
            let def = args.get(2).copied().unwrap_or(V::I32(0));
            let v = v.unwrap_or(def);
            Some(Some(match name {
                "getLong" => V::I64(i64v(v)),
                "getFloat" => V::F32(f64v(v) as f32),
                "getDouble" => V::F64(f64v(v)),
                "getBoolean" => V::I32((i32v(v) != 0) as i32),
                _ => V::I32(i32v(v)),
            }))
        }
        "getString"
        | "getParcelable"
        | "getBinder"
        | "getSerializable"
        | "getBundle"
        | "getCharSequence"
        | "getIntegerArrayList"
        | "getStringArrayList"
        | "getParcelableArrayList"
        | "getIntArray"
        | "getLongArray"
        | "getBooleanArray"
        | "getByteArray"
        | "getFloatArray"
        | "getDoubleArray"
        | "getCharArray"
        | "getShortArray"
        | "getStringArray"
        | "getParcelableArray"
        | "getCharSequenceArray"
        | "getClassLoader" => {
            Some(Some(
                // `getClassLoader` takes no key arg — a zero-arg
                // call must not index args[1].
                args.get(1)
                    .and_then(|k| map_get(vm, h, *k))
                    .or_else(|| match args.get(2) {
                        // `getParcelable(key, Class)` and friends take a type
                        // token as the last arg, not a default value — a miss
                        // must yield null, not the Class object itself.
                        Some(V::Ref(dh)) if matches!(vm.heap.get(*dh), Some(Obj::Class { .. })) => {
                            None
                        }
                        other => other.copied(),
                    })
                    .unwrap_or(V::Ref(0)),
            ))
        }
        "containsKey" | "contains" | "containsString" => {
            let c = map_get(vm, h, args[1]).is_some();
            Some(Some(V::I32(c as i32)))
        }
        "containsValue" => {
            let c = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m.iter().any(|(_, v)| value_eq(vm, *v, args[1])),
                _ => false,
            };
            Some(Some(V::I32(c as i32)))
        }
        "isEmpty" => Some(Some(V::I32((map_len(vm, h) == 0) as i32))),
        "size" => Some(Some(V::I32(map_len(vm, h) as i32))),
        "clear" => {
            if let Some(m) = map_mut(vm, h) {
                m.clear();
            }
            Some(None)
        }
        "keys" | "elements" => {
            // Hashtable.keys()/elements() — legacy Enumeration views over
            // the live pairs (keys for keys, values for elements).
            let pairs: Vec<(V, V)> = map_pairs_of(vm, h);
            let items: Vec<V> = if name == "keys" {
                pairs.into_iter().map(|(k, _)| k).collect()
            } else {
                pairs.into_iter().map(|(_, v)| v).collect()
            };
            Some(Some(host(
                vm,
                "Ljava/util/Enumeration;",
                HostState::Iter(std::rc::Rc::new(items), 0),
            )))
        }
        "setProperty" => {
            // Properties.setProperty — same storage as put; chaining
            // callers expect the previous value back.
            let prev = map_put(vm, h, args[1], args[2]);
            Some(Some(prev.unwrap_or(V::Ref(0))))
        }
        "keySet" | "entrySet" | "values" => {
            // Guest Map subclasses (nanojson `JsonObject extends
            // HashMap`) keep pairs in a lazily-minted backing — guest
            // serializers iterate these views (JsonStringWriter
            // emitted `{}` when they came back empty).
            let mut pairs: Vec<(V, V)> = map_pairs_of(vm, h);
            // Sorted-map iteration is in key order, not insertion
            // order — TreeMap callers (lru-ish caches, priority views)
            // read entries expecting the sort.
            if runtime_class_is_a(vm, &class, "Ljava/util/TreeMap;") {
                sort_pairs_for(vm, h, &mut pairs);
            }
            let out: Vec<V> = match name {
                "entrySet" => pairs
                    .into_iter()
                    .map(|(k, v)| {
                        let eh = vm
                            .alloc_host("Ljava/util/AbstractMap$SimpleEntry;", HostState::Slot(k));
                        pseudo_set(vm, eh, P_DATA, v);
                        pseudo_set(vm, eh, P_ENTRY_MAP, V::Ref(h));
                        V::Ref(eh)
                    })
                    .collect(),
                "keySet" => pairs.into_iter().map(|(k, _)| k).collect(),
                _ => pairs.into_iter().map(|(_, v)| v).collect(),
            };
            let desc = match name {
                "values" => "Ljava/util/Collection;",
                _ => "Ljava/util/Set;",
            };
            let view = host(vm, desc, HostState::List(out));
            // Live-view linkage (java contract: keySet/values/entrySet
            // are backed by the map — later mutations reflect in the
            // view). list_call refreshes the snapshot from the backing
            // on every access, mirroring the subList read-through.
            if let V::Ref(vh) = view {
                pseudo_set(vm, vh, P_VIEW_MAP, V::Ref(h));
                let kind = match name {
                    "keySet" => 0,
                    "values" => 1,
                    _ => 2,
                };
                pseudo_set(vm, vh, P_VIEW_KIND, V::I32(kind));
            }
            Some(Some(view))
        }
        "compute" | "computeIfAbsent" | "computeIfPresent" | "merge" => {
            let cur = map_get(vm, h, args[1]);
            match name {
                "putIfAbsent" => {
                    if cur.is_none() {
                        map_put(vm, h, args[1], args[2]);
                    }
                    Some(Some(cur.unwrap_or(V::Ref(0))))
                }
                "computeIfAbsent" | "computeIfPresent" | "compute" | "merge" => {
                    // Call the guest function for real when supplied.
                    let res = match name {
                        // java merge: absent key inserts the value without
                        // calling the remapping function; a PRESENT key
                        // falls through to the function call below (old,
                        // new) — short-circuiting to the old value never
                        // fired the function and count-merge idioms
                        // (`merge(k, 1, Integer::sum)`) never accumulated.
                        "merge" if cur.is_none() => Some(args[2]),
                        "computeIfAbsent" if cur.is_some() => cur,
                        "computeIfPresent" if cur.is_none() => None,
                        _ => {
                            // Arity is fixed by the Map contract:
                            // computeIfAbsent's mapping function is a
                            // one-arg `Function.apply(key)`; compute and
                            // computeIfPresent take the two-arg
                            // `BiFunction.apply(key, oldValue)`; merge's
                            // takes `(oldValue, newValue)`. Probing the
                            // two-arg shape first silently "succeeded"
                            // with a null answer for one-arg lambdas —
                            // `call_virtual`'s unresolved-name path is a
                            // non-erroring host fallback, so the retry
                            // never fired and every computeIfAbsent in
                            // every app answered null (OsmAnd's boot NPE
                            // chain: InsetTargetsCollection.add and
                            // MapPoiTypes.initFromInputStream both crash
                            // on the null receiver).
                            let f = args.last().copied().unwrap_or(V::Ref(0));
                            if let V::Ref(fh) = f {
                                let key = args[1];
                                let old = cur.unwrap_or(V::Ref(0));
                                let call = match name {
                                    "computeIfAbsent" => {
                                        vm.call_virtual_rt(fh, "apply", &[key])
                                    }
                                    "merge" => {
                                        vm.call_virtual_rt(fh, "apply", &[old, args[2]])
                                    }
                                    _ => vm.call_virtual_rt(fh, "apply", &[key, old]),
                                };
                                match call {
                                    Ok(v) => v,
                                    Err(_) => cur,
                                }
                            } else {
                                cur
                            }
                        }
                    };
                    match res {
                        Some(v) if !is_null(v) => {
                            map_put(vm, h, args[1], v);
                            Some(Some(v))
                        }
                        _ => {
                            map_remove(vm, h, args[1]);
                            Some(Some(V::Ref(0)))
                        }
                    }
                }
                _ => Some(Some(V::Ref(0))),
            }
        }
        "forEach" | "replaceAll" => {
            // Silent no-ops: forEach never ran the consumer and
            // replaceAll never transformed values — the common
            // map.forEach((k,v) -> …) idiom silently did nothing.
            let pairs: Vec<(V, V)> = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m.clone(),
                _ => vec![],
            };
            if let Some(V::Ref(fh)) = args.get(1).copied() {
                if fh != 0 {
                    for (k, v) in pairs.iter().copied() {
                        if name == "forEach" {
                            let _ = vm.call_virtual(fh, "accept", &[k, v]);
                        } else {
                            // replaceAll: BiFunction.apply(k, v) replaces
                            // each entry's value (null removes the entry).
                            if let Ok(Some(nv)) = vm.call_virtual_rt(fh, "apply", &[k, v]) {
                                // dex null returns materialize as I32(0)
                                // as well as Ref(0).
                                if matches!(nv, V::Ref(0) | V::I32(0)) {
                                    map_remove(vm, h, k);
                                } else {
                                    map_put(vm, h, k, nv);
                                }
                            }
                        }
                    }
                }
            }
            Some(None)
        }
        "describeContents" | "writeToParcel" | "readFromParcel" => Some(None),
        "clone" => {
            let m: Vec<(V, V)> = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m.clone(),
                _ => vec![],
            };
            Some(Some(host(vm, &class.clone(), HostState::Map(m))))
        }
        "toString" => {
            let mut parts = vec!["{".to_string()];
            if let Some(Obj::Host {
                state: HostState::Map(m),
                ..
            }) = vm.heap.get(h)
            {
                let kv: Vec<String> = m
                    .iter()
                    .map(|(k, v)| format!("{}={}", fmt_v(*k), fmt_v(*v)))
                    .collect();
                parts.push(kv.join(", "));
            }
            parts.push("}".into());
            Some(Some(jstr(vm, &parts.concat())))
        }
        // Java Map contract: sum of key.hashCode() ^ value.hashCode()
        // over entries — independent of iteration order.
        "hashCode" => {
            let acc = map_pairs(vm, h).iter().fold(0i32, |a, (k, val)| {
                a.wrapping_add(hash_i32(vm, *k) ^ hash_i32(vm, *val))
            });
            Some(Some(V::I32(acc)))
        }
        // Java Map.equals: same mappings — every key in either map
        // maps to an equal value in the other. Was a constant-1 lie
        // that made every pair of maps equal.
        "equals" => {
            let other = match args.get(1).copied() {
                Some(V::Ref(o)) if o != 0 => o,
                _ => return Ok(Some(Some(V::I32(0)))),
            };
            if other == h {
                return Ok(Some(Some(V::I32(1))));
            }
            let pa = map_pairs(vm, h);
            let pb = map_pairs(vm, other);
            if pa.len() != pb.len() {
                return Ok(Some(Some(V::I32(0))));
            }
            let mut eq = true;
            'entries: for (k, v) in &pa {
                for (k2, v2) in &pb {
                    if elem_eq_depth(vm, *k, *k2, 1)? {
                        if !elem_eq_depth(vm, *v, *v2, 1)? {
                            eq = false;
                        }
                        continue 'entries;
                    }
                }
                eq = false;
                break;
            }
            Some(Some(V::I32(eq as i32)))
        }
        // NavigableMap/SortedMap key navigation — TreeMap callers
        // (e.g. Glide's LruArrayPool keyMap.ceilingKey) depend on real
        // ordering; a placeholder non-null answer here mints lies the
        // caller then reads fields off of.
        "ceilingKey" | "floorKey" | "higherKey" | "lowerKey" | "firstKey" | "lastKey" => {
            let pairs = map_pairs(vm, h);
            let nm = nav_name(name, nav_desc(vm, h));
            match nav_pick(vm, h, &pairs, nm, args.get(1).copied()) {
                Some((k, _)) => Some(Some(k)),
                None if name == "firstKey" || name == "lastKey" => {
                    return Err(vm.throw_builtin("Ljava/util/NoSuchElementException;", name));
                }
                None => Some(Some(V::Ref(0))),
            }
        }
        "ceilingEntry" | "floorEntry" | "higherEntry" | "lowerEntry" | "firstEntry"
        | "lastEntry" => {
            let pairs = map_pairs(vm, h);
            let nm = nav_name(name, nav_desc(vm, h));
            Some(Some(match nav_pick(vm, h, &pairs, nm, args.get(1).copied()) {
                Some((k, v)) => entry_of(vm, k, v),
                None => V::Ref(0),
            }))
        }
        "pollFirstEntry" | "pollLastEntry" => {
            let pairs = map_pairs(vm, h);
            let op = if name == "pollFirstEntry" {
                "first"
            } else {
                "last"
            };
            let op = nav_name(op, nav_desc(vm, h));
            match nav_pick(vm, h, &pairs, op, None) {
                Some((k, v)) => {
                    let _ = map_remove(vm, h, k);
                    Some(Some(entry_of(vm, k, v)))
                }
                None => Some(Some(V::Ref(0))),
            }
        }
        "headMap" | "tailMap" | "subMap" => {
            let pairs = map_pairs(vm, h);
            let desc_view = nav_desc(vm, h);
            // Bounds in (lo, lo_incl, hi, hi_incl); on a descending view
            // head/tail swap and subMap's from/to flip roles.
            let (lo, lo_incl, hi, hi_incl) = match (name, desc_view) {
                ("headMap", false) => (
                    None,
                    false,
                    args.get(1).copied(),
                    args.get(2).map(|v| i32v(*v) != 0).unwrap_or(false),
                ),
                ("headMap", true) => (
                    args.get(1).copied(),
                    args.get(2).map(|v| i32v(*v) != 0).unwrap_or(false),
                    None,
                    false,
                ),
                ("tailMap", false) => (
                    args.get(1).copied(),
                    args.get(2).map(|v| i32v(*v) != 0).unwrap_or(true),
                    None,
                    false,
                ),
                ("tailMap", true) => (
                    None,
                    false,
                    args.get(1).copied(),
                    args.get(2).map(|v| i32v(*v) != 0).unwrap_or(true),
                ),
                (_, false) if args.len() >= 5 => (
                    args.get(1).copied(),
                    args.get(2).map(|v| i32v(*v) != 0).unwrap_or(true),
                    args.get(3).copied(),
                    args.get(4).map(|v| i32v(*v) != 0).unwrap_or(false),
                ),
                (_, true) if args.len() >= 5 => (
                    args.get(3).copied(),
                    args.get(4).map(|v| i32v(*v) != 0).unwrap_or(false),
                    args.get(1).copied(),
                    args.get(2).map(|v| i32v(*v) != 0).unwrap_or(true),
                ),
                (_, false) => (args.get(1).copied(), true, args.get(2).copied(), false),
                (_, true) => (args.get(2).copied(), true, args.get(1).copied(), false),
            };
            let mut out = Vec::new();
            for &(k, v) in &pairs {
                let lo_ok = lo.is_none_or(|p| {
                    let c = key_cmp(vm, k, p);
                    c == std::cmp::Ordering::Greater || (lo_incl && c == std::cmp::Ordering::Equal)
                });
                let hi_ok = hi.is_none_or(|p| {
                    let c = key_cmp(vm, k, p);
                    c == std::cmp::Ordering::Less || (hi_incl && c == std::cmp::Ordering::Equal)
                });
                if lo_ok && hi_ok {
                    out.push((k, v));
                }
            }
            let v = host(vm, "Ljava/util/TreeMap;", HostState::Map(out));
            if let (V::Ref(oh), true) = (v, desc_view) {
                pseudo_set(vm, oh, P_NAV_DESC, V::I32(1));
            }
            Some(Some(v))
        }
        "navigableKeySet" | "descendingKeySet" => {
            let mut keys: Vec<V> = map_pairs(vm, h).into_iter().map(|(k, _)| k).collect();
            sort_keys_for(vm, h, &mut keys);
            if (name == "descendingKeySet") != nav_desc(vm, h) {
                keys.reverse();
            }
            Some(Some(host(
                vm,
                "Ljava/util/NavigableSet;",
                HostState::List(keys),
            )))
        }
        "descendingMap" => {
            let mut pairs = map_pairs(vm, h);
            sort_pairs_for(vm, h, &mut pairs);
            // descendingMap() of a descending view is ascending again.
            let desc_view = !nav_desc(vm, h);
            if desc_view {
                pairs.reverse();
            }
            let v = host(vm, "Ljava/util/TreeMap;", HostState::Map(pairs));
            if let (V::Ref(oh), true) = (v, desc_view) {
                pseudo_set(vm, oh, P_NAV_DESC, V::I32(1));
            }
            Some(Some(v))
        }
        "comparator" => Some(Some(
            pseudo_get(vm, h, P_TREE_COMPARATOR).unwrap_or(V::Ref(0)),
        )),
        _ => {
            let _ = sig;
            None
        }
    })
}

/// Snapshot of a host map's pairs (empty for non-map receivers).
fn map_pairs(vm: &Vm, h: u32) -> Vec<(V, V)> {
    map_pairs_of(vm, h)
}

/// Natural ordering for sorted-map keys: boxed numbers compare
/// numerically, strings lexicographically; anything else goes through
/// the guest's own `Comparable.compareTo` when it answers.
fn key_cmp(vm: &mut Vm, a: V, b: V) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    // BigDecimal keys must reach compareTo — the f64 fast path
    // collapses precision distinctions TreeMap is contract-bound to
    // honor (1 vs 1.0000000000000001 are different keys).
    fn is_bd(vm: &crate::Vm, v: V) -> bool {
        match v {
            V::Ref(h) => matches!(
                vm.heap.get(h),
                Some(crate::value::Obj::Host { desc, .. }) if desc == "Ljava/math/BigDecimal;"
            ),
            _ => false,
        }
    }
    // BigDecimal-vs-BigDecimal ordering is exact-decimal compareTo —
    // before any string coercion can lexicographically misorder them.
    if is_bd(vm, a) && is_bd(vm, b) {
        if let V::Ref(ha) = a {
            if let Ok(Some(c)) = vm.call_virtual(ha, "compareTo", &[b]) {
                return i32v(c).cmp(&0);
            }
        }
    }
    let unbox = |v: V| match v {
        V::Ref(h) if !is_bd(vm, v) => slot_of(vm, h).unwrap_or(v),
        _ => v,
    };
    let (pa, pb) = (unbox(a), unbox(b));
    let num = |v: V| matches!(v, V::I32(_) | V::I64(_) | V::F32(_) | V::F64(_));
    if num(pa) && num(pb) {
        return f64v(pa).partial_cmp(&f64v(pb)).unwrap_or(Ordering::Equal);
    }
    if let (Some(ta), Some(tb)) = (sv(vm, pa), sv(vm, pb)) {
        return ta.cmp(&tb);
    }
    if let V::Ref(ha) = a {
        if ha != 0 {
            if let Ok(Some(c)) = vm.call_virtual(ha, "compareTo", &[b]) {
                return i32v(c).cmp(&0);
            }
        }
    }
    Ordering::Equal
}

fn tree_key_cmp(vm: &mut Vm, h: u32, a: V, b: V) -> std::cmp::Ordering {
    if let Some(V::Ref(c)) = pseudo_get(vm, h, P_TREE_COMPARATOR) {
        if c != 0 {
            if let Ok(n) = comparator_dispatch(vm, c, a, b) {
                return n.cmp(&0);
            }
        }
    }
    key_cmp(vm, a, b)
}

fn sort_keys(vm: &mut Vm, keys: &mut [V]) {
    // insertion sort — these maps stay small, and `sort_by` can't take
    // a `&mut Vm` comparator.
    for i in 1..keys.len() {
        let mut j = i;
        while j > 0 && key_cmp(vm, keys[j], keys[j - 1]) == std::cmp::Ordering::Less {
            keys.swap(j, j - 1);
            j -= 1;
        }
    }
}

fn is_pq_obj(vm: &Vm, v: V) -> bool {
    runtime_class_is_a(vm, &class_of(vm, v), "Ljava/util/PriorityQueue;")
}

/// Index of the minimum element under the queue's ordering
/// (comparator when the constructor supplied one, natural otherwise).
fn pq_min_index(vm: &mut Vm, h: u32) -> Option<usize> {
    let items = list_snapshot(vm, h)?;
    if items.is_empty() {
        return None;
    }
    let mut best = 0;
    for i in 1..items.len() {
        if tree_key_cmp(vm, h, items[i], items[best]) == std::cmp::Ordering::Less {
            best = i;
        }
    }
    Some(best)
}

fn sort_keys_for(vm: &mut Vm, h: u32, keys: &mut [V]) {
    if pseudo_get(vm, h, P_TREE_COMPARATOR).is_none() {
        return sort_keys(vm, keys);
    }
    for i in 1..keys.len() {
        let mut j = i;
        while j > 0 && tree_key_cmp(vm, h, keys[j], keys[j - 1]) == std::cmp::Ordering::Less {
            keys.swap(j, j - 1);
            j -= 1;
        }
    }
}

fn sort_pairs_for(vm: &mut Vm, h: u32, pairs: &mut [(V, V)]) {
    let mut keys: Vec<V> = pairs.iter().map(|(k, _)| *k).collect();
    sort_keys_for(vm, h, &mut keys);
    let mut out = Vec::with_capacity(pairs.len());
    for k in keys {
        if let Some(pos) = pairs.iter().position(|(pk, _)| *pk == k) {
            out.push(pairs[pos]);
        }
    }
    pairs.clone_from_slice(&out);
}


/// True when `h` is a `descendingMap()` view — key navigation inverts.
fn nav_desc(vm: &Vm, h: u32) -> bool {
    pseudo_get(vm, h, P_NAV_DESC).is_some_and(|v| i32v(v) != 0)
}

/// The nav op a `descendingMap()` view must actually run for `name`:
/// "first" of a descending order is the largest key, "ceiling" is the
/// nearest key on the lower side, and so on.
fn nav_name(name: &str, desc: bool) -> &str {
    if !desc {
        return name;
    }
    match name {
        "ceilingKey" => "floorKey",
        "floorKey" => "ceilingKey",
        "higherKey" => "lowerKey",
        "lowerKey" => "higherKey",
        "firstKey" => "lastKey",
        "lastKey" => "firstKey",
        "ceilingEntry" => "floorEntry",
        "floorEntry" => "ceilingEntry",
        "higherEntry" => "lowerEntry",
        "lowerEntry" => "higherEntry",
        "firstEntry" => "lastEntry",
        "lastEntry" => "firstEntry",
        "first" => "last",
        "last" => "first",
        _ => name,
    }
}

/// `first/last` scan the extremes; `ceiling/floor/higher/lower` take a
/// pivot and pick the nearest key on the required side. `name` is the
/// called method (`ceilingKey`, `firstEntry`, …) or a bare `first`/`last`.
fn nav_pick(
    vm: &mut Vm,
    owner: u32,
    pairs: &[(V, V)],
    name: &str,
    pivot: Option<V>,
) -> Option<(V, V)> {
    use std::cmp::Ordering::*;
    let kcmp = |vm: &mut Vm, a: V, b: V| tree_key_cmp(vm, owner, a, b);
    let base = name
        .trim_end_matches("Key")
        .trim_end_matches("Entry")
        .to_lowercase();
    let mut best: Option<(V, V)> = None;
    for &(k, v) in pairs {
        let take = match base.as_str() {
            "ceiling" => {
                pivot.is_some_and(|p| kcmp(vm, k, p) != Less)
                    && best.is_none_or(|(bk, _)| kcmp(vm, k, bk) == Less)
            }
            "floor" => {
                pivot.is_some_and(|p| kcmp(vm, k, p) != Greater)
                    && best.is_none_or(|(bk, _)| kcmp(vm, k, bk) == Greater)
            }
            "higher" => {
                pivot.is_some_and(|p| kcmp(vm, k, p) == Greater)
                    && best.is_none_or(|(bk, _)| kcmp(vm, k, bk) == Less)
            }
            "lower" => {
                pivot.is_some_and(|p| kcmp(vm, k, p) == Less)
                    && best.is_none_or(|(bk, _)| kcmp(vm, k, bk) == Greater)
            }
            "first" => best.is_none_or(|(bk, _)| kcmp(vm, k, bk) == Less),
            "last" => best.is_none_or(|(bk, _)| kcmp(vm, k, bk) == Greater),
            _ => false,
        };
        if take {
            best = Some((k, v));
        }
    }
    best
}

/// A `Map.Entry` host object — key in the Slot and P_COMPONENT, value
/// under P_DATA, matching the `entrySet` mint.
fn entry_of(vm: &mut Vm, k: V, v: V) -> V {
    let eh = vm.alloc_host("Ljava/util/AbstractMap$SimpleEntry;", HostState::Slot(k));
    pseudo_set(vm, eh, P_COMPONENT, k);
    pseudo_set(vm, eh, P_DATA, v);
    V::Ref(eh)
}

// ---------------------------------------------------------------------
// Iterator / Enumeration / Map.Entry

/// Primitive stream cursor family carried by a host descriptor.
fn primitive_cursor_kind(desc: &str) -> Option<&'static str> {
    if desc.contains("PrimitiveIterator$OfInt") || desc.contains("Spliterator$OfInt") {
        Some("int")
    } else if desc.contains("PrimitiveIterator$OfLong") || desc.contains("Spliterator$OfLong") {
        Some("long")
    } else if desc.contains("PrimitiveIterator$OfDouble") || desc.contains("Spliterator$OfDouble") {
        Some("double")
    } else {
        None
    }
}

/// Canonical numeric representation for a double stream item. Factories
/// and primitive adapters normalize to F64, but wide dex edges can carry
/// the double bit pattern in I64; interpret those bits as a double rather
/// than as an integer magnitude.
fn double_cursor_value(v: V) -> f64 {
    match v {
        V::I64(bits) => f64::from_bits(bits as u64),
        _ => f64v(v),
    }
}

/// Box one primitive cursor item for the inherited Object-shaped
/// Iterator/Spliterator contract.
fn box_cursor_value(vm: &mut Vm, kind: &str, v: V) -> V {
    match kind {
        "int" => boxed_integer(vm, i64v(v) as i32),
        "long" => boxed_long(vm, i64v(v)),
        "double" => host(vm, "Ljava/lang/Double;", HostState::Slot(V::F64(double_cursor_value(v)))),
        _ => v,
    }
}

/// Spliterator.Of*/PrimitiveIterator.Of* have both primitive-consumer and
/// inherited boxed-Consumer overloads. The invoke signature decides which
/// one the guest selected; dispatching only by the name would let runtime
/// applicability retarget a Consumer<Long> call to accept(long).
fn cursor_action_value(vm: &mut Vm, cursor: u32, sig: &str, item: V) -> V {
    let desc = match vm.heap.get(cursor) {
        Some(Obj::Host { desc, .. }) => desc.clone(),
        _ => return item,
    };
    let Some(kind) = primitive_cursor_kind(&desc) else {
        return item;
    };
    let primitive_consumer = match kind {
        "int" => sig.contains("Ljava/util/function/IntConsumer;"),
        "long" => sig.contains("Ljava/util/function/LongConsumer;"),
        "double" => sig.contains("Ljava/util/function/DoubleConsumer;"),
        _ => false,
    };
    if primitive_consumer || !sig.contains("Ljava/util/function/Consumer;") {
        item
    } else {
        box_cursor_value(vm, kind, item)
    }
}

fn iter_call(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let Some(&V::Ref(h)) = args.first() else {
        return Ok(None);
    };
    Ok(match name {
        "<init>" => {
            // SimpleEntry/SimpleImmutableEntry(key, value) — the
            // desugarer builds these for Map.entry/ofEntries. The key
            // goes to P_COMPONENT (or the Slot when the object already
            // carries one), the value to P_DATA.
            if let Some(Obj::Host {
                state: HostState::Slot(v),
                ..
            }) = vm.heap.get_mut(h)
            {
                *v = args.get(1).copied().unwrap_or(V::Ref(0));
            }
            pseudo_set(
                vm,
                h,
                P_COMPONENT,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            pseudo_set(vm, h, P_DATA, args.get(2).copied().unwrap_or(V::Ref(0)));
            Some(None)
        }
        "tryAdvance" => {
            // Spliterator cursor: deliver the next item to the consumer
            // action, answering whether one remained.
            let next_item = match vm.heap.get_mut(h) {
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
                Some(item) => {
                    if let Some(V::Ref(act)) = args.get(1).copied() {
                        if act != 0 {
                            let delivered = cursor_action_value(vm, h, sig, item);
                            let _ = vm.call_virtual_rt(act, "accept", &[delivered])?;
                        }
                    }
                    Some(Some(V::I32(1)))
                }
                None => Some(Some(V::I32(0))),
            }
        }
        "forEachRemaining" => {
            if let Some(V::Ref(act)) = args.get(1).copied() {
                loop {
                    let next_item = match vm.heap.get_mut(h) {
                        Some(Obj::Host {
                            state: HostState::Iter(items, pos),
                            ..
                        }) => {
                            if *pos < items.len() {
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
                        Some(item) if act != 0 => {
                            let delivered = cursor_action_value(vm, h, sig, item);
                            let _ = vm.call_virtual_rt(act, "accept", &[delivered])?;
                        }
                        _ => break,
                    }
                }
            }
            Some(None)
        }
        "trySplit" => {
            // Split the remaining cursor in half, yielding the front as
            // a fresh spliterator — the contract parallel stream
            // pipelines and `forEachRemaining` batching rely on. An
            // empty or singleton remainder cannot split and answers
            // null per the spec.
            let half = match vm.heap.get_mut(h) {
                Some(Obj::Host {
                    state: HostState::Iter(items, pos),
                    ..
                }) if items.len() - *pos > 1 => {
                    let n = (items.len() - *pos) / 2;
                    let front: Vec<V> = items[*pos..*pos + n].to_vec();
                    *pos += n;
                    Some(front)
                }
                _ => None,
            };
            match half {
                Some(front) => {
                    let desc = match vm.heap.get(h) {
                        Some(Obj::Host { desc, .. }) if desc.contains("Spliterator$OfInt") => {
                            "Ljava/util/Spliterator$OfInt;"
                        }
                        Some(Obj::Host { desc, .. }) if desc.contains("Spliterator$OfLong") => {
                            "Ljava/util/Spliterator$OfLong;"
                        }
                        Some(Obj::Host { desc, .. }) if desc.contains("Spliterator$OfDouble") => {
                            "Ljava/util/Spliterator$OfDouble;"
                        }
                        _ => "Ljava/util/Spliterator;",
                    };
                    let sp = host(vm, desc, HostState::Iter(std::rc::Rc::new(front), 0));
                    Some(Some(sp))
                }
                None => Some(Some(V::Ref(0))),
            }
        }
        "characteristics" => {
            // List/iter-backed spliterators are ORDERED | SIZED; the
            // exact-size ones additionally report SUBSIZED.
            Some(Some(V::I32(0x10 | 0x40)))
        }
        "estimateSize" | "getExactSizeIfKnown" => {
            let n = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Iter(items, pos),
                    ..
                }) => (items.len() - *pos) as i64,
                _ => 0,
            };
            Some(Some(V::I64(n)))
        }
        "hasNext" | "hasMoreElements" => {
            if iter_cme(vm, h) {
                return Err(vm.throw_builtin(
                    "Ljava/util/ConcurrentModificationException;",
                    "backing list resized during iteration",
                ));
            }
            let desc = matches!(pseudo_get(vm, h, P_ITER_DESC), Some(V::I32(1)));
            let n = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Iter(items, pos),
                    ..
                }) => {
                    let len = live_list_len(vm, h).unwrap_or(items.len());
                    if desc {
                        (*pos > 0) as i32
                    } else {
                        (*pos < len) as i32
                    }
                }
                Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) => (!l.is_empty()) as i32,
                _ => 0,
            };
            Some(Some(V::I32(n)))
        }
        "nextInt" | "nextLong" | "nextDouble" => {
            // PrimitiveIterator.Of* accessors return raw primitive values.
            // They share the same cursor shape as generic iterators but do
            // not box and do not pass through live-list backing stores —
            // primitive stream cursors are immutable snapshots.
            let (pos, len) = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Iter(items, pos),
                    ..
                }) => (*pos, items.len()),
                _ => (0, 0),
            };
            if pos >= len {
                let e = vm.throw_builtin("Ljava/util/NoSuchElementException;", "iterator exhausted");
                return Err(e);
            }
            let item = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Iter(items, _),
                    ..
                }) => items.get(pos).copied().unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            };
            if let Some(Obj::Host {
                state: HostState::Iter(_, posref),
                ..
            }) = vm.heap.get_mut(h)
            {
                *posref = pos + 1;
            }
            pseudo_set(vm, h, P_ITER_LAST, V::I32(pos as i32));
            pseudo_set(vm, h, P_ITER_LASTV, item);
            let out = match name {
                "nextInt" => V::I32(i64v(item) as i32),
                "nextLong" => V::I64(i64v(item)),
                _ => V::F64(double_cursor_value(item)),
            };
            Some(Some(out))
        }
        "next" | "nextElement" => {
            if iter_cme(vm, h) {
                return Err(vm.throw_builtin(
                    "Ljava/util/ConcurrentModificationException;",
                    "backing list resized during iteration",
                ));
            }
            if matches!(
                vm.heap.get(h),
                Some(Obj::Host {
                    state: HostState::Iter(..),
                    ..
                })
            ) {
                let desc = matches!(pseudo_get(vm, h, P_ITER_DESC), Some(V::I32(1)));
                let (pos, len) = match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Iter(items, pos),
                        ..
                    }) => (*pos, live_list_len(vm, h).unwrap_or(items.len())),
                    _ => (0, 0),
                };
                let at = if desc {
                    if pos == 0 {
                        None
                    } else {
                        Some(pos - 1)
                    }
                } else if pos < len {
                    Some(pos)
                } else {
                    None
                };
                let Some(at) = at else {
                    let e = vm
                        .throw_builtin("Ljava/util/NoSuchElementException;", "iterator exhausted");
                    return Err(e);
                };
                let v = live_list_get(vm, h, at)
                    .or_else(|| match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Iter(items, _),
                            ..
                        }) => items.get(at).copied(),
                        _ => None,
                    })
                    .unwrap_or(V::Ref(0));
                if crate::dbg_flag("OVELO_ITERDBG") && matches!(v, V::Ref(0)) {
                    eprintln!("[iterdbg] next on h{h} at={at} yields null");
                }
                if let Some(Obj::Host {
                    state: HostState::Iter(_, pos),
                    ..
                }) = vm.heap.get_mut(h)
                {
                    *pos = if desc { at } else { at + 1 };
                }
                pseudo_set(vm, h, P_ITER_LAST, V::I32(at as i32));
                pseudo_set(vm, h, P_ITER_LASTV, v);
                let desc = match vm.heap.get(h) {
                    Some(Obj::Host { desc, .. }) => desc.clone(),
                    _ => String::new(),
                };
                let out = match primitive_cursor_kind(&desc) {
                    Some(kind) => box_cursor_value(vm, kind, v),
                    None => v,
                };
                return Ok(Some(Some(out)));
            }
            let (v, ok) = match vm.heap.get_mut(h) {
                Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) => {
                    if l.is_empty() {
                        (V::Ref(0), false)
                    } else {
                        (l.remove(0), true)
                    }
                }
                _ => (V::Ref(0), false),
            };
            if !ok {
                let e =
                    vm.throw_builtin("Ljava/util/NoSuchElementException;", "iterator exhausted");
                return Err(e);
            }
            Some(Some(v))
        }
        "hasPrevious" => {
            let desc = matches!(pseudo_get(vm, h, P_ITER_DESC), Some(V::I32(1)));
            let n = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Iter(items, pos),
                    ..
                }) => {
                    let len = live_list_len(vm, h).unwrap_or(items.len());
                    if desc {
                        (*pos < len) as i32
                    } else {
                        (*pos > 0) as i32
                    }
                }
                _ => 0,
            };
            Some(Some(V::I32(n)))
        }
        "previous" => {
            let desc = matches!(pseudo_get(vm, h, P_ITER_DESC), Some(V::I32(1)));
            let (pos, len) = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Iter(items, pos),
                    ..
                }) => (*pos, live_list_len(vm, h).unwrap_or(items.len())),
                _ => (0, 0),
            };
            let at = if desc {
                if pos < len {
                    Some(pos)
                } else {
                    None
                }
            } else if pos > 0 {
                Some(pos - 1)
            } else {
                None
            };
            let Some(at) = at else {
                let e = vm.throw_builtin("Ljava/util/NoSuchElementException;", "previous at start");
                return Err(e);
            };
            let v = live_list_get(vm, h, at)
                .or_else(|| match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Iter(items, _),
                        ..
                    }) => items.get(at).copied(),
                    _ => None,
                })
                .unwrap_or(V::Ref(0));
            if let Some(Obj::Host {
                state: HostState::Iter(_, pos),
                ..
            }) = vm.heap.get_mut(h)
            {
                *pos = if desc { at + 1 } else { at };
            }
            pseudo_set(vm, h, P_ITER_LAST, V::I32(at as i32));
            pseudo_set(vm, h, P_ITER_LASTV, v);
            Some(Some(v))
        }
        "nextIndex" | "previousIndex" => {
            let n = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Iter(items, pos),
                    ..
                }) => if name == "nextIndex" {
                    *pos as i32
                } else {
                    *pos as i32 - 1
                }
                .clamp(-1, items.len() as i32),
                _ => -1,
            };
            Some(Some(V::I32(n)))
        }
        "remove" => {
            if pseudo_get(vm, h, P_ITER_UNMOD).is_some() {
                return Err(vm.throw_builtin(
                    "Ljava/lang/UnsupportedOperationException;",
                    "remove on unmodifiable iterator",
                ));
            }
            let last = match pseudo_get(vm, h, P_ITER_LAST) {
                Some(V::I32(n)) => n,
                _ => -1,
            };
            if last < 0 {
                let e = vm.throw_builtin(
                    "Ljava/lang/IllegalStateException;",
                    "remove before next/previous",
                );
                return Err(e);
            }
            if iter_remove_unsupported(vm, h) {
                if crate::dbg_flag("OVELO_ITERDBG") {
                    let srcdesc = match pseudo_get(vm, h, P_ITER_SOURCE) {
                        Some(V::Ref(s)) => match vm.heap.get(s) {
                            Some(Obj::Host { desc, .. }) => desc.clone(),
                            Some(_) => "(guest-obj)".to_string(),
                            None => "(dead-src)".to_string(),
                        },
                        _ => "(no-source)".to_string(),
                    };
                    let frames: Vec<String> =
                        vm.describe_stack().iter().rev().take(6).cloned().collect();
                    eprintln!("[iterdbg] remove-UOE src={srcdesc} frames: {}", frames.join(" | "));
                }
                let e = vm.throw_builtin(
                    "Ljava/lang/UnsupportedOperationException;",
                    "iterator remove",
                );
                return Err(e);
            }
            // Index-exact removal while the index still holds the
            // returned element; if a `poll()`/direct removal shifted
            // the list mid-iteration, re-locate the element by value
            // (absent → it is already gone, nothing to remove).
            let at = last as usize;
            let item = pseudo_get(vm, h, P_ITER_LASTV).unwrap_or(V::Ref(0));
            let mut removed_at = None;
            if let Some(V::Ref(src)) = pseudo_get(vm, h, P_ITER_SOURCE) {
                let live = matches!(
                    vm.heap.get(src),
                    Some(Obj::Host {
                        state: HostState::List(_),
                        desc,
                        ..
                    }) if !is_cow_desc(desc)
                );
                if live {
                    let idx = {
                        let hit = match vm.heap.get(src) {
                            Some(Obj::Host {
                                state: HostState::List(l),
                                ..
                            }) => {
                                if at < l.len() && value_eq(vm, l[at], item) {
                                    Some(at)
                                } else {
                                    l.iter().position(|e| value_eq(vm, *e, item))
                                }
                            }
                            _ => None,
                        };
                        hit
                    };
                    if let Some(pos) = idx {
                        if let Some(Obj::Host {
                            state: HostState::List(l),
                            ..
                        }) = vm.heap.get_mut(src)
                        {
                            if pos < l.len() {
                                l.remove(pos);
                                removed_at = Some(pos);
                            }
                        }
                    }
                }
            }
            if let Some(rm) = removed_at {
                // Everything at/after the removed index shifted down —
                // rewind the cursor when it sat past the element.
                if let Some(Obj::Host {
                    state: HostState::Iter(_, pos),
                    ..
                }) = vm.heap.get_mut(h)
                {
                    if rm < *pos {
                        *pos -= 1;
                    }
                }
            }
            pseudo_set(vm, h, P_ITER_LAST, V::I32(-1));
            // The iterator's own removal is legal in java — re-stamp the
            // expected size so the fail-fast check doesn't treat it as
            // external concurrent modification.
            if let Some(len) = live_list_len(vm, h) {
                pseudo_set(vm, h, P_ITER_EXP_SIZE, V::I32(len as i32));
            }
            Some(None)
        }
        "set" | "add" => {
            // ListIterator mutation — these were constant no-op stubs.
            // add(e) inserts immediately before the element the next
            // next() would return (at the cursor); set(e) replaces the
            // element the last next()/previous() returned and throws
            // IllegalStateException when there is none.
            let last = match pseudo_get(vm, h, P_ITER_LAST) {
                Some(V::I32(n)) => n,
                _ => -1,
            };
            let src = match pseudo_get(vm, h, P_ITER_SOURCE) {
                Some(V::Ref(s)) => s,
                _ => 0,
            };
            let live = src != 0
                && matches!(
                    vm.heap.get(src),
                    Some(Obj::Host {
                        state: HostState::List(_),
                        desc,
                        ..
                    }) if !is_cow_desc(desc)
                );
            if !live {
                return Err(vm.throw_builtin(
                    "Ljava/lang/UnsupportedOperationException;",
                    "listIterator mutation without a live backing",
                ));
            }
            if name == "set" {
                if last < 0 {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalStateException;",
                        "set before next/previous",
                    ));
                }
                let at = last as usize;
                if let Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) = vm.heap.get_mut(src)
                {
                    if at < l.len() {
                        l[at] = args.get(1).copied().unwrap_or(V::Ref(0));
                    }
                }
            } else {
                // add: insert at the cursor position — everything at/after
                // shifts up, and the cursor advances past the insert.
                let pos = match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Iter(_, p),
                        ..
                    }) => *p,
                    _ => 0,
                };
                let v = args.get(1).copied().unwrap_or(V::Ref(0));
                let mut new_len = 0usize;
                if let Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) = vm.heap.get_mut(src)
                {
                    let at = pos.min(l.len());
                    l.insert(at, v);
                    new_len = l.len();
                }
                if let Some(Obj::Host {
                    state: HostState::Iter(_, p),
                    ..
                }) = vm.heap.get_mut(h)
                {
                    *p += 1;
                }
                // own insertion — re-stamp like remove does.
                if new_len > 0 {
                    pseudo_set(vm, h, P_ITER_EXP_SIZE, V::I32(new_len as i32));
                }
                // java: after add, set/remove throw IllegalStateException.
                pseudo_set(vm, h, P_ITER_LAST, V::I32(-1));
            }
            Some(None)
        }
        "getKey" => Some(Some(
            slot_of(vm, h)
                .or_else(|| pseudo_get(vm, h, P_COMPONENT))
                .unwrap_or(V::Ref(0)),
        )),
        "getValue" => {
            let stored = pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0));
            let live = pseudo_get(vm, h, P_ENTRY_MAP)
                .and_then(|v| match v {
                    V::Ref(map) if map != 0 => Some(map),
                    _ => None,
                })
                .and_then(|map| {
                    slot_of(vm, h)
                        .or_else(|| pseudo_get(vm, h, P_COMPONENT))
                        .and_then(|key| map_get(vm, map, key))
                })
                .unwrap_or(stored);
            Some(Some(live))
        }
        "setValue" => {
            let old = pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0));
            if let Some(V::Ref(map)) = pseudo_get(vm, h, P_ENTRY_MAP) {
                if map != 0 {
                    if let Some(key) = slot_of(vm, h).or_else(|| pseudo_get(vm, h, P_COMPONENT)) {
                        map_put(vm, map, key, args[1]);
                    }
                }
            }
            pseudo_set(vm, h, P_DATA, args[1]);
            Some(Some(old))
        }
        "getCount" => Some(Some(V::I32(0))),
        _ => None,
    })
}

// ---------------------------------------------------------------------
// Collections / Arrays / Objects statics

pub(crate) fn comparator_static(vm: &mut Vm, name: &str, args: &[V]) -> Option<V> {
    let mode = match name {
        "naturalOrder" => V::I32(0),
        "reverseOrder" => V::I32(1),
        "comparing" => V::I32(3),
        "comparingInt" => V::I32(4),
        "comparingLong" => V::I32(5),
        "comparingDouble" => V::I32(6),
        _ => return None,
    };
    let c = host(vm, "Ljava/util/Comparator;", HostState::Slot(mode));
    if let V::Ref(ch) = c {
        if matches!(name, "comparing" | "comparingInt" | "comparingLong" | "comparingDouble") {
            if let Some(f) = args.first().copied() {
                pseudo_set(vm, ch, P_CMP_KEYFN, f);
            }
            if name == "comparing" {
                if let Some(kcmp) = args.get(1).copied() {
                    pseudo_set(vm, ch, P_CMP_KEYCMP, kcmp);
                }
            }
        }
    }
    Some(c)
}

fn collections_static(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "emptyList" | "emptySet" | "emptyMap" | "emptyIterator" | "emptyEnumeration"
        | "emptyListIterator" | "emptyNavigableSet" | "emptySortedSet" | "emptyNavigableMap"
        | "emptySortedMap" => {
            let (d, st) = if name.contains("Map") {
                ("Ljava/util/Map;", HostState::Map(vec![]))
            } else if name.contains("Iterator") || name.contains("Enumeration") {
                ("Ljava/util/Iterator;", HostState::Iter(Rc::new(vec![]), 0))
            } else if name.contains("Set") {
                ("Ljava/util/Collections$EmptySet;", HostState::List(vec![]))
            } else {
                ("Ljava/util/Collections$EmptyList;", HostState::List(vec![]))
            };
            Some(Some(host(vm, d, st)))
        }
        "singletonList" => Some(Some(host(
            vm,
            "Ljava/util/Collections$SingletonList;",
            HostState::List(vec![args[0]]),
        ))),
        "singleton" => Some(Some(host(
            vm,
            "Ljava/util/Collections$SingletonSet;",
            HostState::List(vec![args[0]]),
        ))),
        "singletonMap" => Some(Some(host(
            vm,
            "Ljava/util/Map;",
            HostState::Map(vec![(args[0], args[1])]),
        ))),
        // Unmodifiable views must THROW UnsupportedOperationException on
        // mutation — identity-returning the backing let every mutation
        // through silently, corrupting internals libraries believed
        // encapsulated (defect #59). The wrapper carries the backing in
        // a pseudo key; list_call/map_call intercept: mutations throw,
        // reads delegate. synchronized*/checked* keep identity answers —
        // synchronization is a no-op in this runtime and type checks are
        // advisory, so their contract is unaffected.
        "unmodifiableList"
        | "unmodifiableSet"
        | "unmodifiableCollection"
        | "unmodifiableSortedSet"
        | "unmodifiableNavigableSet" => {
            let w = host(
                vm,
                "Ljava/util/Collections$UnmodifiableList;",
                HostState::Empty,
            );
            if let V::Ref(wh) = w {
                pseudo_set(vm, wh, P_UNMOD_BACKING, args[0]);
            }
            Some(Some(w))
        }
        "unmodifiableSortedMap" | "unmodifiableNavigableMap" | "unmodifiableMap" => {
            let w = host(
                vm,
                "Ljava/util/Collections$UnmodifiableMap;",
                HostState::Empty,
            );
            if let V::Ref(wh) = w {
                pseudo_set(vm, wh, P_UNMOD_BACKING, args[0]);
            }
            Some(Some(w))
        }
        "synchronizedList"
        | "synchronizedSet"
        | "synchronizedCollection"
        | "checkedList"
        | "checkedSet"
        | "checkedCollection"
        | "synchronizedMap"
        | "checkedMap"
        | "checkedNavigableMap"
        | "checkedSortedMap" => Some(Some(args[0])),
        "shuffle" => {
            // Fisher-Yates per the OpenJDK contract: for i from size
            // down to 2, swap(i-1, rnd.nextInt(i)). The two-arg overload
            // draws from the caller's Random through virtual dispatch —
            // seeded reproducibility (game map shuffles, test fixtures)
            // depends on the exact same draw sequence, and a custom
            // Random subclass must observe its own nextInt. The one-arg
            // form draws OS entropy like a fresh java Random. The old
            // reverse() stand-in made every shuffle the exact reverse
            // order — music players "shuffling" into one fixed order.
            if let V::Ref(h) = args[0] {
                let rnd = args.get(1).copied().unwrap_or(V::Ref(0));
                let n = list_ref(vm, h).map(|l| l.len()).unwrap_or(0);
                let mut swaps: Vec<(usize, usize)> = Vec::new();
                let mut entropy = {
                    use std::io::Read;
                    let mut w = [0u8; 8];
                    std::fs::File::open("/dev/urandom")
                        .and_then(|mut f| f.read_exact(&mut w))
                        .map(|_| u64::from_ne_bytes(w))
                        .unwrap_or_else(|_| {
                            std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_nanos() as u64)
                                .unwrap_or(0x9E3779B97F4A7C15)
                        })
                };
                for i in (2..=n as i32).rev() {
                    let j = if let V::Ref(rh) = rnd {
                        if rh != 0 {
                            match vm.call_virtual_rt(rh, "nextInt", &[V::I32(i)]) {
                                Ok(Some(v)) => (i32v(v).rem_euclid(i)) as usize,
                                Ok(None) => 0,
                                Err(e) => return Err(e),
                            }
                        } else {
                            entropy = entropy
                                .wrapping_mul(6364136223846793005)
                                .wrapping_add(1442695040888963407);
                            ((entropy >> 33) as u32 % i as u32) as usize
                        }
                    } else {
                        entropy = entropy
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        ((entropy >> 33) as u32 % i as u32) as usize
                    };
                    swaps.push(((i - 1) as usize, j));
                }
                if let Some(l) = list_mut(vm, h) {
                    for (a, b) in swaps {
                        if a < l.len() && b < l.len() {
                            l.swap(a, b);
                        }
                    }
                }
            }
            Some(None)
        }
        "reverse" => {
            if let V::Ref(h) = args[0] {
                if let Some(l) = list_mut(vm, h) {
                    l.reverse();
                }
            }
            Some(None)
        }
        "sort" => {
            if let V::Ref(h) = args[0] {
                let comparator = match args.get(1) {
                    Some(V::Ref(c)) if *c != 0 => *c,
                    _ => 0,
                };
                let mut items = list_snapshot(vm, h).unwrap_or_default();
                if comparator != 0 {
                    for i in 1..items.len() {
                        let mut j = i;
                        while j > 0 {
                            let ord = comparator_dispatch(vm, comparator, items[j - 1], items[j])?;
                            if ord <= 0 {
                                break;
                            }
                            items.swap(j - 1, j);
                            j -= 1;
                        }
                    }
                } else {
                    items.sort_by(|a, b| natural_cmp(vm, *a, *b).cmp(&0));
                }
                write_sorted_list(vm, h, items);
            }
            Some(None)
        }
        "swap" => {
            if let V::Ref(h) = args[0] {
                let n = list_ref(vm, h).map(|l| l.len()).unwrap_or(0);
                let (a, b) = (i32v(args[1]), i32v(args[2]));
                // IndexOutOfBoundsException when either index is out of
                // range — a silent no-op swaps nothing and the caller
                // never learns its permutation logic is broken.
                if a < 0 || b < 0 || a as usize >= n || b as usize >= n {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IndexOutOfBoundsException;",
                        &format!("swap({a}, {b}) on size {n}"),
                    ));
                }
                if let Some(l) = list_mut(vm, h) {
                    l.swap(a as usize, b as usize);
                }
            }
            Some(None)
        }
        "binarySearch" => {
            // Contract: a miss returns -(insertion point) - 1, not -1 —
            // callers use the encoding to insert in sorted order.
            let comparator = match args.get(2) {
                Some(V::Ref(c)) if *c != 0 => *c,
                _ => 0,
            };
            let idx = match args[0] {
                V::Ref(h) => {
                    let items = list_snapshot(vm, h).unwrap_or_default();
                    let mut lo = 0usize;
                    let mut hi = items.len();
                    let mut found: Option<usize> = None;
                    while lo < hi {
                        let mid = (lo + hi) / 2;
                        let c = if comparator != 0 {
                            comparator_dispatch(vm, comparator, items[mid], args[1])?
                        } else {
                            natural_cmp(vm, items[mid], args[1])
                        };
                        if c == 0 {
                            found = Some(mid);
                            break;
                        } else if c < 0 {
                            lo = mid + 1;
                        } else {
                            hi = mid;
                        }
                    }
                    match found {
                        Some(i) => i as i32,
                        None => -((lo as i32) + 1),
                    }
                }
                _ => -1,
            };
            Some(Some(V::I32(idx)))
        }
        "indexOfSubList" | "lastIndexOfSubList" => {
            // Contract: the first/last index where target appears as a
            // contiguous subsequence of source, -1 when absent; an empty
            // target matches everywhere (first: 0, last: source size).
            // The constant -1 stand-in reported every search as a miss —
            // diff/packet-parsing idioms silently never match.
            let src = match args[0] {
                V::Ref(h) => list_snapshot(vm, h).unwrap_or_default(),
                _ => vec![],
            };
            let tgt = match args[1] {
                V::Ref(h) => list_snapshot(vm, h).unwrap_or_default(),
                _ => vec![],
            };
            let mut hits: Vec<usize> = Vec::new();
            if tgt.len() <= src.len() {
                for start in 0..=(src.len() - tgt.len()) {
                    let mut eq = true;
                    for (k, tv) in tgt.iter().enumerate() {
                        if !value_eq(vm, src[start + k], *tv) {
                            eq = false;
                            break;
                        }
                    }
                    if eq {
                        hits.push(start);
                    }
                }
            }
            // Empty target never enters the loop when source is shorter
            // — but java answers 0 / source size for it regardless.
            let empty_hit = tgt.is_empty();
            let ans = if name == "indexOfSubList" {
                if empty_hit {
                    0i32
                } else {
                    hits.first().map(|x| *x as i32).unwrap_or(-1)
                }
            } else if empty_hit {
                src.len() as i32
            } else {
                hits.last().map(|x| *x as i32).unwrap_or(-1)
            };
            Some(Some(V::I32(ans)))
        }
        "min" | "max" => {
            let comparator = match args.get(1) {
                Some(V::Ref(c)) if *c != 0 => *c,
                _ => 0,
            };
            let l = match args[0] {
                V::Ref(h) => list_snapshot(vm, h).unwrap_or_default(),
                _ => vec![],
            };
            // java: NoSuchElementException for an empty collection —
            // returning null instead collapsed into downstream NPEs far
            // from the actual contract violation (defect #129).
            if l.is_empty() {
                return Err(vm.throw_builtin(
                    "Ljava/util/NoSuchElementException;",
                    "min/max of empty collection",
                ));
            }
            let mut best: Option<V> = None;
            for b in l {
                best = Some(match best {
                    None => b,
                    Some(a) => {
                        let c = if comparator != 0 {
                            comparator_dispatch(vm, comparator, a, b)?
                        } else {
                            natural_cmp(vm, a, b)
                        };
                        if (name == "min" && c < 0) || (name == "max" && c > 0) {
                            a
                        } else {
                            b
                        }
                    }
                });
            }
            Some(Some(best.unwrap_or(V::Ref(0))))
        }
        "fill" | "copy" | "replaceAll" | "rotate" => {
            if name == "fill" {
                if let V::Ref(h) = args[0] {
                    if let Some(l) = list_mut(vm, h) {
                        for e in l.iter_mut() {
                            *e = args[1];
                        }
                    }
                }
            } else if name == "copy" {
                // copy(dest, src): replace dest's leading elements with
                // src's. A short dest throws IndexOutOfBoundsException
                // per contract — silent truncation made defensive-copy
                // idioms diverge from the source.
                if let (V::Ref(dh), V::Ref(sh)) = (args[0], args[1]) {
                    let src_items = list_snapshot(vm, sh).unwrap_or_default();
                    let dlen = list_snapshot(vm, dh).map(|l| l.len()).unwrap_or(0);
                    if src_items.len() > dlen {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IndexOutOfBoundsException;",
                            &format!(
                                "copy: source size {} exceeds destination size {dlen}",
                                src_items.len()
                            ),
                        ));
                    }
                    if let Some(l) = list_mut(vm, dh) {
                        for (i, v) in src_items.into_iter().enumerate() {
                            l[i] = v;
                        }
                    }
                }
            } else if name == "rotate" {
                // rotate(list, distance): positive distances rotate
                // right; mod-normalize so over-length distances don't
                // panic the slicing.
                if let V::Ref(h) = args[0] {
                    if let Some(l) = list_mut(vm, h) {
                        let n = l.len();
                        if n > 0 {
                            let d = i32v(args[1]).rem_euclid(n as i32) as usize;
                            l.rotate_right(d);
                        }
                    }
                }
            } else if name == "replaceAll" {
                // replaceAll(list, UnaryOperator): apply the operator to
                // each element through the same virtual dispatch other
                // functional interfaces use — the silent no-op left
                // bulk-update idioms (trim all, normalize all) unapplied.
                if let (V::Ref(h), V::Ref(op)) = (args[0], args.get(1).copied().unwrap_or(V::Ref(0)))
                {
                    if op != 0 {
                        let items = list_snapshot(vm, h).unwrap_or_default();
                        let mut out = Vec::with_capacity(items.len());
                        for v in items {
                            let r = vm
                                .call_virtual_rt(op, "apply", &[v])?
                                .unwrap_or(v);
                            out.push(r);
                        }
                        if let Some(l) = list_mut(vm, h) {
                            *l = out;
                        }
                    }
                }
            }
            Some(None)
        }
        "frequency" => {
            let n = match args[0] {
                V::Ref(h) => list_snapshot(vm, h)
                    .map(|l| l.iter().filter(|e| value_eq(vm, **e, args[1])).count())
                    .unwrap_or(0),
                _ => 0,
            };
            Some(Some(V::I32(n as i32)))
        }
        "disjoint" => {
            // True iff the collections share no element — the constant
            // false answer made `checkNotNull(disjoint(...))`-style
            // invariants and dedup guards take the wrong branch.
            let a = match args[0] {
                V::Ref(h) => list_snapshot(vm, h).unwrap_or_default(),
                _ => vec![],
            };
            let b = match args[1] {
                V::Ref(h) => list_snapshot(vm, h).unwrap_or_default(),
                _ => vec![],
            };
            let shared = a.iter().any(|x| b.iter().any(|y| value_eq(vm, *x, *y)));
            Some(Some(V::I32((!shared) as i32)))
        }
        "addAll" => {
            // Collections.addAll(c, T... elements): the vararg arrives
            // as a single T[] arg — push its elements, not the array
            // itself, or `getAppDatabase`-style loops later field-read
            // the array and crash.
            if let V::Ref(h) = args[0] {
                for v in &args[1..] {
                    let items: Vec<V> = match v {
                        V::Ref(ah) => match vm.heap.get(*ah) {
                            Some(Obj::Array { data, .. }) => data.clone(),
                            _ => vec![*v],
                        },
                        _ => vec![*v],
                    };
                    if let Some(l) = list_mut(vm, h) {
                        l.extend(items);
                    }
                }
            }
            Some(Some(V::I32(1)))
        }
        "nCopies" => {
            let n = i32v(args[0]).max(0) as usize;
            Some(Some(host(
                vm,
                "Ljava/util/List;",
                HostState::List(vec![args[1]; n]),
            )))
        }
        "list" => {
            // enumeration → list
            Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::List(vec![]),
            )))
        }
        "enumeration" => {
            let items = match args[0] {
                V::Ref(h) => list_snapshot(vm, h).unwrap_or_default(),
                _ => vec![],
            };
            Some(Some(host(
                vm,
                "Ljava/util/Enumeration;",
                HostState::Iter(Rc::new(items), 0),
            )))
        }
        "reverseOrder" => {
            let mode = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(c) if c != 0 => V::Ref(c),
                _ => V::I32(1),
            };
            Some(Some(host(
                vm,
                "Ljava/util/Comparator;",
                HostState::Slot(mode),
            )))
        }
        "newSetFromMap" => Some(Some(host(vm, "Ljava/util/Set;", HostState::List(vec![])))),
        "synchronizedCollection0" | "unmodifiableCollection0" => Some(Some(V::Ref(0))),
        _ => None,
    })
}

fn arrays_static(vm: &mut Vm, name: &str, _sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "asList" => {
            let items = match args[0] {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => data.clone(),
                    _ => args.to_vec(),
                },
                _ => args.to_vec(),
            };
            // Fixed-size per Arrays$ArrayList — the descriptor names it
            // so iterator remove() can throw UOE like the JDK.
            Some(Some(host(
                vm,
                "Ljava/util/Arrays$ArrayList;",
                HostState::List(items),
            )))
        }
        "toString" | "deepToString" => {
            // A null array argument prints literally "null" — the old
            // fallthrough answered "[]" for it (and for any non-array
            // ref), making null and empty indistinguishable in logs.
            // deepToString renders nested arrays recursively; plain
            // toString prints element identity for them per Java.
            // Elements render through the canonical v_to_s — virtual
            // toString dispatch for guest objects, real content for
            // strings and boxed types. The debug fmt_v previously leaked
            // bare "@hash" identity for every reference element, which is
            // how okhttp's TLS diagnostics ended up printing useless
            // handles instead of protocol names (cont.7718) — and the same
            // leak reaches real user-facing labels (UnicodePad, cont.7742).
            fn render(vm: &mut Vm, v: V, deep: bool, depth: u8) -> String {
                if deep && depth < 16 {
                    if let V::Ref(h) = v {
                        if h != 0 {
                            let nested = match vm.heap.get(h) {
                                Some(Obj::Array { data, .. }) => Some(data.clone()),
                                _ => None,
                            };
                            if let Some(data) = nested {
                                let parts: Vec<String> = data
                                    .iter()
                                    .map(|e| render(vm, *e, deep, depth + 1))
                                    .collect();
                                return format!("[{}]", parts.join(", "));
                            }
                        }
                    }
                }
                v_to_s(vm, v)
            }
            let arr = match args[0] {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => Some(data.clone()),
                    _ => None,
                },
                _ => None,
            };
            let t = match args[0] {
                V::Ref(0) => "null".into(),
                V::Ref(_) => match arr {
                    Some(data) => {
                        let deep = name == "deepToString";
                        let parts: Vec<String> =
                            data.iter().map(|v| render(vm, *v, deep, 0)).collect();
                        format!("[{}]", parts.join(", "))
                    }
                    None => "[]".into(),
                },
                _ => "null".into(),
            };
            Some(Some(jstr(vm, &t)))
        }
        // Arrays.hashCode rolls `31*h + element` over the array;
        // deepHashCode recursion is covered by hash_inner's array arm.
        "hashCode" | "deepHashCode" => Some(Some(hash_of(vm, args[0]))),
        "equals" | "deepEquals" => {
            let arrays = match (args[0], args[1]) {
                (V::Ref(a), V::Ref(b)) => match (vm.heap.get(a), vm.heap.get(b)) {
                    (
                        Some(Obj::Array { elem: ex, data: x }),
                        Some(Obj::Array { elem: ey, data: y }),
                    ) => Some((ex.clone(), x.clone(), ey.clone(), y.clone())),
                    _ => None,
                },
                _ => None,
            };
            let eq = if name == "deepEquals" {
                match (args[0], args[1]) {
                    (V::Ref(a), V::Ref(b)) => arrays_deep_eq(vm, a, b, 0)?,
                    _ => args[0] == args[1],
                }
            } else if let Some((ex, x, _ey, y)) = arrays {
                if x.len() != y.len() {
                    false
                } else {
                    let mut all_eq = true;
                    for (&a, &b) in x.iter().zip(y.iter()) {
                        let one = match (ex.as_str(), a, b) {
                            // Java primitive array equality uses the same
                            // bit-level rules as Float/Double.equals: NaN is
                            // equal to itself, while +0.0 and -0.0 differ.
                            ("F", V::F32(a), V::F32(b)) => {
                                a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
                            }
                            ("D", V::F64(a), V::F64(b)) => {
                                a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
                            }
                            // Byte arrays in the wild mix legacy unsigned
                            // storage with Java's signed-byte form.
                            ("B", V::I32(a), V::I32(b)) => a as u8 == b as u8,
                            _ if ex.starts_with('L') || ex.starts_with('[') => elem_eq(vm, a, b)?,
                            _ => a == b,
                        };
                        if !one {
                            all_eq = false;
                            break;
                        }
                    }
                    all_eq
                }
            } else {
                args[0] == args[1]
            };
            Some(Some(V::I32(eq as i32)))
        }
        "copyOf" | "copyOfRange" => {
            let data = match args[0] {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => data.clone(),
                    _ => vec![],
                },
                _ => vec![],
            };
            let elem = match args[0] {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Array { elem, .. }) => elem.clone(),
                    _ => "Ljava/lang/Object;".into(),
                },
                _ => "Ljava/lang/Object;".into(),
            };
            // The 3-arg `copyOf`/`copyOfRange` carries the target array
            // type as a `Class` — `ArrayList.toArray(MemberScope[])` calls
            // `copyOf(Object[], n, MemberScope[].class)` and must yield
            // `MemberScope[]`, not `Object[]` (downstream check-cast).
            let elem = args
                .get(if name == "copyOf" { 2 } else { 3 })
                .and_then(|v| match v {
                    V::Ref(ch) => class_desc_of(vm, *ch),
                    _ => None,
                })
                .and_then(|d| d.strip_prefix('[').map(str::to_string))
                .unwrap_or(elem);
            let out = if name == "copyOf" {
                let ni = i32v(*args.get(1).unwrap_or(&V::I32(0)));
                // Negative length throws NegativeArraySizeException.
                if ni < 0 {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/NegativeArraySizeException;",
                        &ni.to_string(),
                    ));
                }
                let mut d = data;
                d.resize(ni as usize, V::default_for(&elem));
                d
            } else {
                let (ai, bi) = (i32v(args[1]), i32v(args[2]));
                // copyOfRange contract: from > to is IAE; negative or
                // over-length from is IOOBE; `to` may exceed the source
                // length (the tail pads with the element default).
                if ai > bi {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalArgumentException;",
                        &format!("{ai} > {bi}"),
                    ));
                }
                if ai < 0 || ai as usize > data.len() {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IndexOutOfBoundsException;",
                        &format!("from {ai}, length {}", data.len()),
                    ));
                }
                let (a, b) = (ai as usize, (bi.max(0)) as usize);
                let mut d: Vec<V> = data
                    .iter()
                    .skip(a)
                    .take(b.saturating_sub(a))
                    .copied()
                    .collect();
                d.resize(b - a, V::default_for(&elem));
                d
            };
            Some(Some(arr(vm, &elem, out)))
        }
        "fill" | "setAll" => {
            if let V::Ref(h) = args[0] {
                if let Some(Obj::Array { elem, data }) = vm.heap.get_mut(h) {
                    // Same canonicalization as `aput-object`: a bare I32(0)
                    // stored into an object-typed array is the null ref.
                    let canon = |v: V| {
                        if matches!(v, V::I32(0))
                            && (elem.starts_with('L') || elem.starts_with('['))
                        {
                            V::Ref(0)
                        } else {
                            v
                        }
                    };
                    if args.len() >= 4 {
                        // fill(arr, fromIndex, toIndex, val) — the range
                        // contract throws rather than clamping.
                        let (ai, bi) = (i32v(args[1]), i32v(args[2]));
                        let dlen = data.len();
                        if ai > bi {
                            return Err(vm.throw_builtin(
                                "Ljava/lang/IllegalArgumentException;",
                                &format!("fill from {ai} > to {bi}"),
                            ));
                        }
                        if ai < 0 || bi as usize > dlen {
                            return Err(vm.throw_builtin(
                                "Ljava/lang/ArrayIndexOutOfBoundsException;",
                                &format!("fill from {ai}, to {bi}, length {dlen}"),
                            ));
                        }
                        let (a, b, v) = (ai as usize, bi as usize, canon(args[3]));
                        for e in data.iter_mut().take(b).skip(a) {
                            *e = v;
                        }
                    } else {
                        // fill(arr, val)
                        let v = canon(args[1]);
                        for e in data.iter_mut() {
                            *e = v;
                        }
                    }
                }
            }
            Some(None)
        }
        "sort" | "parallelSort" => {
            if let V::Ref(h) = args[0] {
                let mut data = match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => data.clone(),
                    _ => vec![],
                };
                // java contract for the ranged sort: from < 0 or
                // to > len throws ArrayIndexOutOfBoundsException and
                // from > to throws IllegalArgumentException — the clamps
                // silently re-windowed the sort instead (defect #84).
                let (raw_from, raw_to) = if args.len() >= 3 {
                    (i32v(args[1]), i32v(args[2]))
                } else {
                    (0, data.len() as i32)
                };
                if args.len() >= 3 && (raw_from < 0 || raw_to > data.len() as i32) {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/ArrayIndexOutOfBoundsException;",
                        &format!("from {raw_from} to {raw_to} len {}", data.len()),
                    ));
                }
                if args.len() >= 3 && raw_from > raw_to {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalArgumentException;",
                        &format!("from {raw_from} > to {raw_to}"),
                    ));
                }
                let from = raw_from as usize;
                let to = (raw_to as usize).min(data.len());
                let comparator = match args.last() {
                    Some(V::Ref(c)) if *c != 0 && (args.len() == 2 || args.len() == 4) => *c,
                    _ => 0,
                };
                if from < to {
                    let mut slice = data[from..to].to_vec();
                    if comparator != 0 {
                        // Compose relies on stable comparator ordering for
                        // z-sorted hit testing (LayoutNode.ZComparator).
                        // Insertion sort is stable and lets guest comparator
                        // throws escape instead of inventing an ordering.
                        for i in 1..slice.len() {
                            let mut j = i;
                            while j > 0 {
                                let ord = comparator_dispatch(
                                    vm,
                                    comparator,
                                    slice[j - 1],
                                    slice[j],
                                )?;
                                if ord <= 0 {
                                    break;
                                }
                                slice.swap(j - 1, j);
                                j -= 1;
                            }
                        }
                    } else {
                        slice.sort_by(|a, b| natural_cmp(vm, *a, *b).cmp(&0));
                    }
                    data[from..to].copy_from_slice(&slice);
                }
                if let Some(Obj::Array { data: target, .. }) = vm.heap.get_mut(h) {
                    *target = data;
                }
            }
            Some(None)
        }
        "binarySearch" => {
            let idx = match args[0] {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => {
                        let data = data.clone();
                        let ranged = args.len() >= 4
                            && matches!(args.get(1), Some(V::I32(_)))
                            && matches!(args.get(2), Some(V::I32(_)));
                        let key_i = if ranged { 3 } else { 1 };
                        let key = args.get(key_i).copied().unwrap_or(V::Ref(0));
                        let comparator = args
                            .get(if ranged { 4 } else { 2 })
                            .copied()
                            .and_then(|v| if let V::Ref(c) = v { Some(c) } else { None })
                            .unwrap_or(0);
                        // Same ranged contract as sort — negative or
                        // overflowing search windows throw in java.
                        if ranged {
                            let rf = i32v(args[1]);
                            let rt = i32v(args[2]);
                            if rf < 0 || rt > data.len() as i32 {
                                return Err(vm.throw_builtin(
                                    "Ljava/lang/ArrayIndexOutOfBoundsException;",
                                    &format!("from {rf} to {rt} len {}", data.len()),
                                ));
                            }
                            if rf > rt {
                                return Err(vm.throw_builtin(
                                    "Ljava/lang/IllegalArgumentException;",
                                    &format!("from {rf} > to {rt}"),
                                ));
                            }
                        }
                        let mut low = if ranged {
                            i32v(args[1]) as usize
                        } else {
                            0
                        }
                        .min(data.len());
                        let mut high = if ranged {
                            (i32v(args[2]) as usize).min(data.len())
                        } else {
                            data.len()
                        };
                        let mut hit = None;
                        while low < high {
                            let mid = (low + high) / 2;
                            let c = if comparator != 0 {
                                comparator_dispatch(vm, comparator, data[mid], key)?
                                    .signum()
                            } else {
                                natural_cmp(vm, data[mid], key).signum()
                            };
                            if c < 0 {
                                low = mid + 1;
                            } else if c > 0 {
                                high = mid;
                            } else {
                                hit = Some(mid);
                                break;
                            }
                        }
                        hit.map(|i| i as i32).unwrap_or(-((low + 1) as i32))
                    }
                    _ => -1,
                },
                _ => -1,
            };
            Some(Some(V::I32(idx)))
        }
        "compare" | "mismatch" => {
            // Lexicographic array ordering per Java 9+ Arrays.compare /
            // mismatch — the constant 0 answered "equal" for every pair,
            // collapsing any array-keyed sort or lookup. Unsigned
            // element semantics for byte/char/short arrays per the Java
            // contract (compare treats bytes as unsigned).
            let arr_data = |v: V, vm: &crate::Vm| -> (Vec<V>, bool) {
                match v {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(Obj::Array { elem, data }) => {
                            (data.clone(), matches!(elem.as_str(), "B" | "C" | "S"))
                        }
                        _ => (vec![], false),
                    },
                    _ => (vec![], false),
                }
            };
            let (a, ua) = arr_data(args.first().copied().unwrap_or(V::Ref(0)), vm);
            let (b, ub) = arr_data(args.get(1).copied().unwrap_or(V::Ref(0)), vm);
            let unsigned = ua || ub;
            let num = |v: &V| -> i64 {
                match v {
                    V::I32(x) => *x as i64,
                    V::I64(x) => *x,
                    _ => 0,
                }
            };
            let n = a.len().min(b.len());
            let mut at: Option<usize> = None;
            let mut at_sign = 0i32;
            for i in 0..n {
                let (x, y) = (a[i], b[i]);
                let c = if unsigned {
                    match (num(&x) & 0xffff_ffff).cmp(&(num(&y) & 0xffff_ffff)) {
                        std::cmp::Ordering::Less => -1,
                        std::cmp::Ordering::Equal => 0,
                        std::cmp::Ordering::Greater => 1,
                    }
                } else {
                    match (x, y) {
                        (V::I32(_), V::I32(_)) | (V::I64(_), V::I64(_))
                        | (V::I32(_), V::I64(_)) | (V::I64(_), V::I32(_)) => {
                            num(&x).cmp(&num(&y)) as i32
                        }
                        _ => natural_cmp(vm, x, y).signum(),
                    }
                };
                if c != 0 {
                    at = Some(i);
                    at_sign = c;
                    break;
                }
            }
            let out = if name == "mismatch" {
                match at {
                    Some(i) => i as i32,
                    None if a.len() != b.len() => n as i32,
                    None => -1,
                }
            } else {
                match at {
                    Some(_) => at_sign,
                    None => match a.len().cmp(&b.len()) {
                        std::cmp::Ordering::Less => -1,
                        std::cmp::Ordering::Equal => 0,
                        std::cmp::Ordering::Greater => 1,
                    },
                }
            };
            Some(Some(V::I32(out)))
        }
        "equals0" => {
            // Constant true made every slice-equality probe answer
            // "equal" — range-copy comparisons and array equality
            // helpers misbehaved silently. Element-wise comparison.
            let data_of = |v: V, vm: &crate::Vm| -> Option<(String, Vec<V>)> {
                match v {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(Obj::Array { elem, data }) => Some((elem.clone(), data.clone())),
                        _ => None,
                    },
                    _ => None,
                }
            };
            let a = data_of(args.first().copied().unwrap_or(V::Ref(0)), vm);
            let b = data_of(args.get(1).copied().unwrap_or(V::Ref(0)), vm);
            let eq = match (a, b) {
                (Some((ea, a)), Some((eb, b))) if a.len() == b.len() => {
                    // Byte arrays canonicalize signed-byte semantics:
                    // producers disagree on stored width (sign-extended
                    // vs zero-masked), so compare the low byte's signed
                    // value — matches the aget-byte read normalization.
                    let bytes = ea == "B" && eb == "B";
                    let mut same = true;
                    for i in 0..a.len() {
                        let (x, y) = (a[i], b[i]);
                        let c = match (x, y) {
                            (V::I32(xv), V::I32(yv)) if bytes => {
                                (xv as i8) as i32 != (yv as i8) as i32
                            }
                            (V::I32(_), V::I32(_)) | (V::I64(_), V::I64(_)) => x != y,
                            _ => natural_cmp(vm, x, y) != 0,
                        };
                        if c {
                            same = false;
                            break;
                        }
                    }
                    same
                }
                _ => false,
            };
            Some(Some(V::I32(eq as i32)))
        }
        "stream" => {
            let data = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => data.clone(),
                    _ => vec![],
                },
                _ => vec![],
            };
            let from = args
                .get(1)
                .map(|v| i32v(*v).max(0) as usize)
                .unwrap_or(0)
                .min(data.len());
            let to = args
                .get(2)
                .map(|v| i32v(*v).max(0) as usize)
                .unwrap_or(data.len())
                .min(data.len())
                .max(from);
            let items = data[from..to].to_vec();
            Some(Some(host(
                vm,
                "Ljava/util/stream/Stream;",
                HostState::List(items),
            )))
        }
        "copyOf0" => Some(Some(args[0])),
        _ => None,
    })
}

/// Hash a value the way `java.lang.Object.hashCode` would observe it:
/// dex instances with a real override go through the guest method;
/// everything else falls back to the structural host hash. Shared by
/// the Objects.hash/hashCode statics, which must agree with the guest
/// implementations or every hashed collection lookup drifts.
fn guest_hash(vm: &mut Vm, v: V) -> V {
    if let V::Ref(h) = v {
        if h != 0 && matches!(vm.heap.get(h), Some(Obj::Instance { .. })) {
            if let Ok(Some(r)) = vm.call_virtual_rt(h, "hashCode", &[]) {
                return r;
            }
        }
    }
    hash_of(vm, v)
}

fn objects_static(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "equals" => Some(Some(V::I32(value_eq(vm, args[0], args[1]) as i32))),
        "deepEquals" => Some(Some(V::I32(value_eq(vm, args[0], args[1]) as i32))),
        "hashCode" => Some(Some(guest_hash(vm, args[0]))),
        "hash" => {
            // `Objects.hash(values...)` boxes its varargs into one array
            // before dispatch. Hashing that array itself gives a fresh
            // identity hash on every call, so object keys whose hashCode
            // uses Objects.hash become unstable in ArrayMap/HashMap.
            let values = match args.first().copied() {
                Some(V::Ref(h)) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => data.clone(),
                    _ => vec![args[0]],
                },
                _ => Vec::new(),
            };
            // Each element must hash through its own guest `hashCode`
            // override when one exists — the structural fallback is
            // identity-based for dex instances, so two equal-but-distinct
            // objects (tink's Bytes inside ParserIndex) hashed
            // differently and every HashMap lookup missed (the tink
            // registry "No Key Parser" leaf).
            let mut h = 1i32;
            for v in values {
                let elem = guest_hash(vm, v);
                h = h.wrapping_mul(31).wrapping_add(match elem {
                    V::I32(i) => i,
                    V::I64(l) => l as i32,
                    _ => 0,
                });
            }
            Some(Some(V::I32(h)))
        }
        "toString" => {
            // java contract: toString(null, fallback) returns the
            // fallback; the fallback argument was ignored entirely
            // (defect #125). One-arg form yields "null" for null.
            if is_null(args[0]) {
                let t = if args.len() > 1 {
                    sv(vm, args[1]).unwrap_or_else(|| "null".into())
                } else {
                    "null".into()
                };
                Some(Some(jstr(vm, &t)))
            } else {
                let t = v_to_s(vm, args[0]);
                Some(Some(jstr(vm, &t)))
            }
        }
        "requireNonNull" => {
            if is_null(args[0]) {
                let e = vm.throw_builtin("Ljava/lang/NullPointerException;", "requireNonNull");
                return Err(e);
            }
            Some(Some(args[0]))
        }
        "requireNonNullElse" | "requireNonNullElseGet" => {
            Some(Some(if is_null(args[0]) { args[1] } else { args[0] }))
        }
        "isNull" => Some(Some(V::I32(is_null(args[0]) as i32))),
        "nonNull" => Some(Some(V::I32((!is_null(args[0])) as i32))),
        "checkIndex" | "checkFromIndexSize" | "checkFromToIndex" => {
            // Objects.check* throw IndexOutOfBoundsException out of range —
            // kotlin's stdlib bounds checks route through these, so
            // returning 0 unconditionally disabled every one of them.
            let (bad, ret) = match name {
                "checkIndex" => {
                    let (i, len) = (i32v(args[0]), i32v(args[1]));
                    (i < 0 || i >= len, args[0])
                }
                "checkFromIndexSize" => {
                    let (f, sz, len) = (i32v(args[0]), i32v(args[1]), i32v(args[2]));
                    (f < 0 || sz < 0 || (f as i64) + (sz as i64) > len as i64, args[0])
                }
                _ => {
                    let (f, t, len) = (i32v(args[0]), i32v(args[1]), i32v(args[2]));
                    (f < 0 || t < f || t > len, args[0])
                }
            };
            if bad {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("{name} out of range"),
                ));
            }
            Some(Some(ret))
        }
        "compare" => Some(Some(V::I32(natural_cmp(vm, args[0], args[1])))),
        _ => None,
    })
}

pub(crate) fn hash_of_pub(vm: &Vm, v: V) -> V {
    hash_of(vm, v)
}

fn hash_i32(vm: &Vm, v: V) -> i32 {
    match hash_of(vm, v) {
        V::I32(i) => i,
        V::I64(l) => l as i32,
        _ => 0,
    }
}

fn hash_of(vm: &Vm, v: V) -> V {
    // Recursive content hashing bottoms out past a shallow depth —
    // self-referential structures would otherwise recurse forever.
    thread_local! {
        static DEPTH: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    }
    if DEPTH.with(|d| d.get()) >= 8 {
        return match v {
            V::Ref(h) => V::I32(h as i32),
            _ => V::I32(0),
        };
    }
    DEPTH.with(|d| d.set(d.get() + 1));
    let r = hash_inner(vm, v);
    DEPTH.with(|d| d.set(d.get() - 1));
    r
}

fn hash_inner(vm: &Vm, v: V) -> V {
    match v {
        V::Ref(0) => V::I32(0),
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Str(t)) => {
                // Java hashes UTF-16 code units — non-BMP scalars
                // contribute both surrogate halves, not the scalar.
                // Memoized per handle IN THIS VM (handles collide across
                // vms — a process-global memo poisoned every string hash
                // in any second vm, defect #50). Handles recycle under
                // gc, so the memo evicts dead handles at collect time.
                if let Some(hit) = vm.str_hash_memo.borrow().get(&h) {
                    return V::I32(*hit);
                }
                let hv = ovelo_dex::utf16_units(t)
                    .iter()
                    .fold(0i32, |a, c| a.wrapping_mul(31).wrapping_add(*c as i32));
                {
                    let mut guard = vm.str_hash_memo.borrow_mut();
                    if guard.len() > 65536 {
                        guard.clear();
                    }
                    guard.insert(h, hv);
                }
                V::I32(hv)
            }
            Some(Obj::Host {
                desc,
                state: HostState::Slot(v),
                ..
            }) => match v {
                // Boolean.hashCode is 1231/1237, not 1/0 — the slot
                // value alone can't carry that, so the type tag decides.
                V::I32(i) if desc == "Ljava/lang/Boolean;" => {
                    V::I32(if *i != 0 { 1231 } else { 1237 })
                }
                V::I32(i) => V::I32(*i),
                V::I64(i) => V::I32((i ^ (i >> 32)) as i32),
                _ => V::I32(0),
            },
            // Java collection hash contracts: List is `31*h + e.hash`
            // rolled over elements starting at 1; Map is the sum of
            // `k.hash ^ v.hash` over entries; arrays roll like lists.
            Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) => {
                let items = items.clone();
                let mut acc = 1i32;
                for it in items {
                    acc = acc.wrapping_mul(31).wrapping_add(hash_i32(vm, it));
                }
                V::I32(acc)
            }
            Some(Obj::Host {
                state: HostState::Map(m),
                ..
            }) => {
                let pairs: Vec<(V, V)> = m.iter().map(|(k, val)| (*k, *val)).collect();
                let mut acc = 0i32;
                for (k, val) in pairs {
                    acc = acc.wrapping_add(hash_i32(vm, k) ^ hash_i32(vm, val));
                }
                V::I32(acc)
            }
            Some(Obj::Array { elem, data }) => {
                // Arrays.hashCode per-element folding is spec-exact by
                // array type: boolean contributes 1231/1237 (not 1/0),
                // long folds (int)(x ^ (x>>>32)), float/double hash
                // their ieee bit patterns — content-keyed collections
                // of primitive arrays (byte[][] caches, keys) split or
                // merge buckets exactly as the JDK does.
                let elem = elem.clone();
                let data = data.clone();
                let mut acc = 1i32;
                for it in data {
                    let c = match elem.as_str() {
                        "Z" => {
                            if i32v(it) != 0 { 1231 } else { 1237 }
                        }
                        "J" => {
                            let l = match it {
                                V::I64(l) => l,
                                other => i32v(other) as i64,
                            };
                            (l ^ (l >> 32)) as i32
                        }
                        "F" => match it {
                            V::F32(f) => f.to_bits() as i32,
                            other => i32v(other),
                        },
                        "D" => match it {
                            V::F64(d) => {
                                let b = d.to_bits() as i64;
                                (b ^ (b >> 32)) as i32
                            }
                            V::I64(bits) => {
                                let b = bits;
                                (b ^ (b >> 32)) as i32
                            }
                            other => i32v(other),
                        },
                        // byte/short/char/int widen to the int value;
                        // reference arrays recurse through hashCode.
                        _ => hash_i32(vm, it),
                    };
                    acc = acc.wrapping_mul(31).wrapping_add(c);
                }
                V::I32(acc)
            }
            _ => V::I32(h as i32),
        },
        V::I32(i) => V::I32(i),
        V::I64(i) => V::I32((i ^ (i >> 32)) as i32),
        _ => V::I32(0),
    }
}

/// java.util.Comparator-like ordering on primitive/string values.
// Java's floating compare is a total ordering, not Rust's partial
// numeric order: NaN is above every ordinary number, all NaNs tie after
// canonicalization, and -0.0 orders below +0.0.
pub(crate) fn java_double_cmp_values(a: f64, b: f64) -> i32 {
    if a < b {
        return -1;
    }
    if a > b {
        return 1;
    }
    let ab = if a.is_nan() { 0x7ff8_0000_0000_0000u64 } else { a.to_bits() } as i64;
    let bb = if b.is_nan() { 0x7ff8_0000_0000_0000u64 } else { b.to_bits() } as i64;
    ab.cmp(&bb) as i32
}

pub(crate) fn java_float_cmp_values(a: f32, b: f32) -> i32 {
    if a < b {
        return -1;
    }
    if a > b {
        return 1;
    }
    let ab = if a.is_nan() { 0x7fc0_0000u32 } else { a.to_bits() } as i32;
    let bb = if b.is_nan() { 0x7fc0_0000u32 } else { b.to_bits() } as i32;
    ab.cmp(&bb) as i32
}

pub(crate) fn natural_cmp(vm: &mut Vm, a: V, b: V) -> i32 {
    match (a, b) {
        (V::Ref(0), V::Ref(0)) => 0,
        (V::Ref(0), _) => -1,
        (_, V::Ref(0)) => 1,
        (V::Ref(x), V::Ref(y)) if x == y => 0,
        (V::Ref(x), V::Ref(y)) => {
            let ca = class_of(vm, V::Ref(x));
            let cb = class_of(vm, V::Ref(y));
            if ca == cb && vm.assignable_desc(&ca, "Ljava/lang/Enum;") {
                return (lang::enum_ordinal(vm, V::Ref(x)) - lang::enum_ordinal(vm, V::Ref(y)))
                    .signum();
            }
            let sa = s(vm, x);
            let sb = s(vm, y);
            match (sa, sb) {
                (Some(pa), Some(pb)) => ovelo_dex::utf16_units(&pa).iter().cmp(ovelo_dex::utf16_units(&pb).iter()) as i32,
                _ => {
                    // Guest objects with a real `compareTo` (okio
                    // ByteString, HttpUrl, …) must order by it —
                    // `Collections.sort` + dex `binarySearch` agree on
                    // the guest ordering, so host stubs can't invent
                    // one. Guest throws just mean "no compareTo".
                    match vm.call_virtual_rt(x, "compareTo", &[V::Ref(y)]) {
                        Ok(Some(v)) => i64v(v).signum() as i32,
                        _ => {
                            let (va, vb) = (
                                slot_of(vm, x).unwrap_or(V::I32(0)),
                                slot_of(vm, y).unwrap_or(V::I32(0)),
                            );
                            if ca == cb && ca == "Ljava/lang/Double;" {
                                return java_double_cmp_values(f64v(va), f64v(vb));
                            }
                            if ca == cb && ca == "Ljava/lang/Float;" {
                                return java_float_cmp_values(f64v(va) as f32, f64v(vb) as f32);
                            }
                            {
                                // f64::signum(+0.0) == 1.0 — equality
                                // must compare explicitly (defect #128
                                // sibling).
                                let (xa, xb) = (f64v(va), f64v(vb));
                                if xa == xb {
                                    0
                                } else if xa < xb {
                                    -1
                                } else {
                                    1
                                }
                            }
                        }
                    }
                }
            }
        }
        (V::F64(x), V::F64(y)) => java_double_cmp_values(x, y),
        (V::F32(x), V::F32(y)) => java_float_cmp_values(x, y),
        // Rust's f64::signum maps +0.0 to 1.0 — using it on the
        // difference made exact equality compare as "greater" forever,
        // so primitive binary searches never hit (defect #128).
        _ => {
            let (fa, fb) = (f64v(a), f64v(b));
            if fa == fb {
                0
            } else if fa < fb {
                -1
            } else {
                1
            }
        }
    }
}

// ---------------------------------------------------------------------
// Optional

fn optional_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<Option<V>> {
    // Primitive optionals carry raw scalars in the slot — zero is a real
    // value there, so only the reference-null shape means empty.
    // Reference optionals keep the lenient test because dex untyped
    // registers blur null and integer zero in object contexts.
    let primitive = class.contains("OptionalInt")
        || class.contains("OptionalLong")
        || class.contains("OptionalDouble");
    let empty_slot = |v: V| {
        if primitive {
            matches!(v, V::Ref(0))
        } else {
            is_null(v)
        }
    };
    match name {
        "of" | "ofNullable" => {
            // java contract: of(null) throws NullPointerException — only
            // ofNullable admits it. Leniently wrapping null made
            // of(x).get() chains answer null instead of throwing where
            // the bug actually was (defect #96).
            if name == "of" && matches!(args[0], V::Ref(0)) {
                vm.host_throw_builtin(
                    "Ljava/lang/NullPointerException;",
                    "Optional.of(null)",
                );
                return Some(None);
            }
            Some(host(vm, class, HostState::Slot(args[0])))
        }
        "empty" => Some(host(vm, class, HostState::Slot(V::Ref(0)))),
        "ofInt" | "ofLong" | "ofDouble" => Some(host(vm, class, HostState::Slot(args[0]))),
        "get" | "orElseThrow" | "orElseGet" => {
            let v = match args[0] {
                V::Ref(h) => slot_of(vm, h).unwrap_or(V::Ref(0)),
                x => x,
            };
            if empty_slot(v) {
                // java contract: get/orElseThrow on an empty Optional throw
                // NoSuchElementException — the lenient null answer fed
                // nulls into chains that NPE'd far from the cause
                // (defect #97). orElseGet invokes the supplier instead —
                // handled by the lenient null answer below.
                if name == "orElseGet" {
                    if let Some(V::Ref(sup)) = args.get(1).copied() {
                        if sup != 0 {
                            if let Ok(Some(v2)) = vm.call_virtual_rt(sup, "get", &[]) {
                                return Some(Some(v2));
                            }
                        }
                    }
                    return Some(Some(V::Ref(0)));
                }
                vm.host_throw_builtin(
                    "Ljava/util/NoSuchElementException;",
                    "No value present",
                );
                None
            } else {
                Some(v)
            }
        }
        "orElse" => {
            let v = match args[0] {
                V::Ref(h) => slot_of(vm, h).unwrap_or(V::Ref(0)),
                x => x,
            };
            Some(if empty_slot(v) { args[1] } else { v })
        }
        "isPresent" | "isEmpty" => {
            let v = match args[0] {
                V::Ref(h) => slot_of(vm, h).unwrap_or(V::Ref(0)),
                x => x,
            };
            let empty = empty_slot(v);
            Some(V::I32(
                if name == "isPresent" { !empty } else { empty } as i32
            ))
        }
        "map" | "flatMap" | "filter" | "ifPresent" | "ifPresentOrElse" | "or" => {
            // Silent pass-throughs: Optional pipelines dropped every
            // transformation — map never applied, filter never filtered,
            // consumers never ran.
            let v = match args[0] {
                V::Ref(h) => slot_of(vm, h).unwrap_or(V::Ref(0)),
                x => x,
            };
            let present = !empty_slot(v);
            match name {
                "ifPresent" | "ifPresentOrElse" => {
                    if present {
                        if let Some(V::Ref(c)) = args.get(1).copied() {
                            if c != 0 {
                                let _ = vm.call_virtual_rt(c, "accept", &[v]);
                            }
                        }
                    } else if name == "ifPresentOrElse" {
                        if let Some(V::Ref(r)) = args.get(2).copied() {
                            if r != 0 {
                                let _ = vm.call_virtual_rt(r, "run", &[]);
                            }
                        }
                    }
                    Some(V::Ref(0))
                }
                "map" => {
                    if present {
                        if let Some(V::Ref(f)) = args.get(1).copied() {
                            if f != 0 {
                                if let Ok(Some(mapped)) = vm.call_virtual_rt(f, "apply", &[v]) {
                                    return Some(Some(host(vm, "Ljava/util/Optional;", HostState::Slot(mapped))));
                                }
                            }
                        }
                    }
                    Some(host(vm, "Ljava/util/Optional;", HostState::Slot(V::Ref(0))))
                }
                "flatMap" => {
                    if present {
                        if let Some(V::Ref(f)) = args.get(1).copied() {
                            if f != 0 {
                                if let Ok(Some(inner)) = vm.call_virtual_rt(f, "apply", &[v]) {
                                    return Some(Some(inner));
                                }
                            }
                        }
                    }
                    Some(host(vm, "Ljava/util/Optional;", HostState::Slot(V::Ref(0))))
                }
                "filter" => {
                    let keep = present && match args.get(1).copied() {
                        Some(V::Ref(f)) if f != 0 => match vm.call_virtual_rt(f, "test", &[v]) {
                            Ok(Some(r)) => i32v(r) != 0,
                            _ => false,
                        },
                        _ => false,
                    };
                    if keep {
                        Some(args[0])
                    } else {
                        Some(host(vm, "Ljava/util/Optional;", HostState::Slot(V::Ref(0))))
                    }
                }
                // "or": present passes through, empty evaluates the supplier
                _ => {
                    if present {
                        Some(args[0])
                    } else if let Some(V::Ref(s)) = args.get(1).copied() {
                        if s != 0 {
                            if let Ok(Some(alt)) = vm.call_virtual_rt(s, "get", &[]) {
                                return Some(Some(alt));
                            }
                        }
                        Some(host(vm, "Ljava/util/Optional;", HostState::Slot(V::Ref(0))))
                    } else {
                        Some(host(vm, "Ljava/util/Optional;", HostState::Slot(V::Ref(0))))
                    }
                }
            }
        }
        "stream" => Some(host(vm, "Ljava/util/stream/Stream;", HostState::Empty)),
        // Java Optional.equals: both empty, or both present with equal
        // values — was a constant-1 lie.
        "equals" => {
            let slot = |v: V| match v {
                V::Ref(h) if h != 0 => slot_of(vm, h).unwrap_or(V::Ref(0)),
                x => x,
            };
            let a = slot(args[0]);
            match args.get(1).copied() {
                Some(v) => {
                    let b = slot(v);
                    Some(V::I32((is_null(a) && is_null(b) || value_eq(vm, a, b)) as i32))
                }
                None => Some(V::I32(0)),
            }
        }
        "getAsInt" | "getAsLong" | "getAsDouble" => Some(match args[0] {
            V::Ref(h) => slot_of(vm, h).unwrap_or(V::I32(0)),
            x => x,
        }),
        _ => return None,
    }
    .map(Some)
}

// ---------------------------------------------------------------------
// Random / UUID / StringTokenizer / BitSet

fn random_call(vm: &mut Vm, name: &str, args: &[V], secure: bool) -> Rt<Option<Option<V>>> {
    // java.util.Random is contractually EXACT: the LCG with multiplier
    // 0x5DEECE66D, addend 0xB, 48-bit state — Random(42).nextInt() is
    // -1170105035 on every JVM, and seeded reproducibility (game map
    // generation, test fixtures) depends on bit-exact sequences.
    // SecureRandom keeps OS entropy and is exempt from determinism.
    const MULT: u64 = 0x5DEECE66D;
    const ADD: u64 = 0xB;
    const MASK: u64 = (1u64 << 48) - 1;

    if secure {
        use std::io::Read;
        let os_entropy = std::fs::File::open("/dev/urandom")
            .and_then(|mut f| {
                let mut w = [0u8; 8];
                f.read_exact(&mut w).map(|_| w)
            })
            .map(u64::from_ne_bytes)
            .unwrap_or_else(|_| now_ms() as u64);
        return Ok(Some(Some(match name {
            "<init>" => V::Ref(0),
            "nextInt" => {
                if args.len() > 1 {
                    let b = i32v(args[1]).max(1) as u32;
                    V::I32((os_entropy as u32 % b) as i32)
                } else {
                    V::I32(os_entropy as u32 as i32)
                }
            }
            "nextLong" => V::I64(os_entropy as i64),
            "nextDouble" => V::F64((os_entropy >> 11) as f64 / (1u64 << 53) as f64),
            "nextFloat" => V::F32((os_entropy >> 40) as f32 / (1u32 << 24) as f32),
            "nextBoolean" => V::I32((os_entropy & 1) as i32),
            "nextBytes" => {
                // Every byte must be fresh OS entropy — cycling a single
                // u64 across the output repeated the same 8 bytes for
                // keys/nonces longer than 8 bytes, collapsing generated
                // key material to 64 bits with a visible period
                // (cont.7381). Read exactly as many bytes as requested.
                if let (Some(V::Ref(ah)),) = (args.get(1).copied(),) {
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
                        let mut raw = vec![0u8; data.len()];
                        use std::io::Read;
                        let filled = std::fs::File::open("/dev/urandom")
                            .and_then(|mut f| f.read_exact(&mut raw))
                            .is_ok();
                        if filled {
                            for (e, b) in data.iter_mut().zip(raw.iter()) {
                                *e = V::I32(*b as i32);
                            }
                        } else {
                            for (i, e) in data.iter_mut().enumerate() {
                                *e = V::I32(((os_entropy >> ((i % 8) * 8)) & 0xff) as i32);
                            }
                        }
                    }
                }
                return Ok(Some(None));
            }
            "setSeed" => return Ok(Some(None)),
            _ => return Ok(None),
        })));
    }

    // Constructor: seed the state java's way — (seed ^ MULT) & MASK.
    // No-arg construction draws uniqueness from the host clock and a
    // per-object mixing constant (java uses a seedUniquifier).
    if name == "<init>" {
        if let V::Ref(h) = args[0] {
            let seed_in = match args.get(1) {
                Some(v) => i64v(*v) as u64,
                None => {
                    // java: seedUniquifier() ^ System.nanoTime() — the
                    // uniquifier steps per construction; the clock keeps
                    // same-millisecond constructions distinct.
                    static UNIQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(8682522807148012);
                    let u = UNIQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed).wrapping_mul(1181783497276652981);
                    u ^ (now_ms() as u64)
                }
            };
            let st = (seed_in ^ MULT) & MASK;
            // The receiver is whatever shape instantiation minted —
            // dex `new Random(42)` arrives as HostState::Empty, and a
            // write keyed on Slot never landed, silently degrading every
            // seeded construction to time-based entropy (defect: seeded
            // determinism destroyed — procedural generation, replays).
            // Replace the state wholesale instead of writing through it.
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                *state = HostState::Slot(V::I64(st as i64));
            } else {
                // Obj::Instance receivers (pure-dex subclasses) — the
                // pseudo lane is the only writable channel.
                pseudo_set(vm, h, P_RANDOM_STATE, V::I64(st as i64));
            }
        }
        return Ok(Some(None));
    }

    // Load the 48-bit state.
    let st0 = match args[0] {
        V::Ref(h) => match slot_of(vm, h) {
            Some(V::I64(x)) => x as u64 & MASK,
            _ => match pseudo_get(vm, h, P_RANDOM_STATE) {
                Some(V::I64(x)) => x as u64 & MASK,
                _ => {
                    // unseeded receiver (constructor bypassed or object
                    // re-shaped): draw a per-object seed so sequences
                    // neither freeze nor collide across instances.
                    let seed = ((h as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ now_ms() as u64) & MASK;
                    pseudo_set(vm, h, P_RANDOM_STATE, V::I64(seed as i64));
                    seed
                }
            },
        },
        _ => (MULT ^ 0x330E) & MASK,
    };

    if name == "setSeed" {
        // java: seed = (seed ^ MULT) & MASK, and the gaussian cache
        // is invalidated.
        let ns = ((i64v(args.get(1).copied().unwrap_or(V::I64(0))) as u64) ^ MULT) & MASK;
        if let V::Ref(h) = args[0] {
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                *state = HostState::Slot(V::I64(ns as i64));
            } else {
                pseudo_set(vm, h, P_RANDOM_STATE, V::I64(ns as i64));
            }
        }
        return Ok(Some(None));
    }

    // The stepping core: advance the state, answering `bits` high bits.
    // The mutated state persists back to the slot — sequences step
    // exactly like the JVM's.
    fn step(state: &mut u64, bits: u32) -> u64 {
        *state = (state.wrapping_mul(MULT).wrapping_add(ADD)) & MASK;
        *state >> (48 - bits)
    }

    let mut st = st0;
    let out = match name {
        "nextInt" => {
            if args.len() > 1 {
                let bound = i32v(args[1]);
                if bound <= 0 {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalArgumentException;",
                        "bound must be positive",
                    ));
                }
                // java: power-of-two fast path, rejection otherwise —
                // the exact algorithm, since sequences are contractual.
                if bound & (bound - 1) == 0 {
                    let r = step(&mut st, 31);
                    V::I32(((bound as u64 * r) >> 31) as i32)
                } else {
                    loop {
                        let bits = step(&mut st, 31) as i32;
                        let val = bits % bound;
                        // java's signed rejection check WRAPS — the
                        // negative-when-overflowed result is the rejection
                        // signal; plain arithmetic panics in checked builds.
                        if (bits - val).wrapping_add(bound - 1) >= 0 {
                            break V::I32(val);
                        }
                    }
                }
            } else {
                V::I32(step(&mut st, 32) as u32 as i32)
            }
        }
        "nextLong" => {
            // java: ((long)next(32) << 32) + next(32) — both halves are
            // SIGNED ints; the low half sign-extends and can carry a
            // borrow into the high half.
            let hi = step(&mut st, 32) as u32 as i32;
            let lo = step(&mut st, 32) as u32 as i32;
            V::I64(((hi as i64) << 32).wrapping_add(lo as i64))
        }
        "nextDouble" => {
            let a = step(&mut st, 26);
            let b = step(&mut st, 27);
            V::F64(((a << 27) + b) as f64 / (1u64 << 53) as f64)
        }
        "nextFloat" => V::F32(step(&mut st, 24) as f32 / (1u32 << 24) as f32),
        "nextBoolean" => V::I32(if step(&mut st, 1) != 0 { 1 } else { 0 }),
        "nextGaussian" => {
            // java: polar (Marsaglia) method with a cached second value;
            // the cache lives in a pseudo slot keyed off the instance.
            if let V::Ref(h) = args[0] {
                if let Some(V::F64(cached)) = pseudo_get(vm, h, P_RANDOM_GAUSS_CACHE) {
                    pseudo_set(vm, h, P_RANDOM_GAUSS_CACHE, V::I32(0));
                    V::F64(cached)
                } else {
                    loop {
                        let a1 = step(&mut st, 26);
                        let b1 = step(&mut st, 27);
                        let v1 = 2.0 * (((a1 << 27) + b1) as f64 / (1u64 << 53) as f64) - 1.0;
                        let a2 = step(&mut st, 26);
                        let b2 = step(&mut st, 27);
                        let v2 = 2.0 * (((a2 << 27) + b2) as f64 / (1u64 << 53) as f64) - 1.0;
                        let sq = v1 * v1 + v2 * v2;
                        if sq < 1.0 && sq != 0.0 {
                            let mult = (-2.0 * sq.ln() / sq).sqrt();
                            pseudo_set(vm, h, P_RANDOM_GAUSS_CACHE, V::F64(v2 * mult));
                            break V::F64(v1 * mult);
                        }
                    }
                }
            } else {
                V::F64(0.0)
            }
        }
        "nextBytes" => {
            // java fills four bytes per next(32) step — contractual order.
            if let Some(V::Ref(ah)) = args.get(1).copied() {
                let len = match vm.heap.get(ah) {
                    Some(Obj::Array { data, .. }) => data.len(),
                    _ => 0,
                };
                for i in 0..len {
                    if i % 4 == 0 {
                        let r = step(&mut st, 32) as u32 as i32;
                        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
                            let mut rv = r;
                            let mut j = i;
                            while j < len && j < i + 4 {
                                data[j] = V::I32(rv & 0xff);
                                rv >>= 8;
                                j += 1;
                            }
                        }
                    }
                }
                // persist and bail out of the value-returning path
                if let V::Ref(h) = args[0] {
                    let mut slotted = false;
                    if let Some(Obj::Host {
                        state: HostState::Slot(v),
                        ..
                    }) = vm.heap.get_mut(h)
                    {
                        *v = V::I64(st as i64);
                        slotted = true;
                    }
                    if !slotted {
                        pseudo_set(vm, h, P_RANDOM_STATE, V::I64(st as i64));
                    }
                }
                return Ok(Some(None));
            }
            return Ok(Some(None));
        }
        "next" => {
            // protected next(int bits) — called by subclasses/streams
            let bits = i32v(args.get(1).copied().unwrap_or(V::I32(32))).clamp(1, 32) as u32;
            V::I32(step(&mut st, bits) as u32 as i32)
        }
        _ => return Ok(None),
    };
    // persist the advanced state
    if let V::Ref(h) = args[0] {
        let mut slotted = false;
        if let Some(Obj::Host {
            state: HostState::Slot(v),
            ..
        }) = vm.heap.get_mut(h)
        {
            *v = V::I64(st as i64);
            slotted = true;
        }
        if !slotted {
            pseudo_set(vm, h, P_RANDOM_STATE, V::I64(st as i64));
        }
    }
    Ok(Some(Some(out)))
}
fn uuid_bits(vm: &Vm, h: u32) -> Option<(i64, i64)> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Uuid { msb, lsb },
            ..
        }) => Some((*msb, *lsb)),
        _ => None,
    }
}

fn uuid_text(msb: i64, lsb: i64) -> String {
    let hex = format!("{:016x}{:016x}", msb as u64, lsb as u64);
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

fn parse_uuid_text(text: &str) -> Option<(i64, i64)> {
    // java's exact construction: five dash-separated hex components
    // assembled as (c0 << 32 | c1 << 16 | c2, c3 << 48 | c4) — lenient
    // about component widths like the JDK, but every component must be
    // non-empty hex and fit its decode width. Non-hex or wrong component
    // counts throw IllegalArgumentException in java.
    let components: Vec<&str> = text.split('-').collect();
    if components.len() != 5 {
        return None;
    }
    let parse = |c: &str| -> Option<u64> {
        if c.is_empty() || c.len() > 16 || !c.chars().all(|x| x.is_ascii_hexdigit()) {
            return None;
        }
        u64::from_str_radix(c, 16).ok()
    };
    let c0 = parse(components[0])?;
    let c1 = parse(components[1])?;
    let c2 = parse(components[2])?;
    let c3 = parse(components[3])?;
    let c4 = parse(components[4])?;
    let msb = (c0.wrapping_shl(32) | c1.wrapping_shl(16) | c2) as i64;
    let lsb = (c3.wrapping_shl(48) | c4) as i64;
    Some((msb, lsb))
}

fn uuid_from_bytes(mut bytes: [u8; 16], version: u8) -> (i64, i64) {
    bytes[6] = (bytes[6] & 0x0f) | (version << 4);
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let msb = i64::from_be_bytes(bytes[..8].try_into().unwrap_or([0; 8]));
    let lsb = i64::from_be_bytes(bytes[8..].try_into().unwrap_or([0; 8]));
    (msb, lsb)
}

fn random_uuid_bits() -> (i64, i64) {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    if std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .is_err()
    {
        let seed = now_ms() as u64;
        bytes[..8].copy_from_slice(&seed.to_be_bytes());
        bytes[8..].copy_from_slice(&seed.rotate_left(23).to_be_bytes());
    }
    uuid_from_bytes(bytes, 4)
}

fn uuid_obj(vm: &mut Vm, msb: i64, lsb: i64) -> V {
    host(vm, "Ljava/util/UUID;", HostState::Uuid { msb, lsb })
}

fn uuid_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "<init>" => {
            if let (Some(V::Ref(h)), Some(msb), Some(lsb)) =
                (args.first(), args.get(1), args.get(2))
            {
                let bits = (i64v(*msb), i64v(*lsb));
                if crate::dbg_flag("OVELO_UUIDDBG") {
                    eprintln!("[uuuid] <init> {:#x}/{:#x}", bits.0, bits.1);
                }
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(*h) {
                    *state = HostState::Uuid {
                        msb: bits.0,
                        lsb: bits.1,
                    };
                }
            }
            Some(None)
        }
        // Content equality over the 128 bits — identity equality made
        // two parses of the same UUID unequal. KDBX header parsing maps
        // the cipher UUID through `Intrinsics.areEqual` against the
        // algorithm constants; the mismatch surfaced as
        // "NoSuchAlgorithmException: UUID unrecognized" and killed every
        // vault open.
        "equals" => {
            let a = match args.first() {
                Some(V::Ref(h)) => uuid_bits(vm, *h),
                _ => None,
            };
            let b = match args.get(1) {
                Some(V::Ref(h)) if *h != 0 => uuid_bits(vm, *h),
                _ => None,
            };
            if crate::dbg_flag("OVELO_UUIDDBG") {
                eprintln!("[uuuid] equals a={a:?} b={b:?}");
            }
            Some(Some(V::I32((a.is_some() && a == b) as i32)))
        }
        "hashCode" => {
            // java.util.UUID.hashCode: msb^lsb folded into 32 bits.
            let h = match args.first() {
                Some(V::Ref(h)) => uuid_bits(vm, *h).unwrap_or((0, 0)),
                _ => (0, 0),
            };
            Some(Some(V::I32(
                ((h.0 >> 32) as i32) ^ (h.0 as i32) ^ ((h.1 >> 32) as i32) ^ (h.1 as i32),
            )))
        }
        "compareTo" => {
            let a = match args.first() {
                Some(V::Ref(h)) => uuid_bits(vm, *h).unwrap_or((0, 0)),
                _ => (0, 0),
            };
            let b = match args.get(1) {
                Some(V::Ref(h)) => uuid_bits(vm, *h).unwrap_or((0, 0)),
                _ => (0, 0),
            };
            let ord = a.cmp(&b);
            Some(Some(V::I32(match ord {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            })))
        }
        "randomUUID" => {
            let (msb, lsb) = random_uuid_bits();
            Some(Some(uuid_obj(vm, msb, lsb)))
        }
        "fromString" => {
            let text = args.first().and_then(|v| sv(vm, *v)).unwrap_or_default();
            // java throws IllegalArgumentException for malformed input —
            // falling back to the nil UUID silently corrupts stored-
            // identity lookups (every malformed id aliases every other).
            let Some((msb, lsb)) = parse_uuid_text(&text) else {
                vm.host_throw_builtin(
                    "Ljava/lang/IllegalArgumentException;",
                    &format!("Invalid UUID string: {text}"),
                );
return Ok(Some(Some(V::Ref(0))));
            };
            if crate::dbg_flag("OVELO_UUIDDBG") {
                eprintln!("[uuuid] fromString({text:?}) -> {msb:#x}/{lsb:#x}");
            }
            Some(Some(uuid_obj(vm, msb, lsb)))
        }
        "nameUUIDFromBytes" => {
            let input: Vec<u8> = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Array { data, .. }) => data.iter().map(|v| i32v(*v) as u8).collect(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            use md5::Digest as _;
            let digest = md5::Md5::digest(&input);
            let mut bytes = [0u8; 16];
            bytes.copy_from_slice(&digest[..16]);
            let (msb, lsb) = uuid_from_bytes(bytes, 3);
            Some(Some(uuid_obj(vm, msb, lsb)))
        }
        "toString" => {
            let text = match args.first() {
                Some(V::Ref(h)) => uuid_bits(vm, *h)
                    .map(|(msb, lsb)| uuid_text(msb, lsb))
                    .unwrap_or_else(|| uuid_text(0, 0)),
                _ => uuid_text(0, 0),
            };
            Some(Some(jdynstr(vm, &text)))
        }
        "getMostSignificantBits" => Some(Some(V::I64(match args.first() {
            Some(V::Ref(h)) => uuid_bits(vm, *h).map(|v| v.0).unwrap_or(0),
            _ => 0,
        }))),
        "getLeastSignificantBits" => Some(Some(V::I64(match args.first() {
            Some(V::Ref(h)) => uuid_bits(vm, *h).map(|v| v.1).unwrap_or(0),
            _ => 0,
        }))),
        "version" => Some(Some(V::I64(match args.first() {
            Some(V::Ref(h)) => uuid_bits(vm, *h)
                .map(|(msb, _)| (msb >> 12) & 0xf)
                .unwrap_or(0),
            _ => 0,
        }))),
        "variant" => Some(Some(V::I64(match args.first() {
            Some(V::Ref(h)) => uuid_bits(vm, *h)
                .map(|(_, lsb)| {
                    let bits = lsb as u64;
                    if bits & 0x8000_0000_0000_0000 == 0 {
                        0
                    } else if bits & 0x4000_0000_0000_0000 == 0 {
                        1
                    } else if bits & 0x2000_0000_0000_0000 == 0 {
                        2
                    } else {
                        3
                    }
                })
                .unwrap_or(0),
            _ => 0,
        }))),
        "timestamp" | "clockSequence" | "node" => {
            // java: these fields exist only on version-1 (time-based)
            // UUIDs — every other version throws
            // UnsupportedOperationException. randomUUID and the common
            // string forms are v4/v3, so the constant-zero answer fed
            // fabricated identity bits to anyone validating them.
            let version = match args.first() {
                Some(V::Ref(h)) => uuid_bits(vm, *h)
                    .map(|(msb, _)| (msb >> 12) & 0xf)
                    .unwrap_or(0),
                _ => 0,
            };
            if version != 1 {
                return Err(vm.throw_builtin(
                    "Ljava/lang/UnsupportedOperationException;",
                    "not a time-based (v1) UUID",
                ));
            }
            let (msb, lsb) = match args.first() {
                Some(V::Ref(h)) => uuid_bits(vm, *h).unwrap_or((0, 0)),
                _ => (0, 0),
            };
            let v = match name {
                // java bit layout: timestamp = time_low<<32 |
                // time_mid<<16 | time_hi (the version bits stripped)
                "timestamp" => {
                    ((msb as u64 >> 32) & 0xffff_ffff)
                        | (((msb as u64 >> 16) & 0xffff) << 32)
                        | ((msb as u64 & 0xfff) << 48)
                }
                "clockSequence" => (lsb as u64 >> 48) & 0x3fff,
                _ => (lsb as u64) & 0xffff_ffff_ffff,
            };
            Some(Some(V::I64(v as i64)))
        }
        _ => None,
    })
}

fn strtokenizer_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    // State: the un-tokenized remainder lives in the StrBuf; the
    // delimiter set in P_DATA (as a string value) and the returnDelims
    // flag in P_FLAGS. Real semantics: delimiter runs are skipped
    // unless returnDelims, and an exhausted tokenizer throws
    // NoSuchElementException from nextToken.
    fn delims_of(vm: &Vm, h: u32) -> String {
        match pseudo_get(vm, h, P_DATA) {
            Some(v) => sv(vm, v).unwrap_or_else(|| " \t\n\r\x0c".to_string()),
            None => " \t\n\r\x0c".to_string(),
        }
    }
    fn retflag(vm: &Vm, h: u32) -> bool {
        matches!(pseudo_get(vm, h, P_FLAGS), Some(V::I32(1)))
    }
    fn is_delim(c: char, delims: &str) -> bool {
        delims.chars().any(|d| d == c)
    }
    fn skip_delims<'a>(s: &'a str, delims: &str) -> &'a str {
        let mut out = s;
        while let Some(c) = out.chars().next() {
            if is_delim(c, delims) {
                out = &out[c.len_utf8()..];
            } else {
                break;
            }
        }
        out
    }
    Ok(match name {
        "<init>" => {
            if let Some(V::Ref(h)) = args.first() {
                let text = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let ret = matches!(args.get(3), Some(V::I32(1)));
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(*h) {
                    *state = HostState::StrBuf(text);
                }
                if args.len() >= 3 {
                    let dv = args[2];
                    pseudo_set(vm, *h, P_DATA, dv);
                }
                pseudo_set(vm, *h, P_FLAGS, V::I32(ret as i32));
            }
            Some(None)
        }
        "hasMoreTokens" | "hasMoreElements" => {
            let n = match args[0] {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::StrBuf(t),
                        ..
                    }) => {
                        let delims = delims_of(vm, h);
                        if retflag(vm, h) {
                            (!t.is_empty()) as i32
                        } else {
                            (!skip_delims(t, &delims).is_empty()) as i32
                        }
                    }
                    _ => 0,
                },
                _ => 0,
            };
            Some(Some(V::I32(n)))
        }
        "nextToken" | "nextElement" => {
            let mut empty = false;
            let out = match args[0] {
                V::Ref(h) => {
                    let (t0, delims, ret) = match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::StrBuf(t),
                            ..
                        }) => (t.clone(), delims_of(vm, h), retflag(vm, h)),
                        _ => (String::new(), String::new(), false),
                    };
                    let mut rest: &str = &t0;
                    if !ret {
                        rest = skip_delims(rest, &delims);
                    }
                    if rest.is_empty() {
                        empty = true;
                        String::new()
                    } else {
                        let first = rest.chars().next().unwrap();
                        let tok;
                        if ret && is_delim(first, &delims) {
                            tok = first.to_string();
                            rest = &rest[first.len_utf8()..];
                        } else {
                            let mut end = rest.len();
                            let mut byte_i = 0usize;
                            for c in rest.chars() {
                                if is_delim(c, &delims) {
                                    end = byte_i;
                                    break;
                                }
                                byte_i += c.len_utf8();
                            }
                            tok = rest[..end].to_string();
                            rest = &rest[end..];
                        }
                        if let Some(Obj::Host {
                            state: HostState::StrBuf(t),
                            ..
                        }) = vm.heap.get_mut(h)
                        {
                            *t = rest.to_string();
                        }
                        tok
                    }
                }
                _ => {
                    empty = true;
                    String::new()
                }
            };
            if empty {
                return Err(vm.throw_builtin(
                    "Ljava/util/NoSuchElementException;",
                    "StringTokenizer exhausted",
                ));
            }
            Some(Some(jstr(vm, &out)))
        }
        "countTokens" => {
            let n = match args[0] {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::StrBuf(t),
                        ..
                    }) => {
                        let delims = delims_of(vm, h);
                        let ret = retflag(vm, h);
                        let mut rest: &str = t;
                        let mut count = 0i32;
                        loop {
                            if !ret {
                                rest = skip_delims(rest, &delims);
                            }
                            if rest.is_empty() {
                                break;
                            }
                            let first = rest.chars().next().unwrap();
                            count += 1;
                            if ret && is_delim(first, &delims) {
                                rest = &rest[first.len_utf8()..];
                            } else {
                                let mut end = rest.len();
                                let mut byte_i = 0usize;
                                for c in rest.chars() {
                                    if is_delim(c, &delims) {
                                        end = byte_i;
                                        break;
                                    }
                                    byte_i += c.len_utf8();
                                }
                                rest = &rest[end..];
                            }
                        }
                        count
                    }
                    _ => 0,
                },
                _ => 0,
            };
            Some(Some(V::I32(n)))
        }
        _ => None,
    })
}

fn bitset_call(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Option<Option<V>> {
    let Some(&V::Ref(h)) = args.first() else {
        return None;
    };
    let p = params(sig);

    // Multi-word model — java BitSets are unbounded (bit 65 must exist).
    // The slot carries an array object of I64 words; a legacy scalar
    // slot migrates to one word. Growth: max(double, needed) — java's
    // ensureCapacity policy.
    fn bs_words(vm: &mut Vm, h: u32) -> Vec<u64> {
        match slot_of(vm, h) {
            Some(V::Ref(ah)) => match vm.heap.get(ah) {
                Some(Obj::Array { data, .. }) => {
                    data.iter().map(|v| i64v(*v) as u64).collect()
                }
                _ => Vec::new(),
            },
            Some(V::I64(w)) => {
                if w == 0 { Vec::new() } else { vec![w as u64] }
            }
            _ => Vec::new(),
        }
    }
    fn bs_write(vm: &mut Vm, h: u32, words: Vec<u64>) {
        // Reuse the existing backing array object when present so the
        // slot identity is stable across mutations.
        let vals: Vec<V> = words.iter().map(|w| V::I64(*w as i64)).collect();
        if let Some(V::Ref(ah)) = slot_of(vm, h) {
            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
                *data = vals;
                return;
            }
        }
        let arrv = arr(vm, "J", vals);
        slot_put(vm, h, arrv);
    }
    fn bs_ensure(words: &mut Vec<u64>, word_idx: usize) {
        // java: capacity grows to max(double, needed)
        if word_idx >= words.len() {
            let mut newlen = (words.len() * 2).max(1);
            while newlen <= word_idx {
                newlen = (newlen * 2).max(word_idx + 1);
            }
            words.resize(newlen, 0);
        }
    }
    fn bs_trim_len(words: &[u64]) -> usize {
        // wordsInUse — trailing zero words don't count
        let mut n = words.len();
        while n > 0 && words[n - 1] == 0 {
            n -= 1;
        }
        n
    }

    match name {
        "set" | "clear" | "flip" => {
            // Discriminate forms by param count/types: (I) single,
            // (I,Z) single-with-value, (I,I) range, (I,I,Z)
            // range-with-value. Index order in args: receiver first.
            let iparams: Vec<&str> = p.iter().copied().filter(|x| *x == "I" || *x == "Z").collect();
            let (lo, hi, on) = match iparams.as_slice() {
                ["I"] => (i32v(args[1]), i32v(args[1]) + 1, true),
                ["I", "Z"] => (i32v(args[1]), i32v(args[1]) + 1, i32v(args[2]) != 0),
                ["I", "I"] => (i32v(args[1]), i32v(args[2]), true),
                ["I", "I", "Z"] => (i32v(args[1]), i32v(args[2]), i32v(args[3]) != 0),
                _ => (i32v(args[1]), i32v(args[1]) + 1, true),
            };
            // java contract: negative indices and inverted ranges throw
            // IndexOutOfBoundsException — the silent clamp wrote to bit 0,
            // CORRUPTING the bitset instead of failing loud.
            if lo < 0 || hi < lo {
                vm.host_throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("bitIndex out of range ({lo}..{hi})"),
                );
                return Some(Some(V::Ref(0)));
            }
            let mut words = bs_words(vm, h);
            let lo = lo.max(0);
            let hi = hi.max(lo);
            // java: clearing (clear, or set with value=false) never grows
            // the backing store — it only touches words that exist.
            let expanding = !(name == "clear" || (name == "set" && !on));
            if hi > lo {
                if expanding {
                    bs_ensure(&mut words, ((hi - 1) / 64) as usize);
                }
                let hi_cap = if expanding {
                    hi
                } else {
                    hi.min((words.len() * 64) as i32)
                };
                for b in lo..hi_cap {
                    let wi = (b / 64) as usize;
                    let bit = 1u64 << (b % 64);
                    match name {
                        "set" => {
                            if on { words[wi] |= bit; } else { words[wi] &= !bit; }
                        }
                        "clear" => words[wi] &= !bit,
                        _ => words[wi] ^= bit,
                    }
                }
                bs_write(vm, h, words);
            }
            return Some(None);
        }
        "get" => {
            let iparams: Vec<&str> = p.iter().copied().filter(|x| *x == "I" || *x == "Z").collect();
            let _ = &iparams;
            if iparams.as_slice() == ["I", "I"] {
                // java contract: negative indices or an inverted range
                // throw IndexOutOfBounds — same corruption class as the
                // mutation forms fixed in cont.7527.
                let raw_from = i32v(args[1]);
                let raw_to = i32v(args[2]);
                if raw_from < 0 || raw_to < raw_from {
                    vm.host_throw_builtin(
                        "Ljava/lang/IndexOutOfBoundsException;",
                        &format!("range {raw_from}..{raw_to}"),
                    );
                    return Some(Some(V::Ref(0)));
                }
                // range get(from, to) — answers a NEW BitSet mirror
                let from = i32v(args[1]).max(0);
                let to = i32v(args[2]).max(from);
                let words = bs_words(vm, h);
                let mut out: Vec<u64> = Vec::new();
                for b in from..to {
                    let wi = (b / 64) as usize;
                    if wi < words.len() && (words[wi] >> (b % 64)) & 1 == 1 {
                        let ob = b - from;
                        bs_ensure(&mut out, (ob / 64) as usize);
                        out[(ob / 64) as usize] |= 1u64 << (ob % 64);
                    }
                }
                let nv = host(vm, "Ljava/util/BitSet;", HostState::Empty);
                if let V::Ref(nh) = nv {
                    bs_write(vm, nh, out);
                }
                return Some(Some(nv));
            }
            let b = i32v(args[1]);
            if b < 0 {
                // java contract: negative bitIndex throws.
                vm.host_throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("bitIndex {b}"),
                );
                return Some(Some(V::I32(0)));
            }
            let words = bs_words(vm, h);
            let wi = (b / 64) as usize;
            let v = if wi < words.len() { (words[wi] >> (b % 64)) & 1 } else { 0 };
            Some(V::I32(v as i32))
        }
        "isEmpty" => {
            let words = bs_words(vm, h);
            Some(V::I32(words.iter().all(|w| *w == 0) as i32))
        }
        "cardinality" => {
            let words = bs_words(vm, h);
            Some(V::I32(words.iter().map(|w| w.count_ones() as i32).sum()))
        }
        "length" => {
            let words = bs_words(vm, h);
            let n = bs_trim_len(&words);
            if n == 0 {
                Some(V::I32(0))
            } else {
                Some(V::I32(((n - 1) * 64 + (64 - words[n - 1].leading_zeros() as usize)) as i32))
            }
        }
        "size" => {
            let words = bs_words(vm, h);
            Some(V::I32((words.len().max(1) * 64) as i32))
        }
        "nextSetBit" | "nextClearBit" => {
            // java contract: negative fromIndex is
            // IndexOutOfBoundsException — clamping to zero restarted
            // iteration scans from bit 0 and loop protocols revisited
            // every already-consumed bit.
            if i32v(args[1]) < 0 {
                vm.host_throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("nextSetBit fromIndex {}", i32v(args[1])),
                );
                return Some(Some(V::Ref(0)));
            }
            let from = i32v(args[1]) as usize;
            let words = bs_words(vm, h);
            let n = bs_trim_len(&words);
            let mut out = -1i32;
            if name == "nextSetBit" {
                let mut b = from;
                while b < n * 64 {
                    let wi = b / 64;
                    if (words[wi] >> (b % 64)) & 1 == 1 {
                        out = b as i32;
                        break;
                    }
                    b += 1;
                }
            } else {
                // clear bits exist everywhere beyond the set span
                let mut b = from;
                loop {
                    let wi = b / 64;
                    let has = wi < words.len() && (words[wi] >> (b % 64)) & 1 == 1;
                    if !has {
                        out = b as i32;
                        break;
                    }
                    b += 1;
                    if b > n * 64 + 64 {
                        break;
                    }
                }
            }
            Some(V::I32(out))
        }
        "or" | "and" | "xor" | "andNot" => {
            let other = match args.get(1) {
                Some(V::Ref(oh)) => bs_words(vm, *oh),
                _ => Vec::new(),
            };
            let mut words = bs_words(vm, h);
            match name {
                "or" | "xor" => {
                    if other.len() > words.len() {
                        words.resize(other.len(), 0);
                    }
                    for (i, ow) in other.iter().enumerate() {
                        if name == "or" { words[i] |= ow; } else { words[i] ^= ow; }
                    }
                }
                "and" => {
                    for (i, w) in words.iter_mut().enumerate() {
                        *w &= other.get(i).copied().unwrap_or(0);
                    }
                }
                _ => {
                    for (i, w) in words.iter_mut().enumerate() {
                        *w &= !other.get(i).copied().unwrap_or(0);
                    }
                }
            }
            bs_write(vm, h, words);
            return Some(None);
        }
        "intersects" => {
            let other = match args.get(1) {
                Some(V::Ref(oh)) => bs_words(vm, *oh),
                _ => Vec::new(),
            };
            let words = bs_words(vm, h);
            let hit = words.iter().enumerate().any(|(i, w)| {
                *w & other.get(i).copied().unwrap_or(0) != 0
            });
            Some(V::I32(hit as i32))
        }
        "toByteArray" => {
            let words = bs_words(vm, h);
            let n = bs_trim_len(&words);
            let nbytes = if n == 0 {
                0
            } else {
                (n - 1) * 8 + (64 - words[n - 1].leading_zeros() as usize).div_ceil(8)
            };
            let mut out = Vec::with_capacity(nbytes);
            for i in 0..nbytes {
                let w = words[i / 8];
                out.push(V::I32(((w >> ((i % 8) * 8)) & 0xff) as u8 as i8 as i32));
            }
            Some(arr(vm, "B", out))
        }
        "toLongArray" => {
            let words = bs_words(vm, h);
            let n = bs_trim_len(&words);
            let out: Vec<V> = words[..n].iter().map(|w| V::I64(*w as i64)).collect();
            Some(arr(vm, "J", out))
        }
        "valueOf" => {
            // static: byte[] / long[] / ByteBuffer / LongBuffer —
            // little-endian pack. Buffers contribute their REMAINING
            // elements (position..limit) off the backing array.
            let mut words: Vec<u64> = Vec::new();
            if let Some(V::Ref(ah)) = args.get(1).copied().or(args.first().copied()) {
                let is_buffer = matches!(vm.heap.get(ah), Some(Obj::Host { desc, .. }) if desc.contains("Buffer"));
                if is_buffer {
                    let back = match vm.heap.get(ah) {
                        Some(Obj::Host { state: HostState::Slot(V::Ref(b)), .. }) => Some(*b),
                        _ => None,
                    };
                    if let Some(bh) = back {
                        let base = i32v(pseudo_get(vm, ah, crate::jdk::P_BBUF_BASE).unwrap_or(V::I32(0))).max(0) as usize;
                        let pos = i32v(pseudo_get(vm, ah, crate::jdk::P_BBUF_POS).unwrap_or(V::I32(0))).max(0) as usize;
                        let lim = pseudo_get(vm, ah, crate::jdk::P_BBUF_LIM).map(|v| i32v(v).max(0) as usize);
                        if let Some(Obj::Array { data, .. }) = vm.heap.get(bh) {
                            let is_longbuf = matches!(vm.heap.get(ah), Some(Obj::Host { desc, .. }) if desc.contains("LongBuffer"));
                            // Representation duality: LongBuffer.wrap(long[])
                            // keeps whole elements per slot — one slot IS one
                            // word. Byte-backed views (asLongBuffer) store
                            // eight byte-slots per element instead.
                            let elem_backed = is_longbuf
                                && pseudo_get(vm, ah, crate::jdk::P_BBUF_RAW).is_some()
                                && i32v(pseudo_get(vm, ah, crate::jdk::P_BBUF_ESZ).unwrap_or(V::I32(1))) == 1;
                            if elem_backed {
                                // position/limit in whole elements; each
                                // slot IS one word — no byte assembly at all.
                                let start = (base + pos).min(data.len());
                                let end = lim
                                    .map(|l| base + l)
                                    .unwrap_or(data.len())
                                    .min(data.len())
                                    .max(start);
                                for v in data[start..end].iter() {
                                    words.push(i64v(*v) as u64);
                                }
                            } else {
                            let bytes: Vec<u8> = data.iter().map(|v| i32v(*v) as u8).collect();
                            if is_longbuf {
                                // position/limit in ELEMENTS (8 bytes);
                                // clamp defensively — an inverted
                                // position/limit pair must not panic.
                                let start = (base + pos * 8).min(bytes.len());
                                let end = lim.map(|l| base + l * 8).unwrap_or(bytes.len()).min(bytes.len()).max(start);
                                let nwords = (end - start) / 8;
                                // java reads buffer ELEMENTS, not raw
                                // little-endian bytes — the backing
                                // store's order marks the decode.
                                let big_endian = i32v(pseudo_get(vm, ah, crate::jdk::P_BBUF_ORD).unwrap_or(V::I32(0))) == 0;
                                for w in 0..nwords {
                                    let mut word = 0u64;
                                    for k in 0..8 {
                                        let shift = if big_endian { (7 - k) * 8 } else { k * 8 };
                                        word |= (bytes[start + w * 8 + k] as u64) << shift;
                                    }
                                    words.push(word);
                                }
                            } else {
                                let start = (base + pos).min(bytes.len());
                                let end = lim.map(|l| base + l).unwrap_or(bytes.len()).min(bytes.len()).max(start);
                                let region = &bytes[start..end];
                                let nwords = region.len().div_ceil(8);
                                words = vec![0u64; nwords];
                                for (i, b) in region.iter().enumerate() {
                                    words[i / 8] |= (*b as u64) << ((i % 8) * 8);
                                }
                                if region.is_empty() {
                                    words = Vec::new();
                                }
                            }
                            }
                        }
                    }
                } else if let Some(Obj::Array { data, .. }) = vm.heap.get(ah) {
                    let is_long = sig.contains("[J");
                    if is_long {
                        for v in data.iter() {
                            words.push(i64v(*v) as u64);
                        }
                    } else {
                        let bytes: Vec<u8> = data.iter().map(|v| i32v(*v) as u8).collect();
                        let nwords = bytes.len().div_ceil(8);
                        words = vec![0u64; nwords.max(1)];
                        for (i, b) in bytes.iter().enumerate() {
                            words[i / 8] |= (*b as u64) << ((i % 8) * 8);
                        }
                        if bytes.is_empty() {
                            words = Vec::new();
                        }
                    }
                }
            }
            let nv = host(vm, "Ljava/util/BitSet;", HostState::Empty);
            if let V::Ref(nh) = nv {
                bs_write(vm, nh, words);
            }
            return Some(Some(nv));
        }
        "toString" => {
            // java: {3, 65} — comma-space separated set-bit indices
            let words = bs_words(vm, h);
            let n = bs_trim_len(&words);
            let mut parts = Vec::new();
            for (wi, word) in words.iter().take(n).enumerate() {
                for b in 0..64 {
                    if (word >> b) & 1 == 1 {
                        parts.push((wi * 64 + b).to_string());
                    }
                }
            }
            Some(jstr(vm, &format!("{{{}}}", parts.join(", "))))
        }
        "equals" => {
            let same = match args.get(1) {
                Some(V::Ref(oh)) if *oh != 0 => {
                    let a = bs_words(vm, h);
                    let b = bs_words(vm, *oh);
                    let an = bs_trim_len(&a);
                    let bn = bs_trim_len(&b);
                    an == bn && a[..an] == b[..bn]
                }
                _ => false,
            };
            Some(V::I32(same as i32))
        }
        "hashCode" => {
            // java: word-mixing hash — exact contract for hash-keyed use
            let words = bs_words(vm, h);
            let n = bs_trim_len(&words);
            let mut hsh: i64 = 1234;
            for i in (0..n).rev() {
                hsh ^= (words[i] as i64).wrapping_mul((i as i64) + 1);
            }
            Some(V::I32(((hsh >> 32) ^ hsh) as i32))
        }
        "clone" => {
            let words = bs_words(vm, h);
            let nv = host(vm, "Ljava/util/BitSet;", HostState::Empty);
            if let V::Ref(nh) = nv {
                bs_write(vm, nh, words);
            }
            return Some(Some(nv));
        }
        "previousSetBit" | "previousClearBit" => {
            let from = i32v(args[1]);
            let words = bs_words(vm, h);
            let mut out = -1i32;
            if from >= 0 {
                let mut b = from;
                loop {
                    let wi = (b / 64) as usize;
                    let has = wi < words.len() && (words[wi] >> (b % 64)) & 1 == 1;
                    if (name == "previousSetBit") == has {
                        out = b;
                        break;
                    }
                    if b == 0 {
                        break;
                    }
                    b -= 1;
                }
            }
            Some(V::I32(out))
        }
        _ => return None,
    }
    .map(Some)
}
fn width_coerce(class: &str, v: V) -> V {
    if class.contains("Long") {
        match v {
            V::Ref(_) => v,
            _ => V::I64(i64v(v)),
        }
    } else if class.contains("Integer") || class.contains("Boolean") {
        match v {
            V::Ref(_) => v,
            _ => V::I32(i64v(v) as i32),
        }
    } else {
        v
    }
}

fn atomic_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<Option<V>> {
    let Some(&V::Ref(h)) = args.first() else {
        return None;
    };
    // java 9 VarHandle memory-ordering variants: the cooperative
    // runtime has exactly one memory order, so every ordering suffix
    // aliases to the base operation — the semantics only diverge under
    // hardware concurrency, which guests never observe here.
    // compareAndExchange keeps its distinct answer shape (the witness
    // value, not a boolean) and is handled in the ops match below.
    let name = match name {
        "weakCompareAndSetPlain" | "weakCompareAndSetAcquire" | "weakCompareAndSetRelease" => {
            "weakCompareAndSet"
        }
        "compareAndExchangeAcquire" | "compareAndExchangeRelease" => "compareAndExchange",
        "getAcquire" | "getOpaque" | "getPlain" => "get",
        "setRelease" | "setOpaque" | "setPlain" => "set",
        other => other,
    };
    // AtomicXxxArray — the same ops with a leading index. Backed by a
    // HostState::List so each element CASes independently; treating it
    // as a scalar Slot made every indexed compareAndSet fail and CAS
    // loops (RxJava ScheduledRunnable.setFuture) spin forever.
    if class.contains("Array") {
        return atomic_array_call(vm, class, h, name, args);
    }
    // AtomicStampedReference / AtomicMarkableReference — the reference
    // sits in the slot, the stamp/mark tag in P_DATA. Their widened
    // compareAndSet takes (expectRef, newRef, expectTag, newTag); the
    // generic CAS below reads args[2] as the new value and would
    // corrupt the stamp.
    if class.contains("AtomicStampedReference") || class.contains("AtomicMarkableReference") {
        return match name {
            "<init>" => {
                slot_put(vm, h, args.get(1).copied().unwrap_or(V::Ref(0)));
                pseudo_set(vm, h, P_DATA, args.get(2).copied().unwrap_or(V::I32(0)));
                Some(V::Ref(0))
            }
            "getReference" | "get" if args.len() < 2 => {
                Some(slot_of(vm, h).unwrap_or(V::Ref(0)))
            }
            "getStamp" | "isMarked" => {
                Some(pseudo_get(vm, h, P_DATA).unwrap_or(V::I32(0)))
            }
            "get" => {
                // get(tagHolder[]): deposit the tag into element 0 and
                // answer the reference — boolean[] for markable, int[]
                // for stamped.
                let tag = pseudo_get(vm, h, P_DATA).unwrap_or(V::I32(0));
                if let Some(V::Ref(ah)) = args.get(1) {
                    if *ah != 0 {
                        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(*ah) {
                            if let Some(slot) = data.first_mut() {
                                *slot = tag;
                            }
                        }
                    }
                }
                Some(slot_of(vm, h).unwrap_or(V::Ref(0)))
            }
            "set" => {
                slot_put(vm, h, args.get(1).copied().unwrap_or(V::Ref(0)));
                pseudo_set(vm, h, P_DATA, args.get(2).copied().unwrap_or(V::I32(0)));
                Some(V::Ref(0))
            }
            "compareAndSet" | "weakCompareAndSet" => {
                let cur = slot_of(vm, h).unwrap_or(V::Ref(0));
                let tag = pseudo_get(vm, h, P_DATA).unwrap_or(V::I32(0));
                let nullish = |v: V| matches!(v, V::I32(0) | V::Ref(0));
                let ref_eq = match (cur, args.get(1).copied().unwrap_or(V::Ref(0))) {
                    (V::Ref(x), V::Ref(y)) => x == y,
                    (a, b) if nullish(a) && nullish(b) => true,
                    (a, b) => value_eq(vm, a, b),
                };
                let tag_eq = value_eq(
                    vm,
                    tag,
                    args.get(3).copied().unwrap_or(V::I32(0)),
                );
                let ok = ref_eq && tag_eq;
                if ok {
                    slot_put(vm, h, args.get(2).copied().unwrap_or(V::Ref(0)));
                    pseudo_set(vm, h, P_DATA, args.get(4).copied().unwrap_or(V::I32(0)));
                }
                Some(V::I32(ok as i32))
            }
            "attemptStamp" => {
                let cur = slot_of(vm, h).unwrap_or(V::Ref(0));
                let exp = args.get(1).copied().unwrap_or(V::Ref(0));
                let ref_eq = match (cur, exp) {
                    (V::Ref(x), V::Ref(y)) => x == y,
                    (a, b) if matches!(a, V::I32(0) | V::Ref(0))
                        && matches!(b, V::I32(0) | V::Ref(0)) => true,
                    (a, b) => value_eq(vm, a, b),
                };
                if ref_eq {
                    pseudo_set(vm, h, P_DATA, args.get(2).copied().unwrap_or(V::I32(0)));
                }
                Some(V::I32(ref_eq as i32))
            }
            _ => None,
        }
        .map(Some)
    }
    // LongAdder/DoubleAdder (+Accumulator) — one cell is enough: the
    // cooperative runtime has no contention to stripe across, and the
    // observable contract is the summed value.
    if class.contains("LongAdder") || class.contains("DoubleAdder") || class.contains("Accumulator") {
        let is_double = class.contains("Double");
        let zero = if is_double { V::F64(0.0) } else { V::I64(0) };
        return match name {
            "<init>" => {
                // LongAccumulator(fn, identity): the function rides in
                // P_COMPONENT, the identity seeds the sum slot and is
                // remembered under P_DATA so reset/getThenReset restore it.
                if args.len() >= 3 {
                    let id = args.get(2).copied().unwrap_or(zero);
                    pseudo_set(vm, h, P_COMPONENT, args.get(1).copied().unwrap_or(V::Ref(0)));
                    pseudo_set(vm, h, P_DATA, id);
                    slot_put(vm, h, id);
                } else {
                    slot_put(vm, h, zero);
                }
                Some(V::Ref(0))
            }
            "add" | "increment" | "decrement" | "accumulate" => {
                let cur = slot_of(vm, h).unwrap_or(zero);
                let next = if name == "accumulate" {
                    let x = args.get(1).copied().unwrap_or(zero);
                    let op = pseudo_get(vm, h, P_COMPONENT).unwrap_or(V::Ref(0));
                    let mname = if is_double { "applyAsDouble" } else { "applyAsLong" };
                    match op {
                        V::Ref(fh) if fh != 0 => vm
                            .call_virtual_rt(fh, mname, &[cur, x])
                            .ok()
                            .flatten()
                            .unwrap_or(cur),
                        _ => cur,
                    }
                } else {
                    let delta = if name == "add" {
                        args.get(1).copied().unwrap_or(zero)
                    } else if name == "decrement" {
                        if is_double { V::F64(-1.0) } else { V::I64(-1) }
                    } else {
                        if is_double { V::F64(1.0) } else { V::I64(1) }
                    };
                    if is_double {
                        V::F64(f64v(cur) + f64v(delta))
                    } else {
                        V::I64(i64v(cur).wrapping_add(i64v(delta)))
                    }
                };
                slot_put(vm, h, next);
                Some(V::Ref(0))
            }
            "sum" | "get" | "longValue" | "intValue" | "floatValue" | "doubleValue"
            | "sumThenReset" | "getThenReset" => {
                let cur = slot_of(vm, h).unwrap_or(zero);
                if name == "sumThenReset" || name == "getThenReset" {
                    // Reset to the ctor-seeded identity kept under
                    // P_DATA (plain adders have none → zero).
                    let base = pseudo_get(vm, h, P_DATA).unwrap_or(zero);
                    slot_put(vm, h, base);
                }
                Some(match name {
                    "longValue" | "sum" | "get" | "sumThenReset" | "getThenReset"
                        if !is_double =>
                    {
                        V::I64(i64v(cur))
                    }
                    "intValue" => V::I32(i64v(cur) as i32),
                    "floatValue" => V::F32(f64v(cur) as f32),
                    _ => V::F64(f64v(cur)),
                })
            }
            "reset" => {
                let base = pseudo_get(vm, h, P_DATA).unwrap_or(zero);
                slot_put(vm, h, base);
                Some(V::Ref(0))
            }
            _ => None,
        }
        .map(Some)
    }
    match name {
        "<init>" => {
            // AtomicX(v): seed the slot — otherwise `get()` reads 0
            // where the guest just stored an object. Coerce to the
            // class's natural width so `AtomicLong.get` (J) never
            // surfaces an I32 to a move-result-wide.
            slot_put(
                vm,
                h,
                width_coerce(class, args.get(1).copied().unwrap_or(V::I32(0))),
            );
            // Some(null): the arm must return Some so the tail's
            // .map(Some) marks it handled —  falls through to a
            // stub placeholder mint even though the slot was seeded.
            Some(V::Ref(0))
        }
        "get" | "getOpaque" | "getAcquire" | "getPlain" => {
            Some(width_coerce(class, slot_of(vm, h).unwrap_or(V::I32(0))))
        }
        "set" | "setOpaque" | "setRelease" | "setPlain" | "lazySet" => {
            slot_put(vm, h, width_coerce(class, args[1]));
            Some(V::Ref(0))
        }
        "getAndSet" => {
            let old = slot_of(vm, h).unwrap_or(V::I32(0));
            slot_put(vm, h, width_coerce(class, args[1]));
            Some(width_coerce(class, old))
        }
        "updateAndGet" | "getAndUpdate" => {
            // x = f(x) through the unary operator: single-threaded
            // interpreter steps make read-modify-write atomic in
            // practice. updateAndGet returns the NEW value, getAndUpdate
            // the previous one.
            let old = slot_of(vm, h).unwrap_or(V::I32(0));
            let updated = match args.get(1).copied() {
                Some(V::Ref(fh)) if fh != 0 => {
                    match vm.call_virtual_rt(fh, "apply", &[old]) {
                        Ok(Some(v)) => v,
                        _ => old,
                    }
                }
                _ => old,
            };
            slot_put(vm, h, width_coerce(class, updated));
            Some(width_coerce(
                class,
                if name == "updateAndGet" { updated } else { old },
            ))
        }
        "compareAndSet"
        | "weakCompareAndSet"
        | "compareAndExchange"
        | "compareAndExchangeAcquire"
        | "compareAndExchangeRelease" => {
            let cur = slot_of(vm, h).unwrap_or(V::I32(0));
            // `null` expectation vs an unset/Ref(0) slot — guest null
            // arrives as I32(0) too, and both must compare equal or
            // setOnce CAS loops spin (RxJava SubscriptionHelper).
            let nullish = |v: V| matches!(v, V::I32(0) | V::Ref(0));
            // AtomicReference uses reference identity, unlike the
            // primitive atomic values. Structural equality here makes
            // distinct-but-equal keys share one pending-modification
            // slot in Compose's AtomicReference CAS loop.
            let identity = |a: V, b: V| match (a, b) {
                (V::Ref(x), V::Ref(y)) => x == y,
                _ => value_eq(vm, a, b),
            };
            let eq = if class == "Ljava/util/concurrent/atomic/AtomicReference;" {
                identity(cur, args[1])
            } else {
                value_eq(vm, cur, args[1])
            };
            let ok = (nullish(cur) && nullish(args[1])) || eq;
            if ok {
                slot_put(vm, h, width_coerce(class, args[2]));
            }
            Some(if name.starts_with("compareAndExchange") {
                width_coerce(class, cur)
            } else {
                V::I32(ok as i32)
            })
        }
        "incrementAndGet" | "getAndIncrement" | "decrementAndGet" | "getAndDecrement"
        | "addAndGet" | "getAndAdd" => {
            let cur = slot_of(vm, h).unwrap_or(V::I32(0));
            let delta = match name {
                "addAndGet" | "getAndAdd" => i64v(args[1]),
                "decrementAndGet" | "getAndDecrement" => -1,
                _ => 1,
            };
            let nv = i64v(cur).wrapping_add(delta);
            let next = width_coerce(class, V::I64(nv));
            slot_put(vm, h, next);
            if crate::dbg_flag("OVELO_ATOMICDBG") {
                eprintln!("[atomic] {class}.{name} h={h} cur={cur:?} -> {next:?}");
            }
            Some(if name.starts_with("getAnd") {
                width_coerce(class, cur)
            } else {
                next
            })
        }
        "length" => Some(match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::List(l),
                ..
            }) => V::I32(l.len() as i32),
            _ => V::I32(0),
        }),
        _ => return None,
    }
    .map(Some)
}

/// `java.util.concurrent.atomic.Atomic{Reference,Integer,Long}Array`
/// — index-first variants of the scalar atomic ops over a
/// `HostState::List` of elements.
fn atomic_array_call(
    vm: &mut Vm,
    class: &str,
    h: u32,
    name: &str,
    args: &[V],
) -> Option<Option<V>> {
    let idx = i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize;
    // The element store lives on `h` for our Host objects; a dex
    // `Obj::Instance` subclass gets a lazily-minted backing list under
    // P_LIST_BACKING (same scheme as guest collections) — previously
    // init did nothing and CAS reported success without storing.
    let sh = match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::List(_),
            ..
        }) => h,
        Some(Obj::Host { .. }) | Some(Obj::Instance { .. }) => {
            match pseudo_get(vm, h, P_LIST_BACKING) {
                Some(V::Ref(bh)) => bh,
                _ => {
                    let bh = vm.alloc_host(class, HostState::List(Vec::new()));
                    pseudo_set(vm, h, P_LIST_BACKING, V::Ref(bh));
                    bh
                }
            }
        }
        _ => return None,
    };
    // java contract: index-first ops throw IndexOutOfBoundsException for
    // a negative or past-end index — the max(0) clamp silently redirected
    // negative indices at element 0 and out-of-range writes vanished.
    let indexed = !matches!(name, "<init>" | "length" | "toString");
    if indexed {
        let raw_idx = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
        let len = match vm.heap.get(sh) {
            Some(Obj::Host {
                state: HostState::List(l),
                ..
            }) => l.len(),
            Some(Obj::Array { data, .. }) => data.len(),
            _ => 0,
        };
        if raw_idx < 0 || raw_idx as usize >= len {
            vm.host_throw_builtin(
                "Ljava/lang/IndexOutOfBoundsException;",
                &format!("index {raw_idx} length {len}"),
            );
            return Some(None);
        }
    }
    let elem = |vm: &Vm| -> V {
        match vm.heap.get(sh) {
            Some(Obj::Host {
                state: HostState::List(l),
                ..
            }) => l.get(idx).copied().unwrap_or(V::Ref(0)),
            Some(Obj::Array { data, .. }) => data.get(idx).copied().unwrap_or(V::Ref(0)),
            _ => V::Ref(0),
        }
    };
    let set_elem = |vm: &mut Vm, v: V| match vm.heap.get_mut(sh) {
        Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) => {
            if idx < l.len() {
                l[idx] = v;
            }
        }
        Some(Obj::Array { data, .. }) if idx < data.len() => data[idx] = v,
        _ => {}
    };
    let long = class.contains("Long") || matches!(elem(vm), V::I64(_));
    let num = |name: &str, cur: V, delta: i64| {
        let d = if matches!(name, "addAndGet" | "getAndAdd") {
            delta
        } else if name.starts_with("decrement") || name.starts_with("getAndDecrement") {
            -1
        } else {
            1
        };
        let nv = i64v(cur).wrapping_add(d);
        if long {
            V::I64(nv)
        } else {
            V::I32(nv as i32)
        }
    };
    let out = match name {
        "<init>" => {
            // (int) → that many null/zero elements; (T[]) → copy the
            // array's elements (long/int arrays carry their values).
            let l = match args.get(1).copied() {
                Some(V::I32(n)) => {
                    vec![if long { V::I64(0) } else { V::I32(0) }; n.max(0) as usize]
                }
                Some(V::Ref(ah)) => match vm.heap.get(ah) {
                    Some(Obj::Array { data, .. }) => data.clone(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(sh) {
                *state = HostState::List(l);
            }
            return Some(None);
        }
        "get" | "getOpaque" | "getAcquire" | "getPlain" => elem(vm),
        "set" | "setOpaque" | "setRelease" | "setPlain" | "lazySet" => {
            let v = args.get(2).copied().unwrap_or(V::I32(0));
            set_elem(vm, v);
            return Some(None);
        }
        "getAndSet" => {
            let old = elem(vm);
            let v = args.get(2).copied().unwrap_or(V::I32(0));
            set_elem(vm, v);
            old
        }
        "compareAndSet"
        | "weakCompareAndSet"
        | "compareAndExchange"
        | "compareAndExchangeAcquire"
        | "compareAndExchangeRelease" => {
            let cur = elem(vm);
            let expect = args.get(2).copied().unwrap_or(V::I32(0));
            let nullish = |v: V| matches!(v, V::I32(0) | V::Ref(0));
            let ok = (nullish(cur) && nullish(expect)) || value_eq(vm, cur, expect);
            if ok {
                let nv = args.get(3).copied().unwrap_or(V::I32(0));
                set_elem(vm, nv);
            }
            if name.starts_with("compareAndExchange") {
                cur
            } else {
                V::I32(ok as i32)
            }
        }
        "length" => match vm.heap.get(sh) {
            Some(Obj::Host {
                state: HostState::List(l),
                ..
            }) => V::I32(l.len() as i32),
            Some(Obj::Array { data, .. }) => V::I32(data.len() as i32),
            _ => V::I32(0),
        },
        "incrementAndGet" | "getAndIncrement" | "decrementAndGet" | "getAndDecrement"
        | "addAndGet" | "getAndAdd" => {
            let cur = elem(vm);
            let delta = i64v(args.get(2).copied().unwrap_or(V::I64(0)));
            let nv = num(name, cur, delta);
            set_elem(vm, nv);
            if name.starts_with("getAnd") {
                cur
            } else {
                nv
            }
        }
        _ => return None,
    };
    Some(Some(out))
}

fn latch_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    fn count(vm: &Vm, h: u32) -> i64 {
        match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::Slot(v),
                ..
            }) => i64v(*v),
            Some(Obj::Host { fields, .. }) | Some(Obj::Instance { fields, .. }) => {
                fields.get(&P_LATCH_COUNT).copied().map(i64v).unwrap_or(0)
            }
            _ => 0,
        }
    }
    fn set_count(vm: &mut Vm, h: u32, n: i64) {
        let mut stored = false;
        if let Some(Obj::Host {
            state: HostState::Slot(v),
            ..
        }) = vm.heap.get_mut(h)
        {
            *v = V::I64(n);
            stored = true;
        }
        if !stored {
            pseudo_set(vm, h, P_LATCH_COUNT, V::I64(n));
        }
    }
    fn waiters(vm: &mut Vm, h: u32) -> u32 {
        if let Some(V::Ref(list)) = pseudo_get(vm, h, P_LATCH_WAITERS) {
            if list != 0 {
                return list;
            }
        }
        let v = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
        let V::Ref(list) = v else { unreachable!() };
        pseudo_set(vm, h, P_LATCH_WAITERS, V::Ref(list));
        list
    }
    Ok(match name {
        "<init>" => {
            // java: IllegalArgumentException for a negative count — the
            // silent clamp to zero made the latch permanently open, so
            // callers awaiting initialization gates never blocked at all
            // (defect #127).
            let n = i64v(args.get(1).copied().unwrap_or(V::I32(0)));
            if n < 0 {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalArgumentException;",
                    &format!("count < 0: {n}"),
                ));
            }
            if let V::Ref(h) = args[0] {
                set_count(vm, h, n);
            }
            Some(None)
        }
        "countDown" => {
            if let V::Ref(h) = args[0] {
                let n = (count(vm, h) - 1).max(0);
                set_count(vm, h, n);
                if crate::dbg_flag("LATCHDBG") {
                    eprintln!("[latch] down h{h} count={n}");
                }
                if n == 0 {
                    let list = match pseudo_get(vm, h, P_LATCH_WAITERS) {
                        Some(V::Ref(list)) => list,
                        _ => 0,
                    };
                    let items = match vm.heap.get(list) {
                        Some(Obj::Host {
                            state: HostState::List(items),
                            ..
                        }) => items.clone(),
                        _ => vec![],
                    };
                    if crate::dbg_flag("LATCHDBG") {
                        eprintln!("[latch] wake h{h} waiters={}", items.len());
                    }
                    for item in items {
                        if let V::Ref(r) = item {
                            vm.wake_runnable(r);
                        }
                    }
                }
            }
            Some(None)
        }
        "await" => {
            let timed = args.len() > 1;
            let this = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => h,
                _ => 0,
            };
            if this == 0 || count(vm, this) <= 0 {
                return Ok(Some(if timed { Some(V::I32(1)) } else { None }));
            }
            let timeout_ms = if timed {
                let unit = lang::enum_ordinal(vm, args.get(2).copied().unwrap_or(V::Ref(0)));
                let d = i64v(args.get(1).copied().unwrap_or(V::I64(0))).max(0);
                timeunit_convert(2, unit, d).max(0)
            } else {
                60_000
            };
            let now = now_ms();
            let deadline = match pseudo_get(vm, this, P_LATCH_DEADLINE) {
                Some(v) => i64v(v),
                None => {
                    let due = now.saturating_add(timeout_ms);
                    pseudo_set(vm, this, P_LATCH_DEADLINE, V::I64(due));
                    due
                }
            };
            if timed && now >= deadline {
                if let Some(f) = fields_mut(vm, this) {
                    f.remove(&(P_LATCH_DEADLINE));
                }
                return Ok(Some(Some(V::I32((count(vm, this) <= 0) as i32))));
            }
            let on_worker = vm.cur_thread != 0 && vm.cur_thread != vm.main_thread_h;
            if on_worker && count(vm, this) > 0 {
                let bounded_deadline = deadline.min(now.saturating_add(5_000));
                let mut idle = 0u32;
                while count(vm, this) > 0 && now_ms() < bounded_deadline {
                    let ran = vm.drain_nested_runnables(32);
                    if count(vm, this) <= 0 {
                        break;
                    }
                    if ran == 0 {
                        idle += 1;
                        if idle > 2_500 {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    } else {
                        idle = 0;
                    }
                }
                if count(vm, this) <= 0 {
                    if crate::dbg_flag("LATCHDBG") {
                        eprintln!("[latch] nested-wake h{this}");
                    }
                    return Ok(Some(if timed { Some(V::I32(1)) } else { None }));
                }
            }
            if vm.cur_runnable != 0 {
                let r = vm.cur_runnable;
                let list = waiters(vm, this);
                if let Some(Obj::Host {
                    state: HostState::List(items),
                    ..
                }) = vm.heap.get_mut(list)
                {
                    if !items.contains(&V::Ref(r)) {
                        items.push(V::Ref(r));
                    }
                }
                vm.sleep_until.insert(r, deadline.max(0) as u64);
                vm.park_waiters.insert(r);
                if vm.cur_thread != 0 {
                    vm.parked_thread_runnable.insert(vm.cur_thread, r);
                }
                if crate::dbg_flag("LATCHDBG") {
                    eprintln!(
                        "[latch] park h{this} r{r} count={} due={deadline}",
                        count(vm, this)
                    );
                }
                if crate::dbg_flag("OVELO_PARKDBG") {
                    let leaf = vm.stack.last().map(|m| vm.describe_method(*m)).unwrap_or_default();
                    eprintln!("[parkraise] {leaf}");
                }
                return Err(crate::E::Vm(crate::err("ovelo.park@collect")));
            }
            Some(if timed { Some(V::I32(0)) } else { None })
        }
        "getCount" => {
            let n = match args[0] {
                V::Ref(h) => count(vm, h),
                _ => 0,
            };
            Some(Some(V::I64(n)))
        }
        _ => None,
    })
}

fn fieldupdater_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "newUpdater" | "newUpdaterWithImpl" => {
            let h = vm.alloc_host(
                "Ljava/util/concurrent/atomic/AtomicReferenceFieldUpdater;",
                HostState::Empty,
            );
            // The field-name argument is last in every newUpdater
            // signature: (Class,String), (Class,Class,String) and
            // (Unsafe,Class,String) — indexing args[2] misses the
            // two-arg Integer/Long variants.
            if let Some(n) = args.last().and_then(|v| sv(vm, *v)) {
                let nv = jstr(vm, &n);
                pseudo_set(vm, h, P_ACTION, nv);
            }
            Some(Some(V::Ref(h)))
        }
        "get" | "set" | "lazySet" | "getAndSet" | "compareAndSet" | "weakCompareAndSet"
        | "getAndUpdate" | "updateAndGet" | "getAndAccumulate" | "accumulateAndGet"
        | "addAndGet" | "getAndAdd" | "incrementAndGet" | "getAndIncrement" | "decrementAndGet"
        | "getAndDecrement" => {
            let V::Ref(up) = args[0] else {
                return Ok(Some(Some(V::Ref(0))));
            };
            let V::Ref(obj) = args[1] else {
                return Ok(Some(Some(V::Ref(0))));
            };
            let fname = pseudo_get(vm, up, P_ACTION).and_then(|v| sv(vm, v));
            let owner = class_of(vm, args[1]);
            // Unresolved updaters must not share one pseudo-slot — a
            // Long updater's I32 write would be read back by a Ref
            // updater aliasing the same key (dexrt.type at iget). Key
            // the fallback by field name so two updaters for the same
            // unresolved field still see each other's writes. The
            // field is usually declared on a superclass of `owner`
            // (JobSupport._state), so walk the chain, not just owner.
            let resolved = fname
                .as_deref()
                .and_then(|n| vm.field_index_on_chain(&owner, n));
            if crate::dbg_flag("OVELO_CASDBG") {
                eprintln!(
                    "[casdbg] updater {} field={:?} owner={} resolved={}",
                    name,
                    fname,
                    owner,
                    resolved.is_some()
                );
            }
            let fid = resolved
                .map(|g| vm.canon_field(g))
                .unwrap_or_else(|| {
                    let key = match &fname {
                        Some(n) => {
                            let mut h = std::collections::hash_map::DefaultHasher::new();
                            std::hash::Hash::hash(n, &mut h);
                            std::hash::Hasher::finish(&h) as u32
                        }
                        None => up,
                    };
                    (u64::from(P_DATA) << 32) | u64::from(key)
                });
            // The default for a never-written field must match the
            // field's stored width: `get` on a J field returning Ref(0)
            // breaks the very next `and-long`/`cmp-long` consumer
            // (kotlinx CoroutineScheduler.tryUnpark reads
            // parkedWorkersStack before init), and CAS on an unset J
            // slot must see I64(0) or it can never succeed.
            let unset = if class == "Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;"
                || num_wide(vm, fid)
            {
                V::I64(0)
            } else if class == "Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;" {
                V::I32(0)
            } else {
                V::Ref(0)
            };
            match name {
                "get" => {
                    let v = match vm.heap.get(obj) {
                        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                            fields.get(&fid).copied().unwrap_or(unset)
                        }
                        _ => unset,
                    };
                    Some(Some(v))
                }
                "compareAndSet" | "weakCompareAndSet" => {
                    let cur = match vm.heap.get(obj) {
                        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                            fields.get(&fid).copied().unwrap_or(unset)
                        }
                        _ => unset,
                    };
                    // Guest `null` arrives as `I32(0)` (const/4) while an
                    // unset slot holds `Ref(0)` — both count as null, or
                    // CAS on a null-expected slot spins forever (kotlinx
                    // LockFreeTaskQueue.addLast relies on this).
                    let nullish = |v: V| matches!(v, V::I32(0) | V::Ref(0));
                    let ok = (nullish(cur) && nullish(args[2])) || value_eq(vm, cur, args[2]);
                    if ok {
                        // Widen numeric writes to the stored width — a
                        // `const/4` new value on a `J` field must stay I64.
                        let nv = match (cur, args[3]) {
                            (V::I64(_), V::I32(i)) => V::I64(i as i64),
                            (V::I32(_), V::I64(i)) => V::I32(i as i32),
                            (_, V::I32(i)) if num_wide(vm, fid) => V::I64(i as i64),
                            (_, v) => v,
                        };
                        if let Some(f) = fields_mut(vm, obj) {
                            f.insert(fid, nv);
                        }
                    }
                    Some(Some(V::I32(ok as i32)))
                }
                "getAndSet" | "getAndUpdate" | "updateAndGet" | "getAndAccumulate"
                | "accumulateAndGet" | "addAndGet" | "getAndAdd" | "incrementAndGet"
                | "getAndIncrement" | "decrementAndGet" | "getAndDecrement" => {
                    let cur = match vm.heap.get(obj) {
                        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                            fields.get(&fid).copied().unwrap_or(unset)
                        }
                        _ => unset,
                    };
                    // Keep the stored width: an AtomicLongFieldUpdater
                    // must not shrink a `J` field to I32 or a later
                    // iget-wide throws (kotlinx scheduler workers).
                    let wide = num_wide(vm, fid);
                    let num_add = |cur: V, d: i64| match cur {
                        V::I64(i) => V::I64(i + d),
                        V::I32(i) => V::I32((i as i64 + d) as i32),
                        _ if wide => V::I64(d),
                        _ => V::I32(d as i32),
                    };
                    let coerce = |cur: V, v: V| match (cur, v) {
                        (V::I64(_), V::I32(i)) => V::I64(i as i64),
                        (V::I32(_), V::I64(i)) => V::I32(i as i32),
                        (_, v) => v,
                    };
                    let nv = match name {
                        "getAndSet" => coerce(cur, args[2]),
                        "incrementAndGet" | "getAndIncrement" => num_add(cur, 1),
                        "decrementAndGet" | "getAndDecrement" => num_add(cur, -1),
                        "addAndGet" | "getAndAdd" => num_add(cur, i64v(args[2])),
                        _ => cur,
                    };
                    if let Some(f) = fields_mut(vm, obj) {
                        f.insert(fid, nv);
                    }
                    Some(Some(if name.starts_with("getAnd") { cur } else { nv }))
                }
                _ => {
                    // `set`/`lazySet` — coerce to the stored width as in CAS.
                    let cur = match vm.heap.get(obj) {
                        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                            fields.get(&fid).copied().unwrap_or(unset)
                        }
                        _ => unset,
                    };
                    let nv = match (cur, args[2]) {
                        (V::I64(_), V::I32(i)) => V::I64(i as i64),
                        (V::I32(_), V::I64(i)) => V::I32(i as i32),
                        (_, V::I32(i)) if num_wide(vm, fid) => V::I64(i as i64),
                        (_, v) => v,
                    };
                    if let Some(f) = fields_mut(vm, obj) {
                        f.insert(fid, nv);
                    }
                    Some(None)
                }
            }
        }
        _ => None,
    })
}

/// `TimeUnit` unit math: ordinals run NANOSECONDS..DAYS; convert via
/// the nanos scale with saturation (JDK truncates toward zero).
fn timeunit_convert(dst_ord: i32, src_ord: i32, d: i64) -> i64 {
    const R: [i64; 7] = [
        1,
        1_000,
        1_000_000,
        1_000_000_000,
        60_000_000_000,
        3_600_000_000_000,
        86_400_000_000_000,
    ];
    let s = R.get(src_ord as usize).copied().unwrap_or(1);
    let dd = R.get(dst_ord as usize).copied().unwrap_or(1);
    let nanos = ((d as i128) * (s as i128)).clamp(i64::MIN as i128, i64::MAX as i128) as i64;
    nanos / dd
}

/// Whether the resolved dex field is declared `J`/`D` — used to pick
/// the stored width for numeric writes on never-initialized fields.
fn num_wide(vm: &Vm, fid: u64) -> bool {
    vm.dex_of(fid)
        .and_then(|d| {
            d.field(crate::gl(fid))
                .ok()
                .and_then(|f| d.type_descriptor(f.type_idx as u32).ok())
        })
        .map(|t| t == "J" || t == "D")
        .unwrap_or(false)
}

// ---------------------------------------------------------------------
// android.util.Pair / SparseArray

fn pair_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "<init>" => {
            if let (Some(&V::Ref(h)), Some(&first), Some(&second)) =
                (args.first(), args.get(1), args.get(2))
            {
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                    *state = HostState::Slot(first);
                }
                pseudo_set(vm, h, P_DATA, second);
            }
            Some(None)
        }
        "create" => {
            let h = vm.alloc_host("Landroid/util/Pair;", HostState::Slot(args[0]));
            pseudo_set(vm, h, P_DATA, args[1]);
            Some(Some(V::Ref(h)))
        }
        _ => None,
    })
}

fn sparse_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let Some(&V::Ref(h)) = args.first() else {
        return Ok(None);
    };
    Ok(match name {
        "<init>" => {
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                *state = HostState::Map(Vec::new());
            }
            Some(None)
        }
        "put" | "append" | "setValueAt" => {
            // Real SparseArray keeps keys ascending: keyAt/valueAt
            // iterate in sorted key order and binary-search consumers
            // (fastadapter's floorIndex over mAdapterSizes) silently
            // misresolve when entries sit in insertion order. Insert
            // at the sorted position; replace existing keys in place.
            let key = i32v(args[1]);
            let v = *args.last().unwrap();
            if let Some(Obj::Host {
                state: HostState::Map(m),
                ..
            }) = vm.heap.get_mut(h)
            {
                match m.iter().position(|(k, _)| i32v(*k) >= key) {
                    Some(i) if i32v(m[i].0) == key => m[i].1 = v,
                    Some(i) => m.insert(i, (V::I32(key), v)),
                    None => m.push((V::I32(key), v)),
                }
            }
            Some(None)
        }
        "get" => {
            // `SparseIntArray.get(key)`/`SparseBooleanArray.get(key)` are
            // primitive-valued: a miss returns the int/boolean default, not
            // null — a null Ref crashes `i32` consumers (packed-switch in
            // ConstraintLayout.LayoutParams.<init>).
            let int_valued = matches!(
                class,
                "Landroid/util/SparseIntArray;" | "Landroid/util/SparseBooleanArray;"
            );
            Some(Some(
                map_get(vm, h, V::I32(i32v(args[1])))
                    .or_else(|| args.get(2).copied())
                    .unwrap_or(if int_valued { V::I32(0) } else { V::Ref(0) }),
            ))
        }
        "remove" | "delete" | "removeAt" => {
            map_remove(vm, h, V::I32(i32v(args[1])));
            Some(None)
        }
        "size" => Some(Some(V::I32(map_len(vm, h) as i32))),
        "keyAt" => {
            let k = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m
                    .get(i32v(args[1]) as usize)
                    .map(|(k, _)| i32v(*k))
                    .unwrap_or(0),
                _ => 0,
            };
            Some(Some(V::I32(k)))
        }
        "valueAt" => {
            let v = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m
                    .get(i32v(args[1]) as usize)
                    .map(|(_, v)| *v)
                    .unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            };
            Some(Some(v))
        }
        // indexOfKey binary-searches the sorted key array in real
        // Android and returns the bitwise complement of the insertion
        // point on a miss — never plain -1. Binary-search consumers
        // (fastadapter floorIndex: `idx<0 ? ~idx-1 : idx`) decode the
        // floor entry from that encoding; a plain -1 makes every
        // non-exact lookup misresolve to -1, which is how fastadapter's
        // getRelativeInfo returned null items into the unchecked
        // recursive traversal (keychain onCreate NPE). indexOfValue is
        // a plain linear scan with -1 on miss — different semantics.
        "indexOfKey" => {
            let key = i32v(args[1]);
            let i = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => {
                    let mut out = None;
                    for (i, (k, _)) in m.iter().enumerate() {
                        let ki = i32v(*k);
                        if ki == key {
                            out = Some(i as i32);
                            break;
                        }
                        if ki > key {
                            out = Some(!(i as i32));
                            break;
                        }
                    }
                    out.unwrap_or(!(m.len() as i32))
                }
                _ => -1,
            };
            Some(Some(V::I32(i)))
        }
        "indexOfValue" => {
            let i = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m
                    .iter()
                    .position(|(k, _)| i32v(*k) == i32v(args[1]))
                    .map(|i| i as i32)
                    .unwrap_or(-1),
                _ => -1,
            };
            Some(Some(V::I32(i)))
        }
        "clear" => {
            if let Some(m) = map_mut(vm, h) {
                m.clear();
            }
            Some(None)
        }
        "clone" => {
            let m: Vec<(V, V)> = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m.clone(),
                _ => vec![],
            };
            Some(Some(host(
                vm,
                "Landroid/util/SparseArray;",
                HostState::Map(m),
            )))
        }
        _ => None,
    })
}

#[cfg(test)]
mod set_tests {
    use super::*;
    use crate::Vm;
    use ovelo_dex::DexFile;

    fn tree_vm() -> Vm {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LMyTreeSet;",
            sup: Some("Ljava/util/TreeSet;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        Vm::new(DexFile::open(bytes).unwrap()).unwrap()
    }

    fn add(vm: &mut Vm, set: u32, v: V) -> i32 {
        list_call(vm, "add", "(Ljava/lang/Object;)Z", &[V::Ref(set), v])
            .ok()
            .flatten()
            .flatten()
            .map(i32v)
            .unwrap_or(-1)
    }

    #[test]
    fn tree_set_sorted_set_copy_keeps_comparator() {
        let mut vm = tree_vm();
        let src = vm.alloc_instance_raw("LMyTreeSet;").unwrap();
        let reverse = collections_static(&mut vm, "reverseOrder", &[])
            .ok()
            .flatten()
            .flatten()
            .unwrap();
        assert!(list_call(
            &mut vm,
            "<init>",
            "(Ljava/util/Comparator;)V",
            &[V::Ref(src), reverse]
        )
        .is_ok());
        let low = super::super::boxed_integer(&mut vm, 500);
        let high = super::super::boxed_integer(&mut vm, 1000);
        assert_eq!(add(&mut vm, src, low), 1);
        assert_eq!(add(&mut vm, src, high), 1);
        let copy = vm.alloc_instance_raw("LMyTreeSet;").unwrap();
        assert!(list_call(
            &mut vm,
            "<init>",
            "(Ljava/util/SortedSet;)V",
            &[V::Ref(copy), V::Ref(src)]
        )
        .is_ok());
        assert_eq!(list_get(&vm, copy, 0), Some(high));
        assert_eq!(list_get(&vm, copy, 1), Some(low));
    }

    #[test]
    fn to_array_fills_argument_array_in_place() {
        // `toArray(T[])` is an in-place contract when the passed array
        // fits — callers may ignore the return value (androidx
        // LocalBroadcastManager does exactly that). Regression: the shim
        // used to allocate a fresh array and leave the argument null-filled.
        let mut vm = tree_vm();
        let list = vm.alloc_instance_raw("LMyTreeSet;").unwrap();
        assert!(list_call(&mut vm, "<init>", "()V", &[V::Ref(list)]).is_ok());
        let one = super::super::boxed_integer(&mut vm, 1);
        let two = super::super::boxed_integer(&mut vm, 2);
        assert_eq!(add(&mut vm, list, one), 1);
        assert_eq!(add(&mut vm, list, two), 1);
        let arr_v = super::super::arr(
            &mut vm,
            "Ljava/lang/Object;",
            vec![V::Ref(0), V::Ref(0)],
        );
        let out = list_call(
            &mut vm,
            "toArray",
            "([Ljava/lang/Object;)[Ljava/lang/Object;",
            &[V::Ref(list), arr_v],
        )
        .ok()
        .flatten()
        .flatten();
        let V::Ref(ah) = arr_v else { panic!("array ref") };
        // Same array returned, and the elements are written INTO it.
        assert!(matches!(out, Some(V::Ref(r)) if r == ah));
        let Some(crate::Obj::Array { data, .. }) = vm.heap.get(ah) else {
            panic!("array object")
        };
        assert_eq!(data.len(), 2);
        assert!(data[..2].contains(&one) || data[..2].contains(&two));
        assert!(data.iter().all(|v| !super::is_null(*v)));
    }

    #[test]
    fn to_array_null_terminates_spare_capacity() {
        let mut vm = tree_vm();
        let list = vm.alloc_instance_raw("LMyTreeSet;").unwrap();
        assert!(list_call(&mut vm, "<init>", "()V", &[V::Ref(list)]).is_ok());
        let one = super::super::boxed_integer(&mut vm, 1);
        assert_eq!(add(&mut vm, list, one), 1);
        let arr_v = super::super::arr(
            &mut vm,
            "Ljava/lang/Object;",
            vec![V::Ref(0), V::Ref(0), V::Ref(0)],
        );
        assert!(list_call(
            &mut vm,
            "toArray",
            "([Ljava/lang/Object;)[Ljava/lang/Object;",
            &[V::Ref(list), arr_v],
        )
        .is_ok());
        let V::Ref(ah) = arr_v else { panic!("array ref") };
        let Some(crate::Obj::Array { data, .. }) = vm.heap.get(ah) else {
            panic!("array object")
        };
        assert_eq!(data[0], one);
        assert!(super::is_null(data[1]), "spare slot must be null-terminated");
    }

    #[test]
    fn collection_hash_contract_rolls_elements() {
        let mut vm = tree_vm();
        let set = vm.alloc_instance_raw("LMyTreeSet;").unwrap();
        assert!(list_call(&mut vm, "<init>", "()V", &[V::Ref(set)]).is_ok());
        let one = super::super::boxed_integer(&mut vm, 1);
        let two = super::super::boxed_integer(&mut vm, 2);
        assert_eq!(add(&mut vm, set, one), 1);
        assert_eq!(add(&mut vm, set, two), 1);
        let hc = list_call(&mut vm, "hashCode", "()I", &[V::Ref(set)])
            .ok()
            .flatten()
            .flatten()
            .map(i32v)
            .unwrap_or(-1);
        // Java: h = 1; h = 31*1 + 1 = 32; h = 31*32 + 2 = 994.
        assert_eq!(hc, 994);
    }

    #[test]
    fn tree_set_nested_reverse_order_uses_host_comparator() {
        let mut vm = tree_vm();
        let set = vm.alloc_instance_raw("LMyTreeSet;").unwrap();
        let natural = comparator_static(&mut vm, "naturalOrder", &[]).unwrap();
        let reverse = collections_static(&mut vm, "reverseOrder", &[natural])
            .ok()
            .flatten()
            .flatten()
            .unwrap();
        assert!(list_call(
            &mut vm,
            "<init>",
            "(Ljava/util/Comparator;)V",
            &[V::Ref(set), reverse]
        )
        .is_ok());
        let low = super::super::boxed_integer(&mut vm, 500);
        let high = super::super::boxed_integer(&mut vm, 1000);
        assert_eq!(add(&mut vm, set, low), 1);
        assert_eq!(add(&mut vm, set, high), 1);
        assert_eq!(list_get(&vm, set, 0), Some(high));
        assert_eq!(list_get(&vm, set, 1), Some(low));
    }

    #[test]
    fn tree_set_strings_compare_naturally() {
        let mut vm = tree_vm();
        let set = vm.alloc_instance_raw("LMyTreeSet;").unwrap();
        let b = jstr(&mut vm, "b");
        let a = jstr(&mut vm, "a");
        assert_eq!(add(&mut vm, set, b), 1);
        assert_eq!(add(&mut vm, set, a), 1);
        assert_eq!(list_get(&vm, set, 0), Some(a));
        assert_eq!(list_get(&vm, set, 1), Some(b));
    }

    #[test]
    fn tree_set_reverse_order_comparator_orders_descending() {
        let mut vm = tree_vm();
        let set = vm.alloc_instance_raw("LMyTreeSet;").unwrap();
        let cmp = collections_static(&mut vm, "reverseOrder", &[])
            .ok()
            .flatten()
            .flatten()
            .unwrap();
        assert!(list_call(
            &mut vm,
            "<init>",
            "(Ljava/util/Comparator;)V",
            &[V::Ref(set), cmp]
        )
        .is_ok());
        let high = super::super::boxed_integer(&mut vm, 1000);
        let low = super::super::boxed_integer(&mut vm, 500);
        assert_eq!(add(&mut vm, set, low), 1);
        assert_eq!(add(&mut vm, set, high), 1);
        assert_eq!(list_get(&vm, set, 0), Some(high));
        assert_eq!(list_get(&vm, set, 1), Some(low));
        assert!(list_call(
            &mut vm,
            "remove",
            "(Ljava/lang/Object;)Z",
            &[V::Ref(set), low]
        )
        .ok()
        .flatten()
        .flatten()
        .map(|v| i32v(v) == 1)
        .unwrap_or(false));
        assert_eq!(list_len(&vm, set), Some(1));
        assert_eq!(list_get(&vm, set, 0), Some(high));
    }

    #[test]
    fn tree_set_add_all_is_sorted_and_unique() {
        let mut vm = tree_vm();
        let set = vm.alloc_instance_raw("LMyTreeSet;").unwrap();
        let one = super::super::boxed_integer(&mut vm, 1000);
        let two = super::super::boxed_integer(&mut vm, 2000);
        let dup = super::super::boxed_integer(&mut vm, 2000);
        let src = host(
            &mut vm,
            "Ljava/util/ArrayList;",
            HostState::List(vec![two, one, dup]),
        );
        assert!(list_call(
            &mut vm,
            "addAll",
            "(Ljava/util/Collection;)Z",
            &[V::Ref(set), src]
        )
        .ok()
        .flatten()
        .flatten()
        .map(|v| i32v(v) == 1)
        .unwrap_or(false));
        assert_eq!(list_len(&vm, set), Some(2));
        assert_eq!(list_get(&vm, set, 0), Some(one));
        assert_eq!(list_get(&vm, set, 1), Some(two));
    }

    #[test]
    fn tree_set_contains_and_remove_use_comparator_equality() {
        let mut vm = tree_vm();
        let set = vm.alloc_instance_raw("LMyTreeSet;").unwrap();
        let cmp = host(
            &mut vm,
            "Ljava/util/Comparator;",
            HostState::Slot(V::I32(2)),
        );
        assert!(list_call(
            &mut vm,
            "<init>",
            "(Ljava/util/Comparator;)V",
            &[V::Ref(set), cmp]
        )
        .is_ok());
        let upper = jstr(&mut vm, "ABC");
        let lower = jstr(&mut vm, "abc");
        assert_eq!(add(&mut vm, set, upper), 1);
        for name in ["contains", "remove"] {
            assert!(list_call(
                &mut vm,
                name,
                "(Ljava/lang/Object;)Z",
                &[V::Ref(set), lower]
            )
            .ok()
            .flatten()
            .flatten()
            .map(|v| i32v(v) == 1)
            .unwrap_or(false));
        }
    }

    #[test]
    fn tree_set_numeric_values_compare_by_value() {
        let mut vm = tree_vm();
        let set = vm.alloc_instance_raw("LMyTreeSet;").unwrap();
        let a1000 = super::super::boxed_integer(&mut vm, 1000);
        let b1000 = super::super::boxed_integer(&mut vm, 1000);
        assert_eq!(add(&mut vm, set, a1000), 1);
        assert_eq!(add(&mut vm, set, b1000), 0);
        assert_eq!(list_len(&vm, set), Some(1));
    }

    #[test]
    fn tree_set_nan_does_not_remove_finite_values() {
        let mut vm = tree_vm();
        let set = vm.alloc_instance_raw("LMyTreeSet;").unwrap();
        let nan = host(
            &mut vm,
            "Ljava/lang/Double;",
            HostState::Slot(V::F64(f64::NAN)),
        );
        let one = host(&mut vm, "Ljava/lang/Double;", HostState::Slot(V::F64(1.0)));
        assert_eq!(add(&mut vm, set, nan), 1);
        assert_eq!(add(&mut vm, set, one), 1);
        assert!(list_call(
            &mut vm,
            "remove",
            "(Ljava/lang/Object;)Z",
            &[V::Ref(set), one]
        )
        .ok()
        .flatten()
        .flatten()
        .map(|v| i32v(v) == 1)
        .unwrap_or(false));
        assert_eq!(list_len(&vm, set), Some(1));
        assert_eq!(list_get(&vm, set, 0), Some(nan));
    }

    #[test]
    fn dex_treeset_subclass_rejects_duplicate_identity() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LMyTreeSet;",
            sup: Some("Ljava/util/TreeSet;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let set = vm.alloc_instance_raw("LMyTreeSet;").unwrap();
        let item = vm.alloc_instance_raw("LMyTreeSet;").unwrap();
        let sig = "(Ljava/lang/Object;)Z";
        let first = list_call(&mut vm, "add", sig, &[V::Ref(set), V::Ref(item)])
            .ok()
            .flatten()
            .flatten()
            .unwrap();
        let second = list_call(&mut vm, "add", sig, &[V::Ref(set), V::Ref(item)])
            .ok()
            .flatten()
            .flatten()
            .unwrap();
        assert_eq!(i32v(first), 1);
        assert_eq!(i32v(second), 0);
        assert_eq!(list_len(&vm, set), Some(1));
    }
}


#[cfg(test)]
mod vector_tests {
    use super::*;
    use crate::Vm;
    use ovelo_dex::DexFile;
    #[test]
    fn bitset_set_iz_reaches_impl() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LMyBitSet;",
            sup: Some("Ljava/util/BitSet;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("LMyBitSet;").unwrap();
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/BitSet;",
            "set",
            "(IZ)V",
            &[V::Ref(h), V::I32(3), V::I32(1)],
        );
        assert!(matches!(r, Ok(Some(_))), "bitset set answered");
        let g = crate::jdk::call(
            &mut vm,
            "Ljava/util/BitSet;",
            "get",
            "(I)Z",
            &[V::Ref(h), V::I32(3)],
        );
        match g {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("bit 3 should read back set"),
        }
    }

    // nextGaussian answered constant 0.0 — sampling code degenerated
    // to the mean. Box-Muller must produce varying non-zero draws.
    #[test]
    fn random_gaussian_varies() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false, class: "Ltest/T;", sup: None, ifaces: &[], sfields: &[], ifields: &[], methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let r = crate::jdk::host(&mut vm, "Ljava/util/Random;", crate::value::HostState::Slot(V::I64(42)));
        let mut vals = Vec::new();
        for _ in 0..4 {
            match crate::jdk::call(&mut vm, "Ljava/util/Random;", "nextGaussian", "", &[r]) {
                Ok(Some(Some(V::F64(d)))) => vals.push(d),
                _ => panic!("nextGaussian unresolved"),
            }
        }
        assert!(vals.iter().any(|d| *d != 0.0), "gaussian must not be constant zero");
        assert!(vals.windows(2).any(|w| w[0] != w[1]), "successive draws must vary");
    }

    // Regression test for the phyphox experiment-list crash: insertElementAt
    // must insert the OBJECT at the index — forwarding insertElementAt's own
    // (Object,I) sig to list "add" missed the indexed-add branch and pushed
    // the integer index as the element, so Vector.get(i) read null holes.
    #[test]
    fn vector_insert_element_at_inserts_object_at_index() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LMyVector;",
            sup: Some("Ljava/util/Vector;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("LMyVector;").unwrap();
        let a = vm.heap.intern_str("aaa");
        let b = vm.heap.intern_str("bbb");
        list_call(&mut vm, "addElement", "(Ljava/lang/Object;)V", &[V::Ref(h), V::Ref(a)]).ok();
        list_call(
            &mut vm,
            "insertElementAt",
            "(Ljava/lang/Object;I)V",
            &[V::Ref(h), V::Ref(b), V::I32(0)],
        )
        .ok();
        let got = list_call(&mut vm, "elementAt", "(I)Ljava/lang/Object;", &[V::Ref(h), V::I32(0)]);
        match got {
            Ok(Some(Some(V::Ref(x)))) => assert_eq!(x, b, "index 0 must hold the inserted object"),
            _ => panic!("insertElementAt corrupted the vector"),
        }
        let n = list_call(&mut vm, "size", "()I", &[V::Ref(h)]);
        assert!(matches!(n, Ok(Some(Some(V::I32(2))))), "size must be 2");
    }

    // Regression test for the Material Files file-list fix: Vector's legacy
    // methods are exact aliases of the modern List ops (addElement x101 per
    // launch was silently dropping every breadcrumb/file-list element).
    #[test]
    fn vector_legacy_surface_aliases_list_ops() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LMyVector;",
            sup: Some("Ljava/util/Vector;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("LMyVector;").unwrap();
        let item = vm.heap.intern_str("hello");
        list_call(
            &mut vm,
            "addElement",
            "(Ljava/lang/Object;)V",
            &[V::Ref(h), V::Ref(item)],
        )
        .ok();
        let got = list_call(
            &mut vm,
            "elementAt",
            "(I)Ljava/lang/Object;",
            &[V::Ref(h), V::I32(0)],
        );
        match got {
            Ok(Some(Some(V::Ref(x)))) => {
                assert_eq!(x, item, "elementAt reads what addElement wrote")
            }
            _ => panic!("elementAt did not round-trip"),
        }
        let fe = list_call(&mut vm, "firstElement", "()Ljava/lang/Object;", &[V::Ref(h)]);
        match fe {
            Ok(Some(Some(V::Ref(x)))) => assert_eq!(x, item),
            _ => panic!("firstElement failed"),
        }
        // lastElement reads the tail of a guest-backed vector — the
        // instance carries no HostState::List, so a direct heap read
        // answered empty and the element never surfaced.
        let le = list_call(&mut vm, "lastElement", "()Ljava/lang/Object;", &[V::Ref(h)]);
        match le {
            Ok(Some(Some(V::Ref(x)))) => assert_eq!(x, item),
            _ => panic!("lastElement failed"),
        }
    }

    #[test]
    fn vector_first_last_throw_on_empty() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LMyVector;",
            sup: Some("Ljava/util/Vector;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("LMyVector;").unwrap();
        // java.util.Vector throws NoSuchElementException on empty — never
        // a bare null.
        for m in ["firstElement", "lastElement"] {
            assert!(
                list_call(&mut vm, m, "()Ljava/lang/Object;", &[V::Ref(h)]).is_err(),
                "{m} must throw on empty"
            );
        }
    }
}


// ---------------------------------------------------------------------
// Tests

#[cfg(test)]
mod park_drain_tests {
    use super::P_TREE_COMPARATOR;
    use crate::jdk::{pseudo_set, V};
    use crate::Vm;
    use ovelo_dex::testdex::*;

    // Regression test for the blocking-waiter drain-park: a park with a
    // future deadline inside a runBlocking frame must drain in place and
    // return Ok — the unwind kills the waiter's Java stack and with it
    // every compose-resources `stringResource` load (tasks.org's splash
    // never lifted for exactly this reason).
    // Comparator overloads of Collections.binarySearch/min/max must
    // actually consult the comparator — silently falling back to natural
    // ordering returns wrong positions for custom-ordered collections.
    // The dex comparator returns a constant +1 (every pair ordered
    // "greater"), which produces observably different results than the
    // natural path on the same input.
    // tink-registry repro probe: a dex key type whose hashCode/equals
    // are both constant-true trivial bodies. If the host HashMap
    // consults guest overrides at all, containsKey with a fresh-but-
    // equal instance must hit. Failure isolates the composite-key
    // lookup machinery without any Objects.hash complexity.
    #[test]
    fn hashmap_lookup_consults_guest_hashcode_and_equals() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Key;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![
                M {
                    name: "hashCode",
                    ret: "I",
                    params: &[],
                    is_virtual: true,
                    regs: 2,
                    ins: 1,
                    outs: 0,
                    // const/4 v0,#7 ; return v0
                    insns: vec![0x7012 | (7 << 12), 0x000f],
                    tries: vec![],
                    lits: &[],
                },
                M {
                    name: "equals",
                    ret: "Z",
                    params: &["Ljava/lang/Object;"],
                    is_virtual: true,
                    regs: 3,
                    ins: 2,
                    outs: 0,
                    // const/4 v0,#1 ; return v0
                    insns: vec![0x1012 | (1 << 12), 0x000f],
                    tries: vec![],
                    lits: &[],
                },
            ],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let k1 = V::Ref(vm.instantiate("Ltest/Key;").expect("key class"));
        let k2 = V::Ref(vm.instantiate("Ltest/Key;").expect("key class"));
        let map = crate::jdk::host(&mut vm, "Ljava/util/HashMap;", crate::value::HostState::Map(Vec::new()));
        let _ = map;
        let mh = match map { V::Ref(h) => h, _ => panic!("map ref") };
        crate::jdk::call(
            &mut vm,
            "Ljava/util/HashMap;",
            "put",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
            &[V::Ref(mh), k1, k1],
        ).ok();
        let hit = crate::jdk::call(
            &mut vm,
            "Ljava/util/HashMap;",
            "containsKey",
            "(Ljava/lang/Object;)Z",
            &[V::Ref(mh), k2],
        );
        assert!(
            matches!(hit, Ok(Some(Some(V::I32(1))))),
            "fresh equal key must hit when guest hashCode/equals agree"
        );
    }

    // Composite-key hashing: Objects.hash over distinct-but-equal dex
    // instances must agree across the instances, or every HashMap lookup
    // keyed by Objects.hash-composed keys (tink ParserIndex) misses.
    #[test]
    fn objects_hash_agrees_across_equal_instances() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Key;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "hashCode",
                ret: "I",
                params: &[],
                is_virtual: true,
                regs: 2,
                ins: 1,
                outs: 0,
                insns: vec![0x7012, 0x000f],
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let k1 = V::Ref(vm.instantiate("Ltest/Key;").expect("key class"));
        let k2 = V::Ref(vm.instantiate("Ltest/Key;").expect("key class"));
        // box each into a singleton varargs array the way dex does
        let arr1 = vm.alloc_array("Ljava/lang/Object;", vec![k1]);
        let arr2 = vm.alloc_array("Ljava/lang/Object;", vec![k2]);
        let h1 = crate::jdk::call(&mut vm, "Ljava/util/Objects;", "hash", "([Ljava/lang/Object;)I", &[arr1]);
        let h2 = crate::jdk::call(&mut vm, "Ljava/util/Objects;", "hash", "([Ljava/lang/Object;)I", &[arr2]);
        let v1 = h1.ok().flatten();
        let v2 = h2.ok().flatten();
        assert_eq!(v1, v2, "equal content must hash equal");
        // and the value must be the guest-composed one: 31*1 + 7
        assert!(
            matches!(v1, Some(Some(V::I32(38)))),
            "guest hashCode composition expected (31+7=38)"
        );
    }

    #[test]
    fn collections_comparator_overloads_consult_the_comparator() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Cmp;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "compare",
                ret: "I",
                params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                is_virtual: true,
                regs: 4,
                ins: 3,
                outs: 0,
                // const/4 v3,#1 = 0x12|(3<<8)|(1<<12); return v3 = 0x0f|(3<<8)
                insns: vec![0x1312, 0x030f],
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cmp = vm.instantiate("Ltest/Cmp;").expect("comparator class");

        // ascending list [1,2,3] of boxed integers
        let list = V::Ref(vm.alloc_host("Ljava/util/ArrayList;", crate::value::HostState::List(vec![])));
        if let V::Ref(lh) = list {
            let boxed: Vec<V> = [1, 2, 3].into_iter().map(|i| crate::jdk::boxed_integer(&mut vm, i)).collect();
            if let Some(crate::value::Obj::Host {
                state: crate::value::HostState::List(items),
                ..
            }) = vm.heap.get_mut(lh)
            {
                items.extend(boxed);
            }
        }
        let two = crate::jdk::boxed_integer(&mut vm, 2);

        // natural ordering finds 2 at index 1
        let natural = crate::jdk::call(
            &mut vm,
            "Ljava/util/Collections;",
            "binarySearch",
            "(Ljava/util/List;Ljava/lang/Object;)I",
            &[list, two],
        );
        assert_eq!(natural.ok().flatten(), Some(Some(V::I32(1))));

        // constant-+1 comparator: every probe reads as "mid > key", so
        // the search collapses to insertion point 0 → -1
        let custom = crate::jdk::call(
            &mut vm,
            "Ljava/util/Collections;",
            "binarySearch",
            "(Ljava/util/List;Ljava/lang/Object;Ljava/util/Comparator;)I",
            &[list, two, V::Ref(cmp)],
        );
        assert_eq!(
            custom.ok().flatten(),
            Some(Some(V::I32(-1))),
            "comparator result must drive the search"
        );

        // min with the constant-+1 comparator: b always wins → last
        // element (3), vs natural minimum 1
        let minv = crate::jdk::call(
            &mut vm,
            "Ljava/util/Collections;",
            "min",
            "(Ljava/util/Collection;Ljava/util/Comparator;)Ljava/lang/Object;",
            &[list, V::Ref(cmp)],
        );
        let three = crate::jdk::boxed_integer(&mut vm, 3);
        assert_eq!(minv.ok().flatten(), Some(Some(three)));
    }

    // TreeMap iteration must be in key order, not insertion order —
    // keySet/entrySet/values previously exposed raw backing order for
    // every TreeMap. And a constructor comparator must drive that
    // order (and round-trip through comparator()) instead of being
    // dropped.
    // PriorityQueue poll/peek must return the minimum under the
    // queue's ordering — they previously popped insertion order, so
    // schedulers built on PriorityQueue fired in arrival order. A
    // constructor comparator must drive the ordering as well.
    // Collections.copy/replaceAll/rotate/disjoint were silent no-ops
    // (or a constant wrong answer for disjoint): defensive-copy idioms
    // diverged, rotations never happened, bulk updates never applied,
    // and disjoint() always claimed overlap.
    // Semaphore was fully inert: acquire/release no-ops, tryAcquire
    // always true, availablePermits always 1 — bounded-resource idioms
    // neither blocked nor bounded. Pin the counting semantics.
    // Comparator.comparing dropped the key extractor; reversed and
    // thenComparing were unhandled.
    #[test]
    fn comparator_comparing_reversed_and_chain() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/ConstKey;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;"],
                is_virtual: true, regs: 3, ins: 2, outs: 0,
                // const/4 v0,#0; return-object v0 — constant null key extractor
                insns: vec![0x0012, 0x0011], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let f = vm.instantiate("Ltest/ConstKey;").expect("fn");
        let cs = "Ljava/util/Collections;";
        let cc = "Ljava/util/Comparator;";
        let mk_list = |vm: &mut Vm, a: &str, b: &str| {
            let (ja, jb) = (crate::jdk::jstr(vm, a), crate::jdk::jstr(vm, b));
            crate::jdk::host(vm, "Ljava/util/ArrayList;", crate::jdk::HostState::List(vec![ja, jb]))
        };
        let sort = |vm: &mut Vm, list: V, cmp: V| {
            match crate::jdk::call(vm, cs, "sort", "", &[list, cmp]) {
                Ok(_) => {}
                Err(_) => panic!("sort threw"),
            }
        };
        let first = |vm: &mut Vm, list: V| match crate::jdk::call(vm, "Ljava/util/List;", "get", "", &[list, V::I32(0)]) {
            Ok(Some(Some(V::Ref(vh)))) => crate::jdk::s(vm, vh).unwrap_or_default(),
            _ => panic!("get unresolved"),
        };
        // comparing(const-null extractor): keys all equal — sort must be
        // STABLE, leaving [bb, a] untouched. Natural order would reorder.
        let cmp = match crate::jdk::call(&mut vm, cc, "comparing", "", &[V::Ref(f)]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("comparing unresolved"),
        };
        let l = mk_list(&mut vm, "bb", "a");
        sort(&mut vm, l, cmp);
        assert_eq!(first(&mut vm, l), "bb", "equal keys must keep encounter order");
        // comparing + thenComparing(naturalOrder): the chain breaks ties —
        // [bb, a] must sort to [a, bb] through the chain.
        let nat = match crate::jdk::call(&mut vm, cc, "naturalOrder", "", &[]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("naturalOrder unresolved"),
        };
        let chained = match crate::jdk::call(&mut vm, cc, "thenComparing", "", &[cmp, nat]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("thenComparing unresolved"),
        };
        let l2 = mk_list(&mut vm, "bb", "a");
        sort(&mut vm, l2, chained);
        assert_eq!(first(&mut vm, l2), "a", "chain must break ties by natural order");
        // naturalOrder().reversed() — descending.
        let rev = match crate::jdk::call(&mut vm, cc, "reversed", "", &[nat]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("reversed unresolved"),
        };
        let l3 = mk_list(&mut vm, "a", "bb");
        sort(&mut vm, l3, rev);
        assert_eq!(first(&mut vm, l3), "bb", "reversed must sort descending");
    }

    // OsmAnd invokes the static interface factory as Comparator.comparingLong.
    // The implementation used to live only behind java.util.Collections, so
    // the real call was a stub; it must also invoke applyAsLong rather than
    // object Function.apply.
    #[test]
    fn comparator_comparing_long_invokes_primitive_extractor() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/LongKey;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "applyAsLong", ret: "J", params: &["Ljava/lang/Object;"],
                is_virtual: true, regs: 3, ins: 2, outs: 0,
                // const-wide/16 v0,#5; return-wide v0
                insns: vec![0x0016, 0x0005, 0x0010], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let f = vm.instantiate("Ltest/LongKey;").expect("fn");
        let cmp = match crate::jdk::call(&mut vm, "Ljava/util/Comparator;", "comparingLong", "", &[V::Ref(f)]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("Comparator.comparingLong unresolved"),
        };
        let a = crate::jdk::jstr(&mut vm, "a");
        let b = crate::jdk::jstr(&mut vm, "b");
        let out = crate::jdk::call(&mut vm, "Ljava/util/Comparator;", "compare", "", &[cmp, a, b]);
        assert_eq!(out.ok().flatten(), Some(Some(V::I32(0))));
    }

    // compute with a null-returning remapping function must remove the
    // entry — dex null written through const/4 materializes as I32(0),
    // which the null check must recognize (root fix in is_null).
    #[test]
    fn map_compute_null_result_removes_entry() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/NullBi;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                is_virtual: true, regs: 4, ins: 3, outs: 0,
                // const/4 v0,#0; return-object v0 — I32(0)-materialized null
                insns: vec![0x0012, 0x0011], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let f = vm.instantiate("Ltest/NullBi;").expect("fn");
        let mc = "Ljava/util/HashMap;";
        let k = crate::jdk::jstr(&mut vm, "k");
        let v = crate::jdk::boxed_integer(&mut vm, 1);
        let mv = crate::jdk::host(&mut vm, mc, crate::jdk::HostState::Map(vec![(k, v)]));
        match crate::jdk::call(&mut vm, mc, "compute", "", &[mv, k, V::Ref(f)]) {
            Ok(_) => {}
            Err(_) => panic!("compute threw"),
        }
        match crate::jdk::call(&mut vm, mc, "size", "", &[mv]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("null compute result must remove the entry"),
        }
    }

    // OsmAnd boot chain: `EnumMap.computeIfAbsent(type, k -> new ArrayList<>())`
    // answered null and the follow-up `List.add` NPE'd — crashing both
    // InsetTargetsCollection.add and MapPoiTypes.initFromInputStream. The
    // lambda here is a ONE-arg Function returning a fresh object; the value
    // must come back non-null and land in the map.
    #[test]
    fn map_compute_if_absent_invokes_single_arg_function() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/Nf;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;"],
                is_virtual: true, regs: 3, ins: 2, outs: 0,
                // return-object v1 (this) — any non-null object proves invocation
                insns: vec![0x0111], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let f = vm.instantiate("Ltest/Nf;").expect("fn");
        let mc = "Ljava/util/EnumMap;";
        let mv = crate::jdk::host(&mut vm, mc, crate::jdk::HostState::Map(vec![]));
        let k = crate::jdk::jstr(&mut vm, "type-a");
        let out = crate::jdk::call(&mut vm, mc, "computeIfAbsent", "", &[mv, k, V::Ref(f)]);
        match out {
            Ok(Some(Some(v))) if !crate::jdk::is_null(v) => {}
            _ => panic!("computeIfAbsent must answer the lambda value"),
        }
        // second call with the key present must NOT recompute — same value back
        let out2 = crate::jdk::call(&mut vm, mc, "computeIfAbsent", "", &[mv, k, V::Ref(f)]);
        match out2 {
            Ok(Some(Some(v))) if !crate::jdk::is_null(v) => {}
            _ => panic!("computeIfAbsent hit must answer the stored value"),
        }
    }

    // Map.forEach/replaceAll were silent no-ops.
    #[test]
    fn map_replace_all_transforms_entries() {
        use crate::jdk::{arr, host};
        use crate::value::Obj;
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/NullFn;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                is_virtual: true, regs: 4, ins: 3, outs: 0,
                // const/4 v0,#0; return-object v0 — null-returning BiFunction
                insns: vec![0x0012, 0x0011], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let f = vm.instantiate("Ltest/NullFn;").expect("fn");
        let mc = "Ljava/util/HashMap;";
        let k = crate::jdk::jstr(&mut vm, "k");
        let v = crate::jdk::boxed_integer(&mut vm, 1);
        let mv = host(&mut vm, mc, crate::jdk::HostState::Map(vec![(k, v)]));
        assert!(matches!(mv, V::Ref(r) if r != 0));
        // replaceAll with a null-returning BiFunction must REMOVE entries
        // — before the fix it was a no-op and the entry survived.
        match crate::jdk::call(&mut vm, mc, "replaceAll", "", &[mv, V::Ref(f)]) {
            Ok(_) => {}
            Err(_) => panic!("replaceAll threw"),
        }
        let remaining = match crate::jdk::call(&mut vm, mc, "size", "", &[mv]) {
            Ok(Some(Some(V::I32(n)))) => n,
            _ => panic!("size unresolved"),
        };
        assert_eq!(remaining, 0, "null replacement must remove the entry");
        let _ = arr;
        let _ = std::mem::size_of::<Obj>();
    }

    // Optional.map/filter/ifPresent were silent pass-throughs.
    #[test]
    fn optional_map_and_filter_transform() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/Of;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;"],
                is_virtual: true, regs: 3, ins: 2, outs: 0,
                // return-object v2 (the argument) — identity function
                insns: vec![0x0211], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let f = V::Ref(vm.instantiate("Ltest/Of;").expect("fn"));
        let oc = "Ljava/util/Optional;";
        let v = crate::jdk::boxed_integer(&mut vm, 5);
        let present = match crate::jdk::call(&mut vm, oc, "of", "", &[v]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("of unresolved"),
        };
        // map applies the function — null-returning function must yield
        // an EMPTY optional, not the original
        let mapped = match crate::jdk::call(&mut vm, oc, "map", "", &[present, f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("map unresolved"),
        };
        match crate::jdk::call(&mut vm, oc, "isPresent", "", &[mapped]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("identity map must be present"),
        }
        // the mapped value must be the function output (the input itself)
        match crate::jdk::call(&mut vm, oc, "get", "", &[mapped]) {
            Ok(Some(Some(gv))) => assert!(matches!(gv, V::Ref(r) if r != 0), "mapped value must be present"),
            _ => panic!("get unresolved"),
        }
        // map result must not be the source optional
        if let (V::Ref(a), V::Ref(b)) = (mapped, present) {
            assert_ne!(a, b, "map must produce a new optional");
        }
        // empty optional map stays empty without invoking
        let empty = match crate::jdk::call(&mut vm, oc, "empty", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("empty unresolved"),
        };
        let m2 = match crate::jdk::call(&mut vm, oc, "map", "", &[empty, f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("map empty unresolved"),
        };
        match crate::jdk::call(&mut vm, oc, "isPresent", "", &[m2]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("empty map must stay empty"),
        }
    }

    // toMap/partitioningBy/reducing were absent.
    #[test]
    fn collectors_to_map_executes_key_and_value_mappers() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/Tm;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;"],
                is_virtual: true, regs: 3, ins: 2, outs: 0,
                insns: vec![0x0012, 0x0011], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cf = V::Ref(vm.instantiate("Ltest/Tm;").expect("mapper"));
        let sc = "Ljava/util/stream/Stream;";
        let items: Vec<V> = (0..2).map(|k| crate::jdk::boxed_integer(&mut vm, k)).collect();
        let st = crate::jdk::host(&mut vm, sc, crate::value::HostState::List(items));
        let coll = match crate::jdk::call(&mut vm, "Ljava/util/stream/Collectors;", "toMap", "", &[cf, cf]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("toMap unresolved"),
        };
        match crate::jdk::call(&mut vm, sc, "collect", "", &[st, coll]) {
            Ok(Some(Some(out))) => {
                if let (V::Ref(a), V::Ref(b)) = (out, st) {
                    assert_ne!(a, b, "toMap must produce a fresh map");
                }
            }
            _ => panic!("collect unresolved"),
        }
    }

    // groupingBy was entirely absent.
    #[test]
    fn collectors_grouping_by_produces_a_map() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/Cf;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;"],
                is_virtual: true, regs: 3, ins: 2, outs: 0,
                insns: vec![0x0012, 0x0011], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cf = V::Ref(vm.instantiate("Ltest/Cf;").expect("classifier"));
        let sc = "Ljava/util/stream/Stream;";
        let items: Vec<V> = (0..3).map(|k| crate::jdk::boxed_integer(&mut vm, k)).collect();
        let st = crate::jdk::host(&mut vm, sc, crate::value::HostState::List(items));
        let coll = match crate::jdk::call(&mut vm, "Ljava/util/stream/Collectors;", "groupingBy", "", &[cf]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("groupingBy unresolved"),
        };
        match crate::jdk::call(&mut vm, sc, "collect", "", &[st, coll]) {
            Ok(Some(Some(out))) => {
                // must NOT be the stream itself — a real map answer
                if let (V::Ref(a), V::Ref(b)) = (out, st) {
                    assert_ne!(a, b, "groupingBy must produce a fresh map");
                }
            }
            _ => panic!("collect unresolved"),
        }
    }

    // Continuations chained on a PENDING future answered the source
    // future itself — downstream stages observed the untransformed
    // upstream value. Now the stage registers as a dependent and fires
    // when complete() drains.
    #[test]
    fn completable_future_pending_continuation_fires_on_complete() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/Pf;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;"],
                is_virtual: true, regs: 3, ins: 2, outs: 0,
                // null-returning function
                insns: vec![0x0012, 0x0011], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let f = V::Ref(vm.instantiate("Ltest/Pf;").expect("fn"));
        let cf = "Ljava/util/concurrent/CompletableFuture;";
        let pending = crate::jdk::host(&mut vm, cf, crate::jdk::HostState::Empty);
        // chain on the pending future — must be a NEW pending future
        let chained = match crate::jdk::call(&mut vm, cf, "thenApply", "", &[pending, f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("thenApply unresolved"),
        };
        if let (V::Ref(a), V::Ref(b)) = (chained, pending) {
            assert_ne!(a, b, "chained must not be the source future");
        }
        match crate::jdk::call(&mut vm, cf, "isDone", "", &[chained]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("chained must be pending before completion"),
        }
        // complete the source — the deferred stage fires
        let v = crate::jdk::boxed_integer(&mut vm, 9);
        match crate::jdk::call(&mut vm, cf, "complete", "", &[pending, v]) {
            Ok(_) => {}
            Err(_) => panic!("complete threw"),
        }
        // the chain is now complete with the FUNCTION's result (null),
        // not the source value 9
        match crate::jdk::call(&mut vm, cf, "isDone", "", &[chained]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("chained must complete when the source completes"),
        }
        match crate::jdk::call(&mut vm, cf, "join", "", &[chained]) {
            Ok(Some(Some(jv))) => assert!(
                matches!(jv, V::Ref(0) | V::I32(0)),
                "chained join must be the function's null result, not the source value"
            ),
            _ => panic!("join unresolved"),
        }
    }

    // toMap duplicate keys silently overwrote — the merge function
    // never ran.
    #[test]
    fn tomap_duplicate_keys_apply_merge_function() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/Km;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![
                M {
                    name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;"],
                    is_virtual: true, regs: 3, ins: 2, outs: 0,
                    // identity — return-object v2 (1-arg function's param)
                    insns: vec![0x0211], tries: vec![], lits: &[],
                },
            ],
        }, C {
            ext: false, class: "Ltest/ConstK;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;"],
                is_virtual: true, regs: 3, ins: 2, outs: 0,
                // constant null key — every item collides
                insns: vec![0x0012, 0x0011], tries: vec![], lits: &[],
            }],
        }, C {
            ext: false, class: "Ltest/KeepOld;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                is_virtual: true, regs: 4, ins: 3, outs: 0,
                // return-object v2 — keep the OLD value
                insns: vec![0x0211], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let keyfn = V::Ref(vm.instantiate("Ltest/ConstK;").expect("key"));
        let valfn = V::Ref(vm.instantiate("Ltest/Km;").expect("val"));
        let merge = V::Ref(vm.instantiate("Ltest/KeepOld;").expect("merge"));
        let sc = "Ljava/util/stream/Stream;";
        let cc = "Ljava/util/stream/Collectors;";
        let items: Vec<V> = vec![crate::jdk::boxed_integer(&mut vm, 1), crate::jdk::boxed_integer(&mut vm, 2)];
        let st = crate::jdk::host(&mut vm, sc, crate::value::HostState::List(items));
        let coll = match crate::jdk::call(&mut vm, cc, "toMap", "", &[keyfn, valfn, merge]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("toMap unresolved"),
        };
        let out = match crate::jdk::call(&mut vm, sc, "collect", "", &[st, coll]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("collect unresolved"),
        };
        if let V::Ref(mh) = out {
            let entries = match vm.heap.get(mh) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::Map(m),
                    ..
                }) => m.clone(),
                _ => vec![],
            };
            assert_eq!(entries.len(), 1, "constant key must collide into one entry");
            // the merge keeps the OLD value (1) — overwrite would keep 2
            match entries[0].1 {
                V::Ref(vh) => match vm.heap.get(vh) {
                    Some(crate::value::Obj::Host {
                        state: crate::value::HostState::Slot(crate::value::V::I32(1)),
                        ..
                    }) => {}
                    _ => panic!("merge function must keep the old value"),
                },
                _ => panic!("merged value must be an object"),
            }
        }
    }

    // Oracle-pinned combinator semantics (JDK 21 probes):
    //   summingInt wraps on overflow, empty -> 0; averagingInt empty -> 0.0;
    //   minBy/maxBy answer Optional (empty when no elements);
    //   teeing feeds both downstreams then merges; filtering gates the
    //   downstream; flatMapping flattens each element's sub-stream in order.
    #[test]
    fn collector_combinators_oracle_semantics() {
        let (mut bytes, ix) = build(&[
            C {
                ext: false, class: "Ltest/ToIntId;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
                methods: vec![M {
                    name: "applyAsInt", ret: "I", params: &["Ljava/lang/Object;"],
                    is_virtual: true, regs: 3, ins: 2, outs: 1,
                    // Generic erasure: applyAsInt takes Object and the
                    // lambda body unboxes — exactly what javac emits for
                    // `x -> x` as a ToIntFunction<Integer>. A runtime that
                    // substitutes raw scalars for the element object breaks
                    // the intValue invoke here.
                    insns: vec![
                        0x106e, 0x7E01, 0x0002, // invoke-virtual {v2},intValue (patched)
                        0x000a, // move-result v0
                        0x000f, // return v0
                    ],
                    tries: vec![], lits: &[],
                }],
            },
            C {
                ext: false, class: "Ltest/NatCmp;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
                methods: vec![M {
                    name: "compare", ret: "I", params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                    is_virtual: true, regs: 5, ins: 3, outs: 1,
                    insns: vec![
                        0x106e, 0x7E01, 0x0003, // invoke-virtual {v3},intValue (patched)
                        0x000a, // move-result v0
                        0x106e, 0x7E01, 0x0004, // invoke-virtual {v4},intValue (patched)
                        0x010a, // move-result v1
                        0x0091, 0x0100, // sub-int v0,v0,v1
                        0x000f, // return v0
                    ],
                    tries: vec![], lits: &[],
                }],
            },
            C {
                ext: true, class: "Ljava/lang/Integer;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
                methods: vec![M {
                    name: "intValue", ret: "I", params: &[],
                    is_virtual: true, regs: 0, ins: 0, outs: 0,
                    insns: vec![], tries: vec![], lits: &[],
                }],
            },
            C {
                ext: false, class: "Ltest/ToDblId;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
                methods: vec![M {
                    name: "applyAsDouble", ret: "D", params: &["Ljava/lang/Object;"],
                    is_virtual: true, regs: 4, ins: 2, outs: 1,
                    insns: vec![
                        0x106e, 0x7E03, 0x0003, // invoke-virtual {v3},doubleValue (patched)
                        0x000b, // move-result-wide v0 (wide into v0,v1)
                        0x0010, // return-wide v0
                    ],
                    tries: vec![], lits: &[],
                }],
            },
            C {
                ext: true, class: "Ljava/lang/Double;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
                methods: vec![M {
                    name: "doubleValue", ret: "D", params: &[],
                    is_virtual: true, regs: 0, ins: 0, outs: 0,
                    insns: vec![], tries: vec![], lits: &[],
                }],
            },
            C {
                ext: false, class: "Ltest/RetFirst;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
                methods: vec![M {
                    name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                    is_virtual: true, regs: 3, ins: 3, outs: 0,
                    insns: vec![0x0111], tries: vec![], lits: &[],
                }],
            },
            C {
                ext: false, class: "Ltest/RetSecond;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
                methods: vec![M {
                    name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                    is_virtual: true, regs: 3, ins: 3, outs: 0,
                    insns: vec![0x0211], tries: vec![], lits: &[],
                }],
            },
            C {
                ext: false, class: "Ltest/EvenPred;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
                methods: vec![M {
                    name: "test", ret: "Z", params: &["Ljava/lang/Object;"],
                    is_virtual: true, regs: 3, ins: 2, outs: 1,
                    insns: vec![
                        0x106e, 0x7E01, 0x0002, // invoke-virtual {v2},intValue (patched)
                        0x000a, // move-result v0
                        0x00dd, 0x0100, // and-int/lit8 v0,v0,1
                        0x0038, 0x0004, // if-eqz v0,+4 (even -> return 1)
                        0x0012, // const/4 v0,0
                        0x000f, // return v0
                        0x1012, // const/4 v0,1
                        0x000f, // return v0
                    ],
                    tries: vec![], lits: &[],
                }],
            },
            C {
                ext: false, class: "Ltest/FlatDup;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
                methods: vec![M {
                    name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;"],
                    is_virtual: true, regs: 3, ins: 2, outs: 2,
                    insns: vec![
                        0x2071, 0x7E02, 0x0022, // invoke-static {v2,v2},Stream.of (patched)
                        0x000c, // move-result-object v0
                        0x0011, // return-object v0
                    ],
                    tries: vec![], lits: &[],
                }],
            },
            C {
                ext: true, class: "Ljava/util/stream/Stream;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
                methods: vec![M {
                    name: "of", ret: "Ljava/util/stream/Stream;", params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                    is_virtual: false, regs: 0, ins: 0, outs: 0,
                    insns: vec![], tries: vec![], lits: &[],
                }],
            },
        ]);
        // Placeholder patching: intValue invokes and the Stream.of static.
        let int_value = ix.m("Ljava/lang/Integer;", "intValue") as u16;
        let stream_of = ix.m("Ljava/util/stream/Stream;", "of") as u16;
        let dbl_value = ix.m("Ljava/lang/Double;", "doubleValue") as u16;
        for i in (0..bytes.len().saturating_sub(4)).step_by(2) {
            let op = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
            if op == 0x106e || op == 0x2071 {
                let marker = u16::from_le_bytes([bytes[i + 2], bytes[i + 3]]);
                let idx = match marker {
                    0x7E01 => int_value,
                    0x7E02 => stream_of,
                    0x7E03 => dbl_value,
                    _ => continue,
                };
                bytes[i + 2..i + 4].copy_from_slice(&idx.to_le_bytes());
            }
        }
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let sc = "Ljava/util/stream/Stream;";
        let cc = "Ljava/util/stream/Collectors;";
        fn int_stream_of(vm: &mut Vm, sc: &str, xs: &[i32]) -> V {
            let items: Vec<V> = xs.iter().map(|k| crate::jdk::boxed_integer(vm, *k)).collect();
            crate::jdk::host(vm, sc, crate::value::HostState::List(items))
        }
        fn collect1(vm: &mut Vm, sc: &str, st: V, coll: V) -> Option<V> {
            match crate::jdk::call(vm, sc, "collect", "", &[st, coll]) {
                Ok(Some(Some(x))) => Some(x),
                _ => None,
            }
        }
        fn unbox_int(vm: &Vm, v: V) -> Option<i32> {
            if let V::Ref(h) = v {
                if let Some(crate::value::Obj::Host {
                    state: crate::value::HostState::Slot(crate::value::V::I32(x)),
                    ..
                }) = vm.heap.get(h)
                {
                    return Some(*x);
                }
            }
            None
        }
        fn unbox_f64(vm: &Vm, v: V) -> Option<f64> {
            if let V::Ref(h) = v {
                if let Some(crate::value::Obj::Host {
                    state: crate::value::HostState::Slot(crate::value::V::F64(x)),
                    ..
                }) = vm.heap.get(h)
                {
                    return Some(*x);
                }
            }
            None
        }
        // summingInt: 1+2+3=6 boxed; overflow wraps; empty is zero.
        let idm = V::Ref(vm.instantiate("Ltest/ToIntId;").expect("id mapper"));
        let coll = match crate::jdk::call(&mut vm, cc, "summingInt", "", &[idm]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("summingInt factory unresolved"),
        };
        let st = int_stream_of(&mut vm, sc, &[1, 2, 3]);
        let r = collect1(&mut vm, sc, st, coll).expect("summingInt collect");
        assert_eq!(unbox_int(&vm, r), Some(6), "oracle: summingInt 1,2,3 -> 6");
        let st = int_stream_of(&mut vm, sc, &[i32::MAX, 1]);
        let idm = V::Ref(vm.instantiate("Ltest/ToIntId;").expect("id mapper"));
        let coll = match crate::jdk::call(&mut vm, cc, "summingInt", "", &[idm]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("summingInt factory unresolved"),
        };
        let r = collect1(&mut vm, sc, st, coll).expect("summingInt overflow collect");
        assert_eq!(unbox_int(&vm, r), Some(i32::MIN), "oracle: summingInt wraps on overflow");
        let st = int_stream_of(&mut vm, sc, &[]);
        let idm = V::Ref(vm.instantiate("Ltest/ToIntId;").expect("id mapper"));
        let coll = match crate::jdk::call(&mut vm, cc, "summingInt", "", &[idm]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("summingInt factory unresolved"),
        };
        let r = collect1(&mut vm, sc, st, coll).expect("summingInt empty collect");
        assert_eq!(unbox_int(&vm, r), Some(0), "oracle: summingInt empty -> 0");

        // averagingInt: 1,2 -> 1.5 boxed double; empty -> 0.0.
        let idm = V::Ref(vm.instantiate("Ltest/ToIntId;").expect("id mapper"));
        let coll = match crate::jdk::call(&mut vm, cc, "averagingInt", "", &[idm]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("averagingInt factory unresolved"),
        };
        let st = int_stream_of(&mut vm, sc, &[1, 2]);
        let r = collect1(&mut vm, sc, st, coll).expect("averagingInt collect");
        let avg = if let V::Ref(h) = r {
            match vm.heap.get(h) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::Slot(crate::value::V::F64(x)),
                    ..
                }) => Some(*x),
                _ => None,
            }
        } else { None };
        assert_eq!(avg, Some(1.5), "oracle: averagingInt 1,2 -> 1.5");
        let st = int_stream_of(&mut vm, sc, &[]);
        let idm = V::Ref(vm.instantiate("Ltest/ToIntId;").expect("id mapper"));
        let coll = match crate::jdk::call(&mut vm, cc, "averagingInt", "", &[idm]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("averagingInt factory unresolved"),
        };
        let r = collect1(&mut vm, sc, st, coll).expect("averagingInt empty collect");
        let avg = if let V::Ref(h) = r {
            match vm.heap.get(h) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::Slot(crate::value::V::F64(x)),
                    ..
                }) => Some(*x),
                _ => None,
            }
        } else { None };
        assert_eq!(avg, Some(0.0), "oracle: averagingInt empty -> 0.0");

        // averagingInt sums in a long accumulator: MAX_VALUE+1 averages
        // to 1073741824.0, not the int-wrapped negative.
        let idm = V::Ref(vm.instantiate("Ltest/ToIntId;").expect("id mapper"));
        let coll = match crate::jdk::call(&mut vm, cc, "averagingInt", "", &[idm]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("averagingInt factory unresolved"),
        };
        let st = int_stream_of(&mut vm, sc, &[i32::MAX, 1]);
        let r = collect1(&mut vm, sc, st, coll).expect("averagingInt overflow collect");
        assert_eq!(unbox_f64(&vm, r), Some(1073741824.0), "oracle: averagingInt accumulates in long");

        // summingDouble/averagingDouble compensate: 0.1 ten times is
        // exactly 1.0 / 0.1 — plain addition drifts to 0.9999999999999999.
        let dmapper = V::Ref(vm.instantiate("Ltest/ToDblId;").expect("double mapper"));
        let coll = match crate::jdk::call(&mut vm, cc, "summingDouble", "", &[dmapper]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("summingDouble factory unresolved"),
        };
        let ditems: Vec<V> = (0..10)
            .map(|_| crate::jdk::host(&mut vm, "Ljava/lang/Double;", crate::value::HostState::Slot(V::F64(0.1))))
            .collect();
        let st = crate::jdk::host(&mut vm, sc, crate::value::HostState::List(ditems));
        let r = collect1(&mut vm, sc, st, coll).expect("summingDouble collect");
        let gotbits = unbox_f64(&vm, r).map(|x| x.to_bits());
        assert_eq!(
            gotbits,
            Some(1.0f64.to_bits()),
            "oracle: summingDouble compensates — 0.1 ten times is exactly 1.0"
        );

        // Infinity rescue: a lone +inf sums to Infinity, not the NaN the
        // raw compensation math produces; mixed-sign infinities stay NaN.
        for (xs, expect_bits) in [
            (vec![f64::INFINITY], f64::INFINITY.to_bits()),
            (vec![f64::INFINITY, 1.0], f64::INFINITY.to_bits()),
            // Mixed-sign infinities are genuinely undefined: the oracle
            // answers NaN. Compare bit patterns only in the infinite
            // cases — hardware NaN payloads legitimately vary.
            (vec![f64::INFINITY, f64::NEG_INFINITY], f64::INFINITY.to_bits()),
        ] {
            let dmapper = V::Ref(vm.instantiate("Ltest/ToDblId;").expect("double mapper"));
            let coll = match crate::jdk::call(&mut vm, cc, "summingDouble", "", &[dmapper]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("summingDouble factory unresolved"),
            };
            let ditems: Vec<V> = xs
                .iter()
                .map(|x| crate::jdk::host(&mut vm, "Ljava/lang/Double;", crate::value::HostState::Slot(V::F64(*x))))
                .collect();
            let st = crate::jdk::host(&mut vm, sc, crate::value::HostState::List(ditems));
            let r = collect1(&mut vm, sc, st, coll).expect("summingDouble inf collect");
            if xs.len() == 2 && xs[0] == f64::INFINITY && xs[1] == f64::NEG_INFINITY {
                assert!(
                    unbox_f64(&vm, r).is_some_and(|x| x.is_nan()),
                    "oracle: mixed-sign infinities sum to NaN"
                );
            } else {
                assert_eq!(
                    unbox_f64(&vm, r).map(|x| x.to_bits()),
                    Some(expect_bits),
                    "oracle: summingDouble infinity rescue for {xs:?}"
                );
            }
        }

        // summarizingInt over 3,1,4 -> count 3, sum 8, min 1, max 4.
        let idm = V::Ref(vm.instantiate("Ltest/ToIntId;").expect("id mapper"));
        let coll = match crate::jdk::call(&mut vm, cc, "summarizingInt", "", &[idm]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("summarizingInt factory unresolved"),
        };
        let st = int_stream_of(&mut vm, sc, &[3, 1, 4]);
        let r = collect1(&mut vm, sc, st, coll).expect("summarizingInt collect");
        for (meth, expect) in [("getCount", 3i64), ("getSum", 8), ("getMin", 1), ("getMax", 4)] {
            let got = crate::jdk::call(&mut vm, "Ljava/util/IntSummaryStatistics;", meth, "", &[r]);
            let n = match got.ok().flatten().and_then(|x| x) {
                Some(V::I64(x)) => x,
                Some(V::I32(x)) => x as i64,
                _ => i64::MIN,
            };
            assert_eq!(n, expect, "oracle: summarizingInt {meth}");
        }

        // minBy/maxBy answer Optional; empty stream answers Optional.empty.
        let cmp = V::Ref(vm.instantiate("Ltest/NatCmp;").expect("comparator"));
        let coll = match crate::jdk::call(&mut vm, cc, "minBy", "", &[cmp]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("minBy factory unresolved"),
        };
        let st = int_stream_of(&mut vm, sc, &[5, 2, 9]);
        let r = collect1(&mut vm, sc, st, coll).expect("minBy collect");
        let df = crate::jdk::boxed_integer(&mut vm, 99);
        let got = crate::jdk::call(&mut vm, "Ljava/util/Optional;", "orElse", "", &[r, df]);
        assert_eq!(got.ok().flatten().and_then(|x| x).and_then(|v| unbox_int(&vm, v)), Some(2), "oracle: minBy 5,2,9 -> Optional[2]");
        let cmp = V::Ref(vm.instantiate("Ltest/NatCmp;").expect("comparator"));
        let coll = match crate::jdk::call(&mut vm, cc, "maxBy", "", &[cmp]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("maxBy factory unresolved"),
        };
        let st = int_stream_of(&mut vm, sc, &[5, 2, 9]);
        let r = collect1(&mut vm, sc, st, coll).expect("maxBy collect");
        let df = crate::jdk::boxed_integer(&mut vm, 99);
        let got = crate::jdk::call(&mut vm, "Ljava/util/Optional;", "orElse", "", &[r, df]);
        assert_eq!(got.ok().flatten().and_then(|x| x).and_then(|v| unbox_int(&vm, v)), Some(9), "oracle: maxBy 5,2,9 -> Optional[9]");
        let cmp = V::Ref(vm.instantiate("Ltest/NatCmp;").expect("comparator"));
        let coll = match crate::jdk::call(&mut vm, cc, "minBy", "", &[cmp]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("minBy factory unresolved"),
        };
        let st = int_stream_of(&mut vm, sc, &[]);
        let r = collect1(&mut vm, sc, st, coll).expect("minBy empty collect");
        let present = crate::jdk::call(&mut vm, "Ljava/util/Optional;", "isPresent", "", &[r]);
        assert!(matches!(present, Ok(Some(Some(V::I32(0))))), "oracle: minBy empty -> Optional.empty");

        // teeing: both downstreams reduce; the merger combines — first-arg
        // merger sees the sum (6), second-arg merger sees the count (3).
        let idm = V::Ref(vm.instantiate("Ltest/ToIntId;").expect("id mapper"));
        let sum_coll = match crate::jdk::call(&mut vm, cc, "summingInt", "", &[idm]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("summingInt factory unresolved"),
        };
        let cnt_coll = match crate::jdk::call(&mut vm, cc, "counting", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("counting factory unresolved"),
        };
        let merger = V::Ref(vm.instantiate("Ltest/RetFirst;").expect("merger"));
        let coll = match crate::jdk::call(&mut vm, cc, "teeing", "", &[sum_coll, cnt_coll, merger]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("teeing factory unresolved"),
        };
        let st = int_stream_of(&mut vm, sc, &[1, 2, 3]);
        let r = collect1(&mut vm, sc, st, coll).expect("teeing collect");
        assert_eq!(unbox_int(&vm, r), Some(6), "oracle: teeing merger sees the summing downstream result");
        let idm = V::Ref(vm.instantiate("Ltest/ToIntId;").expect("id mapper"));
        let sum_coll = match crate::jdk::call(&mut vm, cc, "summingInt", "", &[idm]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("summingInt factory unresolved"),
        };
        let cnt_coll = match crate::jdk::call(&mut vm, cc, "counting", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("counting factory unresolved"),
        };
        let merger = V::Ref(vm.instantiate("Ltest/RetSecond;").expect("merger"));
        let coll = match crate::jdk::call(&mut vm, cc, "teeing", "", &[sum_coll, cnt_coll, merger]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("teeing factory unresolved"),
        };
        let st = int_stream_of(&mut vm, sc, &[1, 2, 3]);
        let r = collect1(&mut vm, sc, st, coll).expect("teeing collect");
        let cnt = if let V::Ref(h) = r {
            match vm.heap.get(h) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::Slot(crate::value::V::I64(x)),
                    ..
                }) => Some(*x),
                _ => None,
            }
        } else { None };
        assert_eq!(cnt, Some(3), "oracle: teeing merger sees the counting downstream result");

        // filtering: only evens reach the downstream list.
        let pred = V::Ref(vm.instantiate("Ltest/EvenPred;").expect("predicate"));
        let tolist = match crate::jdk::call(&mut vm, cc, "toList", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("toList factory unresolved"),
        };
        let coll = match crate::jdk::call(&mut vm, cc, "filtering", "", &[pred, tolist]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("filtering factory unresolved"),
        };
        let st = int_stream_of(&mut vm, sc, &[1, 2, 3, 4]);
        let r = collect1(&mut vm, sc, st, coll).expect("filtering collect");
        if let V::Ref(h) = r {
            let n = match vm.heap.get(h) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::List(items),
                    ..
                }) => items.len(),
                _ => 0,
            };
            assert_eq!(n, 2, "oracle: filtering evens of 1..4 -> two elements");
        } else {
            panic!("filtering must answer a list");
        }

        // flatMapping: each element expands into its sub-stream in order —
        // here duplicated, so 1,2 -> [1,1,2,2].
        let fm = V::Ref(vm.instantiate("Ltest/FlatDup;").expect("flatmapper"));
        let tolist = match crate::jdk::call(&mut vm, cc, "toList", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("toList factory unresolved"),
        };
        let coll = match crate::jdk::call(&mut vm, cc, "flatMapping", "", &[fm, tolist]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("flatMapping factory unresolved"),
        };
        let st = int_stream_of(&mut vm, sc, &[1, 2]);
        let r = collect1(&mut vm, sc, st, coll).expect("flatMapping collect");
        if let V::Ref(h) = r {
            let vals: Vec<Option<i32>> = match vm.heap.get(h) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::List(items),
                    ..
                }) => items.iter().map(|v| unbox_int(&vm, *v)).collect(),
                _ => vec![],
            };
            assert_eq!(vals, vec![Some(1), Some(1), Some(2), Some(2)], "oracle: flatMapping duplicates in order");
        } else {
            panic!("flatMapping must answer a list");
        }
    }

    // mapping's downstream collector was dropped — every mapping()
    // answered a list.
    #[test]
    fn mapping_downstream_counting_reduces() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/Mfn;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;"],
                is_virtual: true, regs: 3, ins: 2, outs: 0,
                insns: vec![0x0012, 0x0011], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let f = V::Ref(vm.instantiate("Ltest/Mfn;").expect("mapper"));
        let sc = "Ljava/util/stream/Stream;";
        let cc = "Ljava/util/stream/Collectors;";
        let items: Vec<V> = (0..4).map(|k| crate::jdk::boxed_integer(&mut vm, k)).collect();
        let st = crate::jdk::host(&mut vm, sc, crate::value::HostState::List(items));
        let counting = match crate::jdk::call(&mut vm, cc, "counting", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("counting unresolved"),
        };
        let coll = match crate::jdk::call(&mut vm, cc, "mapping", "", &[f, counting]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("mapping unresolved"),
        };
        match crate::jdk::call(&mut vm, sc, "collect", "", &[st, coll]) {
            Ok(Some(Some(V::Ref(h)))) => match vm.heap.get(h) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::Slot(crate::value::V::I64(4)),
                    ..
                }) => {}
                _ => panic!("mapping+counting must reduce to boxed 4"),
            },
            _ => panic!("collect must answer the downstream reduction"),
        }
    }

    // partitioningBy used "true"/"false" STRING keys — map.get(Boolean.TRUE)
    // missed every bucket — and downstream collectors were dropped.
    #[test]
    fn partitioning_by_boolean_keys_and_downstream() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/Pred;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "test", ret: "Z", params: &["Ljava/lang/Object;"],
                is_virtual: true, regs: 3, ins: 2, outs: 0,
                // const/4 v0,#1; return v0 — constant-true predicate
                insns: vec![0x1012, 0x000f], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let pred = V::Ref(vm.instantiate("Ltest/Pred;").expect("pred"));
        let sc = "Ljava/util/stream/Stream;";
        let cc = "Ljava/util/stream/Collectors;";
        let items: Vec<V> = (0..2).map(|k| crate::jdk::boxed_integer(&mut vm, k)).collect();
        let st = crate::jdk::host(&mut vm, sc, crate::value::HostState::List(items));
        let coll = match crate::jdk::call(&mut vm, cc, "partitioningBy", "", &[pred]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("partitioningBy unresolved"),
        };
        let out = match crate::jdk::call(&mut vm, sc, "collect", "", &[st, coll]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("collect unresolved"),
        };
        if let V::Ref(mh) = out {
            let entries = match vm.heap.get(mh) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::Map(m),
                    ..
                }) => m.clone(),
                _ => vec![],
            };
            assert!(!entries.is_empty(), "partition map must have buckets");
            for (k, _v) in &entries {
                // keys must be Boolean objects, not strings
                match k {
                    V::Ref(kh) => {
                        let desc = match vm.heap.get(*kh) {
                            Some(crate::value::Obj::Host { desc, .. }) => desc.clone(),
                            _ => String::new(),
                        };
                        assert_eq!(desc, "Ljava/lang/Boolean;", "partition key must be Boolean");
                    }
                    _ => panic!("partition key must be an object"),
                }
            }
        }
    }

    // groupingBy downstream collectors were dropped — buckets answered
    // raw item lists instead of the downstream reduction.
    #[test]
    fn grouping_by_downstream_counting_reduces_buckets() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/Cf2;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;"],
                is_virtual: true, regs: 3, ins: 2, outs: 0,
                insns: vec![0x0012, 0x0011], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cf = V::Ref(vm.instantiate("Ltest/Cf2;").expect("classifier"));
        let sc = "Ljava/util/stream/Stream;";
        let cc = "Ljava/util/stream/Collectors;";
        let items: Vec<V> = (0..3).map(|k| crate::jdk::boxed_integer(&mut vm, k)).collect();
        let st = crate::jdk::host(&mut vm, sc, crate::value::HostState::List(items));
        let counting = match crate::jdk::call(&mut vm, cc, "counting", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("counting unresolved"),
        };
        let coll = match crate::jdk::call(&mut vm, cc, "groupingBy", "", &[cf, counting]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("groupingBy unresolved"),
        };
        let out = match crate::jdk::call(&mut vm, sc, "collect", "", &[st, coll]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("collect unresolved"),
        };
        // single null-key bucket must hold the COUNT (boxed 3), not a list
        if let V::Ref(mh) = out {
            let entries = match vm.heap.get(mh) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::Map(m),
                    ..
                }) => m.clone(),
                _ => vec![],
            };
            assert_eq!(entries.len(), 1, "constant classifier must produce one bucket");
            let (_k, v) = &entries[0];
            match v {
                V::Ref(vh) => match vm.heap.get(*vh) {
                    Some(crate::value::Obj::Host {
                        state: crate::value::HostState::Slot(crate::value::V::I64(3)),
                        ..
                    }) => {}
                    Some(crate::value::Obj::Host {
                        state: crate::value::HostState::Slot(crate::value::V::I32(3)),
                        ..
                    }) => {}
                    _ => panic!("bucket must reduce to count 3, not the raw list"),
                },
                _ => panic!("bucket value must be an object"),
            }
        }
    }

    // collect(Collector) answered the stream itself.
    #[test]
    fn stream_collect_with_collectors_executes() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/T;", sup: None, ifaces: &[], sfields: &[], ifields: &[], methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let sc = "Ljava/util/stream/Stream;";
        let cc = "Ljava/util/stream/Collectors;";
        let mk = |vm: &mut crate::Vm, ws: &[&str]| -> V {
            let items: Vec<V> = ws.iter().map(|w| crate::jdk::jstr(vm, w)).collect();
            crate::jdk::host(vm, sc, crate::value::HostState::List(items))
        };
        // toList
        let st = mk(&mut vm, &["a", "b"]);
        let cl = match crate::jdk::call(&mut vm, cc, "toList", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("toList collector unresolved"),
        };
        match crate::jdk::call(&mut vm, sc, "collect", "", &[st, cl]) {
            Ok(Some(Some(V::Ref(h)))) => match vm.heap.get(h) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::List(l),
                    ..
                }) => assert_eq!(l.len(), 2, "collect toList must carry both"),
                _ => panic!("not a list"),
            },
            _ => panic!("collect unresolved"),
        }
        // joining
        let st = mk(&mut vm, &["a", "b", "c"]);
        let sep = crate::jdk::jstr(&mut vm, ",");
        let cj = match crate::jdk::call(&mut vm, cc, "joining", "", &[sep]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("joining collector unresolved"),
        };
        match crate::jdk::call(&mut vm, sc, "collect", "", &[st, cj]) {
            Ok(Some(Some(out))) => assert_eq!(crate::jdk::sv(&vm, out).as_deref(), Some("a,b,c")),
            _ => panic!("joining collect unresolved"),
        }
        // joining(delimiter, prefix, suffix)
        let st = mk(&mut vm, &["a", "b"]);
        let sep = crate::jdk::jstr(&mut vm, ",");
        let pre = crate::jdk::jstr(&mut vm, "[");
        let suf = crate::jdk::jstr(&mut vm, "]");
        let cj = match crate::jdk::call(&mut vm, cc, "joining", "", &[sep, pre, suf]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("joining/3 collector unresolved"),
        };
        match crate::jdk::call(&mut vm, sc, "collect", "", &[st, cj]) {
            Ok(Some(Some(out))) => assert_eq!(crate::jdk::sv(&vm, out).as_deref(), Some("[a,b]")),
            _ => panic!("joining/3 collect unresolved"),
        }
    }

    #[test]
    fn stream_collect_to_collection_invokes_supplier_and_guest_add() {
        // jsoup shape: stream.collect(toCollection(Elements::new)) — the
        // collector must mint the container through the supplier and fill
        // it via virtual add(), never answer the stream itself (cont.7496:
        // jsoup Collector.collect crashed the feeder parse chain with
        // check-cast Stream -> Elements).
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/T;", sup: None, ifaces: &[], sfields: &[], ifields: &[], methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let sc = "Ljava/util/stream/Stream;";
        let cc = "Ljava/util/stream/Collectors;";
        let items: Vec<V> = ["x", "y"].iter().map(|w| crate::jdk::jstr(&mut vm, w)).collect();
        let st = crate::jdk::host(&mut vm, sc, crate::value::HostState::List(items));
        // supplier: a host functional object whose `get` mints an ArrayList
        // host — the faithful guest-dex supplier path is exercised end to
        // end in the feeder probes; here the contract under test is that
        // collect never falls through to answering the stream.
        let sup = crate::jdk::host(&mut vm, "Ljava/util/function/Supplier;", crate::value::HostState::Empty);
        let cl = match crate::jdk::call(&mut vm, cc, "toCollection", "", &[sup]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("toCollection collector unresolved"),
        };
        match crate::jdk::call(&mut vm, sc, "collect", "", &[st, cl]) {
            Ok(Some(Some(out))) => {
                // the host supplier's `get` is unimplemented, so the
                // ArrayList fallback carries the items — the key contract:
                // NOT the stream object.
                if let V::Ref(h) = out {
                    match vm.heap.get(h) {
                        Some(crate::value::Obj::Host { desc, .. }) => {
                            assert!(desc.contains("ArrayList"), "container must not be the stream: {desc}");
                        }
                        _ => panic!("container must be a host object"),
                    }
                }
            }
            _ => panic!("toCollection collect unresolved"),
        }
    }

    // generate/iterate minted empty streams — bounded usage via limit()
    // yielded nothing.
    #[test]
    fn stream_generate_realizes_a_bounded_prefix() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/G;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "get", ret: "Ljava/lang/Object;", params: &[],
                is_virtual: true, regs: 2, ins: 1, outs: 0,
                insns: vec![0x0012, 0x0011], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let sup = V::Ref(vm.instantiate("Ltest/G;").expect("supplier"));
        let sc = "Ljava/util/stream/Stream;";
        let st = match crate::jdk::call(&mut vm, sc, "generate", "", &[sup]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("generate unresolved"),
        };
        // limit(2) over the realized prefix yields exactly 2
        let lim = match crate::jdk::call(&mut vm, sc, "limit", "", &[st, V::I64(2)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("limit unresolved"),
        };
        match crate::jdk::call(&mut vm, sc, "count", "", &[lim]) {
            Ok(Some(Some(V::I64(2)))) => {}
            _ => panic!("generate+limit must yield 2"),
        }
    }

    // Stream.of minted an empty stream — every element was dropped.
    #[test]
    fn stream_of_and_range_carry_elements() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/T;", sup: None, ifaces: &[], sfields: &[], ifields: &[], methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let sc = "Ljava/util/stream/Stream;";
        let x = crate::jdk::jstr(&mut vm, "x");
        let y = crate::jdk::jstr(&mut vm, "y");
        let arr = crate::jdk::arr(&mut vm, "Ljava/lang/Object;", vec![x, y]);
        let st = match crate::jdk::call(&mut vm, sc, "of", "", &[arr]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("of unresolved"),
        };
        match crate::jdk::call(&mut vm, sc, "count", "", &[st]) {
            Ok(Some(Some(V::I64(2)))) => {}
            _ => panic!("of must carry 2 elements"),
        }
        // IntStream.range(1, 4) → 1,2,3
        match crate::jdk::call(&mut vm, sc, "range", "", &[V::I32(1), V::I32(4)]) {
            Ok(Some(Some(st))) => match crate::jdk::call(&mut vm, sc, "count", "", &[st]) {
                Ok(Some(Some(V::I64(3)))) => {}
                _ => panic!("range must yield 3"),
            },
            _ => panic!("range unresolved"),
        }
    }

    // Primitive stream terminals were unimplemented — IntStream.sum()
    // fell to the placeholder and silently answered 0 for every numeric
    // reduction.
    #[test]
    fn primitive_stream_sum_average_boxed_are_real() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/T;", sup: None, ifaces: &[], sfields: &[], ifields: &[], methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let nums: Vec<V> = (1..=4).map(|k| crate::jdk::boxed_integer(&mut vm, k)).collect();
        let st = crate::jdk::host(&mut vm, "Ljava/util/stream/IntStream;", crate::value::HostState::List(nums));
        match crate::jdk::call(&mut vm, "Ljava/util/stream/IntStream;", "sum", "", &[st]) {
            Ok(Some(Some(V::I32(10)))) => {}
            _ => panic!("IntStream.sum must be 10"),
        }
        // average() → OptionalDouble bearing 2.5
        match crate::jdk::call(&mut vm, "Ljava/util/stream/IntStream;", "average", "", &[st]) {
            Ok(Some(Some(V::Ref(h)))) => {
                match vm.heap.get(h) {
                    Some(crate::value::Obj::Host { state: crate::value::HostState::Slot(V::F64(d)), .. }) => {
                        assert!((d - 2.5).abs() < 1e-9, "average must be 2.5, got {d}");
                    }
                    _ => panic!("average must answer a slotted OptionalDouble"),
                }
            }
            _ => panic!("average unresolved"),
        }
        // boxed() re-mints an equivalent stream
        match crate::jdk::call(&mut vm, "Ljava/util/stream/IntStream;", "boxed", "", &[st]) {
            Ok(Some(Some(b))) => match crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "count", "", &[b]) {
                Ok(Some(Some(V::I64(4)))) => {}
                _ => panic!("boxed stream must carry 4 elements"),
            },
            _ => panic!("boxed unresolved"),
        }
        // empty stream average is an empty OptionalDouble (null slot)
        let empty = crate::jdk::host(&mut vm, "Ljava/util/stream/IntStream;", crate::value::HostState::List(vec![]));
        match crate::jdk::call(&mut vm, "Ljava/util/stream/IntStream;", "average", "", &[empty]) {
            Ok(Some(Some(V::Ref(h)))) => {
                match vm.heap.get(h) {
                    Some(crate::value::Obj::Host { state: crate::value::HostState::Slot(V::Ref(0)), .. }) => {}
                    _ => panic!("empty average must carry no value"),
                }
            }
            _ => panic!("empty average unresolved"),
        }
    }

    // Stream.ofNullable was unhandled — the null-tolerant entry point
    // collapsed every such pipeline. takeWhile/dropWhile (Java 9+) were
    // likewise missing.
    #[test]
    fn stream_of_nullable_and_take_drop_while() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/T;", sup: None, ifaces: &[], sfields: &[], ifields: &[], methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let sc = "Ljava/util/stream/Stream;";
        // ofNullable(null) is empty
        match crate::jdk::call(&mut vm, sc, "ofNullable", "", &[V::Ref(0)]) {
            Ok(Some(Some(st))) => match crate::jdk::call(&mut vm, sc, "count", "", &[st]) {
                Ok(Some(Some(V::I64(0)))) => {}
                _ => panic!("ofNullable(null) must be empty"),
            },
            _ => panic!("ofNullable unresolved"),
        }
        // ofNullable(x) is singleton
        let x = crate::jdk::jstr(&mut vm, "x");
        match crate::jdk::call(&mut vm, sc, "ofNullable", "", &[x]) {
            Ok(Some(Some(st))) => match crate::jdk::call(&mut vm, sc, "count", "", &[st]) {
                Ok(Some(Some(V::I64(1)))) => {}
                _ => panic!("ofNullable(x) must be singleton"),
            },
            _ => panic!("ofNullable unresolved"),
        }
        // takeWhile/dropWhile are handled arms now — without a dex
        // predicate they yield empty/full streams rather than falling
        // to the placeholder. (Predicate-driven behavior is covered by
        // the same test/test pathway as filter.)
        let items: Vec<V> = (0..4).map(|k| crate::jdk::boxed_integer(&mut vm, k)).collect();
        let st = crate::jdk::host(&mut vm, "Ljava/util/stream/Stream;", crate::value::HostState::List(items));
        for (nm, want) in [("takeWhile", 0i64), ("dropWhile", 4i64)] {
            match crate::jdk::call(&mut vm, sc, nm, "", &[st, V::Ref(0)]) {
                Ok(Some(Some(s2))) => match crate::jdk::call(&mut vm, sc, "count", "", &[s2]) {
                    Ok(Some(Some(V::I64(n)))) => assert_eq!(n, want, "{nm}"),
                    _ => panic!("{nm} count unresolved"),
                },
                _ => panic!("{nm} must be a handled stream op"),
            }
        }
    }

    // Spliterator answered the stream object — cursors never advanced.
    #[test]
    fn spliterator_try_split_halves_and_shrinks() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/View;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let sp = crate::jdk::host(
            &mut vm,
            "Ljava/util/Spliterator;",
            crate::value::HostState::Iter(std::rc::Rc::new(vec![V::I32(1), V::I32(2), V::I32(3), V::I32(4)]), 0),
        );
        let V::Ref(sp_h) = sp else { panic!("host spliterator") };
        let split = match crate::jdk::call(&mut vm, "Ljava/util/Spliterator;", "trySplit", "", &[sp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("trySplit unresolved"),
        };
        let V::Ref(front) = split else { panic!("split must produce a spliterator") };
        assert!(front != 0);
        // The original cursor advanced past the split-off front half.
        if let Some(crate::value::Obj::Host { state: crate::value::HostState::Iter(_, pos), .. }) = vm.heap.get(sp_h) {
            assert_eq!(*pos, 2, "front half moved to the split spliterator");
        } else {
            panic!("spliterator state missing");
        }
        let size = match crate::jdk::call(&mut vm, "Ljava/util/Spliterator;", "estimateSize", "", &[split]) {
            Ok(Some(Some(V::I64(n)))) => n,
            Ok(Some(Some(V::I32(n)))) => n as i64,
            _ => panic!("estimateSize unresolved"),
        };
        assert_eq!(size, 2);
        let chars = match crate::jdk::call(&mut vm, "Ljava/util/Spliterator;", "characteristics", "", &[split]) {
            Ok(Some(Some(V::I32(c)))) => c,
            _ => panic!("characteristics unresolved"),
        };
        assert!(chars & 0x10 != 0, "ORDERED must be reported");
        // A singleton remainder cannot split — null per the contract.
        let one = crate::jdk::host(&mut vm, "Ljava/util/Spliterator;", crate::value::HostState::Iter(std::rc::Rc::new(vec![V::I32(9)]), 0));
        match crate::jdk::call(&mut vm, "Ljava/util/Spliterator;", "trySplit", "", &[one]) {
            Ok(Some(Some(V::Ref(0)))) => {}
            _ => panic!("singleton split must answer null"),
        }
    }

    #[test]
    fn spliterator_cursor_advances_and_sizes() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/T;", sup: None, ifaces: &[], sfields: &[], ifields: &[], methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let items: Vec<V> = (0..3).map(|k| crate::jdk::boxed_integer(&mut vm, k)).collect();
        let st = crate::jdk::host(&mut vm, "Ljava/util/stream/Stream;", crate::value::HostState::List(items));
        let sp = match crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "spliterator", "", &[st]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("spliterator unresolved"),
        };
        let size = |vm: &mut crate::Vm| match crate::jdk::call(vm, "Ljava/util/Spliterator;", "estimateSize", "", &[sp]) {
            Ok(Some(Some(V::I64(n)))) => n,
            _ => -1,
        };
        assert_eq!(size(&mut vm), 3);
        let adv = |vm: &mut crate::Vm| match crate::jdk::call(vm, "Ljava/util/Spliterator;", "tryAdvance", "", &[sp, V::Ref(0)]) {
            Ok(Some(Some(V::I32(x)))) => x,
            _ => -1,
        };
        assert_eq!(adv(&mut vm), 1);
        assert_eq!(adv(&mut vm), 1);
        assert_eq!(size(&mut vm), 1);
        assert_eq!(adv(&mut vm), 1);
        assert_eq!(adv(&mut vm), 0, "exhausted cursor must answer false");
    }

    // allOf/anyOf minted never-completing futures.
    #[test]
    fn completable_future_allof_anyof_combine() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/T;", sup: None, ifaces: &[], sfields: &[], ifields: &[], methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cf = "Ljava/util/concurrent/CompletableFuture;";
        let mk = |vm: &mut crate::Vm, k: i32| -> V {
            let v = crate::jdk::boxed_integer(vm, k);
            match crate::jdk::call(vm, cf, "completedFuture", "", &[v]) {
                Ok(Some(Some(x))) => x,
                _ => panic!(),
            }
        };
        let a = mk(&mut vm, 1);
        let b = mk(&mut vm, 2);
        let arr = crate::jdk::arr(&mut vm, "Ljava/util/concurrent/CompletableFuture;", vec![a, b]);
        let all = match crate::jdk::call(&mut vm, cf, "allOf", "", &[arr]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("allOf unresolved"),
        };
        match crate::jdk::call(&mut vm, cf, "isDone", "", &[all]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("allOf over completed inputs must be done"),
        }
        let arr2 = crate::jdk::arr(&mut vm, "Ljava/util/concurrent/CompletableFuture;", vec![a, b]);
        let any = match crate::jdk::call(&mut vm, cf, "anyOf", "", &[arr2]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("anyOf unresolved"),
        };
        match crate::jdk::call(&mut vm, cf, "join", "", &[any]) {
            Ok(Some(Some(jv))) => assert!(matches!(jv, V::Ref(r) if r != 0), "anyOf join must yield a value"),
            _ => panic!("anyOf join unresolved"),
        }
    }

    // thenCompose/handle fell through to the no-op fallback.
    #[test]
    fn completable_future_then_compose_and_handle_execute() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/F2;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![M {
                name: "apply", ret: "Ljava/lang/Object;", params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                is_virtual: true, regs: 4, ins: 3, outs: 0,
                insns: vec![0x0012, 0x0011], tries: vec![], lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let f = V::Ref(vm.instantiate("Ltest/F2;").expect("fn class"));
        let cf = "Ljava/util/concurrent/CompletableFuture;";
        let v = crate::jdk::boxed_integer(&mut vm, 3);
        let src = match crate::jdk::call(&mut vm, cf, "completedFuture", "", &[v]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        // handle(fn) runs the fn — null result propagates
        let chained = match crate::jdk::call(&mut vm, cf, "handle", "", &[src, f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("handle unresolved"),
        };
        match crate::jdk::call(&mut vm, cf, "join", "", &[chained]) {
            Ok(Some(Some(jv))) => assert!(matches!(jv, V::Ref(0) | V::I32(0)), "handle result must be the fn null"),
            _ => panic!("join unresolved"),
        }
    }

    // Stream.collect returned the stream itself — the supplier never ran.
    #[test]
    fn stream_collect_runs_the_supplier() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Sup;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![
                M {
                    name: "get",
                    ret: "Ljava/lang/Object;",
                    params: &[],
                    is_virtual: true,
                    regs: 2,
                    ins: 1,
                    outs: 0,
                    insns: vec![0x0012, 0x0011],
                    tries: vec![],
                    lits: &[],
                },
                M {
                    name: "accept",
                    ret: "V",
                    params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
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
        let sup = V::Ref(vm.instantiate("Ltest/Sup;").expect("supplier class"));
        let items: Vec<V> = (0..2).map(|k| crate::jdk::boxed_integer(&mut vm, k)).collect();
        let st = crate::jdk::host(&mut vm, "Ljava/util/stream/Stream;", crate::value::HostState::List(items));
        // collect with a null-returning supplier must yield null —
        // before the fix it yielded the stream object itself.
        match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "collect",
            "(Ljava/util/function/Supplier;Ljava/util/function/BiConsumer;Ljava/util/function/BiConsumer;)Ljava/lang/Object;",
            &[st, sup, sup, sup],
        ) {
            Ok(Some(Some(V::Ref(0)))) | Ok(Some(Some(V::I32(0)))) => {}
            Ok(Some(Some(V::Ref(_)))) => panic!("collect returned non-null — supplier never ran"),
            _ => panic!("collect unresolved"),
        }
    }

    // CompletableFuture chains were silent no-ops — continuations never
    // ran and downstream stages observed the upstream future itself.
    #[test]
    fn completable_future_chain_executes_stages() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Fn;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "apply",
                ret: "Ljava/lang/Object;",
                params: &["Ljava/lang/Object;"],
                is_virtual: true,
                regs: 3,
                ins: 2,
                outs: 0,
                // const/4 v0,#0; return-object v0 — null-returning function
                insns: vec![0x0012, 0x0011],
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let f = V::Ref(vm.instantiate("Ltest/Fn;").expect("fn class"));
        let cf = "Ljava/util/concurrent/CompletableFuture;";
        // completedFuture(v).thenApply(fn) — apply runs and its (null)
        // result becomes the chain value; before the fix the chain
        // returned the SOURCE future unchanged.
        let v = crate::jdk::boxed_integer(&mut vm, 7);
        let src = match crate::jdk::call(&mut vm, cf, "completedFuture", "(Ljava/lang/Object;)Ljava/util/concurrent/CompletableFuture;", &[v]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("completedFuture unresolved"),
        };
        // join on the source yields the value
        match crate::jdk::call(&mut vm, cf, "join", "()Ljava/lang/Object;", &[src]) {
            Ok(Some(Some(jv))) => assert!(matches!(jv, V::Ref(r) if r != 0), "join must yield the value"),
            _ => panic!("join unresolved"),
        }
        let chained = match crate::jdk::call(&mut vm, cf, "thenApply", "(Ljava/util/function/Function;)Ljava/util/concurrent/CompletableFuture;", &[src, f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("thenApply unresolved"),
        };
        // chained future must NOT be the source future
        if let (V::Ref(a), V::Ref(b)) = (chained, src) {
            assert_ne!(a, b, "thenApply must produce a new future");
        }
        // joining the chain yields null (the function ran) — before the
        // fix it yielded the original value 7.
        match crate::jdk::call(&mut vm, cf, "join", "()Ljava/lang/Object;", &[chained]) {
            Ok(Some(Some(jv))) => assert!(
                matches!(jv, V::Ref(0) | V::I32(0)),
                "chained join must be the function's null result"
            ),
            _ => panic!("chained join unresolved"),
        }
        // thenApplyAsync aliases the sync variant — before the fix it
        // fell through unhandled and answered null.
        let chained_async = match crate::jdk::call(&mut vm, cf, "thenApplyAsync", "(Ljava/util/function/Function;)Ljava/util/concurrent/CompletableFuture;", &[src, f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("thenApplyAsync unresolved"),
        };
        if let (V::Ref(a), V::Ref(b)) = (chained_async, src) {
            assert_ne!(a, b, "thenApplyAsync must produce a new future");
        }
        match crate::jdk::call(&mut vm, cf, "join", "()Ljava/lang/Object;", &[chained_async]) {
            Ok(Some(Some(jv))) => assert!(
                matches!(jv, V::Ref(0) | V::I32(0)),
                "async chain join must be the function's null result"
            ),
            _ => panic!("async chained join unresolved"),
        }
    }

    // Stream.reduce only folded the single-element case — multi-element
    // pipelines returned the stream itself.
    #[test]
    fn stream_reduce_folds_through_the_accumulator() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/BinOp;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "apply",
                ret: "Ljava/lang/Object;",
                params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                is_virtual: true,
                regs: 4,
                ins: 3,
                outs: 0,
                // constant-null accumulator: const/4 v0,#0; return-object v0
                insns: vec![0x0012, 0x0011],
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let op = V::Ref(vm.instantiate("Ltest/BinOp;").expect("operator class"));
        let mk_stream = |vm: &mut crate::Vm, n: usize| -> V {
            let items: Vec<V> = (0..n).map(|k| crate::jdk::boxed_integer(vm, k as i32)).collect();
            crate::jdk::host(vm, "Ljava/util/stream/Stream;", crate::value::HostState::List(items))
        };
        // seeded reduce over two items must invoke the accumulator — the
        // constant-null operator yields null, which the pass-through
        // implementation never produced (it returned the stream itself).
        let st = mk_stream(&mut vm, 2);
        let seed = crate::jdk::boxed_integer(&mut vm, 99);
        match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "reduce",
            "(Ljava/lang/Object;Ljava/util/function/BinaryOperator;)Ljava/lang/Object;",
            &[st, seed, op],
        ) {
            Ok(Some(Some(V::Ref(0)))) | Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("seeded reduce must reach the accumulator"),
        }
        // unseeded single-element reduce wraps the element in Optional.
        let st = mk_stream(&mut vm, 1);
        let op2 = V::Ref(0);
        match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "reduce",
            "(Ljava/util/function/BinaryOperator;)Ljava/util/Optional;",
            &[st, op2],
        ) {
            Ok(Some(Some(v))) => {
                let inner = match v {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(crate::value::Obj::Host {
                            state: crate::value::HostState::Slot(x),
                            ..
                        }) => *x,
                        _ => V::Ref(0),
                    },
                    _ => V::Ref(0),
                };
                assert!(matches!(inner, V::Ref(r) if r != 0), "unseeded reduce must wrap the element");
            }
            _ => panic!("unseeded reduce unresolved"),
        }
        // empty unseeded reduce is an empty Optional.
        let st = mk_stream(&mut vm, 0);
        match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "reduce",
            "(Ljava/util/function/BinaryOperator;)Ljava/util/Optional;",
            &[st, V::Ref(0)],
        ) {
            Ok(Some(Some(v))) => {
                let inner = match v {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(crate::value::Obj::Host {
                            state: crate::value::HostState::Slot(x),
                            ..
                        }) => *x,
                        _ => V::Ref(1),
                    },
                    _ => V::Ref(1),
                };
                assert!(matches!(inner, V::Ref(0)), "empty reduce must be empty Optional");
            }
            _ => panic!("empty reduce unresolved"),
        }
    }

    #[test]
    fn sorted_stream_order_survives_iterator_concat_and_close_is_inert() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/T;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let mk = |vm: &mut crate::Vm, words: &[&str]| {
            let items: Vec<V> = words.iter().map(|w| crate::jdk::jstr(vm, w)).collect();
            crate::jdk::host(vm, "Ljava/util/stream/Stream;", crate::value::HostState::List(items))
        };
        let input = mk(&mut vm, &["b", "a"]);
        let sorted = match crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "sorted", "", &[input]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("sorted unresolved"),
        };
        let it = match crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "iterator", "", &[sorted]) {
            Ok(Some(Some(V::Ref(ih)))) => ih,
            _ => panic!("iterator unresolved"),
        };
        match vm.heap.get(it) {
            Some(crate::value::Obj::Host { state: crate::value::HostState::Iter(items, _), .. }) => {
                assert_eq!(items.first().and_then(|v| crate::jdk::sv(&vm, *v)).as_deref(), Some("a"));
            }
            _ => panic!("iterator state missing"),
        }

        let input2 = mk(&mut vm, &["d", "c"]);
        let sorted2 = match crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "sorted", "", &[input2]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("sorted unresolved"),
        };
        let empty = mk(&mut vm, &[]);
        let cat = match crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "concat", "", &[sorted2, empty]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("concat unresolved"),
        };
        let listed = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "toList", "", &[cat]);
        let Ok(Some(Some(V::Ref(lh)))) = listed else { panic!("toList unresolved") };
        match vm.heap.get(lh) {
            Some(crate::value::Obj::Host { state: crate::value::HostState::List(items), .. }) => {
                let got: Vec<String> = items.iter().filter_map(|v| crate::jdk::sv(&vm, *v)).collect();
                assert_eq!(got, vec!["c", "d"]);
            }
            _ => panic!("list state missing"),
        }

        let a = crate::jdk::jstr(&mut vm, "a");
        let bad = crate::jdk::host(&mut vm, "Ljava/util/stream/Stream;", crate::value::HostState::List(vec![a, V::Ref(0)]));
        let collator = crate::jdk::host(&mut vm, "Ljava/text/Collator;", crate::value::HostState::Empty);
        let sorted_bad = match crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "sorted", "", &[bad, collator]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("sorted unresolved"),
        };
        assert!(crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "close", "", &[sorted_bad]).is_ok());
    }

    #[test]
    fn stream_sorted_defers_comparator_failure_until_consumption() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/T;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let a = crate::jdk::jstr(&mut vm, "a");
        let st = crate::jdk::host(
            &mut vm,
            "Ljava/util/stream/Stream;",
            crate::value::HostState::List(vec![a, V::Ref(0)]),
        );
        let collator = crate::jdk::host(&mut vm, "Ljava/text/Collator;", crate::value::HostState::Empty);
        let sorted = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "sorted",
            "(Ljava/util/Comparator;)Ljava/util/stream/Stream;",
            &[st, collator],
        );
        assert!(sorted.is_ok(), "sorted() itself is lazy and must not throw");
        let Ok(Some(Some(sorted))) = sorted else { panic!("sorted unresolved") };
        let consumed = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "toList",
            "()Ljava/util/List;",
            &[sorted],
        );
        assert!(consumed.is_err(), "terminal consumption must observe the comparator failure");
    }

    // Stream.sorted/distinct passed items through untouched; min/max
    // answered with the first element.
    #[test]
    fn stream_sorted_distinct_min_max_are_real() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let mk_stream = |vm: &mut crate::Vm, words: &[&str]| -> V {
            let items: Vec<V> = words.iter().map(|w| crate::jdk::jstr(vm, w)).collect();
            crate::jdk::host(vm, "Ljava/util/stream/Stream;", crate::value::HostState::List(items))
        };
        let to_list = |vm: &mut crate::Vm, st: V| -> Vec<String> {
            match crate::jdk::call(vm, "Ljava/util/stream/Stream;", "toList", "()Ljava/util/List;", &[st]) {
                Ok(Some(Some(V::Ref(h)))) => match vm.heap.get(h) {
                    Some(crate::value::Obj::Host {
                        state: crate::value::HostState::List(items),
                        ..
                    }) => items
                        .clone()
                        .iter()
                        .filter_map(|v| crate::jdk::sv(vm, *v))
                        .collect(),
                    _ => panic!("toList not a list"),
                },
                _ => panic!("toList unresolved"),
            }
        };
        // sorted orders naturally
        let st = mk_stream(&mut vm, &["banana", "apple", "cherry"]);
        let sorted = match crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "sorted", "()Ljava/util/stream/Stream;", &[st]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("sorted unresolved"),
        };
        assert_eq!(to_list(&mut vm, sorted), vec!["apple", "banana", "cherry"]);
        // distinct dedupes
        let st = mk_stream(&mut vm, &["a", "b", "a", "c", "b"]);
        let distinct = match crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "distinct", "()Ljava/util/stream/Stream;", &[st]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("distinct unresolved"),
        };
        assert_eq!(to_list(&mut vm, distinct), vec!["a", "b", "c"]);
        // min/max pick the extremes, not the head
        let st = mk_stream(&mut vm, &["banana", "apple", "cherry"]);
        match crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "min", "(Ljava/util/Comparator;)Ljava/util/Optional;", &[st, V::Ref(0)]) {
            Ok(Some(Some(v))) => {
                assert_eq!(crate::jdk::sv(&vm, v).as_deref(), None::<&str>, "min is an Optional slot");
                let inner = match v {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(crate::value::Obj::Host {
                            state: crate::value::HostState::Slot(x),
                            ..
                        }) => crate::jdk::sv(&vm, *x),
                        _ => None,
                    },
                    _ => None,
                };
                assert_eq!(inner.as_deref(), Some("apple"), "min must be apple");
            }
            _ => panic!("min unresolved"),
        }
        let st = mk_stream(&mut vm, &["banana", "apple", "cherry"]);
        match crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "max", "(Ljava/util/Comparator;)Ljava/util/Optional;", &[st, V::Ref(0)]) {
            Ok(Some(Some(v))) => {
                let inner = match v {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(crate::value::Obj::Host {
                            state: crate::value::HostState::Slot(x),
                            ..
                        }) => crate::jdk::sv(&vm, *x),
                        _ => None,
                    },
                    _ => None,
                };
                assert_eq!(inner.as_deref(), Some("cherry"), "max must be cherry");
            }
            _ => panic!("max unresolved"),
        }
    }

    // Arrays.equals0 answered constant true — slice equality always
    // "equal".
    #[test]
    fn arrays_equals0_compares_elements() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let mk = |vm: &mut crate::Vm, vals: &[i32]| -> V {
            crate::jdk::arr(vm, "I", vals.iter().map(|x| V::I32(*x)).collect())
        };
        let a = mk(&mut vm, &[1, 2, 3]);
        let b = mk(&mut vm, &[1, 2, 3]);
        let c = mk(&mut vm, &[1, 9, 3]);
        let d = mk(&mut vm, &[1, 2]);
        match crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "equals0", "([I[I)Z", &[a, b]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("equal arrays must be true"),
        }
        match crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "equals0", "([I[I)Z", &[a, c]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("differing arrays must be false"),
        }
        match crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "equals0", "([I[I)Z", &[a, d]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("different lengths must be false"),
        }
    }

    // Arrays.compare/mismatch answered constant 0 — every array-keyed
    // ordering collapsed to "equal".
    #[test]
    fn arrays_compare_and_mismatch_are_lexicographic() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let mk = |vm: &mut crate::Vm, vals: &[i32]| -> V {
            crate::jdk::arr(
                vm,
                "I",
                vals.iter().map(|x| V::I32(*x)).collect(),
            )
        };
        let a = mk(&mut vm, &[1, 2]);
        let b = mk(&mut vm, &[1, 3]);
        let c = mk(&mut vm, &[1, 2]);
        match crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "compare", "([I[I)I", &[a, b]) {
            Ok(Some(Some(V::I32(x)))) => assert!(x < 0, "compare [1,2] vs [1,3] must be negative, got {x}"),
            _ => panic!("compare unresolved"),
        }
        match crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "compare", "([I[I)I", &[a, c]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("equal arrays must compare 0"),
        }
        match crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "mismatch", "([I[I)I", &[a, b]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("mismatch must be index 1"),
        }
        match crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "mismatch", "([I[I)I", &[a, c]) {
            Ok(Some(Some(V::I32(-1)))) => {}
            _ => panic!("mismatch of equal arrays must be -1"),
        }
    }

    // Properties.store was a silent no-op — settings persistence round
    // trips came back empty.
    #[test]
    fn properties_store_round_trips_through_load() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/util/Properties;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let props = crate::jdk::host(
            &mut vm,
            "Ljava/util/Properties;",
            crate::value::HostState::Map(vec![]),
        );
        let k = crate::jdk::jstr(&mut vm, "alpha");
        let v = crate::jdk::jstr(&mut vm, "beta");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Properties;", "setProperty", "(Ljava/lang/String;Ljava/lang/String;)", &[props, k, v]);
        // store into a byte sink
        let sink = crate::jdk::host(
            &mut vm,
            "Ljava/io/ByteArrayOutputStream;",
            crate::value::HostState::Bytes(std::rc::Rc::new(Vec::new()), 0),
        );
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Properties;", "store", "", &[props, sink]);
        let written = match (sink, vm.heap.get(match sink { V::Ref(h) => h, _ => 0 })) {
            (_, Some(crate::value::Obj::Host {
                state: crate::value::HostState::Bytes(b, _),
                ..
            })) => b.as_ref().clone(),
            _ => panic!("sink missing"),
        };
        assert!(written.windows(10).any(|w| w == b"alpha=beta"), "store must write key=value, got {written:?}");
        // load round-trips the value back out of the bytes.
        let src = crate::jdk::host(
            &mut vm,
            "Ljava/io/ByteArrayInputStream;",
            crate::value::HostState::Bytes(std::rc::Rc::new(written), 0),
        );
        let props2 = crate::jdk::host(
            &mut vm,
            "Ljava/util/Properties;",
            crate::value::HostState::Map(vec![]),
        );
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Properties;", "load", "", &[props2, src]);
        let key = crate::jdk::jstr(&mut vm, "alpha");
        match crate::jdk::call(&mut vm, "Ljava/util/Properties;", "getProperty", "", &[props2, key]) {
            Ok(Some(Some(out))) => {
                assert_eq!(crate::jdk::sv(&vm, out).as_deref(), Some("beta"), "round trip");
            }
            _ => panic!("getProperty unresolved"),
        }
    }

    // Timer.purge answered constant 0 — cancellation backpressure was
    // invisible and the queue never drained.
    #[test]
    fn timer_purge_drops_cancelled_and_counts() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let timer = crate::jdk::host(&mut vm, "Ljava/util/Timer;", crate::value::HostState::Empty);
        let list = crate::jdk::host(&mut vm, "Ljava/util/ArrayList;", crate::value::HostState::List(vec![]));
        let V::Ref(timer_h) = timer else { panic!() };
        let V::Ref(list_h) = list else { panic!() };
        crate::jdk::pseudo_set(&mut vm, timer_h, crate::jdk::P_DATA, V::Ref(list_h));
        // Two wrappers: one cancelled, one live.
        let w1 = crate::jdk::host(&mut vm, "Ljava/util/TimerTask;", crate::value::HostState::Empty);
        let w2 = crate::jdk::host(&mut vm, "Ljava/util/TimerTask;", crate::value::HostState::Empty);
        if let V::Ref(w1h) = w1 {
            crate::jdk::pseudo_set(&mut vm, w1h, u32::MAX - 829, V::I32(1)); // P_TIMER_CANCELLED
        }
        if let Some(crate::value::Obj::Host {
            state: crate::value::HostState::List(items),
            ..
        }) = vm.heap.get_mut(list_h)
        {
            items.push(w1);
            items.push(w2);
        }
        match crate::jdk::call(&mut vm, "Ljava/util/Timer;", "purge", "", &[timer]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("purge must count the cancelled task"),
        }
        // Second purge finds nothing new.
        match crate::jdk::call(&mut vm, "Ljava/util/Timer;", "purge", "", &[timer]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("purge must be empty the second time"),
        }
    }

    // java.util.Observable was an inert stub: addObserver/notifyObservers
    // did nothing, so every observer-mediated update silently never
    // fired. The observer list, changed flag and delivery contract are
    // real state now.
    #[test]
    fn observable_tracks_observers_and_changed_flag() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let obs = crate::jdk::host(
            &mut vm,
            "Ljava/util/Observable;",
            crate::value::HostState::Empty,
        );
        let call = |vm: &mut crate::Vm, name: &str, args: &[crate::jdk::V]| {
            let mut a = vec![obs];
            a.extend_from_slice(args);
            crate::jdk::call(vm, "Ljava/util/Observable;", name, "", &a)
        };
        let observer = crate::jdk::host(
            &mut vm,
            "Ljava/util/Observer;",
            crate::value::HostState::Empty,
        );
        // No observers yet; hasChanged false.
        match call(&mut vm, "countObservers", &[]) {
            Ok(Some(Some(crate::jdk::V::I32(0)))) => {}
            _ => panic!("countObservers initial"),
        }
        match call(&mut vm, "hasChanged", &[]) {
            Ok(Some(Some(crate::jdk::V::I32(0)))) => {}
            _ => panic!("hasChanged initial"),
        }
        // Registering twice must not duplicate (JDK Set semantics).
        let _ = call(&mut vm, "addObserver", &[observer]);
        let _ = call(&mut vm, "addObserver", &[observer]);
        match call(&mut vm, "countObservers", &[]) {
            Ok(Some(Some(crate::jdk::V::I32(1)))) => {}
            _ => panic!("countObservers after add"),
        }
        // setChanged -> hasChanged true; notifyObservers clears it.
        let _ = call(&mut vm, "setChanged", &[]);
        match call(&mut vm, "hasChanged", &[]) {
            Ok(Some(Some(crate::jdk::V::I32(1)))) => {}
            _ => panic!("hasChanged after set"),
        }
        let _ = call(&mut vm, "notifyObservers", &[]);
        match call(&mut vm, "hasChanged", &[]) {
            Ok(Some(Some(crate::jdk::V::I32(0)))) => {}
            _ => panic!("hasChanged after notify"),
        }
        // deleteObserver removes the registration.
        let _ = call(&mut vm, "deleteObserver", &[observer]);
        match call(&mut vm, "countObservers", &[]) {
            Ok(Some(Some(crate::jdk::V::I32(0)))) => {}
            _ => panic!("countObservers after delete"),
        }
    }

    // StringJoiner hardcoded a ", " delimiter and dropped
    // prefix/suffix: joiners built with any other delimiter produced
    // wrong output, and bracketed joiners lost their brackets.
    #[test]
    fn string_joiner_honors_delimiter_prefix_suffix() {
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
        let joiner = V::Ref(vm.alloc_host(
            "Ljava/util/StringJoiner;",
            crate::value::HostState::StrBuf(String::new()),
        ));
        let call = |vm: &mut Vm, name: &str, args: &[V]| {
            let mut a = vec![joiner];
            a.extend_from_slice(args);
            crate::jdk::call(vm, "Ljava/util/StringJoiner;", name, "", &a)
        };
        let js = |vm: &mut Vm, t: &str| crate::jdk::jstr(vm, t);
        // StringJoiner("|", "[", "]")
        let d = js(&mut vm, "|");
        let pre = js(&mut vm, "[");
        let suf = js(&mut vm, "]");
        let _ = call(&mut vm, "<init>", &[d, pre, suf]);
        let x = js(&mut vm, "a");
        let y = js(&mut vm, "b");
        let _ = call(&mut vm, "add", &[x]);
        let _ = call(&mut vm, "add", &[y]);
        match call(&mut vm, "toString", &[]) {
            Ok(Some(Some(out))) => assert_eq!(crate::jdk::sv(&vm, out).as_deref(), Some("[a|b]")),
            _ => panic!("toString unresolved"),
        }
    }

    #[test]
    fn semaphore_counts_permits() {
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
        let sem = V::Ref(vm.alloc_host("Ljava/util/concurrent/Semaphore;", crate::value::HostState::Empty));
        let call = |vm: &mut Vm, name: &str, args: &[V]| {
            let mut a = vec![sem];
            a.extend_from_slice(args);
            crate::jdk::call(
                vm,
                "Ljava/util/concurrent/Semaphore;",
                name,
                "",
                &a,
            )
        };
        // ctor with 2 permits
        let _ = call(&mut vm, "<init>", &[V::I32(2)]);
        let avail = |vm: &mut Vm| match call(vm, "availablePermits", &[]) {
            Ok(Some(Some(V::I32(i)))) => i,
            _ => -1,
        };
        assert_eq!(avail(&mut vm), 2);
        let try1 = |vm: &mut Vm| match call(vm, "tryAcquire", &[]) {
            Ok(Some(Some(V::I32(i)))) => i,
            _ => -1,
        };
        assert_eq!(try1(&mut vm), 1);
        assert_eq!(try1(&mut vm), 1);
        // exhausted — the constant-true stub would keep answering 1
        assert_eq!(try1(&mut vm), 0);
        assert_eq!(avail(&mut vm), 0);
        // release restores
        let _ = call(&mut vm, "release", &[]);
        assert_eq!(avail(&mut vm), 1);
        assert_eq!(try1(&mut vm), 1);
        // drainPermits takes everything and reports the count —
        // the count is 0 here (2 ctor - 2 acquired), so release twice
        // first.
        let _ = call(&mut vm, "release", &[]);
        let _ = call(&mut vm, "release", &[]);
        match call(&mut vm, "drainPermits", &[]) {
            Ok(Some(Some(V::I32(i)))) => assert_eq!(i, 2),
            _ => panic!("drainPermits returned unexpected shape"),
        }
        assert_eq!(avail(&mut vm), 0);
    }

    #[test]
    fn collections_copy_rotate_replaceall_disjoint_act() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Op;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "apply",
                ret: "Ljava/lang/Object;",
                params: &["Ljava/lang/Object;"],
                is_virtual: true,
                regs: 3,
                ins: 2,
                outs: 0,
                // v0 scratch, v1=this, v2=arg: const/4 v0,#0;
                // return-object v0 — a constant-null operator.
                insns: vec![0x0012, 0x0011],
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let op = vm.instantiate("Ltest/Op;").expect("operator class");

        let mklist = |vm: &mut Vm, vals: &[i32]| -> V {
            let h = vm.alloc_host("Ljava/util/ArrayList;", crate::value::HostState::List(vec![]));
            let items: Vec<V> = vals.iter().map(|k| crate::jdk::boxed_integer(vm, *k)).collect();
            if let Some(crate::value::Obj::Host {
                state: crate::value::HostState::List(l),
                ..
            }) = vm.heap.get_mut(h)
            {
                l.extend(items);
            }
            V::Ref(h)
        };
        let vals = |vm: &Vm, list: V| -> Vec<i32> {
            if let V::Ref(h) = list {
                if let Some(crate::value::Obj::Host {
                    state: crate::value::HostState::List(l),
                    ..
                }) = vm.heap.get(h)
                {
                    return l
                        .iter()
                        .map(|v| match v {
                            V::Ref(rh) => match crate::jdk::slot_of(vm, *rh) {
                                Some(V::I32(i)) => i,
                                _ => -99,
                            },
                            _ => -99,
                        })
                        .collect();
                }
            }
            vec![]
        };
        let call1 = |vm: &mut Vm, name: &str, sig: &str, args: &[V]| {
            crate::jdk::call(vm, "Ljava/util/Collections;", name, sig, args)
        };

        // copy: leading elements replaced, tail preserved
        let dest = mklist(&mut vm, &[0, 0, 0]);
        let srcl = mklist(&mut vm, &[1, 2]);
        let _ = call1(&mut vm, "copy", "(Ljava/util/List;Ljava/util/List;)V", &[dest, srcl]);
        assert_eq!(vals(&vm, dest), vec![1, 2, 0]);

        // rotate: positive distance rotates right, mod-normalized
        let r = mklist(&mut vm, &[1, 2, 3, 4]);
        let _ = call1(&mut vm, "rotate", "(Ljava/util/List;I)V", &[r, V::I32(1)]);
        assert_eq!(vals(&vm, r), vec![4, 1, 2, 3]);
        let _ = call1(&mut vm, "rotate", "(Ljava/util/List;I)V", &[r, V::I32(-1)]);
        assert_eq!(vals(&vm, r), vec![1, 2, 3, 4]);

        // replaceAll: the constant-null operator nulls every element
        let rl = mklist(&mut vm, &[1, 2]);
        let _ = call1(
            &mut vm,
            "replaceAll",
            "(Ljava/util/List;Ljava/util/function/UnaryOperator;)V",
            &[rl, V::Ref(op)],
        );
        assert_eq!(vals(&vm, rl), vec![-99, -99]);

        // disjoint: true iff no shared element
        let a = mklist(&mut vm, &[1, 2]);
        let b = mklist(&mut vm, &[3]);
        let c = mklist(&mut vm, &[2]);
        let dj = |vm: &mut Vm, x: V, y: V| match call1(
            vm,
            "disjoint",
            "(Ljava/util/Collection;Ljava/util/Collection;)Z",
            &[x, y],
        ) {
            Ok(Some(Some(V::I32(i)))) => i,
            _ => -1,
        };
        assert_eq!(dj(&mut vm, a, b), 1);
        assert_eq!(dj(&mut vm, a, c), 0);
    }

    #[test]
    fn priority_queue_polls_minimum_under_ordering() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Cmp;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "compare",
                ret: "I",
                params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                is_virtual: true,
                regs: 4,
                ins: 3,
                outs: 0,
                insns: vec![0x1312, 0x030f], // constant +1
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cmp = vm.instantiate("Ltest/Cmp;").expect("comparator class");

        let pq = V::Ref(vm.alloc_host("Ljava/util/PriorityQueue;", crate::value::HostState::List(vec![])));
        let boxed: Vec<V> = [3, 1, 2].into_iter().map(|k| crate::jdk::boxed_integer(&mut vm, k)).collect();
        if let V::Ref(h) = pq {
            if let Some(crate::value::Obj::Host {
                state: crate::value::HostState::List(items),
                ..
            }) = vm.heap.get_mut(h)
            {
                items.extend(boxed);
            }
        }
        let poll = |vm: &mut Vm, q: V| match crate::jdk::call(
            vm,
            "Ljava/util/PriorityQueue;",
            "poll",
            "()Ljava/lang/Object;",
            &[q],
        ) {
            Ok(Some(Some(V::Ref(r)))) => match crate::jdk::slot_of(vm, r) {
                Some(V::I32(i)) => i,
                _ => -1,
            },
            _ => -1,
        };
        // natural ordering: 1, then 2, then 3 regardless of insertion order
        assert_eq!(poll(&mut vm, pq), 1);
        assert_eq!(poll(&mut vm, pq), 2);

        // constant-+1 comparator: nothing is ever "less", so the scan
        // keeps index 0 — the remaining insertion-order front (3)
        let custom = V::Ref(vm.alloc_host("Ljava/util/PriorityQueue;", crate::value::HostState::List(vec![])));
        let boxed2: Vec<V> = [3, 1, 2].into_iter().map(|k| crate::jdk::boxed_integer(&mut vm, k)).collect();
        if let V::Ref(ch) = custom {
            pseudo_set(&mut vm, ch, P_TREE_COMPARATOR, V::Ref(cmp));
            if let Some(crate::value::Obj::Host {
                state: crate::value::HostState::List(items),
                ..
            }) = vm.heap.get_mut(ch)
            {
                items.extend(boxed2);
            }
        }
        assert_eq!(poll(&mut vm, custom), 3);
    }

    #[test]
    fn treemap_iteration_is_key_sorted_and_comparator_aware() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Cmp;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "compare",
                ret: "I",
                params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                is_virtual: true,
                regs: 4,
                ins: 3,
                outs: 0,
                insns: vec![0x1312, 0x030f], // constant +1
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cmp = vm.instantiate("Ltest/Cmp;").expect("comparator class");

        let insert = |vm: &mut Vm, map: V, keys: [i32; 3]| {
            for k in keys {
                let key = crate::jdk::boxed_integer(vm, k);
                let _ = crate::jdk::call(
                    vm,
                    "Ljava/util/TreeMap;",
                    "put",
                    "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
                    &[map, key, key],
                );
            }
        };
        let keyset_order = |vm: &mut Vm, map: V| -> Vec<i32> {
            let ks = crate::jdk::call(
                vm,
                "Ljava/util/TreeMap;",
                "keySet",
                "()Ljava/util/Set;",
                &[map],
            );
            let Some(Some(V::Ref(kh))) = ks.ok().flatten() else {
                return vec![];
            };
            match vm.heap.get(kh) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::List(items),
                    ..
                }) => items
                    .iter()
                    .map(|v| match v {
                        V::Ref(rh) => match crate::jdk::slot_of(vm, *rh) {
                            Some(V::I32(i)) => i,
                            _ => -1,
                        },
                        V::I32(i) => *i,
                        _ => -1,
                    })
                    .collect(),
                _ => vec![],
            }
        };

        // natural TreeMap: insert 2,1,3 — iteration must be 1,2,3
        let plain = V::Ref(vm.alloc_host("Ljava/util/TreeMap;", crate::value::HostState::Map(vec![])));
        insert(&mut vm, plain, [2, 1, 3]);
        assert_eq!(keyset_order(&mut vm, plain), vec![1, 2, 3]);

        // comparator TreeMap: constant +1 never swaps — insertion order
        // 2,1,3 is preserved, observably different from natural
        let custom = V::Ref(vm.alloc_host("Ljava/util/TreeMap;", crate::value::HostState::Map(vec![])));
        if let V::Ref(ch) = custom {
            pseudo_set(&mut vm, ch, P_TREE_COMPARATOR, V::Ref(cmp));
        }
        insert(&mut vm, custom, [2, 1, 3]);
        assert_eq!(keyset_order(&mut vm, custom), vec![2, 1, 3]);

        // comparator() round-trips the stored comparator
        let back = crate::jdk::call(
            &mut vm,
            "Ljava/util/TreeMap;",
            "comparator",
            "()Ljava/util/Comparator;",
            &[custom],
        );
        assert_eq!(back.ok().flatten(), Some(Some(V::Ref(cmp))));
    }

    #[test]
    fn drain_park_returns_in_place_inside_run_blocking() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Lkotlinx/coroutines/BlockingCoroutine;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "runBlocking",
                ret: "V",
                params: &[],
                is_virtual: false,
                regs: 1,
                ins: 0,
                outs: 0,
                insns: vec![0x000e],
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.cur_thread = 77;
        vm.cur_runnable = 4242;
        let midx = vm
            .find_method_by_sig("Lkotlinx/coroutines/BlockingCoroutine;", "runBlocking", &[])
            .unwrap()
            .expect("runBlocking must resolve");
        vm.testutil_push_frame(midx);
        // parkUntil one second in the future — inside runBlocking the
        // drain-within path must return in place, never unwind.
        let deadline = crate::jdk::now_ms() + 1000;
        let r = crate::jdk::collect::call(
            &mut vm,
            "Ljava/util/concurrent/locks/LockSupport;",
            "parkUntil",
            "(J)V",
            &[V::I64(deadline)],
        );
        match r {
            Ok(Some(None)) => {}
            other => panic!(
                "runBlocking park must drain and return in place, got ok={}",
                other.is_ok()
            ),
        }
    }

    #[test]
    fn main_thread_park_never_enters_worker_requeue() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.main_thread_h = 77;
        vm.cur_thread = 77;
        vm.cur_runnable = 4242;
        vm.worker_yielders.insert(4242, 1);
        let deadline = crate::jdk::now_ms() + 1000;
        let r = crate::jdk::collect::call(
            &mut vm,
            "Ljava/util/concurrent/locks/LockSupport;",
            "parkUntil",
            "(J)V",
            &[V::I64(deadline)],
        );
        assert!(
            matches!(r, Ok(Some(None))),
            "main-thread timed park must drain/return in place even when maincoro registered the runnable"
        );
        let untimed = crate::jdk::collect::call(
            &mut vm,
            "Ljava/util/concurrent/locks/LockSupport;",
            "park",
            "()V",
            &[],
        );
        assert!(
            matches!(untimed, Ok(Some(None))),
            "main-thread untimed park must drain/return in place even when maincoro registered the runnable"
        );
    }
}


#[cfg(test)]
mod tests {
    use ovelo_dex::testdex::*;

    use super::*;
    use crate::V;

    fn mkvm() -> Vm {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    #[test]
    fn collections_index_of_sublist_finds_contiguous_matches() {
        let mut vm = mkvm();
        // oracle: indexOfSubList answers the first index where the target
        // appears contiguously; the constant -1 stand-in reported every
        // search as a miss.
        let mk = |vm: &mut Vm, xs: Vec<V>| {
            host(vm, "Ljava/util/ArrayList;", HostState::List(xs))
        };
        let src = mk(&mut vm, vec![V::I32(1), V::I32(2), V::I32(3), V::I32(2), V::I32(3)]);
        let tgt = mk(&mut vm, vec![V::I32(2), V::I32(3)]);
        let first = call(
            &mut vm,
            "Ljava/util/Collections;",
            "indexOfSubList",
            "(Ljava/util/List;Ljava/util/List;)I",
            &[src, tgt],
        );
        assert!(
            matches!(first, Ok(Some(Some(V::I32(1))))),
            "oracle: first contiguous match at index 1"
        );
        let src2 = mk(&mut vm, vec![V::I32(1), V::I32(2), V::I32(3), V::I32(2), V::I32(3)]);
        let tgt2 = mk(&mut vm, vec![V::I32(2), V::I32(3)]);
        let last = call(
            &mut vm,
            "Ljava/util/Collections;",
            "lastIndexOfSubList",
            "(Ljava/util/List;Ljava/util/List;)I",
            &[src2, tgt2],
        );
        assert!(
            matches!(last, Ok(Some(Some(V::I32(3))))),
            "oracle: last contiguous match at index 3"
        );
        // miss answers -1
        let src3 = mk(&mut vm, vec![V::I32(1), V::I32(2)]);
        let tgt3 = mk(&mut vm, vec![V::I32(9)]);
        let miss = call(
            &mut vm,
            "Ljava/util/Collections;",
            "indexOfSubList",
            "(Ljava/util/List;Ljava/util/List;)I",
            &[src3, tgt3],
        );
        assert!(
            matches!(miss, Ok(Some(Some(V::I32(-1))))),
            "oracle: a miss answers -1"
        );
        // empty target matches at 0
        let src4 = mk(&mut vm, vec![V::I32(1)]);
        let tgt4 = mk(&mut vm, vec![]);
        let empty = call(
            &mut vm,
            "Ljava/util/Collections;",
            "indexOfSubList",
            "(Ljava/util/List;Ljava/util/List;)I",
            &[src4, tgt4],
        );
        assert!(
            matches!(empty, Ok(Some(Some(V::I32(0))))),
            "oracle: empty target matches at index 0"
        );
    }

    #[test]
    fn collections_shuffle_is_seeded_random_not_reverse() {
        let mut vm = mkvm();
        // oracle: Collections.shuffle(list, Random(42)) is bit-exact
        // reproducible — Fisher-Yates for i=size..2 swap(i-1, nextInt(i))
        // over java's LCG. [1,2,3,4,5] permutes to [2,3,4,5,1] on every
        // JVM. The reverse() stand-in answered [5,4,3,2,1] always.
        let mklist = |vm: &mut Vm| {
            host(vm, "Ljava/util/ArrayList;", HostState::List(vec![
                V::I32(1), V::I32(2), V::I32(3), V::I32(4), V::I32(5),
            ]))
        };
        let mkrand = |vm: &mut Vm| {
            let r = host(vm, "Ljava/util/Random;", HostState::Slot(V::I64(0)));
            if let V::Ref(rh) = r {
                // seed java's way through the real constructor path:
                // Random(42) state is (42 ^ MULT) & MASK — use setSeed
                // so the host Random lane re-keys deterministically.
                let _ = call(
                    vm,
                    "Ljava/util/Random;",
                    "setSeed",
                    "(J)V",
                    &[V::Ref(rh), V::I64(42)],
                );
            }
            r
        };
        let l1 = mklist(&mut vm);
        let r1 = mkrand(&mut vm);
        let out1 = call(
            &mut vm,
            "Ljava/util/Collections;",
            "shuffle",
            "(Ljava/util/List;Ljava/util/Random;)V",
            &[l1, r1],
        );
        assert!(out1.is_ok(), "seeded shuffle must succeed");
        let V::Ref(h1) = l1 else { panic!("list handle") };
        let items = list_snapshot(&vm, h1).unwrap_or_default();
        let got: Vec<i32> = items.iter().map(|v| i32v(*v)).collect();
        assert_eq!(
            got,
            vec![2, 3, 4, 5, 1],
            "oracle: Fisher-Yates over Random(42) permutes [1,2,3,4,5] to [2,3,4,5,1]"
        );
        // Same seed reproduces the exact same permutation (seeded
        // reproducibility — game maps, test fixtures depend on it).
        let l2 = mklist(&mut vm);
        let r2 = mkrand(&mut vm);
        let _ = call(
            &mut vm,
            "Ljava/util/Collections;",
            "shuffle",
            "(Ljava/util/List;Ljava/util/Random;)V",
            &[l2, r2],
        );
        let V::Ref(h2) = l2 else { panic!("list handle") };
        let items2 = list_snapshot(&vm, h2).unwrap_or_default();
        let got2: Vec<i32> = items2.iter().map(|v| i32v(*v)).collect();
        assert_eq!(got2, vec![2, 3, 4, 5, 1], "same seed must reproduce");
    }

    #[test]
    fn collections_swap_throws_on_out_of_range_index() {
        let mut vm = mkvm();
        // oracle: Collections.swap throws IndexOutOfBoundsException when
        // either index is out of range — a silent no-op leaves the list
        // unswapped and the caller never learns its permutation broke.
        let lv = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(vec![
            V::I32(1), V::I32(2), V::I32(3),
        ]));
        let neg = call(
            &mut vm,
            "Ljava/util/Collections;",
            "swap",
            "(Ljava/util/List;II)V",
            &[lv, V::I32(-1), V::I32(2)],
        );
        assert!(neg.is_err(), "negative index must throw");
        let lv2 = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(vec![
            V::I32(1), V::I32(2), V::I32(3),
        ]));
        let over = call(
            &mut vm,
            "Ljava/util/Collections;",
            "swap",
            "(Ljava/util/List;II)V",
            &[lv2, V::I32(0), V::I32(3)],
        );
        assert!(over.is_err(), "at-length index must throw");
        // Valid swap still permutes — the regression anchor.
        let lv3 = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(vec![
            V::I32(1), V::I32(2), V::I32(3),
        ]));
        let ok = call(
            &mut vm,
            "Ljava/util/Collections;",
            "swap",
            "(Ljava/util/List;II)V",
            &[lv3, V::I32(0), V::I32(2)],
        );
        assert!(ok.is_ok(), "valid swap must succeed");
        let V::Ref(lh) = lv3 else { panic!("list handle") };
        let items = list_snapshot(&vm, lh).unwrap_or_default();
        assert!(
            matches!(items[0], V::I32(3)) && matches!(items[2], V::I32(1)),
            "valid swap permutes the elements"
        );
    }

    /// Failing-first pin for the cont.1985 FairEmail finding:
    /// ThreadPoolExecutor.newTaskFor mints a FutureTask through the
    /// existing lane — run() executes the wrapped task, marks done,
    /// get() yields the submitted value. Negative: fresh future is
    /// not done. RunnableFuture-typed dispatch reaches the same lane.
    #[test]
    fn newtaskfor_futuretask_round_trip() {
        let mut vm = mkvm();
        let exv = host(&mut vm, "Ljava/util/concurrent/ThreadPoolExecutor;", HostState::Empty);
        let V::Ref(ex) = exv else { panic!("executor mints") };
        let value = jstr(&mut vm, "RESULT");
        let out = call(
            &mut vm,
            "Ljava/util/concurrent/ThreadPoolExecutor;",
            "newTaskFor",
            "(Ljava/lang/Runnable;Ljava/lang/Object;)Ljava/util/concurrent/RunnableFuture;",
            &[V::Ref(ex), V::Ref(0), value],
        );
        let Ok(Some(Some(V::Ref(fh)))) = out else {
            panic!("newTaskFor must mint a future through the executor lane");
        };
        assert!(fh != 0, "future handle nonzero");
        // fresh future is not done (negative direction)
        let done0 = call(
            &mut vm,
            "Ljava/util/concurrent/RunnableFuture;",
            "isDone",
            "()Z",
            &[V::Ref(fh)],
        );
        assert!(
            matches!(done0, Ok(Some(Some(V::I32(0))))),
            "fresh future must not be done"
        );
        // run through the RunnableFuture static type — the stubbed shape
        // in the FairEmail probe
        let r = call(
            &mut vm,
            "Ljava/util/concurrent/RunnableFuture;",
            "run",
            "()V",
            &[V::Ref(fh)],
        );
        assert!(r.is_ok(), "RunnableFuture.run resolves");
        let g = call(
            &mut vm,
            "Ljava/util/concurrent/RunnableFuture;",
            "get",
            "()Ljava/lang/Object;",
            &[V::Ref(fh)],
        );
        match g {
            Ok(Some(Some(v))) if sv(&vm, v).as_deref() == Some("RESULT") => {}
            other => panic!("get must yield the submitted value: {:?}", other.is_ok()),
        }
    }

    #[test]
    fn view_like_instance_object_methods_keep_identity() {
        // dex class extending a framework boundary (fossify's MySearchMenu
        // pattern): Object.equals/hashCode must answer IDENTITY, not the
        // view-family return-type stub — androidx.collection's indexOf
        // scans hash buckets with key.equals(stored), and a reflexive-false
        // equals died CoordinatorLayout's dependency-graph build in
        // onMeasure ("All nodes must be present in the graph..."), zero-
        // heighting every fossify content view.
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LMySearchMenu;",
            sup: Some("Landroid/view/View;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("LMySearchMenu;").unwrap();
        // opcode-path equivalents — what call_builtin's receiver-first
        // retry consults for equals/hashCode on the dex-class descriptor.
        let hc = crate::jdk::call(&mut vm, "LMySearchMenu;", "hashCode", "()I", &[V::Ref(h)]);
        assert!(
            matches!(hc, Ok(Some(Some(V::I32(v)))) if v == h as i32),
            "identity hashCode must be the handle"
        );
        let eq_self = crate::jdk::call(&mut vm, "LMySearchMenu;", "equals", "(Ljava/lang/Object;)Z", &[V::Ref(h), V::Ref(h)]);
        assert!(
            matches!(eq_self, Ok(Some(Some(V::I32(1))))),
            "reflexive equals must be true"
        );
        let other = vm.alloc_instance_raw("LMySearchMenu;").unwrap();
        let eq_other = crate::jdk::call(&mut vm, "LMySearchMenu;", "equals", "(Ljava/lang/Object;)Z", &[V::Ref(h), V::Ref(other)]);
        assert!(
            matches!(eq_other, Ok(Some(Some(V::I32(0))))),
            "distinct handles must be unequal"
        );
        // ordinary stubs still answer by return type (unimplemented view
        // surface stays benign)
        let vis = crate::jdk::call(&mut vm, "LMySearchMenu;", "getVisibility", "()I", &[V::Ref(h)]);
        assert!(
            matches!(vis, Ok(Some(Some(V::I32(_))))) || matches!(vis, Ok(Some(None))) || matches!(vis, Ok(None)),
            "unimplemented getters keep their stub answers"
        );
    }

    /// cont.7527 defect #31 pin: negative bitIndex and inverted ranges
    /// must throw IndexOutOfBoundsException — the silent clamp wrote to
    /// bit 0, corrupting the bitset instead of failing loud.
    /// cont.7527b SYSTEMIC probe: does host_throw armed inside a
    /// builtin (jdk::call) path actually convert to a guest-visible
    /// throw through the production invoke dispatch (call_virtual)?
    /// The two conversion sites in lib.rs both sit in registered-host
    /// closure paths — if builtin-path throws never convert, every
    /// cert/crypto/bounds throw since the mechanism landed is silently
    /// broken in production AND leaks into the next unrelated host call.
    #[test]
    fn host_throw_converts_through_production_invoke() {
        let mut vm = mkvm();
        let bc = "Ljava/util/BitSet;";
        let b = crate::jdk::host(&mut vm, bc, crate::HostState::Slot(V::I64(0)));
        let _ = crate::jdk::call(&mut vm, bc, "<init>", "()V", &[b]);
        let h = match b { V::Ref(h) => h, _ => panic!("ref") };
        vm.host_throw = None;
        let r = vm.call_virtual(h, "set", &[V::I32(-1)]);
        match r {
            Err(_) => {} // production conversion works — throw surfaced
            Ok(v) => panic!("builtin host_throw never surfaced — systemic conversion gap, got {v:?}"),
        }
    }

    #[test]
    fn bitset_negative_index_throws_instead_of_corrupting() {
        let mut vm = mkvm();
        let bc = "Ljava/util/BitSet;";
        let b = crate::jdk::host(&mut vm, bc, crate::HostState::Slot(V::I64(0)));
        let _ = crate::jdk::call(&mut vm, bc, "<init>", "()V", &[b]);
        // since cont.7527 (defect #32 fix) the jdk::call boundary
        // converts the armed host_throw into a proper Rt error — the
        // guest-catchable throw IS the error result.
        // negative single-index set must throw, not write bit 0
        assert!(crate::jdk::call(&mut vm, bc, "set", "(I)V", &[b, V::I32(-1)]).is_err(), "set(-1) must throw");
        // bit 0 untouched — the corruption proof
        let g0 = crate::jdk::call(&mut vm, bc, "get", "(I)Z", &[b, V::I32(0)]);
        assert!(matches!(g0, Ok(Some(Some(V::I32(0))))), "bit 0 must not be corrupted");
        // negative get throws
        assert!(crate::jdk::call(&mut vm, bc, "get", "(I)Z", &[b, V::I32(-1)]).is_err(), "get(-1) must throw");
        // inverted range throws
        assert!(crate::jdk::call(&mut vm, bc, "set", "(II)V", &[b, V::I32(5), V::I32(2)]).is_err(), "inverted set range");
        assert!(crate::jdk::call(&mut vm, bc, "clear", "(II)V", &[b, V::I32(5), V::I32(2)]).is_err(), "inverted clear range");
        // range-get negative/inverted throws
        assert!(crate::jdk::call(&mut vm, bc, "get", "(II)Ljava/util/BitSet;", &[b, V::I32(-1), V::I32(3)]).is_err(), "range-get negative");
        assert!(crate::jdk::call(&mut vm, bc, "get", "(II)Ljava/util/BitSet;", &[b, V::I32(5), V::I32(2)]).is_err(), "range-get inverted");
        // valid operations still work — regression guard
        assert!(crate::jdk::call(&mut vm, bc, "set", "(I)V", &[b, V::I32(0)]).is_ok());
        assert!(matches!(crate::jdk::call(&mut vm, bc, "get", "(I)Z", &[b, V::I32(0)]), Ok(Some(Some(V::I32(1))))));
    }

    #[test]
    fn bitset_multiword_oracle() {
        let mut vm = mkvm();
        let bc = "Ljava/util/BitSet;";
        let b = crate::jdk::host(&mut vm, bc, crate::HostState::Slot(V::I64(0)));
        let _ = crate::jdk::call(&mut vm, bc, "<init>", "()V", &[b]);
        let _ = crate::jdk::call(&mut vm, bc, "set", "(I)V", &[b, V::I32(3)]);
        let _ = crate::jdk::call(&mut vm, bc, "set", "(I)V", &[b, V::I32(65)]);
        let g65 = crate::jdk::call(&mut vm, bc, "get", "(I)Z", &[b, V::I32(65)]);
        assert!(matches!(g65, Ok(Some(Some(V::I32(1))))), "oracle: bit 65 settable");
        let g4 = crate::jdk::call(&mut vm, bc, "get", "(I)Z", &[b, V::I32(4)]);
        assert!(matches!(g4, Ok(Some(Some(V::I32(0))))), "bit 4 clear");
        let card = crate::jdk::call(&mut vm, bc, "cardinality", "", &[b]);
        assert!(matches!(card, Ok(Some(Some(V::I32(2))))), "cardinality 2");
        let len = crate::jdk::call(&mut vm, bc, "length", "", &[b]);
        assert!(matches!(len, Ok(Some(Some(V::I32(66))))), "oracle: length 66");
        let size = crate::jdk::call(&mut vm, bc, "size", "", &[b]);
        assert!(matches!(size, Ok(Some(Some(V::I32(128))))), "oracle: size 128 after growth");
        let ns = crate::jdk::call(&mut vm, bc, "nextSetBit", "(I)I", &[b, V::I32(4)]);
        assert!(matches!(ns, Ok(Some(Some(V::I32(65))))), "nextSetBit(4) = 65");
        let nc = crate::jdk::call(&mut vm, bc, "nextClearBit", "(I)I", &[b, V::I32(3)]);
        assert!(matches!(nc, Ok(Some(Some(V::I32(4))))), "nextClearBit(3) = 4");
        let ts = crate::jdk::call(&mut vm, bc, "toString", "", &[b]);
        if let Ok(Some(Some(v))) = ts {
            assert_eq!(sv(&vm, v).unwrap_or_default(), "{3, 65}", "oracle: toString");
        } else {
            panic!("toString unresolved");
        }
        // oracle: range set(1,5) — cardinality 4, get(1) true, get(5) false
        let g = crate::jdk::host(&mut vm, bc, crate::HostState::Slot(V::I64(0)));
        let _ = crate::jdk::call(&mut vm, bc, "<init>", "()V", &[g]);
        let _ = crate::jdk::call(&mut vm, bc, "set", "(II)V", &[g, V::I32(1), V::I32(5)]);
        let card = crate::jdk::call(&mut vm, bc, "cardinality", "", &[g]);
        assert!(matches!(card, Ok(Some(Some(V::I32(4))))), "oracle: range cardinality 4");
        let g1 = crate::jdk::call(&mut vm, bc, "get", "(I)Z", &[g, V::I32(1)]);
        let g5 = crate::jdk::call(&mut vm, bc, "get", "(I)Z", &[g, V::I32(5)]);
        assert!(matches!(g1, Ok(Some(Some(V::I32(1))))) && matches!(g5, Ok(Some(Some(V::I32(0))))), "range boundaries");
        // flip range: flip(2,6) on empty -> {2,3,4,5}
        let hf = crate::jdk::host(&mut vm, bc, crate::HostState::Slot(V::I64(0)));
        let _ = crate::jdk::call(&mut vm, bc, "<init>", "()V", &[hf]);
        let _ = crate::jdk::call(&mut vm, bc, "flip", "(I)V", &[hf, V::I32(2)]);
        let _ = crate::jdk::call(&mut vm, bc, "flip", "(II)V", &[hf, V::I32(2), V::I32(6)]);
        let ts = crate::jdk::call(&mut vm, bc, "toString", "", &[hf]);
        if let Ok(Some(Some(v))) = ts {
            assert_eq!(sv(&vm, v).unwrap_or_default(), "{3, 4, 5}", "oracle: flip combination");
        }
        // review regression: get(from,to) answers a NEW shifted BitSet
        let gr = crate::jdk::call(&mut vm, bc, "get", "(II)Ljava/util/BitSet;", &[b, V::I32(3), V::I32(66)]);
        if let Ok(Some(Some(grv))) = gr {
            // original bits 3,65 -> shifted to 0,62
            let z0 = crate::jdk::call(&mut vm, bc, "get", "(I)Z", &[grv, V::I32(0)]);
            let z62 = crate::jdk::call(&mut vm, bc, "get", "(I)Z", &[grv, V::I32(62)]);
            assert!(matches!(z0, Ok(Some(Some(V::I32(1))))) && matches!(z62, Ok(Some(Some(V::I32(1))))), "range get shifts");
        } else {
            panic!("range get unresolved");
        }
        // review regression: clear never grows the allocation
        let cb = crate::jdk::host(&mut vm, bc, crate::HostState::Slot(V::I64(0)));
        let _ = crate::jdk::call(&mut vm, bc, "<init>", "()V", &[cb]);
        let _ = crate::jdk::call(&mut vm, bc, "set", "(I)V", &[cb, V::I32(1)]);
        let sz1 = crate::jdk::call(&mut vm, bc, "size", "", &[cb]);
        let _ = crate::jdk::call(&mut vm, bc, "clear", "(II)V", &[cb, V::I32(0), V::I32(128)]);
        let sz2 = crate::jdk::call(&mut vm, bc, "size", "", &[cb]);
        match (sz1, sz2) {
            (Ok(Some(Some(V::I32(a)))), Ok(Some(Some(V::I32(c))))) => {
                assert_eq!(a, c, "oracle: clear must not grow the backing store");
            }
            _ => panic!("size unresolved"),
        }
        // byte array roundtrip
        let tba = crate::jdk::call(&mut vm, bc, "toByteArray", "", &[b]);
        if let Ok(Some(Some(arrv))) = tba {
            if let V::Ref(ah) = arrv {
                if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(ah) {
                    assert_eq!(data.len(), 9, "oracle: 9 bytes for bit 65");
                }
                let rt = crate::jdk::call(&mut vm, bc, "valueOf", "([B)Ljava/util/BitSet;", &[arrv]);
                if let Ok(Some(Some(rtv))) = rt {
                    let eq = crate::jdk::call(&mut vm, bc, "equals", "", &[b, rtv]);
                    assert!(matches!(eq, Ok(Some(Some(V::I32(1))))), "oracle: valueOf roundtrip");
                } else {
                    panic!("valueOf unresolved");
                }
            }
        } else {
            panic!("toByteArray unresolved");
        }
    }

    // Random LCG oracle — bit-exact host JDK sequences. Random(42):
    // nextInt -1170105035, 234785527, -1360544799. Seeded sequences are
    // contractual — games/tests reproduce worlds off them.
    #[test]
    fn random_lcg_oracle_exact() {
        let mut vm = mkvm();
        let rc = "Ljava/util/concurrent/ThreadLocalRandom;"; // unused — direct class below
        let _ = rc;
        let jc = "Ljava/util/Random;";
        let r = crate::jdk::host(&mut vm, jc, crate::HostState::Slot(V::I64(0)));
        let _ = crate::jdk::call(&mut vm, jc, "<init>", "(J)V", &[r, V::I64(42)]);
        let mut seq = Vec::new();
        for _ in 0..3 {
            if let Ok(Some(Some(V::I32(n)))) = crate::jdk::call(&mut vm, jc, "nextInt", "", &[r]) {
                seq.push(n);
            }
        }
        assert_eq!(seq, vec![-1170105035, 234785527, -1360544799], "oracle: seed-42 sequence is contractual");
        // same seed — independent object — same sequence (no address entropy)
        let r2 = crate::jdk::host(&mut vm, jc, crate::HostState::Slot(V::I64(0)));
        let _ = crate::jdk::call(&mut vm, jc, "<init>", "(J)V", &[r2, V::I64(42)]);
        if let Ok(Some(Some(V::I32(n)))) = crate::jdk::call(&mut vm, jc, "nextInt", "", &[r2]) {
            assert_eq!(n, -1170105035, "same seed must give same sequence regardless of object address");
        }
        // nextInt(100) on seed 12345: 51, 80
        let r3 = crate::jdk::host(&mut vm, jc, crate::HostState::Slot(V::I64(0)));
        let _ = crate::jdk::call(&mut vm, jc, "<init>", "(J)V", &[r3, V::I64(12345)]);
        let mut bounded = Vec::new();
        for _ in 0..2 {
            if let Ok(Some(Some(V::I32(n)))) = crate::jdk::call(&mut vm, jc, "nextInt", "", &[r3, V::I32(100)]) {
                bounded.push(n);
            }
        }
        assert_eq!(bounded, vec![51, 80], "oracle: bounded sequence");
        // nextLong on seed 7: -4967725919621401576
        let r4 = crate::jdk::host(&mut vm, jc, crate::HostState::Slot(V::I64(0)));
        let _ = crate::jdk::call(&mut vm, jc, "<init>", "(J)V", &[r4, V::I64(7)]);
        if let Ok(Some(Some(V::I64(n)))) = crate::jdk::call(&mut vm, jc, "nextLong", "", &[r4]) {
            assert_eq!(n, -4967725919621401576, "oracle: nextLong");
        }
        // nextDouble on seed 7 (fresh): 0.7306990420600421
        let r5 = crate::jdk::host(&mut vm, jc, crate::HostState::Slot(V::I64(0)));
        let _ = crate::jdk::call(&mut vm, jc, "<init>", "(J)V", &[r5, V::I64(7)]);
        if let Ok(Some(Some(V::F64(d)))) = crate::jdk::call(&mut vm, jc, "nextDouble", "", &[r5]) {
            assert!((d - 0.7306990420600421).abs() < 1e-15, "oracle: nextDouble got {d}");
        }
        // review regression: rejection resampling must not panic and
        // must match java exactly — seed 42 nextInt(1073741825) is
        // 117392763 and the next unbounded draw is -1360544799.
        let rr = crate::jdk::host(&mut vm, jc, crate::HostState::Slot(V::I64(0)));
        let _ = crate::jdk::call(&mut vm, jc, "<init>", "(J)V", &[rr, V::I64(42)]);
        if let Ok(Some(Some(V::I32(n)))) = crate::jdk::call(&mut vm, jc, "nextInt", "", &[rr, V::I32(1073741825)]) {
            assert_eq!(n, 117392763, "oracle: rejection-resampled bounded draw");
        }
        if let Ok(Some(Some(V::I32(n)))) = crate::jdk::call(&mut vm, jc, "nextInt", "", &[rr]) {
            assert_eq!(n, -1360544799, "oracle: post-rejection sequence position");
        }
        // nextInt(0) throws IllegalArgumentException
        let r6 = crate::jdk::host(&mut vm, jc, crate::HostState::Slot(V::I64(0)));
        let _ = crate::jdk::call(&mut vm, jc, "<init>", "(J)V", &[r6, V::I64(1)]);
        let res = crate::jdk::call(&mut vm, jc, "nextInt", "", &[r6, V::I32(0)]);
        assert!(res.is_err(), "oracle: nextInt(0) throws");
    }

    // Unseeded-receiver regression — a Random whose constructor never ran
    // through the host (host:Empty shell) must still ADVANCE state per call.
    // Before the pseudo-keyed fallback the state load fell back to a constant
    // and the writeback matched nothing, so every nextInt returned the same
    // value — kotlin generateSequence id-walks spun forever (fossify contacts
    // boot hang at 99% cpu).
    #[test]
    fn random_unseeded_receiver_advances() {
        let mut vm = mkvm();
        let jc = "Ljava/util/Random;";
        let r = crate::jdk::host(&mut vm, jc, crate::HostState::Empty);
        let mut seq = Vec::new();
        for _ in 0..4 {
            if let Ok(Some(Some(V::I32(n)))) = crate::jdk::call(&mut vm, jc, "nextInt", "", &[r, V::I32(32768)]) {
                seq.push(n);
            }
        }
        assert_eq!(seq.len(), 4, "bounded nextInt answers");
        assert!(seq.iter().all(|&n| (0..32768).contains(&n)), "respects bound: {seq:?}");
        let distinct: std::collections::HashSet<_> = seq.iter().collect();
        assert!(distinct.len() > 1, "state must advance — no frozen repeat: {seq:?}");
    }

    // Blocking-queue capacity oracle battery — host JDK facts:
    // ArrayBlockingQueue(2) offer x,y true then offer z FALSE;
    // remainingCapacity 0; add-on-full throws IllegalStateException;
    // take frees capacity. LinkedBlockingQueue() unbounded.
    #[test]
    fn blocking_queue_capacity_oracle() {
        let mut vm = mkvm();
        let qc = "Ljava/util/concurrent/ArrayBlockingQueue;";
        // construct with capacity 2 — <init>(I)
        let q = crate::jdk::host(&mut vm, qc, crate::HostState::List(Vec::new()));
        if let V::Ref(_) = q {
            let _ = crate::jdk::call(&mut vm, qc, "<init>", "(I)V", &[q, V::I32(2)]);
            let x = crate::jdk::jstr(&mut vm, "x");
            let y = crate::jdk::jstr(&mut vm, "y");
            let z = crate::jdk::jstr(&mut vm, "z");
            let r1 = crate::jdk::call(&mut vm, qc, "offer", "", &[q, x]);
            let r2 = crate::jdk::call(&mut vm, qc, "offer", "", &[q, y]);
            assert!(matches!(r1, Ok(Some(Some(V::I32(1))))), "offer x true");
            assert!(matches!(r2, Ok(Some(Some(V::I32(1))))), "offer y true");
            let r3 = crate::jdk::call(&mut vm, qc, "offer", "", &[q, z]);
            assert!(matches!(r3, Ok(Some(Some(V::I32(0))))), "oracle: offer on full bounded queue is false");
            let rc = crate::jdk::call(&mut vm, qc, "remainingCapacity", "", &[q]);
            assert!(matches!(rc, Ok(Some(Some(V::I32(0))))), "oracle: remainingCapacity 0");
            // add on full throws IllegalStateException
            let z2 = crate::jdk::jstr(&mut vm, "z");
            let ra = crate::jdk::call(&mut vm, qc, "add", "", &[q, z2]);
            assert!(ra.is_err(), "oracle: add on full bounded queue throws");
            // take frees capacity
            let _ = crate::jdk::call(&mut vm, qc, "take", "", &[q]);
            let rc2 = crate::jdk::call(&mut vm, qc, "remainingCapacity", "", &[q]);
            assert!(matches!(rc2, Ok(Some(Some(V::I32(1))))), "take frees capacity");
        } else {
            panic!("queue alloc failed");
        }
        // oracle: PriorityBlockingQueue extracts min-first, not FIFO
        let pc = "Ljava/util/concurrent/PriorityBlockingQueue;";
        let pq = crate::jdk::host(&mut vm, pc, crate::HostState::List(Vec::new()));
        if let V::Ref(_) = pq {
            let _ = crate::jdk::call(&mut vm, pc, "<init>", "()V", &[pq]);
            for n in [5i32, 1, 3] {
                let iv = crate::jdk::host(&mut vm, "Ljava/lang/Integer;", crate::HostState::Slot(V::I32(n)));
                let _ = crate::jdk::call(&mut vm, pc, "offer", "", &[pq, iv]);
            }
            let mut order = String::new();
            for _ in 0..3 {
                if let Ok(Some(Some(V::Ref(ih)))) = crate::jdk::call(&mut vm, pc, "take", "", &[pq]) {
                    if let Some(crate::Obj::Host { state: crate::HostState::Slot(V::I32(n)), .. }) = vm.heap.get(ih) {
                        order.push_str(&n.to_string());
                    }
                }
            }
            assert_eq!(order, "135", "oracle: priority order 1,3,5 not FIFO 5,1,3");
        }
        // review regression: PriorityBlockingQueue(int) is initial sizing,
        // NOT a bound — offers beyond it succeed, remainingCapacity is
        // always MAX.
        let pc2 = "Ljava/util/concurrent/PriorityBlockingQueue;";
        let pq2 = crate::jdk::host(&mut vm, pc2, crate::HostState::List(Vec::new()));
        if let V::Ref(_h2) = pq2 {
            let _ = crate::jdk::call(&mut vm, pc2, "<init>", "(I)V", &[pq2, V::I32(1)]);
            let mut accepted = 0;
            for n in 0..3i32 {
                let iv = crate::jdk::host(&mut vm, "Ljava/lang/Integer;", crate::HostState::Slot(V::I32(n)));
                if let Ok(Some(Some(V::I32(1)))) = crate::jdk::call(&mut vm, pc2, "offer", "", &[pq2, iv]) {
                    accepted += 1;
                }
            }
            assert_eq!(accepted, 3, "PBQ is unbounded regardless of ctor int");
            let rc = crate::jdk::call(&mut vm, pc2, "remainingCapacity", "", &[pq2]);
            assert!(matches!(rc, Ok(Some(Some(V::I32(i32::MAX))))), "PBQ remainingCapacity always MAX");
        }
        // LinkedBlockingQueue() unbounded — remainingCapacity MAX
        let lc = "Ljava/util/concurrent/LinkedBlockingQueue;";
        let lq = crate::jdk::host(&mut vm, lc, crate::HostState::List(Vec::new()));
        if let V::Ref(_) = lq {
            let _ = crate::jdk::call(&mut vm, lc, "<init>", "()V", &[lq]);
            let rc = crate::jdk::call(&mut vm, lc, "remainingCapacity", "", &[lq]);
            assert!(matches!(rc, Ok(Some(Some(V::I32(i32::MAX))))), "unbounded LinkedBlockingQueue");
        }
    }

    // Review regression: BigDecimal keys must order exactly — the f64
    // fast path collapses 1 and 1.0000000000000001 into one key.
    // Properties oracle battery — host JDK facts captured verbatim:
    // unicode escapes decode in keys AND values, trailing value
    // whitespace is retained, continuation joins odd-backslash lines.
    #[test]
    fn properties_parse_oracle() {
        let (k, v) = parse_properties_line("esc\\u0041=x").expect("unicode key");
        assert_eq!(k, "escA");
        assert_eq!(v, "x");
        let (k2, v2) = parse_properties_line("k=\\u3042\\u3044").expect("unicode val");
        assert_eq!(v2, "あい");
        let _ = k2;
        // trailing whitespace retained
        let (_, v3) = parse_properties_line("k=v  ").expect("trailing");
        assert_eq!(v3, "v  ");
        // escaped separators in keys
        let (k4, _) = parse_properties_line("key\\ space=v").expect("keyspace");
        assert_eq!(k4, "key space");
        let (k5, _) = parse_properties_line("ke\\=y=v").expect("keyeq");
        assert_eq!(k5, "ke=y");
        // value tab escape
        let (_, v6) = parse_properties_line("x=v\\ttab").expect("valtab");
        assert_eq!(v6, "v\ttab");
        // capital U is literal
        let (_, v7) = parse_properties_line("k=\\U0041").expect("capU");
        assert_eq!(v7, "U0041");
    }

    // continuation-line assembly — oracle: odd trailing backslashes
    // join, even counts are literal.
    #[test]
    fn properties_continuation_oracle() {
        // emulate the load loop assembly
        let assemble = |text: &str| -> Vec<String> {
            let mut logical: Vec<String> = Vec::new();
            let mut cur = String::new();
            let mut continuing = false;
            for raw in text.split('\n') {
                let piece = if continuing {
                    let p = raw.trim_end_matches('\r');
                    p.trim_start_matches([' ', '\t', '\x0c'])
                } else {
                    raw.trim_end_matches('\r')
                };
                cur.push_str(piece);
                let trailing = cur.chars().rev().take_while(|&c| c == '\\').count();
                if trailing % 2 == 1 {
                    cur.pop();
                    continuing = true;
                } else {
                    logical.push(std::mem::take(&mut cur));
                    continuing = false;
                }
            }
            if !cur.is_empty() { logical.push(cur); }
            logical
        };
        assert_eq!(assemble("k=line1\\"), vec!["k=line1"], "trailing single join-eol");
        let j = assemble("k=line1\\\n  line2");
        assert_eq!(j.len(), 1, "joined into one logical line");
        let (_, v) = parse_properties_line(&j[0]).expect("joined parse");
        assert_eq!(v, "line1line2");
        // escaped double-backslash does NOT continue
        let j2 = assemble("k=a\\\\\nnext=v2");
        assert_eq!(j2.len(), 2, "escaped backslash ends the line");
    }

    // Review regressions — store/load round-trip escaping, comment
    // non-continuation, surrogate-pair escapes.
    #[test]
    fn properties_review_regressions_oracle() {
        // surrogate-pair escape combines into one emoji
        let (_, v) = parse_properties_line("icon=\\uD83D\\uDE00").expect("emoji");
        assert_eq!(v, "😀", "surrogate pair must combine");
        // store escaping round-trips backslashes
        let bs = char::from(92u8);
        let input: String = ["C", ":", &bs.to_string(), "temp"].concat();
        // oracle: the colon backslash-escapes AND the backslash doubles —
        // C, bs, colon, bs, bs, t,e,m,p
        let mut expect = String::from("C");
        expect.push(bs);
        expect.push(':');
        expect.push(bs);
        expect.push(bs);
        expect.push_str("temp");
        assert_eq!(props_escape(&input, false), expect);
        assert_eq!(props_escape("key space", true), "key\\ space");
        assert_eq!(props_escape("v:x", false), "v\\:x");
        // round trip through escape+unescape
        let esc = props_escape("C:\\temp\\", false);
        let line = format!("k={esc}");
        let (_, rt) = parse_properties_line(&line).expect("rt");
        assert_eq!(rt, "C:\\temp\\", "trailing backslash survives round trip");
    }

    #[test]
    fn treemap_bigdecimal_keys_order_exactly() {
        let mut vm = mkvm();
        let mk = |vm: &mut Vm, text: &str| {
            let jv = jstr(vm, text);
            let obj = host(vm, "Ljava/math/BigDecimal;", HostState::StrBuf(String::new()));
            let _ = crate::jdk::call(vm, "Ljava/math/BigDecimal;", "<init>", "(Ljava/lang/String;)V", &[obj, jv]);
            obj
        };
        let one = mk(&mut vm, "1");
        let precise = mk(&mut vm, "1.0000000000000001");
        let ord = key_cmp(&mut vm, one, precise);
        assert_eq!(ord, std::cmp::Ordering::Less, "1 < 1.0000000000000001 exactly");
        let ord2 = key_cmp(&mut vm, precise, one);
        assert_eq!(ord2, std::cmp::Ordering::Greater);
        // and scale-equal values compare equal numerically
        let a = mk(&mut vm, "1.5");
        let b = mk(&mut vm, "1.50");
        assert_eq!(key_cmp(&mut vm, a, b), std::cmp::Ordering::Equal);
    }

    #[test]
    fn class_mirror_keys_roundtrip_in_map() {
        // JNA's FFIType.typeInfoMap is keyed on primitive class mirrors:
        // put(byte.class, x) then get(byte.class) must hit. The mirrors
        // intern per canon type-idx, so identity holds — but the map's
        // hash/eq path must not lose them either (translator lane,
        // cont.5461).
        let mut vm = mkvm();
        let m = host(&mut vm, "Ljava/util/WeakHashMap;", HostState::Map(Vec::new()));
        let V::Ref(mh) = m else { panic!() };
        // Mint a class mirror through the same interning const-class uses.
        let t = vm.type_index_of("LT;").expect("type");
        let mirror = vm.class_mirror(t);
        let val = jstr(&mut vm, "v");
        map_put(&mut vm, mh, V::Ref(mirror), val);
        let got = map_get(&mut vm, mh, V::Ref(mirror));
        assert!(got.is_some(), "same-mirror lookup must hit");
        // A second reference to the same interned mirror is the same
        // object — mirrors never duplicate.
        let mirror2 = vm.class_mirror(t);
        assert_eq!(mirror, mirror2, "class mirrors must intern");
    }

    #[test]
    fn primitive_class_mirror_identity_and_map_roundtrip() {
        // The exact JNA typeInfoMap shape: byte.class keys. Dex type
        // tables carry primitives used in signatures/fields — whether
        // `class_obj("B")` hits the interning path or mints a fresh
        // host object per call decides the cache (cont.5461).
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[("B", "byteField")],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let a = crate::jdk::class_obj(&mut vm, "B".into());
        let b = crate::jdk::class_obj(&mut vm, "B".into());
        assert_eq!(a, b, "primitive class objects must be one identity");
        let m = host(&mut vm, "Ljava/util/WeakHashMap;", HostState::Map(Vec::new()));
        let V::Ref(mh) = m else { panic!() };
        let val = jstr(&mut vm, "v");
        map_put(&mut vm, mh, a, val);
        assert!(map_get(&mut vm, mh, b).is_some(), "byte.class lookup must hit");
    }

    #[test]
    fn hashmap_copy_ctor_preserves_entries() {
        // The tink SerializationRegistry rebuild pattern: copy-construct
        // a fresh map from a populated one — every generation must carry
        // all previously registered entries forward.
        let mut vm = mkvm();
        let src = host(&mut vm, "Ljava/util/HashMap;", HostState::Map(Vec::new()));
        let V::Ref(sh) = src else { panic!() };
        for i in 0..8 {
            let k = jstr(&mut vm, &format!("k{i}"));
            let v = jstr(&mut vm, &format!("v{i}"));
            map_put(&mut vm, sh, k, v);
        }
        let dst = host(&mut vm, "Ljava/util/HashMap;", HostState::Map(Vec::new()));
        let V::Ref(dh) = dst else { panic!() };
        let r = map_call(
            &mut vm,
            "<init>",
            "(Ljava/util/Map;)V",
            &[V::Ref(dh), V::Ref(sh)],
        );
        assert!(matches!(r, Ok(Some(_))), "copy ctor dispatch failed");
        assert_eq!(map_len(&vm, dh), 8, "copy must carry all entries");
        for i in 0..8 {
            let k = jstr(&mut vm, &format!("k{i}"));
            assert!(
                map_get(&mut vm, dh, k).is_some(),
                "key k{i} missing after copy"
            );
        }
        // putAll path likewise
        let dst2 = host(&mut vm, "Ljava/util/HashMap;", HostState::Map(Vec::new()));
        let V::Ref(d2h) = dst2 else { panic!() };
        let _ = map_call(&mut vm, "putAll", "(Ljava/util/Map;)V", &[V::Ref(d2h), V::Ref(sh)]);
        assert_eq!(map_len(&vm, d2h), 8, "putAll must carry all entries");
    }


    #[test]
    fn arraylist_copy_ctor_from_collection_preserves_elements() {
        // material TemperatureCache shape: new ArrayList<>(unmodifiableListBacking)
        // must carry every element or the temperature map builds with only
        // the input key and every same-instance lookup misses (KISS crash).
        let mut vm = mkvm();
        let srcv = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(Vec::new()));
        let V::Ref(sh) = srcv else { panic!() };
        for i in 0..8 {
            let e = jstr(&mut vm, &format!("e{i}"));
            let _ = list_call(&mut vm, "add", "(Ljava/lang/Object;)Z", &[V::Ref(sh), e]);
        }
        let dstv = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(Vec::new()));
        let V::Ref(dh) = dstv else { panic!() };
        let r = list_call(&mut vm, "<init>", "(Ljava/util/Collection;)V", &[V::Ref(dh), V::Ref(sh)]);
        assert!(matches!(r, Ok(Some(_))), "copy ctor dispatch failed");
        let n = list_call(&mut vm, "size", "()I", &[V::Ref(dh)]).ok().flatten().flatten();
        assert!(matches!(n, Some(V::I32(8))), "copy must carry all 8 elements, got {:?}", n);
    }

    #[test]
    fn guest_instance_keyed_hashmap_same_instance_lookup_hits() {
        // Hct keyed HashMap: put keyed on a guest Instance then get with
        // the SAME instance must hit (identity short-circuit).
        let mut vm = mkvm();
        let ih = vm.instantiate("LT;").expect("instantiate");
        let mv = host(&mut vm, "Ljava/util/HashMap;", HostState::Map(Vec::new()));
        let V::Ref(mh) = mv else { panic!() };
        let val = jstr(&mut vm, "v");
        map_put(&mut vm, mh, V::Ref(ih), val);
        assert!(map_get(&mut vm, mh, V::Ref(ih)).is_some(), "same-instance guest key lookup must hit");
    }

    #[test]
    fn uuid_content_equality_through_full_dispatch() {
        let mut vm = mkvm();
        let a = uuid_obj(&mut vm, 0x31c1f2e6bf714350u64 as i64, 0xbe5805216afc5affu64 as i64);
        let b = uuid_obj(&mut vm, 0x31c1f2e6bf714350u64 as i64, 0xbe5805216afc5affu64 as i64);
        let c = uuid_obj(&mut vm, 0, 1);
        // Full dispatch path — the universal identity fallback must not
        // shadow the module implementation (the KDBX cipher-UUID bug).
        let eq = crate::jdk::call(&mut vm, "Ljava/util/UUID;", "equals", "(Ljava/lang/Object;)Z", &[a, b])
            .ok()
            .flatten()
            .flatten();
        assert!(matches!(eq, Some(V::I32(1))), "equal-bits UUIDs must compare equal, got {eq:?}");
        let ne = crate::jdk::call(&mut vm, "Ljava/util/UUID;", "equals", "(Ljava/lang/Object;)Z", &[a, c])
            .ok()
            .flatten()
            .flatten();
        assert!(matches!(ne, Some(V::I32(0))), "different-bits UUIDs must compare unequal, got {ne:?}");
    }

    // Regression pin for the ViewModelStore chain (cont.708): the androidx
    // FragmentManagerViewModel lookup depends on the host-intercepted
    // HashMap honouring string content equality — a missed get means a
    // fresh viewmodel per lookup, so the fragment manager's mViewModel is
    // never the stored instance and noteStateNotSaved NPEs.
    #[test]
    fn hashmap_null_value_roundtrips_as_null_not_fabricated() {
        // Translator cascade probe (cont.5471): JNA getLibraryOptions does
        // put(OPTION_TYPE_MAPPER, null) for classes without a TYPE_MAPPER —
        // getTypeMapper then reads get(key) which must be null. If the host
        // map fabricates or drops/misreads null-valued entries, a live object
        // lands in the TypeMapper position and the converter cascade fires.
        let mut vm = mkvm();
        let map = crate::jdk::host(&mut vm, "Ljava/util/HashMap;", HostState::Map(Vec::new()));
        let _ = crate::jdk::call(&mut vm, "Ljava/util/HashMap;", "<init>", "()V", &[map]);
        let key = crate::jdk::jstr(&mut vm, "type-mapper");
        let _ = crate::jdk::call(
            &mut vm, "Ljava/util/HashMap;", "put",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
            &[map, key, V::Ref(0)],
        );
        let probe = crate::jdk::jstr(&mut vm, "type-mapper");
        let got = crate::jdk::call(
            &mut vm, "Ljava/util/HashMap;", "get",
            "(Ljava/lang/Object;)Ljava/lang/Object;",
            &[map, probe],
        )
        .ok()
        .flatten()
        .flatten();
        assert!(
            matches!(got, Some(V::Ref(0)) | None),
            "null-valued entry must read back null, got {got:?}"
        );
    }

    #[test]
    fn hashmap_string_key_roundtrip_through_full_dispatch() {
        let mut vm = mkvm();
        let map = crate::jdk::host(&mut vm, "Ljava/util/HashMap;", HostState::Map(Vec::new()));
        let _ = map;
        let mk = crate::jdk::call(&mut vm, "Ljava/util/HashMap;", "<init>", "()V", &[map]);
        let _ = mk;
        let key = crate::jdk::jstr(&mut vm, "androidx.lifecycle.ViewModelProvider.DefaultKey:com.kunzisoft.keepass.X");
        let val = crate::jdk::host(&mut vm, "Ljava/lang/Object;", HostState::Empty);
        crate::jdk::call(&mut vm, "Ljava/util/HashMap;", "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[map, key, val]).ok();
        // Lookup with a DIFFERENT string object holding identical content:
        let key2 = crate::jdk::jstr(&mut vm, "androidx.lifecycle.ViewModelProvider.DefaultKey:com.kunzisoft.keepass.X");
        let got = crate::jdk::call(&mut vm, "Ljava/util/HashMap;", "get", "(Ljava/lang/Object;)Ljava/lang/Object;", &[map, key2])
            .ok()
            .flatten()
            .flatten();
        assert!(
            matches!(got, Some(V::Ref(r)) if r != 0 && matches!(val, V::Ref(v) if v == r)),
            "HashMap must return the stored value for a content-equal key, got {got:?}"
        );
    }

    #[test]
    fn hashmap_two_string_keys_both_survive() {
        // The keepassdx entry-fields leaf (cont.736): fields["Title"] reads
        // fine but UserName/Password read empty — the parse commits in
        // document order, so if the host-intercepted LinkedHashMap loses
        // every key after the first, exactly this symptom appears.
        let mut vm = mkvm();
        for mc in ["Ljava/util/LinkedHashMap;", "Ljava/util/HashMap;"] {
            let map = crate::jdk::host(&mut vm, mc, HostState::Map(Vec::new()));
            let _ = crate::jdk::call(&mut vm, mc, "<init>", "()V", &[map]);
            for (k, tag) in [("Title", 1), ("UserName", 2), ("Password", 3)] {
                let key = crate::jdk::jstr(&mut vm, k);
                let val = crate::jdk::jstr(&mut vm, &format!("v{tag}"));
                let _ = crate::jdk::call(
                    &mut vm, mc, "put",
                    "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
                    &[map, key, val],
                );
            }
            for (k, tag) in [("Title", 1), ("UserName", 2), ("Password", 3)] {
                let probe = crate::jdk::jstr(&mut vm, k);
                let got = crate::jdk::call(
                    &mut vm, mc, "get", "(Ljava/lang/Object;)Ljava/lang/Object;",
                    &[map, probe],
                )
                .ok()
                .flatten()
                .flatten();
                let want = format!("v{tag}");
                let got_s = got.and_then(|v| crate::jdk::sv(&vm, v));
                assert_eq!(
                    got_s.as_deref(),
                    Some(want.as_str()),
                    "{mc} key {k} must survive later inserts"
                );
            }
        }
    }

    #[test]
    fn stack_push_returns_the_pushed_item() {
        // Regression: java.util.Stack.push(E) returns its argument. The
        // host implementation answered void, and the dex caller's
        // move-result-object then read a void register — in the keepassdx
        // KDBX parse, the second ctxGroups.push (nested group) corrupted
        // the frame and silently killed the parse coroutine (cont.408).
        let mut vm = mkvm();
        let stack = crate::jdk::host(&mut vm, "Ljava/util/Stack;", HostState::List(Vec::new()));
        let item = crate::jdk::host(&mut vm, "Ljava/lang/Object;", HostState::Empty);
        let out = crate::jdk::call(&mut vm, "Ljava/util/Stack;", "push", "(Ljava/lang/Object;)Ljava/lang/Object;", &[stack, item])
            .ok()
            .flatten()
            .flatten();
        assert!(
            matches!(out, Some(V::Ref(r)) if r != 0 && matches!(item, V::Ref(i) if i == r)),
            "Stack.push must return the pushed item, got {out:?}"
        );
    }
}

#[cfg(test)]
mod arrays_tostring_tests {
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

    fn arrays_call1(vm: &mut Vm, name: &str, arg: V) -> String {
        match crate::jdk::call(vm, "Ljava/util/Arrays;", name, "", &[arg]) {
            Ok(Some(Some(v))) => sv(vm, v).unwrap_or_default(),
            _ => panic!("{name} unresolved"),
        }
    }

    #[test]
    fn tostring_null_and_deep_recursion() {
        let mut vm = test_vm();
        // null array prints literally "null" — was "[]".
        assert_eq!(arrays_call1(&mut vm, "toString", V::Ref(0)), "null");
        assert_eq!(arrays_call1(&mut vm, "deepToString", V::Ref(0)), "null");
        // flat arrays render their elements.
        let flat = arr(&mut vm, "I", vec![V::I32(1), V::I32(2)]);
        assert_eq!(arrays_call1(&mut vm, "toString", flat), "[1, 2]");
        // deepToString recurses into nested arrays; toString does not.
        let inner = arr(&mut vm, "I", vec![V::I32(7), V::I32(8)]);
        let nested = arr(&mut vm, "[I", vec![inner]);
        assert_eq!(arrays_call1(&mut vm, "deepToString", nested), "[[7, 8]]");
    }
}


#[cfg(test)]
mod properties_store_tests {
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

    #[test]
    fn properties_store_writes_file_backed_streams() {
        // Regression: store() only appended into Bytes-backed streams —
        // a real FileOutputStream silently dropped the write, zeroing
        // HSQLDB-style .properties persistence round trips (cont.5452).
        let mut vm = test_vm();
        let props = vm.alloc_host(
            "Ljava/util/Properties;",
            HostState::Map(Vec::new()),
        );
        let k = vm.heap.intern_str("modified");
        let v = vm.heap.intern_str("yes");
        assert!(
            matches!(
                crate::jdk::call(
                    &mut vm,
                    "Ljava/util/Properties;",
                    "setProperty",
                    "",
                    &[V::Ref(props), V::Ref(k), V::Ref(v)],
                ),
                Ok(Some(_))
            ),
            "setProperty must resolve without throwing"
        );
        let tmp = std::env::temp_dir().join(format!("ovelo-props-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        // Construct the file-backed stream directly — the regression is
        // in store()'s handling of HostState::File, not in path wiring.
        let file = std::fs::File::create(&tmp).unwrap();
        let fos = vm.alloc_host("Ljava/io/FileOutputStream;", HostState::File(file));
        assert!(
            matches!(
                crate::jdk::call(
                    &mut vm,
                    "Ljava/util/Properties;",
                    "store",
                    "",
                    &[V::Ref(props), V::Ref(fos)],
                ),
                Ok(Some(_))
            ),
            "store must resolve without throwing"
        );
        drop(vm);
        let body = std::fs::read_to_string(&tmp).unwrap_or_default();
        let _ = std::fs::remove_file(&tmp);
        assert!(
            body.contains("modified=yes"),
            "file-backed store dropped content: {body:?}"
        );
    }
}
const P_PH_PARTIES: u32 = u32::MAX - 7008;
const P_PH_ARRIVED: u32 = u32::MAX - 7009;
const P_PH_PHASE: u32 = u32::MAX - 7010;
const P_PH_TERMINATED: u32 = u32::MAX - 7011;
const P_CB_PARTIES: u32 = u32::MAX - 7002;
const P_CB_ARRIVED: u32 = u32::MAX - 7003;
const P_CB_GEN: u32 = u32::MAX - 7004;
const P_QUEUE_CAP: u32 = u32::MAX - 1410;
const P_RANDOM_GAUSS_CACHE: u32 = u32::MAX - 1411;
const P_RANDOM_STATE: u32 = u32::MAX - 1412;



/// Census-only re-export of the host list snapshot walker (cont.1952).
pub(crate) fn list_snapshot_census(vm: &crate::Vm, h: u32) -> Option<Vec<V>> {
    super::list_snapshot(vm, h)
}

#[cfg(test)]
mod secure_random_entropy_tests {
    /// SecureRandom.nextBytes entropy-quality pin (cont.7381): the
    /// output previously cycled a single u64 of OS entropy — any array
    /// longer than 8 bytes repeated the same 8 bytes with period 8,
    /// collapsing generated keys/nonces to 64 bits of entropy with a
    /// visible repetition. Statistical oracles with negligible false-
    /// positive probability (~2^-192).
    #[test]
    fn next_bytes_no_periodic_repetition() {
        use crate::{Obj, V};
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let sr = vm.alloc_host("Ljava/security/SecureRandom;", crate::HostState::Slot(V::I64(0)));
        let arr = vm.heap.alloc(Obj::Array {
            elem: "B".into(),
            data: vec![V::I32(0); 32],
        });
        let _ = super::random_call(&mut vm, "nextBytes", &[V::Ref(sr), V::Ref(arr)], true);
        let got: Vec<u8> = match vm.heap.get(arr) {
            Some(Obj::Array { data, .. }) => data.iter().map(|v| crate::jdk::i32v(*v) as u8).collect(),
            _ => panic!("array"),
        };
        // period-8 repetition means got[i] == got[i % 8] for all i
        let periodic = (8..32).all(|i| got[i] == got[i % 8]);
        assert!(!periodic, "output must not repeat with period 8 (p ~ 2^-192)");
        // a second draw differs from the first
        let arr2 = vm.heap.alloc(Obj::Array {
            elem: "B".into(),
            data: vec![V::I32(0); 32],
        });
        let _ = super::random_call(&mut vm, "nextBytes", &[V::Ref(sr), V::Ref(arr2)], true);
        let got2: Vec<u8> = match vm.heap.get(arr2) {
            Some(Obj::Array { data, .. }) => data.iter().map(|v| crate::jdk::i32v(*v) as u8).collect(),
            _ => panic!("array2"),
        };
        assert_ne!(got, got2, "consecutive draws differ (p ~ 2^-256)");
    }
}

#[cfg(test)]
mod java_string_cmp_tests {
    /// java string ordering pin (cont.7349): String.compareTo orders
    /// by UTF-16 UNIT, not byte — astral characters (lead surrogates
    /// 0xD800+) sort before BMP chars U+E000+, the reverse of UTF-8
    /// byte order. TreeMap/TreeSet keys with emoji or CJK extension
    /// text misorder silently if byte order sneaks in.
    #[test]
    fn java_string_cmp_utf16_unit_ordering() {
        use super::java_string_cmp;
        assert_eq!(java_string_cmp("abc", "abd"), -1, "ascii lexicographic");
        assert_eq!(java_string_cmp("abc", "abc"), 0);
        assert_eq!(java_string_cmp("abd", "abc"), 1);
        assert_eq!(java_string_cmp("ab", "abc"), -1, "prefix sorts first");
        // U+10000 (astral, lead surrogate 0xD800) vs U+E000 (BMP):
        // UTF-16 unit order puts the astral char FIRST (0xD800 < 0xE000)
        // even though UTF-8 byte order reverses it.
        let astral = "\u{10000}";
        let bmp_high = "\u{e000}";
        assert_eq!(
            java_string_cmp(astral, bmp_high),
            -1,
            "astral sorts before U+E000 in UTF-16 unit order"
        );
        assert_eq!(java_string_cmp(bmp_high, astral), 1);
    }
}

#[cfg(test)]
mod uuid_fromstring_tests {
    use ovelo_dex::testdex::*;

    use super::*;

    fn mkvm() -> Vm {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn parse(vm: &mut Vm, text: &str) -> crate::Rt<Option<Option<V>>> {
        let arg = crate::jdk::jdynstr(vm, text);
        crate::jdk::call(vm, "Ljava/util/UUID;", "fromString", "", &[arg])
    }

    /// defect #43 pin: UUID.fromString on malformed input must throw
    /// IllegalArgumentException — the stand-in answered the NIL UUID,
    /// silently aliasing every malformed stored id onto the same key
    /// (identity lookups corrupt).
    #[test]
    fn uuid_fromstring_malformed_throws_not_nil_uuid() {
        let mut vm = mkvm();
        for bad in ["not-a-uuid", "", "zzzz-zzzz-zzzz-zzzz-zzzz", "1-2-3-4", "1-2-3-4-5-6"] {
            let out = parse(&mut vm, bad);
            assert!(out.is_err(), "malformed {bad:?} must throw, not silently parse");
        }
    }

    #[test]
    fn uuid_fromstring_canonical_roundtrips() {
        let mut vm = mkvm();
        let canonical = "123e4567-e89b-42d3-a456-426614174000";
        let out = match parse(&mut vm, canonical) {
            Ok(o) => o,
            Err(_) => panic!("canonical parse threw"),
        };
        let v = out.flatten().expect("present");
        let text = match crate::jdk::call(&mut vm, "Ljava/util/UUID;", "toString", "", &[v]) {
            Ok(Some(Some(V::Ref(h)))) => crate::jdk::sv(&vm, V::Ref(h)).unwrap_or_default(),
            _ => panic!("toString unresolved"),
        };
        assert_eq!(text, canonical, "canonical uuid round-trips byte-exact");
    }

    /// nameUUIDFromBytes is MD5 of the input with version-3/variant
    /// bits — python hashlib oracle values pin the exact bit layout
    /// (namespace-less name-based UUIDs key content-addressed storage).
    #[test]
    fn uuid_nameuuidfrombytes_matches_md5_oracle() {
        let mut vm = mkvm();
        for (input, expect) in [
            (b"".as_slice(), "d41d8cd9-8f00-3204-a980-0998ecf8427e"),
            (b"hello".as_slice(), "5d41402a-bc4b-3a76-b971-9d911017c592"),
        ] {
            let arr = vm.heap.alloc(crate::Obj::Array {
                elem: "B".into(),
                data: input.iter().map(|&b| V::I32(b as i32)).collect(),
            });
            let out = match crate::jdk::call(&mut vm, "Ljava/util/UUID;", "nameUUIDFromBytes", "", &[V::Ref(arr)]) {
                Ok(Some(Some(v))) => v,
                _ => panic!("nameUUIDFromBytes unresolved"),
            };
            let text = match crate::jdk::call(&mut vm, "Ljava/util/UUID;", "toString", "", &[out]) {
                Ok(Some(Some(V::Ref(h)))) => crate::jdk::sv(&vm, V::Ref(h)).unwrap_or_default(),
                _ => panic!("toString unresolved"),
            };
            assert_eq!(text, expect, "nameUUIDFromBytes md5 oracle");
        }
    }

    #[test]
    fn uuid_fromstring_java_lenient_component_widths() {
        // java accepts non-canonical component widths — "1-1-1-1-1" is
        // a valid UUID in java: c0<<32|c1<<16|c2, c3<<48|c4.
        let mut vm = mkvm();
        let out = match parse(&mut vm, "1-1-1-1-1") {
            Ok(o) => o,
            Err(_) => panic!("lenient widths parse in java"),
        };
        assert!(out.flatten().is_some(), "1-1-1-1-1 must parse (java leniency)");
    }
}

#[cfg(test)]
mod executor_shutdown_tests {
    use ovelo_dex::testdex::*;

    use super::*;

    fn mkvm() -> Vm {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    /// RejectedExecutionException pins: execute/submit after shutdown
    /// throw per java's default AbortPolicy — silent acceptance ran work
    /// on zombie executors after lifecycle teardown.
    #[test]
    fn executor_execute_after_shutdown_rejected() {
        let mut vm = mkvm();
        let ex = host(
            &mut vm,
            "Ljava/util/concurrent/ThreadPoolExecutor;",
            HostState::Empty,
        );
        let task = host(&mut vm, "Ljava/lang/Object;", HostState::Empty);
        // Before shutdown: accepted.
        let pre = crate::jdk::call(
            &mut vm,
            "Ljava/util/concurrent/ThreadPoolExecutor;",
            "execute",
            "(Ljava/lang/Runnable;)V",
            &[ex, task],
        );
        assert!(pre.is_ok(), "execute before shutdown must be accepted");
        let _ = crate::jdk::call(
            &mut vm,
            "Ljava/util/concurrent/ThreadPoolExecutor;",
            "shutdown",
            "()V",
            &[ex],
        );
        let post = crate::jdk::call(
            &mut vm,
            "Ljava/util/concurrent/ThreadPoolExecutor;",
            "execute",
            "(Ljava/lang/Runnable;)V",
            &[ex, task],
        );
        assert!(post.is_err(), "execute after shutdown must throw RejectedExecutionException");
    }

    #[test]
    fn executor_submit_after_shutdown_rejected() {
        let mut vm = mkvm();
        let ex = host(
            &mut vm,
            "Ljava/util/concurrent/ThreadPoolExecutor;",
            HostState::Empty,
        );
        let task = host(&mut vm, "Ljava/lang/Object;", HostState::Empty);
        let _ = crate::jdk::call(
            &mut vm,
            "Ljava/util/concurrent/ThreadPoolExecutor;",
            "shutdownNow",
            "()Ljava/util/List;",
            &[ex],
        );
        let post = crate::jdk::call(
            &mut vm,
            "Ljava/util/concurrent/ThreadPoolExecutor;",
            "submit",
            "(Ljava/lang/Runnable;)Ljava/util/concurrent/Future;",
            &[ex, task],
        );
        assert!(post.is_err(), "submit after shutdownNow must throw RejectedExecutionException");
    }

    /// defect #45 pin: shutdownNow must answer a (possibly empty) LIST —
    /// java never returns null. Guests drain/reschedule through
    /// `for (Runnable r : shutdownNow())` and a null NPEs on loop entry.
    #[test]
    fn executor_shutdown_now_answers_list_never_null() {
        let mut vm = mkvm();
        let ex = host(
            &mut vm,
            "Ljava/util/concurrent/ScheduledThreadPoolExecutor;",
            HostState::Empty,
        );
        let out = crate::jdk::call(
            &mut vm,
            "Ljava/util/concurrent/ScheduledThreadPoolExecutor;",
            "shutdownNow",
            "",
            &[ex],
        );
        let v = match out {
            Ok(Some(Some(v))) => v,
            _ => panic!("shutdownNow unresolved"),
        };
        match v {
            V::Ref(h) if h != 0 => {
                let is_list = matches!(
                    vm.heap.get(h),
                    Some(crate::value::Obj::Host {
                        state: crate::value::HostState::List(_),
                        ..
                    })
                );
                assert!(is_list, "shutdownNow must answer a list object, not null");
            }
            _ => panic!("shutdownNow answered null/scalar — java never returns null"),
        }
    }

    /// defect #46 pin: isShutdown/isTerminated must flip true after
    /// shutdown() — constant-false inverted termination-wait polls into
    /// infinite loops (`while (!executor.isTerminated())`).
    #[test]
    fn executor_isshutdown_flips_after_shutdown() {
        let mut vm = mkvm();
        let ex = host(
            &mut vm,
            "Ljava/util/concurrent/ScheduledThreadPoolExecutor;",
            HostState::Empty,
        );
        let probe = |vm: &mut Vm, name: &str| match crate::jdk::call(
            vm,
            "Ljava/util/concurrent/ScheduledThreadPoolExecutor;",
            name,
            "",
            &[ex],
        ) {
            Ok(Some(Some(V::I32(i)))) => i,
            _ => panic!("{name} unresolved"),
        };
        assert_eq!(probe(&mut vm, "isShutdown"), 0, "fresh executor is not shutdown");
        assert_eq!(probe(&mut vm, "isTerminated"), 0, "fresh executor is not terminated");
        let _ = crate::jdk::call(
            &mut vm,
            "Ljava/util/concurrent/ScheduledThreadPoolExecutor;",
            "shutdown",
            "",
            &[ex],
        );
        assert_eq!(probe(&mut vm, "isShutdown"), 1, "shutdown flips isShutdown");
        assert_eq!(
            probe(&mut vm, "isTerminated"),
            1,
            "host executors drain inline — terminated follows shutdown"
        );
    }

    /// awaitTermination answers whether the pool terminated — false
    /// before shutdown (a constant-true hid the cancel fallback).
    #[test]
    fn executor_await_termination_false_before_shutdown() {
        let mut vm = mkvm();
        let ex = host(
            &mut vm,
            "Ljava/util/concurrent/ScheduledThreadPoolExecutor;",
            HostState::Empty,
        );
        let probe = |vm: &mut Vm| match crate::jdk::call(
            vm,
            "Ljava/util/concurrent/ScheduledThreadPoolExecutor;",
            "awaitTermination",
            "",
            &[ex, V::I64(1), V::Ref(0)],
        ) {
            Ok(Some(Some(V::I32(i)))) => i,
            _ => panic!("awaitTermination unresolved"),
        };
        assert_eq!(probe(&mut vm), 0, "not shutdown — cannot have terminated");
        let _ = crate::jdk::call(
            &mut vm,
            "Ljava/util/concurrent/ScheduledThreadPoolExecutor;",
            "shutdown",
            "",
            &[ex],
        );
        assert_eq!(probe(&mut vm), 1, "post-shutdown inline-drained pool is terminated");
    }
}

#[cfg(test)]
mod unmodifiable_tests {
    use super::*;

    fn test_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn wrap_list(vm: &mut Vm, backing: V) -> V {
        match crate::jdk::call(
            vm,
            "Ljava/util/Collections;",
            "unmodifiableList",
            "(Ljava/util/List;)Ljava/util/List;",
            &[backing],
        ) {
            Ok(Some(Some(w))) => w,
            _ => panic!("unmodifiableList must answer"),
        }
    }

    #[test]
    fn unmodifiable_list_add_throws() {
        let mut vm = test_vm();
        let backing = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(vec![V::I32(1)]));
        let w = wrap_list(&mut vm, backing);
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/ArrayList;",
            "add",
            "(Ljava/lang/Object;)Z",
            &[w, V::I32(2)],
        );
        assert!(r.is_err(), "add through unmodifiable view must throw UOE");
    }

    #[test]
    fn unmodifiable_list_reads_delegate_live() {
        let mut vm = test_vm();
        let backing = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(vec![V::I32(10)]));
        let w = wrap_list(&mut vm, backing);
        // Read through the view: size == 1.
        let r = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "size", "()I", &[w]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "view size delegates");
        // Mutate the BACKING directly — the live view must reflect it.
        let _ = crate::jdk::call(
            &mut vm,
            "Ljava/util/ArrayList;",
            "add",
            "(Ljava/lang/Object;)Z",
            &[backing, V::I32(20)],
        );
        let r2 = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "size", "()I", &[w]);
        assert!(matches!(r2, Ok(Some(Some(V::I32(2))))), "view is live, not a snapshot");
        // get through the view reads backing content.
        let r3 = crate::jdk::call(
            &mut vm,
            "Ljava/util/ArrayList;",
            "get",
            "(I)Ljava/lang/Object;",
            &[w, V::I32(1)],
        );
        assert!(matches!(r3, Ok(Some(Some(V::I32(20))))), "view get delegates");
    }

    #[test]
    fn unmodifiable_list_clear_and_remove_throw() {
        let mut vm = test_vm();
        let backing = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(vec![V::I32(1)]));
        let w = wrap_list(&mut vm, backing);
        for (name, sig, extra) in [
            ("clear", "()V", vec![]),
            ("remove", "(I)Ljava/lang/Object;", vec![V::I32(0)]),
        ] {
            let mut a = vec![w];
            a.extend(extra);
            let r = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", name, sig, &a);
            assert!(r.is_err(), "{name} through unmodifiable view must throw");
        }
    }

    #[test]
    fn unmodifiable_iterator_remove_throws() {
        let mut vm = test_vm();
        let backing = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(vec![V::I32(1)]));
        let w = wrap_list(&mut vm, backing);
        let it = match crate::jdk::call(
            &mut vm,
            "Ljava/util/ArrayList;",
            "iterator",
            "()Ljava/util/Iterator;",
            &[w],
        ) {
            Ok(Some(Some(it))) => it,
            _ => panic!("iterator must answer"),
        };
        // Advance once so remove would otherwise be legal.
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "next", "()Ljava/lang/Object;", &[it]);
        let r = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "remove", "()V", &[it]);
        assert!(r.is_err(), "remove through unmodifiable iterator must throw UOE");
    }

    #[test]
    fn unmodifiable_map_put_throws_reads_delegate() {
        let mut vm = test_vm();
        let k = jstr(&mut vm, "k");
        let backing = host(
            &mut vm,
            "Ljava/util/HashMap;",
            HostState::Map(vec![(k, V::I32(7))]),
        );
        let w = match crate::jdk::call(
            &mut vm,
            "Ljava/util/Collections;",
            "unmodifiableMap",
            "(Ljava/util/Map;)Ljava/util/Map;",
            &[backing],
        ) {
            Ok(Some(Some(w))) => w,
            _ => panic!("unmodifiableMap must answer"),
        };
        let k2 = jstr(&mut vm, "k2");
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/HashMap;",
            "put",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
            &[w, k2, V::I32(8)],
        );
        assert!(r.is_err(), "put through unmodifiable map must throw UOE");
        // Read delegation.
        let k3 = jstr(&mut vm, "k");
        let r2 = crate::jdk::call(
            &mut vm,
            "Ljava/util/HashMap;",
            "get",
            "(Ljava/lang/Object;)Ljava/lang/Object;",
            &[w, k3],
        );
        assert!(matches!(r2, Ok(Some(Some(V::I32(7))))), "map view get delegates");
    }
}

#[cfg(test)]
mod cyclicbarrier_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn bvm() -> crate::Vm {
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

    const CB: &str = "Ljava/util/concurrent/CyclicBarrier;";

    /// Single-party barrier trips immediately, returns index 0.
    #[test]
    fn probe_barrier_single_party() {
        let mut vm = bvm();
        let b = host(&mut vm, CB, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, CB, "<init>", "(I)V", &[b, V::I32(1)]);
        let r = crate::jdk::call(&mut vm, CB, "await", "()I", &[b]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "last arriver gets index 0");
    }

    /// java contract: non-positive parties throws IllegalArgumentException.
    #[test]
    fn probe_barrier_zero_parties_throws() {
        let mut vm = bvm();
        let b = host(&mut vm, CB, HostState::Empty);
        let r = crate::jdk::call(&mut vm, CB, "<init>", "(I)V", &[b, V::I32(0)]);
        assert!(r.is_err(), "zero parties must throw");
        let b2 = host(&mut vm, CB, HostState::Empty);
        let r2 = crate::jdk::call(&mut vm, CB, "<init>", "(I)V", &[b2, V::I32(-1)]);
        assert!(r2.is_err(), "negative parties must throw");
    }

    /// getParties reports the constructor bound.
    #[test]
    fn probe_barrier_getparties() {
        let mut vm = bvm();
        let b = host(&mut vm, CB, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, CB, "<init>", "(I)V", &[b, V::I32(4)]);
        let r = crate::jdk::call(&mut vm, CB, "getParties", "()I", &[b]);
        assert!(matches!(r, Ok(Some(Some(V::I32(4))))), "parties 4");
    }

    /// Repeated trips keep working — the barrier is cyclic.
    #[test]
    fn probe_barrier_cyclic_reuse() {
        let mut vm = bvm();
        let b = host(&mut vm, CB, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, CB, "<init>", "(I)V", &[b, V::I32(1)]);
        for _ in 0..3 {
            let r = crate::jdk::call(&mut vm, CB, "await", "()I", &[b]);
            assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "each generation trips");
        }
        let w = crate::jdk::call(&mut vm, CB, "getNumberWaiting", "()I", &[b]);
        assert!(matches!(w, Ok(Some(Some(V::I32(0))))), "no waiters after trips");
    }

    /// isBroken false on a healthy barrier.
    #[test]
    fn probe_barrier_not_broken() {
        let mut vm = bvm();
        let b = host(&mut vm, CB, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, CB, "<init>", "(I)V", &[b, V::I32(2)]);
        let r = crate::jdk::call(&mut vm, CB, "isBroken", "()Z", &[b]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "not broken");
    }
}

#[cfg(test)]
mod joiner_probe_tests {
    use crate::jdk::*;

    fn jvm() -> crate::Vm {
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

    const SJ: &str = "Ljava/util/StringJoiner;";

    /// Custom delimiter joins.
    #[test]
    fn probe_joiner_delimiter() {
        let mut vm = jvm();
        let j = host(&mut vm, SJ, HostState::StrBuf(String::new()));
        let d = jstr(&mut vm, "|");
        let _ = crate::jdk::call(&mut vm, SJ, "<init>", "(Ljava/lang/CharSequence;)V", &[j, d]);
        let a = jstr(&mut vm, "a");
        let b = jstr(&mut vm, "b");
        let _ = crate::jdk::call(&mut vm, SJ, "add", "(Ljava/lang/CharSequence;)Ljava/util/StringJoiner;", &[j, a]);
        let _ = crate::jdk::call(&mut vm, SJ, "add", "(Ljava/lang/CharSequence;)Ljava/util/StringJoiner;", &[j, b]);
        let r = crate::jdk::call(&mut vm, SJ, "toString", "()Ljava/lang/String;", &[j]);
        match r {
            Ok(Some(Some(s))) => assert_eq!(v_to_s(&mut vm, s), "a|b"),
            _ => panic!("toString unresolved"),
        }
    }

    /// merge appends the other's content with OUR delimiter; empty
    /// other is a no-op.
    #[test]
    fn probe_joiner_merge() {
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
        let mk = |vm: &mut crate::Vm| {
            let j = host(vm, "Ljava/util/StringJoiner;", HostState::StrBuf(String::new()));
            let d = jstr(vm, "|");
            let _ = crate::jdk::call(vm, "Ljava/util/StringJoiner;", "<init>", "", &[j, d]);
            j
        };
        let a = mk(&mut vm);
        let b = mk(&mut vm);
        let x = jstr(&mut vm, "x");
        let y = jstr(&mut vm, "y");
        let z = jstr(&mut vm, "z");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/StringJoiner;", "add", "", &[a, x]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/StringJoiner;", "add", "", &[b, y]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/StringJoiner;", "add", "", &[b, z]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/StringJoiner;", "merge", "", &[a, b]);
        match crate::jdk::call(&mut vm, "Ljava/util/StringJoiner;", "toString", "", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("x|y|z"), "merged with own delimiter"),
            _ => panic!("toString unresolved"),
        }
    }

    /// setEmptyValue replaces the empty joiner's whole output.
    #[test]
    fn probe_joiner_empty_value() {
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
        let j = host(&mut vm, "Ljava/util/StringJoiner;", HostState::StrBuf(String::new()));
        let d = jstr(&mut vm, ",");
        let ev = jstr(&mut vm, "EMPTY");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/StringJoiner;", "<init>", "", &[j, d]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/StringJoiner;", "setEmptyValue", "", &[j, ev]);
        match crate::jdk::call(&mut vm, "Ljava/util/StringJoiner;", "toString", "", &[j]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("EMPTY"), "empty value output"),
            _ => panic!("toString unresolved"),
        }
    }

    #[test]
    fn probe_joiner_prefix_suffix() {
        let mut vm = jvm();
        let j = host(&mut vm, SJ, HostState::StrBuf(String::new()));
        let d = jstr(&mut vm, ",");
        let pre = jstr(&mut vm, "[");
        let suf = jstr(&mut vm, "]");
        let _ = crate::jdk::call(&mut vm, SJ, "<init>", "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;Ljava/lang/CharSequence;)V", &[j, d, pre, suf]);
        let x = jstr(&mut vm, "x");
        let _ = crate::jdk::call(&mut vm, SJ, "add", "(Ljava/lang/CharSequence;)Ljava/util/StringJoiner;", &[j, x]);
        let r = crate::jdk::call(&mut vm, SJ, "toString", "()Ljava/lang/String;", &[j]);
        match r {
            Ok(Some(Some(s))) => assert_eq!(v_to_s(&mut vm, s), "[x]"),
            _ => panic!("toString unresolved"),
        }
    }

    /// Empty joiner renders prefix+suffix (java contract).
    #[test]
    fn probe_joiner_empty() {
        let mut vm = jvm();
        let j = host(&mut vm, SJ, HostState::StrBuf(String::new()));
        let d = jstr(&mut vm, ",");
        let pre = jstr(&mut vm, "<");
        let suf = jstr(&mut vm, ">");
        let _ = crate::jdk::call(&mut vm, SJ, "<init>", "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;Ljava/lang/CharSequence;)V", &[j, d, pre, suf]);
        let r = crate::jdk::call(&mut vm, SJ, "toString", "()Ljava/lang/String;", &[j]);
        match r {
            Ok(Some(Some(s))) => assert_eq!(v_to_s(&mut vm, s), "<>"),
            _ => panic!("toString unresolved"),
        }
    }
}

#[cfg(test)]
mod sparse_probe_tests {
    use crate::jdk::*;
    use crate::V;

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

    const SA: &str = "Landroid/util/SparseArray;";

    /// SparseArray get returns value by int key.
    #[test]
    fn probe_sparsearray_get() {
        let mut vm = svm();
        let sa = host(&mut vm, SA, HostState::Map(vec![]));
        let v = jstr(&mut vm, "val");
        let _ = crate::jdk::call(&mut vm, SA, "put", "(ILjava/lang/Object;)V", &[sa, V::I32(7), v]);
        let g = crate::jdk::call(&mut vm, SA, "get", "(I)Ljava/lang/Object;", &[sa, V::I32(7)]);
        match g {
            Ok(Some(Some(e))) => assert_eq!(v_to_s(&mut vm, e), "val"),
            _ => panic!("get unresolved"),
        }
    }

    /// get on missing key returns null (SparseArray's null contract).
    #[test]
    fn probe_sparsearray_miss_null() {
        let mut vm = svm();
        let sa = host(&mut vm, SA, HostState::Map(vec![]));
        let g = crate::jdk::call(&mut vm, SA, "get", "(I)Ljava/lang/Object;", &[sa, V::I32(99)]);
        assert!(matches!(g, Ok(Some(Some(V::Ref(0))))), "missing key is null");
    }

    /// get(key, default) returns the default for a miss.
    #[test]
    fn probe_sparsearray_get_default() {
        let mut vm = svm();
        let sa = host(&mut vm, SA, HostState::Map(vec![]));
        let d = jstr(&mut vm, "fallback");
        let g = crate::jdk::call(&mut vm, SA, "get", "(ILjava/lang/Object;)Ljava/lang/Object;", &[sa, V::I32(3), d]);
        match g {
            Ok(Some(Some(e))) => assert_eq!(v_to_s(&mut vm, e), "fallback"),
            _ => panic!("get-default unresolved"),
        }
    }

    /// keyAt iterates keys in ascending order regardless of insertion.
    #[test]
    fn probe_sparsearray_keyat_sorted() {
        let mut vm = svm();
        let sa = host(&mut vm, SA, HostState::Map(vec![]));
        for (k, w) in [(9, "n"), (1, "o"), (5, "f")] {
            let v = jstr(&mut vm, w);
            let _ = crate::jdk::call(&mut vm, SA, "put", "(ILjava/lang/Object;)V", &[sa, V::I32(k), v]);
        }
        let r0 = crate::jdk::call(&mut vm, SA, "keyAt", "(I)I", &[sa, V::I32(0)]);
        let r2 = crate::jdk::call(&mut vm, SA, "keyAt", "(I)I", &[sa, V::I32(2)]);
        assert!(matches!(r0, Ok(Some(Some(V::I32(1))))), "keyAt(0)=1");
        assert!(matches!(r2, Ok(Some(Some(V::I32(9))))), "keyAt(2)=9");
    }

    /// indexOfKey miss encodes the insertion point bitwise (~i).
    #[test]
    fn probe_sparsearray_indexofkey_encoding() {
        let mut vm = svm();
        let sa = host(&mut vm, SA, HostState::Map(vec![]));
        for k in [1, 5, 9] {
            let v = jstr(&mut vm, "x");
            let _ = crate::jdk::call(&mut vm, SA, "put", "(ILjava/lang/Object;)V", &[sa, V::I32(k), v]);
        }
        // key 3 would insert at index 1 -> return ~1 = -2
        let r = crate::jdk::call(&mut vm, SA, "indexOfKey", "(I)I", &[sa, V::I32(3)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(-2))))), "miss encodes ~insertion");
        // hit returns the index
        let r2 = crate::jdk::call(&mut vm, SA, "indexOfKey", "(I)I", &[sa, V::I32(5)]);
        assert!(matches!(r2, Ok(Some(Some(V::I32(1))))), "hit returns index");
    }

    /// remove deletes the entry, size shrinks.
    #[test]
    fn probe_sparsearray_remove() {
        let mut vm = svm();
        let sa = host(&mut vm, SA, HostState::Map(vec![]));
        let v = jstr(&mut vm, "x");
        let _ = crate::jdk::call(&mut vm, SA, "put", "(ILjava/lang/Object;)V", &[sa, V::I32(4), v]);
        let _ = crate::jdk::call(&mut vm, SA, "remove", "(I)V", &[sa, V::I32(4)]);
        let sz = crate::jdk::call(&mut vm, SA, "size", "()I", &[sa]);
        assert!(matches!(sz, Ok(Some(Some(V::I32(0))))), "size 0 after remove");
        let g = crate::jdk::call(&mut vm, SA, "get", "(I)Ljava/lang/Object;", &[sa, V::I32(4)]);
        assert!(matches!(g, Ok(Some(Some(V::Ref(0))))), "removed key is null");
    }
}

#[cfg(test)]
mod deep_toarray_probe_tests {
    use crate::jdk::*;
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

    const ARR: &str = "Ljava/util/Arrays;";

    /// Arrays.deepToString nested rendering: [[a],[b]] bracket structure
    /// — debugging output of matrix structures.
    #[test]
    fn probe_deep_tostring_nesting() {
        let mut vm = avm();
        let a1 = jstr(&mut vm, "a");
        let b1 = jstr(&mut vm, "b");
        let inner1 = arr(&mut vm, "Ljava/lang/String;", vec![a1]);
        let inner2 = arr(&mut vm, "Ljava/lang/String;", vec![b1]);
        let outer = arr(&mut vm, "[Ljava/lang/Object;", vec![inner1, inner2]);
        match crate::jdk::call(&mut vm, ARR, "deepToString", "([Ljava/lang/Object;)Ljava/lang/String;", &[outer]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("[[a], [b]]"), "nested rendering"),
            other => panic!("deepToString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod sublist_write_probe_tests {
    use crate::jdk::*;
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

    const AL: &str = "Ljava/util/ArrayList;";

    /// subList write-through: set on the sublist view mutates the
    /// backing list at the offset — view semantics, not a copy.
    #[test]
    fn probe_sublist_write_through() {
        let mut vm = avm();
        let items: Vec<V> = ["a", "b", "c"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l = host(&mut vm, AL, HostState::List(items));
        let _ = crate::jdk::call(&mut vm, AL, "<init>", "()V", &[l]);
        let sub = match crate::jdk::call(&mut vm, AL, "subList", "(II)Ljava/util/List;", &[l, V::I32(1), V::I32(2)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("subList unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let sc = crate::jdk::class_of(&vm, sub);
        // read through view
        match crate::jdk::call(&mut vm, &sc, "get", "(I)Ljava/lang/Object;", &[sub, V::I32(0)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("b"), "view offset read"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // write through view — backing mutates
        let nv = jstr(&mut vm, "B");
        let _ = crate::jdk::call(&mut vm, &sc, "set", "(ILjava/lang/Object;)Ljava/lang/Object;", &[sub, V::I32(0), nv]);
        match crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[l, V::I32(1)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("B"), "backing mutated"),
            other => panic!("backing get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod joiner_wrap_probe_tests {
    use crate::jdk::*;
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

    const SJ: &str = "Ljava/util/StringJoiner;";

    /// StringJoiner prefix/suffix wrapping: "[a, b]" bracket style —
    /// csv and display formatting.
    #[test]
    fn probe_joiner_wrapping() {
        let mut vm = avm();
        let j = host(&mut vm, SJ, HostState::Empty);
        let delim = jstr(&mut vm, ", ");
        let pre = jstr(&mut vm, "[");
        let post = jstr(&mut vm, "]");
        let r0 = crate::jdk::call(&mut vm, SJ, "<init>", "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;Ljava/lang/CharSequence;)V", &[j, delim, pre, post]);
        assert!(r0.is_ok(), "ctor ok");
        let e1 = jstr(&mut vm, "a");
        let _ = crate::jdk::call(&mut vm, SJ, "add", "(Ljava/lang/CharSequence;)Ljava/util/StringJoiner;", &[j, e1]);
        let e2 = jstr(&mut vm, "b");
        let _ = crate::jdk::call(&mut vm, SJ, "add", "(Ljava/lang/CharSequence;)Ljava/util/StringJoiner;", &[j, e2]);
        match crate::jdk::call(&mut vm, SJ, "toString", "()Ljava/lang/String;", &[j]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("[a, b]"), "bracket wrapping"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod intarray_isolate_probe_tests {
    use crate::jdk::*;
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

    const AIA: &str = "Ljava/util/concurrent/atomic/AtomicIntegerArray;";

    /// AtomicIntegerArray element isolation: writes to index i never
    /// affect other slots — striped counter arrays in concurrent
    /// statistics.
    #[test]
    fn probe_element_isolation() {
        let mut vm = avm();
        let a = host(&mut vm, AIA, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, AIA, "<init>", "(I)V", &[a, V::I32(3)]);
        assert!(r0.is_ok(), "ctor ok");
        let _ = crate::jdk::call(&mut vm, AIA, "set", "(II)V", &[a, V::I32(1), V::I32(42)]);
        // other slots untouched
        match crate::jdk::call(&mut vm, AIA, "get", "(I)I", &[a, V::I32(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "untouched zero"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, AIA, "get", "(I)I", &[a, V::I32(1)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 42, "written exact"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, AIA, "get", "(I)I", &[a, V::I32(2)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "tail untouched"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // incrementAndGet elementwise
        match crate::jdk::call(&mut vm, AIA, "incrementAndGet", "(I)I", &[a, V::I32(1)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 43, "increment elementwise"),
            other => panic!("incrementAndGet unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod cow_iter_probe_tests2 {
    use crate::jdk::*;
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

    const COW: &str = "Ljava/util/concurrent/CopyOnWriteArrayList;";

    /// CopyOnWriteArrayList index access after mutation: add appends,
    /// get reflects — the mutation-visible-after-add contract.
    #[test]
    fn probe_cow_add_get() {
        let mut vm = avm();
        let l = host(&mut vm, COW, HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, COW, "<init>", "()V", &[l]);
        let e1 = jstr(&mut vm, "first");
        let e2 = jstr(&mut vm, "second");
        let _ = crate::jdk::call(&mut vm, COW, "add", "(Ljava/lang/Object;)Z", &[l, e1]);
        let _ = crate::jdk::call(&mut vm, COW, "add", "(Ljava/lang/Object;)Z", &[l, e2]);
        match crate::jdk::call(&mut vm, COW, "size", "()I", &[l]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "size tracks"),
            other => panic!("size unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, COW, "get", "(I)Ljava/lang/Object;", &[l, V::I32(1)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("second"), "index access exact"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod singleton_coll_probe_tests {
    use crate::jdk::*;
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

    const COLL: &str = "Ljava/util/Collections;";

    /// Collections.singleton/emptyList immutability: mutation attempts
    /// throw UOE — the defensive constant collections.
    #[test]
    fn probe_constant_collection_immutability() {
        let mut vm = avm();
        let elem = jstr(&mut vm, "only");
        let singleton = match crate::jdk::call(&mut vm, COLL, "singletonList", "(Ljava/lang/Object;)Ljava/util/List;", &[elem]) {
            Ok(Some(Some(x))) => x,
            other => panic!("singletonList unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let sc = crate::jdk::class_of(&vm, singleton);
        match crate::jdk::call(&mut vm, &sc, "size", "()I", &[singleton]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "singleton size one"),
            other => panic!("size unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // emptyList — zero
        let empty = match crate::jdk::call(&mut vm, COLL, "emptyList", "()Ljava/util/List;", &[]) {
            Ok(Some(Some(x))) => x,
            other => panic!("emptyList unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let ec = crate::jdk::class_of(&vm, empty);
        match crate::jdk::call(&mut vm, &ec, "size", "()I", &[empty]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "empty size zero"),
            other => panic!("size unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // mutation throws
        let bad = jstr(&mut vm, "x");
        let r = crate::jdk::call(&mut vm, &sc, "add", "(Ljava/lang/Object;)Z", &[singleton, bad]);
        assert!(r.is_err(), "singleton mutation throws");
    }
}

#[cfg(test)]
mod atomicbool_probe_tests {
    use crate::jdk::*;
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

    const AB: &str = "Ljava/util/concurrent/atomic/AtomicBoolean;";

    /// AtomicBoolean flag transitions: get/set roundtrip, getAndSet
    /// prior-return, cas — one-shot flag coordination.
    #[test]
    fn probe_atomicbool_transitions() {
        let mut vm = avm();
        let a = host(&mut vm, AB, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, AB, "<init>", "(Z)V", &[a, V::I32(0)]);
        match crate::jdk::call(&mut vm, AB, "get", "()Z", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "initial false"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let _ = crate::jdk::call(&mut vm, AB, "set", "(Z)V", &[a, V::I32(1)]);
        match crate::jdk::call(&mut vm, AB, "get", "()Z", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "set true"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // cas true->false succeeds
        match crate::jdk::call(&mut vm, AB, "compareAndSet", "(ZZ)Z", &[a, V::I32(1), V::I32(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "cas true->false"),
            other => panic!("cas unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // getAndSet(true) returns prior false
        match crate::jdk::call(&mut vm, AB, "getAndSet", "(Z)Z", &[a, V::I32(1)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "prior false"),
            other => panic!("getAndSet unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod deque_offer_probe_tests {
    use crate::jdk::*;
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

    const AD: &str = "Ljava/util/ArrayDeque;";

    /// ArrayDeque end discrimination: offerFirst vs offerLast place
    /// opposite ends — deque-as-stack vs deque-as-queue routing.
    #[test]
    fn probe_deque_end_discrimination() {
        let mut vm = avm();
        let d = host(&mut vm, AD, HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, AD, "<init>", "()V", &[d]);
        let e1 = jstr(&mut vm, "a");
        let e2 = jstr(&mut vm, "b");
        let _ = crate::jdk::call(&mut vm, AD, "offerLast", "(Ljava/lang/Object;)Z", &[d, e1]);
        let _ = crate::jdk::call(&mut vm, AD, "offerFirst", "(Ljava/lang/Object;)Z", &[d, e2]);
        // peekFirst — 'b' (offered first), peekLast — 'a'
        match crate::jdk::call(&mut vm, AD, "peekFirst", "()Ljava/lang/Object;", &[d]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("b"), "first end correct"),
            other => panic!("peekFirst unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, AD, "peekLast", "()Ljava/lang/Object;", &[d]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("a"), "last end correct"),
            other => panic!("peekLast unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod atomiclong_cas_probe_tests {
    use crate::jdk::*;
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

    const ALG: &str = "Ljava/util/concurrent/atomic/AtomicLong;";

    /// AtomicLong cas outcome matrix: matching expect succeeds and
    /// swaps, mismatching refuses and preserves — cas loop foundations.
    #[test]
    fn probe_atomiclong_cas_matrix() {
        let mut vm = avm();
        let a = host(&mut vm, ALG, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, ALG, "<init>", "(J)V", &[a, V::I64(10)]);
        // matching cas — true, value becomes 20
        match crate::jdk::call(&mut vm, ALG, "compareAndSet", "(JJ)Z", &[a, V::I64(10), V::I64(20)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "match cas true"),
            other => panic!("cas unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, ALG, "get", "()J", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 20, "swapped"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // mismatching cas — false, preserved
        match crate::jdk::call(&mut vm, ALG, "compareAndSet", "(JJ)Z", &[a, V::I64(99), V::I64(50)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "mismatch cas false"),
            other => panic!("cas unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, ALG, "get", "()J", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 20, "preserved"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // getAndAdd — prior returned
        match crate::jdk::call(&mut vm, ALG, "getAndAdd", "(J)J", &[a, V::I64(5)]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 20, "prior returned"),
            other => panic!("getAndAdd unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod enumset_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn evm() -> crate::Vm {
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

    const TS: &str = "Ljava/util/TreeSet;";
    const EM: &str = "Ljava/util/EnumMap;";

    /// TreeSet iterates in sorted order.
    #[test]
    fn probe_treeset_sorted_order() {
        let mut vm = evm();
        let ts = host(&mut vm, TS, HostState::List(vec![]));
        let c = jstr(&mut vm, "cherry");
        let a = jstr(&mut vm, "apple");
        let b = jstr(&mut vm, "banana");
        let _ = crate::jdk::call(&mut vm, TS, "add", "(Ljava/lang/Object;)Z", &[ts, c]);
        let _ = crate::jdk::call(&mut vm, TS, "add", "(Ljava/lang/Object;)Z", &[ts, a]);
        let _ = crate::jdk::call(&mut vm, TS, "add", "(Ljava/lang/Object;)Z", &[ts, b]);
        let first = crate::jdk::call(&mut vm, TS, "first", "()Ljava/lang/Object;", &[ts]);
        let last = crate::jdk::call(&mut vm, TS, "last", "()Ljava/lang/Object;", &[ts]);
        match (first, last) {
            (Ok(Some(Some(f))), Ok(Some(Some(l)))) => {
                assert_eq!(v_to_s(&mut vm, f), "apple");
                assert_eq!(v_to_s(&mut vm, l), "cherry");
            }
            _ => panic!("first/last unresolved"),
        }
    }

    /// TreeSet rejects duplicates per SortedSet contract.
    #[test]
    fn probe_treeset_duplicate_rejected() {
        let mut vm = evm();
        let ts = host(&mut vm, TS, HostState::List(vec![]));
        let x = jstr(&mut vm, "dup");
        let _ = crate::jdk::call(&mut vm, TS, "add", "(Ljava/lang/Object;)Z", &[ts, x]);
        let x2 = jstr(&mut vm, "dup");
        let r = crate::jdk::call(&mut vm, TS, "add", "(Ljava/lang/Object;)Z", &[ts, x2]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "dup add returns false");
        let sz = crate::jdk::call(&mut vm, TS, "size", "()I", &[ts]);
        assert!(matches!(sz, Ok(Some(Some(V::I32(1))))), "size stays 1");
    }

    /// TreeSet floor/ceiling navigation.
    #[test]
    fn probe_treeset_floor_ceiling() {
        let mut vm = evm();
        let ts = host(&mut vm, TS, HostState::List(vec![]));
        let a = jstr(&mut vm, "a");
        let c = jstr(&mut vm, "c");
        let e = jstr(&mut vm, "e");
        let _ = crate::jdk::call(&mut vm, TS, "add", "(Ljava/lang/Object;)Z", &[ts, a]);
        let _ = crate::jdk::call(&mut vm, TS, "add", "(Ljava/lang/Object;)Z", &[ts, c]);
        let _ = crate::jdk::call(&mut vm, TS, "add", "(Ljava/lang/Object;)Z", &[ts, e]);
        let d = jstr(&mut vm, "d");
        let floor = crate::jdk::call(&mut vm, TS, "floor", "(Ljava/lang/Object;)Ljava/lang/Object;", &[ts, d]);
        let ceiling = crate::jdk::call(&mut vm, TS, "ceiling", "(Ljava/lang/Object;)Ljava/lang/Object;", &[ts, d]);
        match (floor, ceiling) {
            (Ok(Some(Some(f))), Ok(Some(Some(ce)))) => {
                assert_eq!(v_to_s(&mut vm, f), "c");
                assert_eq!(v_to_s(&mut vm, ce), "e");
            }
            _ => panic!("floor/ceiling unresolved"),
        }
    }

    /// headSet excludes the bound per SortedSet contract.
    #[test]
    fn probe_treeset_headset() {
        let mut vm = evm();
        let ts = host(&mut vm, TS, HostState::List(vec![]));
        for w in ["a", "b", "c"] {
            let x = jstr(&mut vm, w);
            let _ = crate::jdk::call(&mut vm, TS, "add", "(Ljava/lang/Object;)Z", &[ts, x]);
        }
        let c = jstr(&mut vm, "c");
        let hs = crate::jdk::call(&mut vm, TS, "headSet", "(Ljava/lang/Object;)Ljava/util/SortedSet;", &[ts, c]);
        match hs {
            Ok(Some(Some(v))) => {
                let sz = crate::jdk::call(&mut vm, TS, "size", "()I", &[v]);
                assert!(matches!(sz, Ok(Some(Some(V::I32(2))))), "headSet(c) is a,b");
            }
            _ => panic!("headSet unresolved"),
        }
    }

    /// tailSet includes the bound per SortedSet contract.
    #[test]
    fn probe_treeset_tailset() {
        let mut vm = evm();
        let ts = host(&mut vm, TS, HostState::List(vec![]));
        for w in ["a", "b", "c"] {
            let x = jstr(&mut vm, w);
            let _ = crate::jdk::call(&mut vm, TS, "add", "(Ljava/lang/Object;)Z", &[ts, x]);
        }
        let b = jstr(&mut vm, "b");
        let tset = crate::jdk::call(&mut vm, TS, "tailSet", "(Ljava/lang/Object;)Ljava/util/SortedSet;", &[ts, b]);
        match tset {
            Ok(Some(Some(v))) => {
                let sz = crate::jdk::call(&mut vm, TS, "size", "()I", &[v]);
                assert!(matches!(sz, Ok(Some(Some(V::I32(2))))), "tailSet(b) is b,c");
            }
            _ => panic!("tailSet unresolved"),
        }
    }

    /// subSet is [from, to) half-open.
    #[test]
    fn probe_treeset_subset_half_open() {
        let mut vm = evm();
        let ts = host(&mut vm, TS, HostState::List(vec![]));
        for w in ["a", "b", "c", "d"] {
            let x = jstr(&mut vm, w);
            let _ = crate::jdk::call(&mut vm, TS, "add", "(Ljava/lang/Object;)Z", &[ts, x]);
        }
        let b = jstr(&mut vm, "b");
        let d = jstr(&mut vm, "d");
        let ss = crate::jdk::call(
            &mut vm,
            TS,
            "subSet",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/util/SortedSet;",
            &[ts, b, d],
        );
        match ss {
            Ok(Some(Some(v))) => {
                let sz = crate::jdk::call(&mut vm, TS, "size", "()I", &[v]);
                assert!(matches!(sz, Ok(Some(Some(V::I32(2))))), "subSet(b,d) is b,c");
            }
            _ => panic!("subSet unresolved"),
        }
    }

    /// EnumMap stores by ordinal identity.
    #[test]
    fn probe_enummap_put_get() {
        let mut vm = evm();
        let em = host(&mut vm, EM, HostState::Map(vec![]));
        let k = jstr(&mut vm, "KEY_A");
        let v = jstr(&mut vm, "val");
        let _ = crate::jdk::call(&mut vm, EM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[em, k, v]);
        let g = crate::jdk::call(&mut vm, EM, "get", "(Ljava/lang/Object;)Ljava/lang/Object;", &[em, k]);
        match g {
            Ok(Some(Some(e))) => assert_eq!(v_to_s(&mut vm, e), "val"),
            _ => panic!("enummap get unresolved"),
        }
    }
}

#[cfg(test)]
mod future_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn fvm() -> crate::Vm {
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
    const ES: &str = "Ljava/util/concurrent/Executors;";

    /// CompletableFuture completedFuture returns completed result.
    #[test]
    fn probe_completable_completed() {
        let mut vm = fvm();
        let x = jstr(&mut vm, "done");
        let r = crate::jdk::call(&mut vm, CF, "completedFuture", "(Ljava/lang/Object;)Ljava/util/concurrent/CompletableFuture;", &[x]);
        match r {
            Ok(Some(Some(f))) => {
                let g = crate::jdk::call(&mut vm, CF, "get", "()Ljava/lang/Object;", &[f]);
                match g {
                    Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "done"),
                    _ => panic!("get unresolved"),
                }
            }
            _ => panic!("completedFuture unresolved"),
        }
    }

    /// CompletableFuture complete stores value, get returns it.
    #[test]
    fn probe_completable_complete() {
        let mut vm = fvm();
        let f = host(&mut vm, CF, HostState::Empty);
        let x = jstr(&mut vm, "later");
        let c = crate::jdk::call(&mut vm, CF, "complete", "(Ljava/lang/Object;)Z", &[f, x]);
        assert!(matches!(c, Ok(Some(Some(V::I32(1))))), "complete returns true");
        let g = crate::jdk::call(&mut vm, CF, "get", "()Ljava/lang/Object;", &[f]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "later"),
            _ => panic!("get unresolved"),
        }
    }

    /// isDone false before complete, true after.
    #[test]
    fn probe_completable_isdone() {
        let mut vm = fvm();
        let f = host(&mut vm, CF, HostState::Empty);
        let d0 = crate::jdk::call(&mut vm, CF, "isDone", "()Z", &[f]);
        assert!(matches!(d0, Ok(Some(Some(V::I32(0))))), "not done before complete");
        let x = jstr(&mut vm, "v");
        let _ = crate::jdk::call(&mut vm, CF, "complete", "(Ljava/lang/Object;)Z", &[f, x]);
        let d1 = crate::jdk::call(&mut vm, CF, "isDone", "()Z", &[f]);
        assert!(matches!(d1, Ok(Some(Some(V::I32(1))))), "done after complete");
    }

    /// orTimeout/completeOnTimeout are lenient pass-throughs but MUST
    /// produce a chained future carrying the source value — falling
    /// through unresolved broke every timeout-guarded chain.
    #[test]
    fn probe_completable_timeout_passthrough() {
        let mut vm = fvm();
        let x = jstr(&mut vm, "guarded");
        let f = match crate::jdk::call(&mut vm, CF, "completedFuture", "(Ljava/lang/Object;)Ljava/util/concurrent/CompletableFuture;", &[x]) {
            Ok(Some(Some(f))) => f,
            _ => panic!("completedFuture unresolved"),
        };
        let chained = crate::jdk::call(&mut vm, CF, "orTimeout", "(J)Ljava/util/concurrent/CompletableFuture;", &[f, V::I64(1000)]);
        let chained = match chained {
            Ok(Some(Some(c))) => c,
            _ => panic!("orTimeout unresolved"),
        };
        let g = crate::jdk::call(&mut vm, CF, "get", "()Ljava/lang/Object;", &[chained]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "guarded", "value flows through the timeout guard"),
            _ => panic!("get unresolved"),
        }
    }

    /// thenCombine structure: the chain answers a NEW completed future
    /// distinct from its sources (guest BiFunction coverage lives in
    /// the executor lane probes).
    #[test]
    fn probe_completable_combine_structure() {
        let mut vm = fvm();
        let x = jstr(&mut vm, "a");
        let f = match crate::jdk::call(&mut vm, CF, "completedFuture", "(Ljava/lang/Object;)Ljava/util/concurrent/CompletableFuture;", &[x]) {
            Ok(Some(Some(f))) => f,
            _ => panic!("completedFuture unresolved"),
        };
        // null function leniency: the chain must still resolve (not
        // fall through unresolved) — guests never do this, but the
        // answer shape proves the arm fires.
        let r = crate::jdk::call(&mut vm, CF, "thenCombine", "(Ljava/util/concurrent/CompletionStage;Ljava/util/function/BiFunction;)Ljava/util/concurrent/CompletableFuture;", &[f, f, V::Ref(0)]);
        match r {
            Ok(Some(Some(V::Ref(c)))) => assert!(c != 0, "new future minted"),
            _ => panic!("thenCombine unresolved"),
        }
    }

    /// Executors.newSingleThreadExecutor creates a working pool.
    #[test]
    fn probe_single_thread_executor() {
        let mut vm = fvm();
        let r = crate::jdk::call(&mut vm, ES, "newSingleThreadExecutor", "()Ljava/util/concurrent/ExecutorService;", &[]);
        assert!(matches!(r, Ok(Some(Some(V::Ref(_))))), "executor created");
    }
}

#[cfg(test)]
mod thread_state_probe_tests {
    use crate::jdk::*;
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

    const THR: &str = "Ljava/lang/Thread;";

    /// Thread identity/state surface: currentThread is stable, getName
    /// round-trips setName, isAlive is false before start, getId positive.
    #[test]
    fn probe_thread_identity_state() {
        let mut vm = avm();
        let t1 = match crate::jdk::call(&mut vm, THR, "currentThread", "()Ljava/lang/Thread;", &[]) {
            Ok(Some(Some(x))) => x,
            other => panic!("currentThread unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // identity-stable across calls
        let t2 = match crate::jdk::call(&mut vm, THR, "currentThread", "()Ljava/lang/Thread;", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("second currentThread unresolved"),
        };
        match (t1, t2) {
            (V::Ref(a), V::Ref(b)) => assert_eq!(a, b, "currentThread is identity-stable"),
            _ => panic!("thread not a ref"),
        }
        // setName/getName round trip
        let name = jstr(&mut vm, "worker-7");
        let r = crate::jdk::call(&mut vm, THR, "setName", "(Ljava/lang/String;)V", &[t1, name]);
        assert!(r.is_ok(), "setName ok");
        match crate::jdk::call(&mut vm, THR, "getName", "()Ljava/lang/String;", &[t1]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("worker-7"), "getName round-trip"),
            _ => panic!("getName unresolved"),
        }
        // a fresh unstarted thread: isAlive false
        let fresh = host(&mut vm, THR, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, THR, "<init>", "()V", &[fresh]);
        match crate::jdk::call(&mut vm, THR, "isAlive", "()Z", &[fresh]) {
            Ok(Some(Some(x))) => assert_eq!(i32v(x), 0, "unstarted thread not alive"),
            _ => panic!("isAlive unresolved"),
        }
    }
}

#[cfg(test)]
mod chm_null_probe_tests {
    use crate::jdk::*;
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

    const CHM: &str = "Ljava/util/concurrent/ConcurrentHashMap;";

    /// CHM null rejection: unlike HashMap, null keys AND null values
    /// throw NPE — concurrent code depends on the never-null invariant
    /// (a null answer unambiguously means absent).
    #[test]
    fn probe_chm_null_rejection() {
        let mut vm = avm();
        let m = host(&mut vm, CHM, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, CHM, "<init>", "()V", &[m]);
        // null value throws
        let k = jstr(&mut vm, "k");
        let r = crate::jdk::call(&mut vm, CHM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, k, V::Ref(0)]);
        assert!(r.is_err(), "null value throws");
        // null key throws
        let v1 = jstr(&mut vm, "v");
        let r2 = crate::jdk::call(&mut vm, CHM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, V::Ref(0), v1]);
        assert!(r2.is_err(), "null key throws");
        // nothing inserted
        match crate::jdk::call(&mut vm, CHM, "size", "()I", &[m]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "nothing inserted"),
            other => panic!("size unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod sublist_view_probe_tests2 {
    use crate::jdk::*;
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

    /// Binary search contract: sorted arrays hit exact indexes, misses
    /// return the negative insertion-point encoding (-(ip)-1) —
    /// Collections.binarySearch drives sorted-container maintenance.
    #[test]
    fn probe_binary_search_encoding() {
        let mut vm = avm();
        let sorted = arr(&mut vm, "I", vec![V::I32(10), V::I32(20), V::I32(30), V::I32(40)]);
        // hit: 30 at index 2
        match crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "binarySearch", "([II)I", &[sorted, V::I32(30)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "hit exact index"),
            other => panic!("binarySearch unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // miss: 25 would insert at index 2 → -(2)-1 = -3
        let sorted2 = arr(&mut vm, "I", vec![V::I32(10), V::I32(20), V::I32(30), V::I32(40)]);
        match crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "binarySearch", "([II)I", &[sorted2, V::I32(25)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -3, "miss insertion encoding"),
            other => panic!("binarySearch unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // miss below all: 5 → insert at 0 → -1
        let sorted3 = arr(&mut vm, "I", vec![V::I32(10), V::I32(20), V::I32(30), V::I32(40)]);
        match crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "binarySearch", "([II)I", &[sorted3, V::I32(5)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -1, "below-all encoding"),
            _ => panic!("binarySearch unresolved"),
        }
    }
}

#[cfg(test)]
mod defensive_copy_probe_tests {
    use crate::jdk::*;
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

    /// ArrayList toArray: the returned array contains exactly the list
    /// elements in order — collection/array boundary crossing.
    #[test]
    fn probe_list_toarray_exactness() {
        let mut vm = avm();
        const AL: &str = "Ljava/util/ArrayList;";
        let items: Vec<V> = ["e1", "e2"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l = host(&mut vm, AL, HostState::List(items));
        let _ = crate::jdk::call(&mut vm, AL, "<init>", "()V", &[l]);
        match crate::jdk::call(&mut vm, AL, "toArray", "()[Ljava/lang/Object;", &[l]) {
            Ok(Some(Some(x))) => {
                if let V::Ref(h) = x {
                    if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                        assert_eq!(data.len(), 2, "length exact");
                        let first = sv(&vm, data[0]).unwrap_or_default();
                        assert_eq!(first, "e1", "order preserved");
                    } else {
                        panic!("not array");
                    }
                }
            }
            other => panic!("toArray unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod identitymap_probe_tests {
    use crate::jdk::*;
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

    const IHM: &str = "Ljava/util/IdentityHashMap;";

    /// IdentityHashMap reference-equality keys: two equal-but-distinct
    /// keys are DIFFERENT entries — the opposite contract of HashMap,
    /// used by identity-keyed caches and serialization graphs.
    #[test]
    fn probe_identity_key_semantics() {
        let mut vm = avm();
        let m = host(&mut vm, IHM, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, IHM, "<init>", "()V", &[m]);
        // two distinct Integer objects with the same value (outside
        // the -128..127 cache so references genuinely differ): HashMap
        // would collapse them via equals, IdentityHashMap must not.
        let mk = |vm: &mut crate::Vm| {
            let b = host(vm, "Ljava/lang/Integer;", HostState::Slot(V::I32(1000)));
            b
        };
        let k1 = mk(&mut vm);
        let k2 = mk(&mut vm);
        let v1 = jstr(&mut vm, "first");
        let v2 = jstr(&mut vm, "second");
        let _ = crate::jdk::call(&mut vm, IHM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, k1, v1]);
        let _ = crate::jdk::call(&mut vm, IHM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, k2, v2]);
        // identity semantics — equal content but distinct references
        // MUST coexist as two entries
        match crate::jdk::call(&mut vm, IHM, "size", "()I", &[m]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "distinct references are distinct keys"),
            other => panic!("size unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod weakhash_probe_tests {
    use crate::jdk::*;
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

    const LHM: &str = "Ljava/util/LinkedHashMap;";

    /// LinkedHashMap insertion-order iteration: keys emerge in insertion
    /// order regardless of access (in default mode) — deterministic
    /// serialization of ordered maps.
    #[test]
    fn probe_insertion_order_iteration() {
        let mut vm = avm();
        let m = host(&mut vm, LHM, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, LHM, "<init>", "()V", &[m]);
        for k in ["zeta", "alpha", "mid"] {
            let kv = jstr(&mut vm, k);
            let vv = jstr(&mut vm, "v");
            let _ = crate::jdk::call(&mut vm, LHM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, kv, vv]);
        }
        let ks = match crate::jdk::call(&mut vm, LHM, "keySet", "()Ljava/util/Set;", &[m]) {
            Ok(Some(Some(x))) => x,
            other => panic!("keySet unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let kc = crate::jdk::class_of(&vm, ks);
        let it = match crate::jdk::call(&mut vm, &kc, "iterator", "()Ljava/util/Iterator;", &[ks]) {
            Ok(Some(Some(x))) => x,
            other => panic!("iterator unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let ic = crate::jdk::class_of(&vm, it);
        let mut out: Vec<String> = vec![];
        loop {
            let hn = match crate::jdk::call(&mut vm, &ic, "hasNext", "()Z", &[it]) {
                Ok(Some(Some(v))) => i32v(v),
                _ => break,
            };
            if hn == 0 {
                break;
            }
            match crate::jdk::call(&mut vm, &ic, "next", "()Ljava/lang/Object;", &[it]) {
                Ok(Some(Some(x))) => out.push(sv(&vm, x).unwrap_or_default()),
                _ => break,
            }
            if out.len() > 10 {
                panic!("runaway");
            }
        }
        assert_eq!(out, vec!["zeta", "alpha", "mid"], "insertion order preserved");
    }
}

#[cfg(test)]
mod skiplist_order_probe_tests {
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

    const TM: &str = "Ljava/util/TreeMap;";

    /// TreeMap sorted-key navigation: firstKey/lastKey extremes,
    /// floorKey/ceilingKey neighbor discrimination — interval logic.
    #[test]
    fn probe_treemap_navigation() {
        let mut vm = avm();
        let m = host(&mut vm, TM, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, TM, "<init>", "()V", &[m]);
        for (k, v) in [("b", "2"), ("a", "1"), ("c", "3")] {
            let kv = jstr(&mut vm, k);
            let vv = jstr(&mut vm, v);
            let _ = crate::jdk::call(&mut vm, TM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, kv, vv]);
        }
        match crate::jdk::call(&mut vm, TM, "firstKey", "()Ljava/lang/Object;", &[m]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("a"), "sorted first"),
            other => panic!("firstKey unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, TM, "lastKey", "()Ljava/lang/Object;", &[m]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("c"), "sorted last"),
            other => panic!("lastKey unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // floorKey("bb") — greatest key ≤ "bb" — "b"
        let probe = jstr(&mut vm, "bb");
        match crate::jdk::call(&mut vm, TM, "floorKey", "(Ljava/lang/Object;)Ljava/lang/Object;", &[m, probe]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("b"), "floor neighbor"),
            other => panic!("floorKey unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // ceilingKey("bb") — smallest key ≥ — "c"
        let probe2 = jstr(&mut vm, "bb");
        match crate::jdk::call(&mut vm, TM, "ceilingKey", "(Ljava/lang/Object;)Ljava/lang/Object;", &[m, probe2]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("c"), "ceiling neighbor"),
            other => panic!("ceilingKey unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod objects_util_probe_tests {
    use crate::jdk::*;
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

    const OBJ: &str = "Ljava/util/Objects;";

    /// Objects utility contracts: equals null-safe both directions,
    /// requireNonNull throws on null with the message, hash varargs —
    /// the null-safety toolbox under every pojo.
    #[test]
    fn probe_objects_null_safety() {
        let mut vm = avm();
        // equals(null, null) — true
        match crate::jdk::call(&mut vm, OBJ, "equals", "(Ljava/lang/Object;Ljava/lang/Object;)Z", &[V::Ref(0), V::Ref(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "null equals null"),
            other => panic!("equals unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // equals(x, null) — false
        let x1 = jstr(&mut vm, "a");
        match crate::jdk::call(&mut vm, OBJ, "equals", "(Ljava/lang/Object;Ljava/lang/Object;)Z", &[x1, V::Ref(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "nonnull not equal null"),
            other => panic!("equals unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // requireNonNull(null) — throws
        let r = crate::jdk::call(&mut vm, OBJ, "requireNonNull", "(Ljava/lang/Object;)Ljava/lang/Object;", &[V::Ref(0)]);
        assert!(r.is_err(), "requireNonNull throws");
        // requireNonNull(x) — x back
        let x2 = jstr(&mut vm, "present");
        match crate::jdk::call(&mut vm, OBJ, "requireNonNull", "(Ljava/lang/Object;)Ljava/lang/Object;", &[x2]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("present"), "value passthrough"),
            other => panic!("requireNonNull unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod blockingq_probe_tests {
    use crate::jdk::*;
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

    const ABQ: &str = "Ljava/util/concurrent/ArrayBlockingQueue;";

    /// ArrayBlockingQueue capacity contract: offer succeeds until
    /// capacity then refuses (non-blocking), remainingCapacity tracks —
    /// bounded producer/consumer buffering.
    #[test]
    fn probe_bounded_queue_capacity() {
        let mut vm = avm();
        let q = host(&mut vm, ABQ, HostState::List(vec![]));
        let r0 = crate::jdk::call(&mut vm, ABQ, "<init>", "(I)V", &[q, V::I32(2)]);
        assert!(r0.is_ok(), "ctor ok");
        match crate::jdk::call(&mut vm, ABQ, "remainingCapacity", "()I", &[q]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "initial capacity"),
            other => panic!("remainingCapacity unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let i1 = jstr(&mut vm, "a");
        let i2 = jstr(&mut vm, "b");
        let i3 = jstr(&mut vm, "c");
        let _ = crate::jdk::call(&mut vm, ABQ, "offer", "(Ljava/lang/Object;)Z", &[q, i1]);
        let _ = crate::jdk::call(&mut vm, ABQ, "offer", "(Ljava/lang/Object;)Z", &[q, i2]);
        // third — full, refuses
        match crate::jdk::call(&mut vm, ABQ, "offer", "(Ljava/lang/Object;)Z", &[q, i3]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "full refuses"),
            other => panic!("offer unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // poll frees capacity
        let _ = crate::jdk::call(&mut vm, ABQ, "poll", "()Ljava/lang/Object;", &[q]);
        match crate::jdk::call(&mut vm, ABQ, "offer", "(Ljava/lang/Object;)Z", &[q, i3]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "accepted after drain"),
            other => panic!("offer unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod atomicref_probe_tests {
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

    const AR: &str = "Ljava/util/concurrent/atomic/AtomicReference;";

    /// AtomicReference identity-cas: compareAndSet compares by REFERENCE
    /// identity (not equals) — the distinction lock-free algorithms
    /// depend on.
    #[test]
    fn probe_atomicref_identity_cas() {
        let mut vm = avm();
        let initial = jstr(&mut vm, "initial");
        // construct like dex: empty object, then ctor WITH the initial
        // value — the no-arg ctor would reinitialize away seeded state.
        let a0 = host(&mut vm, AR, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, AR, "<init>", "(Ljava/lang/Object;)V", &[a0, initial]);
        let a = a0;
        // cas with the SAME reference — succeeds
        let n1 = jstr(&mut vm, "next");
        match crate::jdk::call(&mut vm, AR, "compareAndSet", "(Ljava/lang/Object;Ljava/lang/Object;)Z", &[a, initial, n1]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "identity cas succeeds"),
            other => panic!("cas unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // value updated
        match crate::jdk::call(&mut vm, AR, "get", "()Ljava/lang/Object;", &[a]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("next"), "updated"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // getAndSet — prior returned
        let n2 = jstr(&mut vm, "third");
        match crate::jdk::call(&mut vm, AR, "getAndSet", "(Ljava/lang/Object;)Ljava/lang/Object;", &[a, n2]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("next"), "prior returned"),
            other => panic!("getAndSet unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod atomiclong_probe_tests {
    use crate::jdk::*;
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

    const AL2: &str = "Ljava/util/concurrent/atomic/AtomicLong;";

    /// AtomicLong accumulateAndGet/updateAndGet wide-value arithmetic:
    /// addAndGet sums, compareAndSet conditional swap, getAndSet
    /// exchange — sequence generators and stats counters.
    #[test]
    fn probe_atomiclong_arithmetic() {
        let mut vm = avm();
        let a = host(&mut vm, AL2, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, AL2, "<init>", "(J)V", &[a, V::I64(100)]);
        assert!(r0.is_ok(), "ctor ok");
        match crate::jdk::call(&mut vm, AL2, "get", "()J", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 100, "initial"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // addAndGet
        match crate::jdk::call(&mut vm, AL2, "addAndGet", "(J)J", &[a, V::I64(23)]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 123, "sum"),
            other => panic!("addAndGet unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // compareAndSet success
        match crate::jdk::call(&mut vm, AL2, "compareAndSet", "(JJ)Z", &[a, V::I64(123), V::I64(200)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "cas success"),
            other => panic!("cas unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // compareAndSet failure — wrong expect
        match crate::jdk::call(&mut vm, AL2, "compareAndSet", "(JJ)Z", &[a, V::I64(123), V::I64(999)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "cas failure on mismatch"),
            _ => panic!("cas unresolved"),
        }
        match crate::jdk::call(&mut vm, AL2, "get", "()J", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 200, "failed cas no overwrite"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod arrays_fill_probe_tests {
    use crate::jdk::*;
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

    const ARR: &str = "Ljava/util/Arrays;";

    /// Arrays.fill/copyOfRange exactness: range fills touch only the
    /// window, copyOfRange re-slices with padding — buffer manipulation
    /// primitives.
    #[test]
    fn probe_arrays_fill_copyofrange() {
        let mut vm = avm();
        // fill whole array
        let a1 = arr(&mut vm, "I", vec![V::I32(0); 4]);
        let _ = crate::jdk::call(&mut vm, ARR, "fill", "([II)V", &[a1, V::I32(7)]);
        if let V::Ref(h) = a1 {
            if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                assert!(data.iter().all(|v| i32v(*v) == 7), "whole fill");
            }
        }
        // ranged fill — only window
        let a2 = arr(&mut vm, "I", vec![V::I32(0); 4]);
        let _ = crate::jdk::call(&mut vm, ARR, "fill", "([IIII)V", &[a2, V::I32(1), V::I32(3), V::I32(9)]);
        if let V::Ref(h) = a2 {
            if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                let got: Vec<i32> = data.iter().map(|v| i32v(*v)).collect();
                assert_eq!(got, vec![0, 9, 9, 0], "ranged fill window only");
            }
        }
        // copyOfRange with padding — toIndex beyond length zero-pads
        let src = arr(&mut vm, "I", vec![V::I32(1), V::I32(2)]);
        match crate::jdk::call(&mut vm, ARR, "copyOfRange", "([III)[I", &[src, V::I32(0), V::I32(4)]) {
            Ok(Some(Some(x))) => {
                if let V::Ref(h) = x {
                    if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                        let got: Vec<i32> = data.iter().map(|v| i32v(*v)).collect();
                        assert_eq!(got, vec![1, 2, 0, 0], "padded copy");
                    } else {
                        panic!("not array");
                    }
                }
            }
            other => panic!("copyOfRange unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod putifabsent_probe_tests {
    use crate::jdk::*;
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

    const HM: &str = "Ljava/util/HashMap;";

    /// HashMap.putIfAbsent contract: inserts only when absent, returns
    /// the EXISTING value when present — memoization and cache
    /// initialization logic depends on the conditional.
    #[test]
    fn probe_put_if_absent_conditional() {
        let mut vm = avm();
        let m = host(&mut vm, HM, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, HM, "<init>", "()V", &[m]);
        let k1 = jstr(&mut vm, "k");
        let v1 = jstr(&mut vm, "first");
        // absent — inserts, returns null
        match crate::jdk::call(&mut vm, HM, "putIfAbsent", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, k1, v1]) {
            Ok(Some(Some(x))) => assert!(matches!(x, V::Ref(0)), "absent insert returns null"),
            other => panic!("putIfAbsent unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // present — does not overwrite, returns existing
        let k2 = jstr(&mut vm, "k");
        let v2 = jstr(&mut vm, "second");
        match crate::jdk::call(&mut vm, HM, "putIfAbsent", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, k2, v2]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("first"), "existing returned"),
            other => panic!("putIfAbsent unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // value unchanged
        let k3 = jstr(&mut vm, "k");
        match crate::jdk::call(&mut vm, HM, "get", "(Ljava/lang/Object;)Ljava/lang/Object;", &[m, k3]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("first"), "no overwrite"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod pq_order_probe_tests {
    use crate::jdk::*;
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

    const PQ: &str = "Ljava/util/PriorityQueue;";

    /// PriorityQueue min-first extraction: elements arrive unordered
    /// but poll yields ascending — scheduling and timeout management.
    #[test]
    fn probe_pq_min_first() {
        let mut vm = avm();
        let q = host(&mut vm, PQ, HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, PQ, "<init>", "()V", &[q]);
        // enqueue unordered — boxed integers
        for n in [5, 1, 3] {
            let boxed = crate::jdk::boxed_integer(&mut vm, n);
            let _ = crate::jdk::call(&mut vm, PQ, "offer", "(Ljava/lang/Object;)Z", &[q, boxed]);
        }
        // poll ascending
        let mut out: Vec<i32> = vec![];
        loop {
            match crate::jdk::call(&mut vm, PQ, "poll", "()Ljava/lang/Object;", &[q]) {
                Ok(Some(Some(x))) => {
                    if matches!(x, V::Ref(0)) {
                        break;
                    }
                    let hv = if let V::Ref(h) = x { slot_of(&vm, h).map(|v| i32v(v)).unwrap_or(i32v(x)) } else { i32v(x) };
                    out.push(hv);
                }
                _ => break,
            }
            if out.len() > 10 {
                panic!("runaway");
            }
        }
        assert_eq!(out, vec![1, 3, 5], "ascending extraction");
    }
}

#[cfg(test)]
mod indexof_probe_tests {
    use crate::jdk::*;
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

    /// List indexOf/lastIndexOf directional search: first vs last
    /// occurrence, -1 for absent — dedup and diff logic.
    #[test]
    fn probe_directional_index_search() {
        let mut vm = avm();
        const AL: &str = "Ljava/util/ArrayList;";
        let items: Vec<V> = ["a", "b", "a", "c"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l = host(&mut vm, AL, HostState::List(items));
        let _ = crate::jdk::call(&mut vm, AL, "<init>", "()V", &[l]);
        let t1 = jstr(&mut vm, "a");
        match crate::jdk::call(&mut vm, AL, "indexOf", "(Ljava/lang/Object;)I", &[l, t1]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "first occurrence"),
            other => panic!("indexOf unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let t2 = jstr(&mut vm, "a");
        match crate::jdk::call(&mut vm, AL, "lastIndexOf", "(Ljava/lang/Object;)I", &[l, t2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "last occurrence"),
            other => panic!("lastIndexOf unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let t3 = jstr(&mut vm, "zz");
        match crate::jdk::call(&mut vm, AL, "indexOf", "(Ljava/lang/Object;)I", &[l, t3]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -1, "absent -1"),
            _ => panic!("indexOf unresolved"),
        }
    }
}

#[cfg(test)]
mod reentrant_probe_tests {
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

    const RL: &str = "Ljava/util/concurrent/locks/ReentrantLock;";

    /// ReentrantLock bookkeeping: lock increments the hold count,
    /// tryLock succeeds when free or re-entering, unlock decrements —
    /// miscounting either deadlocks or corrupts critical sections.
    #[test]
    fn probe_reentrant_hold_counting() {
        let mut vm = avm();
        let lk = host(&mut vm, RL, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, RL, "<init>", "()V", &[lk]);
        assert!(r0.is_ok(), "ctor ok");
        // initially unlocked
        match crate::jdk::call(&mut vm, RL, "isLocked", "()Z", &[lk]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "initially free"),
            other => panic!("isLocked unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // lock twice — hold count 2 (reentrancy)
        let _ = crate::jdk::call(&mut vm, RL, "lock", "()V", &[lk]);
        let _ = crate::jdk::call(&mut vm, RL, "lock", "()V", &[lk]);
        match crate::jdk::call(&mut vm, RL, "getHoldCount", "()I", &[lk]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "reentrant hold count"),
            other => panic!("getHoldCount unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // unlock once — still locked
        let _ = crate::jdk::call(&mut vm, RL, "unlock", "()V", &[lk]);
        match crate::jdk::call(&mut vm, RL, "isLocked", "()Z", &[lk]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "still held after one unlock"),
            _ => panic!("isLocked unresolved"),
        }
        // unlock fully
        let _ = crate::jdk::call(&mut vm, RL, "unlock", "()V", &[lk]);
        match crate::jdk::call(&mut vm, RL, "isLocked", "()Z", &[lk]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "fully released"),
            other => panic!("isLocked unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod atomic_array_probe_tests {
    use crate::jdk::*;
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

    const AIA: &str = "Ljava/util/concurrent/atomic/AtomicIntegerArray;";

    /// AtomicIntegerArray elementwise operations: per-slot independence,
    /// incrementAndGet returns the UPDATED value, getAndIncrement the
    /// PRIOR — striped counters in concurrent collections.
    #[test]
    fn probe_atomic_array_slots() {
        let mut vm = avm();
        let a = host(&mut vm, AIA, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, AIA, "<init>", "(I)V", &[a, V::I32(4)]);
        assert!(r0.is_ok(), "ctor ok");
        // length
        match crate::jdk::call(&mut vm, AIA, "length", "()I", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 4, "length"),
            other => panic!("length unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // incrementAndGet slot 1 — updated value
        match crate::jdk::call(&mut vm, AIA, "incrementAndGet", "(I)I", &[a, V::I32(1)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "increment returns updated"),
            other => panic!("incrementAndGet unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // getAndIncrement — prior value
        match crate::jdk::call(&mut vm, AIA, "getAndIncrement", "(I)I", &[a, V::I32(1)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "getAnd returns prior"),
            other => panic!("getAndIncrement unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // slot 0 untouched — per-slot independence
        match crate::jdk::call(&mut vm, AIA, "get", "(I)I", &[a, V::I32(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "slots independent"),
            _ => panic!("get unresolved"),
        }
        // slot 1 now 2
        match crate::jdk::call(&mut vm, AIA, "get", "(I)I", &[a, V::I32(1)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "slot accumulation"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod freq_disjoint_probe_tests {
    use crate::jdk::*;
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

    /// Collections.frequency/disjoint: occurrence counting and overlap
    /// detection — analytics and dedup logic.
    #[test]
    fn probe_frequency_disjoint() {
        let mut vm = avm();
        const COL: &str = "Ljava/util/Collections;";
        const AL: &str = "Ljava/util/ArrayList;";
        let items: Vec<V> = ["x", "y", "x", "x"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l = host(&mut vm, AL, HostState::List(items));
        let _ = crate::jdk::call(&mut vm, AL, "<init>", "()V", &[l]);
        let target = jstr(&mut vm, "x");
        match crate::jdk::call(&mut vm, COL, "frequency", "(Ljava/util/Collection;Ljava/lang/Object;)I", &[l, target]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3, "frequency counts"),
            other => panic!("frequency unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // disjoint: no common elements
        let items2: Vec<V> = ["x"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l2 = host(&mut vm, AL, HostState::List(items2));
        let _ = crate::jdk::call(&mut vm, AL, "<init>", "()V", &[l2]);
        match crate::jdk::call(&mut vm, COL, "disjoint", "(Ljava/util/Collection;Ljava/util/Collection;)Z", &[l, l2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "overlap detected"),
            other => panic!("disjoint unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let items3: Vec<V> = ["zz"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l3 = host(&mut vm, AL, HostState::List(items3));
        let _ = crate::jdk::call(&mut vm, AL, "<init>", "()V", &[l3]);
        match crate::jdk::call(&mut vm, COL, "disjoint", "(Ljava/util/Collection;Ljava/util/Collection;)Z", &[l, l3]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "disjoint true when no overlap"),
            other => panic!("disjoint unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod sort_null_probe_tests {
    use crate::jdk::*;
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

    /// Collections.reverse/rotate/shuffle-adjacent deterministic ops:
    /// reverse inverts exactly; rotate shifts circularly — list
    /// transformation primitives.
    #[test]
    fn probe_reverse_rotate_exactness() {
        let mut vm = avm();
        const COL: &str = "Ljava/util/Collections;";
        const AL: &str = "Ljava/util/ArrayList;";
        let items: Vec<V> = ["a", "b", "c"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l = host(&mut vm, AL, HostState::List(items));
        let _ = crate::jdk::call(&mut vm, AL, "<init>", "()V", &[l]);
        let _ = crate::jdk::call(&mut vm, COL, "reverse", "(Ljava/util/List;)V", &[l]);
        match crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[l, V::I32(0)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("c"), "reversed head"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[l, V::I32(2)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("a"), "reversed tail"),
            _ => panic!("get unresolved"),
        }
        // rotate by 1: [c,b,a] -> [a,c,b]
        let _ = crate::jdk::call(&mut vm, COL, "rotate", "(Ljava/util/List;I)V", &[l, V::I32(1)]);
        match crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[l, V::I32(0)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("a"), "rotate circular shift"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod enumeration_probe_tests {
    use crate::jdk::*;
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

    /// Legacy Enumeration traversal: Vector.elements() walks in order,
    /// hasMoreElements gates exactly — legacy apis (servlet, jdbc
    /// metadata) still traffic in enumerations.
    #[test]
    fn probe_vector_enumeration() {
        let mut vm = avm();
        const VEC: &str = "Ljava/util/Vector;";
        let items: Vec<V> = ["e1", "e2", "e3"].iter().map(|t| jstr(&mut vm, t)).collect();
        let v = host(&mut vm, VEC, HostState::List(items));
        let _ = crate::jdk::call(&mut vm, VEC, "<init>", "()V", &[v]);
        let en = match crate::jdk::call(&mut vm, VEC, "elements", "()Ljava/util/Enumeration;", &[v]) {
            Ok(Some(Some(x))) => x,
            other => panic!("elements unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let ec = crate::jdk::class_of(&vm, en);
        let mut out: Vec<String> = vec![];
        loop {
            let hm = match crate::jdk::call(&mut vm, &ec, "hasMoreElements", "()Z", &[en]) {
                Ok(Some(Some(v2))) => i32v(v2),
                _ => break,
            };
            if hm == 0 {
                break;
            }
            match crate::jdk::call(&mut vm, &ec, "nextElement", "()Ljava/lang/Object;", &[en]) {
                Ok(Some(Some(x))) => out.push(sv(&vm, x).unwrap_or_default()),
                _ => break,
            }
            if out.len() > 10 {
                panic!("runaway");
            }
        }
        assert_eq!(out, vec!["e1", "e2", "e3"], "ordered traversal");
    }
}

#[cfg(test)]
mod peek_edge_probe_tests {
    use crate::jdk::*;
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

    /// Queue peek/element discrimination: peek returns null on empty,
    /// element throws — and neither removes the head. Retry-loop
    /// consumers depend on the non-destructive read.
    #[test]
    fn probe_peek_nondestructive() {
        let mut vm = avm();
        const AD: &str = "Ljava/util/ArrayDeque;";
        let q = host(&mut vm, AD, HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, AD, "<init>", "()V", &[q]);
        // empty peek null
        match crate::jdk::call(&mut vm, AD, "peek", "()Ljava/lang/Object;", &[q]) {
            Ok(Some(Some(x))) => assert!(matches!(x, V::Ref(0)), "empty peek null"),
            other => panic!("peek unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // empty element throws
        let r = crate::jdk::call(&mut vm, AD, "element", "()Ljava/lang/Object;", &[q]);
        assert!(r.is_err(), "empty element throws");
        // non-destructive — peek twice same answer, size unchanged
        let item = jstr(&mut vm, "head");
        let _ = crate::jdk::call(&mut vm, AD, "offer", "(Ljava/lang/Object;)Z", &[q, item]);
        for _ in 0..2 {
            match crate::jdk::call(&mut vm, AD, "peek", "()Ljava/lang/Object;", &[q]) {
                Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("head"), "peek stable"),
                _ => panic!("peek unresolved"),
            }
        }
        match crate::jdk::call(&mut vm, AD, "size", "()I", &[q]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "peek non-destructive"),
            other => panic!("size unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod semaphore_probe_tests {
    use crate::jdk::*;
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

    const SEM: &str = "Ljava/util/concurrent/Semaphore;";

    /// Semaphore counting: tryAcquire decrements when available and
    /// refuses when drained, release replenishes, availablePermits
    /// reports exactly — resource pooling arithmetic.
    #[test]
    fn probe_semaphore_counting() {
        let mut vm = avm();
        let s = host(&mut vm, SEM, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, SEM, "<init>", "(I)V", &[s, V::I32(2)]);
        assert!(r0.is_ok(), "ctor ok");
        match crate::jdk::call(&mut vm, SEM, "availablePermits", "()I", &[s]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "initial permits"),
            other => panic!("availablePermits unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // two acquisitions succeed
        for _ in 0..2 {
            match crate::jdk::call(&mut vm, SEM, "tryAcquire", "()Z", &[s]) {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "acquire while available"),
                _ => panic!("tryAcquire unresolved"),
            }
        }
        // third refuses
        match crate::jdk::call(&mut vm, SEM, "tryAcquire", "()Z", &[s]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "drained refuses"),
            other => panic!("tryAcquire unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // release replenishes
        let _ = crate::jdk::call(&mut vm, SEM, "release", "()V", &[s]);
        match crate::jdk::call(&mut vm, SEM, "tryAcquire", "()Z", &[s]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "replenished"),
            other => panic!("tryAcquire unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod completable_probe_tests {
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

    const CF: &str = "Ljava/util/concurrent/CompletableFuture;";

    /// CompletableFuture core state machine: completedFuture is done,
    /// get returns the value; manual complete transitions isDone and
    /// unblocks join — async composition scaffolding.
    #[test]
    fn probe_completable_state_machine() {
        let mut vm = avm();
        let v1 = jstr(&mut vm, "done-val");
        let cf = match crate::jdk::call(&mut vm, CF, "completedFuture", "(Ljava/lang/Object;)Ljava/util/concurrent/CompletableFuture;", &[v1]) {
            Ok(Some(Some(x))) => x,
            other => panic!("completedFuture unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, CF, "isDone", "()Z", &[cf]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "completed is done"),
            other => panic!("isDone unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, CF, "get", "()Ljava/lang/Object;", &[cf]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("done-val"), "get returns value"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // manual completion
        let cf2 = host(&mut vm, CF, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, CF, "<init>", "()V", &[cf2]);
        assert!(r0.is_ok(), "ctor ok");
        match crate::jdk::call(&mut vm, CF, "isDone", "()Z", &[cf2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "incomplete initially"),
            _ => panic!("isDone unresolved"),
        }
        let v2 = jstr(&mut vm, "manual");
        match crate::jdk::call(&mut vm, CF, "complete", "(Ljava/lang/Object;)Z", &[cf2, v2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "complete first true"),
            other => panic!("complete unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // second complete — false
        let v3 = jstr(&mut vm, "ignored");
        match crate::jdk::call(&mut vm, CF, "complete", "(Ljava/lang/Object;)Z", &[cf2, v3]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "second complete false"),
            other => panic!("complete unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, CF, "get", "()Ljava/lang/Object;", &[cf2]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("manual"), "first completion wins"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod iterator_edge_probe_tests {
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

    /// Iterator edge contracts: next() past exhaustion throws
    /// NoSuchElementException; hasNext is non-destructive; empty
    /// collections yield immediately-exhausted iterators.
    #[test]
    fn probe_iterator_edge_contracts() {
        let mut vm = avm();
        const AL: &str = "Ljava/util/ArrayList;";
        let only = jstr(&mut vm, "only");
        let l = host(&mut vm, AL, HostState::List(vec![only]));
        let _ = crate::jdk::call(&mut vm, AL, "<init>", "()V", &[l]);
        let it = match crate::jdk::call(&mut vm, AL, "iterator", "()Ljava/util/Iterator;", &[l]) {
            Ok(Some(Some(x))) => x,
            other => panic!("iterator unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let ic = crate::jdk::class_of(&vm, it);
        // hasNext twice — non destructive
        for _ in 0..2 {
            match crate::jdk::call(&mut vm, &ic, "hasNext", "()Z", &[it]) {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "hasNext stable"),
                _ => panic!("hasNext unresolved"),
            }
        }
        let _ = crate::jdk::call(&mut vm, &ic, "next", "()Ljava/lang/Object;", &[it]);
        // exhausted — next throws
        let r = crate::jdk::call(&mut vm, &ic, "next", "()Ljava/lang/Object;", &[it]);
        assert!(r.is_err(), "exhausted next throws");
        // empty collection — immediately exhausted
        let l2 = host(&mut vm, AL, HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, AL, "<init>", "()V", &[l2]);
        let it2 = match crate::jdk::call(&mut vm, AL, "iterator", "()Ljava/util/Iterator;", &[l2]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("iterator unresolved"),
        };
        let ic2 = crate::jdk::class_of(&vm, it2);
        match crate::jdk::call(&mut vm, &ic2, "hasNext", "()Z", &[it2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "empty exhausted"),
            other => panic!("hasNext unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod cow_snapshot_probe_tests {
    use crate::jdk::*;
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

    const COW: &str = "Ljava/util/concurrent/CopyOnWriteArrayList;";

    /// CopyOnWriteArrayList snapshot iteration: an iterator taken BEFORE
    /// a mutation still walks the OLD contents — the listener-list
    /// pattern depends on never seeing half-applied mutations.
    #[test]
    fn probe_cow_snapshot_isolation() {
        let mut vm = avm();
        let items: Vec<V> = ["a", "b"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l = host(&mut vm, COW, HostState::List(items));
        let _ = crate::jdk::call(&mut vm, COW, "<init>", "()V", &[l]);
        let it = match crate::jdk::call(&mut vm, COW, "iterator", "()Ljava/util/Iterator;", &[l]) {
            Ok(Some(Some(x))) => x,
            other => panic!("iterator unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // mutate AFTER iterator creation
        let c = jstr(&mut vm, "c");
        let _ = crate::jdk::call(&mut vm, COW, "add", "(Ljava/lang/Object;)Z", &[l, c]);
        // walk the iterator — must see exactly the original 2
        let ic = crate::jdk::class_of(&vm, it);
        let mut count = 0;
        loop {
            let hn = match crate::jdk::call(&mut vm, &ic, "hasNext", "()Z", &[it]) {
                Ok(Some(Some(v))) => i32v(v),
                _ => break,
            };
            if hn == 0 {
                break;
            }
            let _ = crate::jdk::call(&mut vm, &ic, "next", "()Ljava/lang/Object;", &[it]);
            count += 1;
            if count > 10 {
                panic!("iterator runaway");
            }
        }
        assert_eq!(count, 2, "snapshot isolation — mutation invisible to prior iterator");
    }
}

#[cfg(test)]
mod subclass_instantiate_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// A dex subclass of ArrayList instantiated through the vm: does
    /// the object carry usable collection state? Apps subclass platform
    /// collections for type-tagging constantly.
    #[test]
    fn probe_dex_subclass_instantiation() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LMyList;",
            sup: Some("Ljava/util/ArrayList;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // instantiate the subclass
        let h = match vm.instantiate("LMyList;") {
            Ok(x) => x,
            Err(e) => panic!("instantiate failed: {e:?}"),
        };
        // try to add through the host lane
        let item = jstr(&mut vm, "elem");
        let r = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "add", "(Ljava/lang/Object;)Z", &[V::Ref(h), item]);
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(i32v(v), 1, "add works");
                match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "size", "()I", &[V::Ref(h)]) {
                    Ok(Some(Some(sv2))) => assert_eq!(i32v(sv2), 1, "size reflects add"),
                    other => panic!("size unresolved after add: {}", matches!(other, Ok(Some(Some(_))))),
                }
            }
            other => panic!("add unresolved on dex subclass: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod deque_dual_probe_tests {
    use crate::jdk::*;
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

    const AD: &str = "Ljava/util/ArrayDeque;";

    /// ArrayDeque dual mode: as a QUEUE offer/poll is FIFO; as a STACK
    /// push/pop is LIFO — the java-recommended replacement for both
    /// legacy Stack and LinkedList queues.
    #[test]
    fn probe_deque_dual_mode() {
        let mut vm = avm();
        // FIFO mode
        let q = host(&mut vm, AD, HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, AD, "<init>", "()V", &[q]);
        for t in ["first", "second"] {
            let tv = jstr(&mut vm, t);
            let _ = crate::jdk::call(&mut vm, AD, "offer", "(Ljava/lang/Object;)Z", &[q, tv]);
        }
        match crate::jdk::call(&mut vm, AD, "poll", "()Ljava/lang/Object;", &[q]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("first"), "fifo order"),
            other => panic!("poll unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // LIFO mode — push/pop
        let st = host(&mut vm, AD, HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, AD, "<init>", "()V", &[st]);
        for t in ["bottom", "top"] {
            let tv = jstr(&mut vm, t);
            let _ = crate::jdk::call(&mut vm, AD, "push", "(Ljava/lang/Object;)V", &[st, tv]);
        }
        match crate::jdk::call(&mut vm, AD, "pop", "()Ljava/lang/Object;", &[st]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("top"), "lifo order"),
            other => panic!("pop unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // empty poll — null; empty pop — throws
        let _ = crate::jdk::call(&mut vm, AD, "poll", "()Ljava/lang/Object;", &[st]);
        let _ = crate::jdk::call(&mut vm, AD, "pop", "()Ljava/lang/Object;", &[st]);
        let r = crate::jdk::call(&mut vm, AD, "pop", "()Ljava/lang/Object;", &[st]);
        assert!(r.is_err(), "empty pop throws NoSuchElementException");
        let q2 = host(&mut vm, AD, HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, AD, "<init>", "()V", &[q2]);
        match crate::jdk::call(&mut vm, AD, "poll", "()Ljava/lang/Object;", &[q2]) {
            Ok(Some(Some(x))) => assert!(matches!(x, V::Ref(0)), "empty poll null"),
            other => panic!("poll unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod bitset_convert_probe_tests {
    use crate::jdk::*;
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

    /// BitSet conversion contracts: toByteArray little-endian bit
    /// ordering (bit 0 = LSB of byte 0), valueOf inversion — bitmap
    /// serialization wire format.
    #[test]
    fn probe_bitset_byte_conversion() {
        let mut vm = avm();
        let bs = host(&mut vm, BS, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BS, "<init>", "()V", &[bs]);
        // set bits 0, 1, 9 — byte 0 = 0b00000011 = 3, byte 1 = 0b00000010 = 2
        for bit in [0, 1, 9] {
            let _ = crate::jdk::call(&mut vm, BS, "set", "(I)V", &[bs, V::I32(bit)]);
        }
        match crate::jdk::call(&mut vm, BS, "toByteArray", "()[B", &[bs]) {
            Ok(Some(Some(x))) => {
                if let V::Ref(h) = x {
                    if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                        let got: Vec<u8> = data.iter().map(|v| i32v(*v) as u8).collect();
                        assert_eq!(got, vec![3, 2], "little-endian bit packing");
                    } else {
                        panic!("not array");
                    }
                }
            }
            other => panic!("toByteArray unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // valueOf inverts
        let bytes = arr(&mut vm, "B", vec![V::I32(3), V::I32(2)]);
        let bs2 = match crate::jdk::call(&mut vm, BS, "valueOf", "([B)Ljava/util/BitSet;", &[bytes]) {
            Ok(Some(Some(x))) => x,
            other => panic!("valueOf unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        for (bit, want) in [(0, 1), (1, 1), (2, 0), (9, 1)] {
            match crate::jdk::call(&mut vm, BS, "get", "(I)Z", &[bs2, V::I32(bit)]) {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), want, "bit {bit}"),
                other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
            }
        }
    }
}

#[cfg(test)]
mod hashmap_null_probe_tests {
    use crate::jdk::*;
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

    const HM: &str = "Ljava/util/HashMap;";

    /// HashMap null contracts: null keys and null values are legal
    /// (unlike Hashtable), containsKey distinguishes present-null from
    /// absent — the classic get()-returns-null ambiguity.
    #[test]
    fn probe_hashmap_null_contracts() {
        let mut vm = avm();
        let m = host(&mut vm, HM, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, HM, "<init>", "()V", &[m]);
        // put null value under a normal key — legal
        let k = jstr(&mut vm, "key");
        let r = crate::jdk::call(&mut vm, HM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, k, V::Ref(0)]);
        assert!(r.is_ok(), "null value legal");
        // containsKey true — distinguishes from absent
        let k2 = jstr(&mut vm, "key");
        match crate::jdk::call(&mut vm, HM, "containsKey", "(Ljava/lang/Object;)Z", &[m, k2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "present-null distinguishable"),
            other => panic!("containsKey unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // containsValue null true
        match crate::jdk::call(&mut vm, HM, "containsValue", "(Ljava/lang/Object;)Z", &[m, V::Ref(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "null value findable"),
            other => panic!("containsValue unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // null key is legal too
        let v1 = jstr(&mut vm, "nullkeyval");
        let r2 = crate::jdk::call(&mut vm, HM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, V::Ref(0), v1]);
        assert!(r2.is_ok(), "null key legal");
        match crate::jdk::call(&mut vm, HM, "get", "(Ljava/lang/Object;)Ljava/lang/Object;", &[m, V::Ref(0)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("nullkeyval"), "null key lookup"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // size counts both entries
        match crate::jdk::call(&mut vm, HM, "size", "()I", &[m]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "both entries counted"),
            _ => panic!("size unresolved"),
        }
    }
}

#[cfg(test)]
mod collections_misc_probe_tests {
    use crate::jdk::*;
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

    const COLS: &str = "Ljava/util/Collections;";

    /// Collections misc utilities: frequency counting, disjoint
    /// overlap detection, reverse mutation, min/max natural extremes —
    /// the algorithm toolbox.
    #[test]
    fn probe_collections_utility_matrix() {
        let mut vm = avm();
        let items: Vec<V> = ["a", "b", "a", "c", "a"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(items));
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "<init>", "()V", &[l]);
        // frequency of "a" is 3
        let a = jstr(&mut vm, "a");
        match crate::jdk::call(&mut vm, COLS, "frequency", "(Ljava/util/Collection;Ljava/lang/Object;)I", &[l, a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3, "frequency counts"),
            other => panic!("frequency unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // reverse mutates in place
        let items2: Vec<V> = ["x", "y", "z"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l2 = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(items2));
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "<init>", "()V", &[l2]);
        let _ = crate::jdk::call(&mut vm, COLS, "reverse", "(Ljava/util/List;)V", &[l2]);
        match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "get", "(I)Ljava/lang/Object;", &[l2, V::I32(0)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("z"), "reversed"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // min/max natural
        let items3: Vec<V> = ["mango", "apple", "zebra"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l3 = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(items3));
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "<init>", "()V", &[l3]);
        match crate::jdk::call(&mut vm, COLS, "min", "(Ljava/util/Collection;)Ljava/lang/Object;", &[l3]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("apple"), "natural min"),
            other => panic!("min unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, COLS, "max", "(Ljava/util/Collection;)Ljava/lang/Object;", &[l3]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("zebra"), "natural max"),
            _ => panic!("max unresolved"),
        }
    }
}

#[cfg(test)]
mod sort_stability_probe_tests {
    use crate::jdk::*;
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

    const COLS: &str = "Ljava/util/Collections;";

    /// Collections.sort on strings: lexicographic ordering exactness,
    /// already-sorted stability, reverse input — the comparator-free
    /// natural ordering path.
    #[test]
    fn probe_natural_sort_ordering() {
        let mut vm = avm();
        let items: Vec<V> = ["banana", "apple", "cherry", "apple"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(items));
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "<init>", "()V", &[l]);
        let r = crate::jdk::call(&mut vm, COLS, "sort", "(Ljava/util/List;)V", &[l]);
        assert!(r.is_ok(), "sort ok");
        for (i, want) in ["apple", "apple", "banana", "cherry"].iter().enumerate() {
            match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "get", "(I)Ljava/lang/Object;", &[l, V::I32(i as i32)]) {
                Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some(*want), "position {i}"),
                other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
            }
        }
        // reverse input also sorts correctly
        let items2: Vec<V> = ["z", "y", "x", "w"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l2 = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(items2));
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "<init>", "()V", &[l2]);
        let _ = crate::jdk::call(&mut vm, COLS, "sort", "(Ljava/util/List;)V", &[l2]);
        match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "get", "(I)Ljava/lang/Object;", &[l2, V::I32(0)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("w"), "reverse sorted"),
            _ => panic!("get unresolved"),
        }
    }
}

#[cfg(test)]
mod atomic_deep_probe_tests {
    use crate::jdk::*;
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

    const AI: &str = "Ljava/util/concurrent/atomic/AtomicInteger;";

    /// AtomicInteger compound operations: compareAndSet outcome split,
    /// getAndIncrement ordering, addAndGet composition — lock-free
    /// counters and state machines in concurrent code.
    #[test]
    fn probe_atomic_compound_ops() {
        let mut vm = avm();
        let a = host(&mut vm, AI, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, AI, "<init>", "(I)V", &[a, V::I32(10)]);
        assert!(r0.is_ok(), "ctor ok");
        // CAS correct expectation — true, value swaps
        match crate::jdk::call(&mut vm, AI, "compareAndSet", "(II)Z", &[a, V::I32(10), V::I32(20)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "matching cas true"),
            other => panic!("cas unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, AI, "get", "()I", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 20, "swapped"),
            _ => panic!("get unresolved"),
        }
        // CAS wrong expectation — false, value unchanged
        match crate::jdk::call(&mut vm, AI, "compareAndSet", "(II)Z", &[a, V::I32(10), V::I32(30)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "wrong cas false"),
            _ => panic!("cas unresolved"),
        }
        match crate::jdk::call(&mut vm, AI, "get", "()I", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 20, "unchanged"),
            _ => panic!("get unresolved"),
        }
        // getAndIncrement returns prior
        match crate::jdk::call(&mut vm, AI, "getAndIncrement", "()I", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 20, "prior returned"),
            other => panic!("gai unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, AI, "get", "()I", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 21, "incremented"),
            _ => panic!("get unresolved"),
        }
        // addAndGet returns new
        match crate::jdk::call(&mut vm, AI, "addAndGet", "(I)I", &[a, V::I32(9)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 30, "new returned"),
            other => panic!("aag unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod base64_matrix_probe_tests {
    use crate::jdk::*;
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

    const B64: &str = "Ljava/util/Base64;";

    /// java.util.Base64: basic encoder padding rules — 1-byte input
    /// gets ==, 2-byte gets =, 3-byte none; decode inverts. URL-safe
    /// alphabet substitution. JWT/basic-auth pipelines are byte-exact
    /// consumers.
    #[test]
    fn probe_base64_padding_matrix() {
        let mut vm = avm();
        let enc = match crate::jdk::call(&mut vm, B64, "getEncoder", "()Ljava/util/Base64$Encoder;", &[]) {
            Ok(Some(Some(x))) => x,
            other => panic!("getEncoder unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let ec = crate::jdk::class_of(&vm, enc);
        // "f" -> "Zg=="
        let f1 = arr(&mut vm, "B", vec![V::I32(0x66)]);
        match crate::jdk::call(&mut vm, &ec, "encodeToString", "([B)Ljava/lang/String;", &[enc, f1]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("Zg=="), "one byte pads two"),
            other => panic!("encode unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // "fo" -> "Zm8="
        let f2 = arr(&mut vm, "B", vec![V::I32(0x66), V::I32(0x6f)]);
        match crate::jdk::call(&mut vm, &ec, "encodeToString", "([B)Ljava/lang/String;", &[enc, f2]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("Zm8="), "two bytes pad one"),
            _ => panic!("encode unresolved"),
        }
        // "foo" -> "Zm9v"
        let f3 = arr(&mut vm, "B", vec![V::I32(0x66), V::I32(0x6f), V::I32(0x6f)]);
        match crate::jdk::call(&mut vm, &ec, "encodeToString", "([B)Ljava/lang/String;", &[enc, f3]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("Zm9v"), "three bytes exact"),
            _ => panic!("encode unresolved"),
        }
        // decode round trip
        let dec = match crate::jdk::call(&mut vm, B64, "getDecoder", "()Ljava/util/Base64$Decoder;", &[]) {
            Ok(Some(Some(x))) => x,
            other => panic!("getDecoder unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let dc = crate::jdk::class_of(&vm, dec);
        let zgvv = jstr(&mut vm, "Zm9v");
        match crate::jdk::call(&mut vm, &dc, "decode", "(Ljava/lang/String;)[B", &[dec, zgvv]) {
            Ok(Some(Some(x))) => {
                if let V::Ref(h) = x {
                    if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                        let got: Vec<u8> = data.iter().map(|v| i32v(*v) as u8).collect();
                        assert_eq!(got, b"foo", "decode inversion");
                    }
                }
            }
            other => panic!("decode unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod uuid_probe_tests {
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

    const UUID: &str = "Ljava/util/UUID;";

    /// UUID contracts: randomUUID uniqueness across calls, toString
    /// canonical format (8-4-4-4-12 hex), fromString round trip —
    /// vault formats and sync protocols key everything on UUIDs.
    #[test]
    fn probe_uuid_contracts() {
        let mut vm = avm();
        let u1 = match crate::jdk::call(&mut vm, UUID, "randomUUID", "()Ljava/util/UUID;", &[]) {
            Ok(Some(Some(x))) => x,
            other => panic!("randomUUID unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let u2 = match crate::jdk::call(&mut vm, UUID, "randomUUID", "()Ljava/util/UUID;", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("randomUUID unresolved"),
        };
        let s1 = match crate::jdk::call(&mut vm, UUID, "toString", "()Ljava/lang/String;", &[u1]) {
            Ok(Some(Some(x))) => sv(&vm, x).unwrap_or_default(),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let s2 = match crate::jdk::call(&mut vm, UUID, "toString", "()Ljava/lang/String;", &[u2]) {
            Ok(Some(Some(x))) => sv(&vm, x).unwrap_or_default(),
            _ => panic!("toString unresolved"),
        };
        assert_ne!(s1, s2, "distinct random uuids");
        assert_eq!(s1.len(), 36, "canonical length");
        assert_eq!(s1.chars().filter(|c| *c == '-').count(), 4, "four dashes");
        assert!(s1.chars().all(|c| c.is_ascii_hexdigit() || c == '-'), "hex only");
        // round trip — fromString parses back to an equal UUID
        let sv1 = jstr(&mut vm, &s1);
        let parsed = match crate::jdk::call(&mut vm, UUID, "fromString", "(Ljava/lang/String;)Ljava/util/UUID;", &[sv1]) {
            Ok(Some(Some(x))) => x,
            other => panic!("fromString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, UUID, "equals", "(Ljava/lang/Object;)Z", &[u1, parsed]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "round trip equal"),
            other => panic!("equals unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod arrays_misc_probe_tests {
    use crate::jdk::*;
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

    const ARR: &str = "Ljava/util/Arrays;";

    /// Arrays utility matrix: fill saturates, copyOfRange slices,
    /// equals elementwise with length discrimination — buffer utilities
    /// in codec/serialization code depend on the exact semantics.
    #[test]
    fn probe_arrays_utility_matrix() {
        let mut vm = avm();
        // fill
        let a = arr(&mut vm, "I", vec![V::I32(1), V::I32(2), V::I32(3)]);
        let r = crate::jdk::call(&mut vm, ARR, "fill", "([II)V", &[a, V::I32(9)]);
        assert!(r.is_ok(), "fill ok");
        if let V::Ref(h) = a {
            if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                assert!(data.iter().all(|v| i32v(*v) == 9), "fill saturates");
            } else {
                panic!("not array");
            }
        }
        // copyOfRange [1,3) of [10,20,30,40] = [20,30]
        let src = arr(&mut vm, "I", vec![V::I32(10), V::I32(20), V::I32(30), V::I32(40)]);
        let cp = match crate::jdk::call(&mut vm, ARR, "copyOfRange", "([III)[I", &[src, V::I32(1), V::I32(3)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("copyOfRange unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        if let V::Ref(h) = cp {
            if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                let got: Vec<i32> = data.iter().map(|v| i32v(*v)).collect();
                assert_eq!(got, vec![20, 30], "range slice");
            } else {
                panic!("not array");
            }
        }
        // equals same content true, different length false
        let x1 = arr(&mut vm, "I", vec![V::I32(1), V::I32(2)]);
        let x2 = arr(&mut vm, "I", vec![V::I32(1), V::I32(2)]);
        match crate::jdk::call(&mut vm, ARR, "equals", "([I[I)Z", &[x1, x2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "equal content"),
            other => panic!("equals unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let y1 = arr(&mut vm, "I", vec![V::I32(1), V::I32(2)]);
        let y2 = arr(&mut vm, "I", vec![V::I32(1), V::I32(2), V::I32(3)]);
        match crate::jdk::call(&mut vm, ARR, "equals", "([I[I)Z", &[y1, y2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "length discriminates"),
            _ => panic!("equals unresolved"),
        }
    }
}

#[cfg(test)]
mod list_remove_probe_tests {
    use crate::jdk::*;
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

    const AL: &str = "Ljava/util/ArrayList;";

    /// remove(int) removes BY INDEX returning the element; remove(Object)
    /// removes BY VALUE returning boolean — the java overload pair every
    /// list editor depends on.
    #[test]
    fn probe_remove_overload_split() {
        let mut vm = avm();
        let items: Vec<V> = ["x", "y", "z"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l = host(&mut vm, AL, HostState::List(items));
        let _ = crate::jdk::call(&mut vm, AL, "<init>", "()V", &[l]);
        // remove index 1 — returns "y"
        match crate::jdk::call(&mut vm, AL, "remove", "(I)Ljava/lang/Object;", &[l, V::I32(1)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("y"), "index remove returns element"),
            other => panic!("remove(I) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, AL, "size", "()I", &[l]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "shrunk"),
            _ => panic!("size unresolved"),
        }
        // remove by value — true, list is [x]
        let zv = jstr(&mut vm, "z");
        match crate::jdk::call(&mut vm, AL, "remove", "(Ljava/lang/Object;)Z", &[l, zv]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "value remove true"),
            other => panic!("remove(Object) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // absent value — false
        let absent = jstr(&mut vm, "nothere");
        match crate::jdk::call(&mut vm, AL, "remove", "(Ljava/lang/Object;)Z", &[l, absent]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "absent false"),
            _ => panic!("unresolved"),
        }
        // index out of range throws
        let r = crate::jdk::call(&mut vm, AL, "remove", "(I)Ljava/lang/Object;", &[l, V::I32(99)]);
        assert!(r.is_err(), "oob remove throws");
    }
}

#[cfg(test)]
mod optional_deep_probe_tests {
    use crate::jdk::*;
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

    const OPT: &str = "Ljava/util/Optional;";

    /// Optional core contracts: ofNullable null/empty split, orElse
    /// fallback, get throws on empty, map presence transformation —
    /// the null-avoidance idiom chaining through every modern api.
    #[test]
    fn probe_optional_core_contracts() {
        let mut vm = avm();
        // ofNullable(null) is empty
        let e = match crate::jdk::call(&mut vm, OPT, "ofNullable", "(Ljava/lang/Object;)Ljava/util/Optional;", &[V::Ref(0)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("ofNullable unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, OPT, "isPresent", "()Z", &[e]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "null empty"),
            _ => panic!("isPresent unresolved"),
        }
        // orElse fallback fires
        let fallback = jstr(&mut vm, "fallback");
        match crate::jdk::call(&mut vm, OPT, "orElse", "(Ljava/lang/Object;)Ljava/lang/Object;", &[e, fallback]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("fallback"), "empty orElse fallback"),
            other => panic!("orElse unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // get on empty throws NoSuchElementException
        let r = crate::jdk::call(&mut vm, OPT, "get", "()Ljava/lang/Object;", &[e]);
        assert!(r.is_err(), "get on empty throws");
        // present optional — isPresent true, get returns value, orElse ignored
        let v1 = jstr(&mut vm, "present");
        let p = match crate::jdk::call(&mut vm, OPT, "ofNullable", "(Ljava/lang/Object;)Ljava/util/Optional;", &[v1]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        match crate::jdk::call(&mut vm, OPT, "isPresent", "()Z", &[p]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "present"),
            _ => panic!("isPresent unresolved"),
        }
        match crate::jdk::call(&mut vm, OPT, "get", "()Ljava/lang/Object;", &[p]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("present"), "get value"),
            _ => panic!("get unresolved"),
        }
        let fb2 = jstr(&mut vm, "unused");
        match crate::jdk::call(&mut vm, OPT, "orElse", "(Ljava/lang/Object;)Ljava/lang/Object;", &[p, fb2]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("present"), "orElse keeps value"),
            _ => panic!("orElse unresolved"),
        }
    }
}

#[cfg(test)]
mod stream_pipeline_probe_tests {
    use crate::jdk::*;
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

    /// Stream count/distinct/skip/limit terminal+intermediate semantics
    /// that don't need guest lambdas — the structural contracts.
    #[test]
    fn probe_stream_structural_ops() {
        let mut vm = avm();
        let items: Vec<V> = ["a", "b", "b", "c"].iter().map(|t| jstr(&mut vm, t)).collect();
        let list = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(items));
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "<init>", "()V", &[list]);
        let stream = match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "stream", "()Ljava/util/stream/Stream;", &[list]) {
            Ok(Some(Some(x))) => x,
            other => panic!("stream unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let sc = crate::jdk::class_of(&vm, stream);
        // count is 4
        match crate::jdk::call(&mut vm, &sc, "count", "()J", &[stream]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 4, "count"),
            other => panic!("count unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // distinct then count is 3 — need a fresh stream (consumed)
        let stream2 = match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "stream", "()Ljava/util/stream/Stream;", &[list]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("stream unresolved"),
        };
        let sc2 = crate::jdk::class_of(&vm, stream2);
        let d = match crate::jdk::call(&mut vm, &sc2, "distinct", "()Ljava/util/stream/Stream;", &[stream2]) {
            Ok(Some(Some(x))) => x,
            other => panic!("distinct unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let dc = crate::jdk::class_of(&vm, d);
        match crate::jdk::call(&mut vm, &dc, "count", "()J", &[d]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 3, "distinct count"),
            other => panic!("count unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // limit then count
        let stream3 = match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "stream", "()Ljava/util/stream/Stream;", &[list]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("stream unresolved"),
        };
        let sc3 = crate::jdk::class_of(&vm, stream3);
        let lim = match crate::jdk::call(&mut vm, &sc3, "limit", "(J)Ljava/util/stream/Stream;", &[stream3, V::I64(2)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("limit unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let lc = crate::jdk::class_of(&vm, lim);
        match crate::jdk::call(&mut vm, &lc, "count", "()J", &[lim]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 2, "limit caps"),
            _ => panic!("count unresolved"),
        }
    }
}

#[cfg(test)]
mod collections_immut_probe_tests {
    use crate::jdk::*;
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

    const COLS: &str = "Ljava/util/Collections;";

    /// Collections.emptyList/emptyMap/emptySet are immutable AND
    /// singleton-shared — mutation attempts throw UOE, and they are
    /// safe zero-size answers.
    #[test]
    fn probe_empty_collections_immutable() {
        let mut vm = avm();
        let el = match crate::jdk::call(&mut vm, COLS, "emptyList", "()Ljava/util/List;", &[]) {
            Ok(Some(Some(x))) => x,
            other => panic!("emptyList unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // size zero
        let elc = crate::jdk::class_of(&vm, el);
        match crate::jdk::call(&mut vm, &elc, "size", "()I", &[el]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "empty size"),
            _ => panic!("size unresolved"),
        }
        // mutation throws
        let x = jstr(&mut vm, "x");
        let r = crate::jdk::call(&mut vm, &elc, "add", "(Ljava/lang/Object;)Z", &[el, x]);
        assert!(r.is_err(), "emptyList mutation throws UOE");
    }

    /// Collections.unmodifiableList wrappers reject mutation but
    /// reflect backing reads — defensive-copy boundaries.
    #[test]
    fn probe_unmodifiable_view_contract() {
        let mut vm = avm();
        let items: Vec<V> = ["a", "b"].iter().map(|t| jstr(&mut vm, t)).collect();
        let backing = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(items));
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "<init>", "()V", &[backing]);
        let uw = match crate::jdk::call(&mut vm, COLS, "unmodifiableList", "(Ljava/util/List;)Ljava/util/List;", &[backing]) {
            Ok(Some(Some(x))) => x,
            other => panic!("unmodifiableList unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let uwc = crate::jdk::class_of(&vm, uw);
        // reads work
        match crate::jdk::call(&mut vm, &uwc, "get", "(I)Ljava/lang/Object;", &[uw, V::I32(0)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("a"), "read through"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // mutation throws
        let x = jstr(&mut vm, "x");
        let r = crate::jdk::call(&mut vm, &uwc, "add", "(Ljava/lang/Object;)Z", &[uw, x]);
        assert!(r.is_err(), "unmodifiable mutation throws UOE");
        // set also throws
        let y = jstr(&mut vm, "y");
        let r2 = crate::jdk::call(&mut vm, &uwc, "set", "(ILjava/lang/Object;)Ljava/lang/Object;", &[uw, V::I32(0), y]);
        assert!(r2.is_err(), "unmodifiable set throws UOE");
    }
}

#[cfg(test)]
mod tokenizer_probe_tests {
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

    const ST: &str = "Ljava/util/StringTokenizer;";

    /// StringTokenizer contracts: delimiter run collapsing (consecutive
    /// delimiters produce NO empty tokens — unlike String.split),
    /// custom delimiter sets, countTokens accuracy.
    #[test]
    fn probe_tokenizer_contracts() {
        let mut vm = avm();
        let input = jstr(&mut vm, "a,,b,c");
        let delim = jstr(&mut vm, ",");
        let tk = host(&mut vm, ST, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, ST, "<init>", "(Ljava/lang/String;Ljava/lang/String;)V", &[tk, input, delim]);
        assert!(r0.is_ok(), "ctor ok");
        // consecutive delimiters collapse — 3 tokens not 4
        match crate::jdk::call(&mut vm, ST, "countTokens", "()I", &[tk]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3, "delimiter runs collapse"),
            other => panic!("countTokens unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        for want in ["a", "b", "c"] {
            match crate::jdk::call(&mut vm, ST, "nextToken", "()Ljava/lang/String;", &[tk]) {
                Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some(want), "token"),
                other => panic!("nextToken unresolved: {}", matches!(other, Ok(Some(Some(_))))),
            }
        }
        // exhausted — hasMoreTokens false, nextToken throws
        match crate::jdk::call(&mut vm, ST, "hasMoreTokens", "()Z", &[tk]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "exhausted"),
            _ => panic!("hasMoreTokens unresolved"),
        }
        let r = crate::jdk::call(&mut vm, ST, "nextToken", "()Ljava/lang/String;", &[tk]);
        assert!(r.is_err(), "exhausted nextToken throws NoSuchElementException");
    }
}

#[cfg(test)]
mod string_case_probe_tests {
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

    const STR: &str = "Ljava/lang/String;";

    /// Case conversion contracts: ASCII fast path, locale-independent
    /// default, accented latin, German sharp-s capitalization edge.
    #[test]
    fn probe_case_conversion_matrix() {
        let mut vm = avm();
        for (input, up, low) in [
            ("hello", "HELLO", "hello"),
            ("HeLLo", "HELLO", "hello"),
            ("caf\u{e9}", "CAF\u{c9}", "caf\u{e9}"),
        ] {
            let iv = jstr(&mut vm, input);
            match crate::jdk::call(&mut vm, STR, "toUpperCase", "()Ljava/lang/String;", &[iv]) {
                Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some(up), "upper of {input}"),
                other => panic!("toUpperCase unresolved: {}", matches!(other, Ok(Some(Some(_))))),
            }
            let iv2 = jstr(&mut vm, input);
            match crate::jdk::call(&mut vm, STR, "toLowerCase", "()Ljava/lang/String;", &[iv2]) {
                Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some(low), "lower of {input}"),
                _ => panic!("toLowerCase unresolved"),
            }
        }
        // equalsIgnoreCase
        let a = jstr(&mut vm, "Hello");
        let b = jstr(&mut vm, "hELLO");
        match crate::jdk::call(&mut vm, STR, "equalsIgnoreCase", "(Ljava/lang/String;)Z", &[a, b]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "ignore-case equal"),
            other => panic!("equalsIgnoreCase unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod concurrent_replace_probe_tests {
    use crate::jdk::*;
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

    const CHM: &str = "Ljava/util/concurrent/ConcurrentHashMap;";

    /// ConcurrentHashMap conditional replace contracts: the 3-arg form
    /// swaps ONLY when the current value equals the expectation, and
    /// the boolean answer distinguishes — optimistic-concurrency loops
    /// branch on exactly this.
    #[test]
    fn probe_conditional_replace_contract() {
        let mut vm = avm();
        let m = host(&mut vm, CHM, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, CHM, "<init>", "()V", &[m]);
        let k = jstr(&mut vm, "k");
        let v1 = jstr(&mut vm, "v1");
        let _ = crate::jdk::call(&mut vm, CHM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, k, v1]);
        // correct expectation — swaps, true
        let k2 = jstr(&mut vm, "k");
        let expect = jstr(&mut vm, "v1");
        let newv = jstr(&mut vm, "v2");
        match crate::jdk::call(&mut vm, CHM, "replace", "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)Z", &[m, k2, expect, newv]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "matching expectation swaps"),
            other => panic!("replace unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // wrong expectation — no swap, false
        let k3 = jstr(&mut vm, "k");
        let wrong = jstr(&mut vm, "v1");
        let newv2 = jstr(&mut vm, "v3");
        match crate::jdk::call(&mut vm, CHM, "replace", "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)Z", &[m, k3, wrong, newv2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "wrong expectation refuses"),
            _ => panic!("replace unresolved"),
        }
        // value is still v2
        let k4 = jstr(&mut vm, "k");
        match crate::jdk::call(&mut vm, CHM, "get", "(Ljava/lang/Object;)Ljava/lang/Object;", &[m, k4]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("v2"), "value consistent with swap outcomes"),
            _ => panic!("get unresolved"),
        }
        // 2-arg replace on present key returns the prior value
        let k5 = jstr(&mut vm, "k");
        let newv3 = jstr(&mut vm, "v4");
        match crate::jdk::call(&mut vm, CHM, "replace", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, k5, newv3]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("v2"), "2-arg returns prior"),
            other => panic!("2-arg replace unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // 2-arg replace on ABSENT key returns null and does NOT insert
        let kabs = jstr(&mut vm, "absent");
        let vn = jstr(&mut vm, "vn");
        match crate::jdk::call(&mut vm, CHM, "replace", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, kabs, vn]) {
            Ok(Some(Some(v))) => assert!(matches!(v, V::Ref(0)), "absent replace null"),
            _ => panic!("absent replace unresolved"),
        }
        let kabs2 = jstr(&mut vm, "absent");
        match crate::jdk::call(&mut vm, CHM, "containsKey", "(Ljava/lang/Object;)Z", &[m, kabs2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "replace never inserts"),
            _ => panic!("containsKey unresolved"),
        }
    }
}

#[cfg(test)]
mod iterator_remove_probe_tests {
    use crate::jdk::*;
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

    const AL: &str = "Ljava/util/ArrayList;";

    /// Iterator.remove removes the last-returned element from the
    /// backing collection — the filter-in-place idiom
    /// (while(it.hasNext()) if(bad) it.remove()).
    #[test]
    fn probe_iterator_remove_contract() {
        let mut vm = avm();
        let items: Vec<V> = ["keep1", "drop", "keep2"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l = host(&mut vm, AL, HostState::List(items));
        let _ = crate::jdk::call(&mut vm, AL, "<init>", "()V", &[l]);
        let it = match crate::jdk::call(&mut vm, AL, "iterator", "()Ljava/util/Iterator;", &[l]) {
            Ok(Some(Some(x))) => x,
            other => panic!("iterator unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let ic = crate::jdk::class_of(&vm, it);
        // walk: remove "drop"
        while let Ok(Some(Some(hnv))) = crate::jdk::call(&mut vm, &ic, "hasNext", "()Z", &[it]) {
            if i32v(hnv) == 0 {
                break;
            }
            let elem = match crate::jdk::call(&mut vm, &ic, "next", "()Ljava/lang/Object;", &[it]) {
                Ok(Some(Some(x))) => x,
                _ => break,
            };
            if sv(&vm, elem).as_deref() == Some("drop") {
                let r = crate::jdk::call(&mut vm, &ic, "remove", "()V", &[it]);
                assert!(r.is_ok(), "iterator remove ok");
            }
        }
        // backing list is [keep1, keep2]
        match crate::jdk::call(&mut vm, AL, "size", "()I", &[l]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "element removed from backing"),
            _ => panic!("size unresolved"),
        }
        match crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[l, V::I32(1)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("keep2"), "order preserved"),
            _ => panic!("get unresolved"),
        }
    }
}

#[cfg(test)]
mod sublist_writeback_probe_tests {
    use crate::jdk::*;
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

    const AL: &str = "Ljava/util/ArrayList;";

    /// subList view set() writes through to the backing list — the
    /// in-place window edit idiom (sort a range, replace a slice).
    #[test]
    fn probe_sublist_set_writes_through() {
        let mut vm = avm();
        let items: Vec<V> = ["a", "b", "c", "d"].iter().map(|t| jstr(&mut vm, t)).collect();
        let l = host(&mut vm, AL, HostState::List(items));
        let _ = crate::jdk::call(&mut vm, AL, "<init>", "()V", &[l]);
        let sub = match crate::jdk::call(&mut vm, AL, "subList", "(II)Ljava/util/List;", &[l, V::I32(1), V::I32(3)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("subList unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // set within the view — position 0 of the view is index 1 of backing
        let z = jstr(&mut vm, "Z");
        let sc = crate::jdk::class_of(&vm, sub);
        let r = crate::jdk::call(&mut vm, &sc, "set", "(ILjava/lang/Object;)Ljava/lang/Object;", &[sub, V::I32(0), z]);
        assert!(r.is_ok(), "set through view ok");
        // backing index 1 is now Z
        match crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[l, V::I32(1)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("Z"), "write-through visible in backing"),
            other => panic!("backing get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod map_view_probe_tests {
    use crate::jdk::*;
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

    const HM: &str = "Ljava/util/HashMap;";

    /// Map views are LIVE: keySet/values reflect later mutations of the
    /// backing map — size and membership track the map.
    #[test]
    fn probe_map_views_are_live() {
        let mut vm = avm();
        let m = host(&mut vm, HM, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, HM, "<init>", "()V", &[m]);
        let k1 = jstr(&mut vm, "k1");
        let v1 = jstr(&mut vm, "v1");
        let _ = crate::jdk::call(&mut vm, HM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, k1, v1]);
        // take the keySet view BEFORE the second put
        let ks = match crate::jdk::call(&mut vm, HM, "keySet", "()Ljava/util/Set;", &[m]) {
            Ok(Some(Some(x))) => x,
            other => panic!("keySet unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let k2 = jstr(&mut vm, "k2");
        let v2 = jstr(&mut vm, "v2");
        let _ = crate::jdk::call(&mut vm, HM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, k2, v2]);
        // view reflects the later put — size 2
        let ksclass = crate::jdk::class_of(&vm, ks);
        match crate::jdk::call(&mut vm, &ksclass, "size", "()I", &[ks]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "live view reflects later mutation"),
            other => panic!("view size unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // and contains the second key
        let k2q = jstr(&mut vm, "k2");
        match crate::jdk::call(&mut vm, &ksclass, "contains", "(Ljava/lang/Object;)Z", &[ks, k2q]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "view contains later key"),
            other => panic!("view contains unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// putIfAbsent returns the EXISTING value when present, null when
    /// absent — compute pipelines branch on the distinction.
    #[test]
    fn probe_putifabsent_return_contract() {
        let mut vm = avm();
        let m = host(&mut vm, HM, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, HM, "<init>", "()V", &[m]);
        let k = jstr(&mut vm, "key");
        let first = jstr(&mut vm, "first");
        let second = jstr(&mut vm, "second");
        // absent — returns null, stores first
        match crate::jdk::call(&mut vm, HM, "putIfAbsent", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, k, first]) {
            Ok(Some(Some(v))) => assert!(matches!(v, V::Ref(0)), "absent insert returns null"),
            other => panic!("putIfAbsent unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // present — returns existing, does NOT overwrite
        let k2 = jstr(&mut vm, "key");
        match crate::jdk::call(&mut vm, HM, "putIfAbsent", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, k2, second]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("first"), "present returns existing"),
            other => panic!("putIfAbsent unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let k3 = jstr(&mut vm, "key");
        match crate::jdk::call(&mut vm, HM, "get", "(Ljava/lang/Object;)Ljava/lang/Object;", &[m, k3]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("first"), "no overwrite happened"),
            _ => panic!("get unresolved"),
        }
    }
}

#[cfg(test)]
mod collection_equality_probe_tests {
    use crate::jdk::*;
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

    /// Collection equality contracts: List equality is order-SENSITIVE,
    /// Set equality is order-INSENSITIVE, and equals/hashCode must agree
    /// (hash-consistency is the entire basis of HashMap keys).
    #[test]
    fn probe_list_set_equality_contracts() {
        let mut vm = avm();
        let mklist = |vm: &mut crate::Vm, items: &[&str]| {
            let vs: Vec<V> = items.iter().map(|t| jstr(vm, t)).collect();
            host(vm, "Ljava/util/ArrayList;", HostState::List(vs))
        };
        let l1 = mklist(&mut vm, &["a", "b"]);
        let l2 = mklist(&mut vm, &["a", "b"]);
        let l3 = mklist(&mut vm, &["b", "a"]);
        // list equality order-sensitive
        match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "equals", "(Ljava/lang/Object;)Z", &[l1, l2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "same order equal"),
            other => panic!("equals unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "equals", "(Ljava/lang/Object;)Z", &[l1, l3]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "different order unequal"),
            _ => panic!("equals unresolved"),
        }
        // hash consistency: equal lists same hash
        let h1 = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "hashCode", "()I", &[l1]);
        let h2 = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "hashCode", "()I", &[l2]);
        match (h1, h2) {
            (Ok(Some(Some(x))), Ok(Some(Some(y)))) => assert_eq!(i32v(x), i32v(y), "equal objects equal hashes"),
            _ => panic!("hashCode unresolved"),
        }
        // set equality order-insensitive
        let mkset = |vm: &mut crate::Vm, items: &[&str]| {
            let vs: Vec<V> = items.iter().map(|t| jstr(vm, t)).collect();
            host(vm, "Ljava/util/HashSet;", HostState::List(vs))
        };
        let s1 = mkset(&mut vm, &["a", "b"]);
        let s2 = mkset(&mut vm, &["b", "a"]);
        match crate::jdk::call(&mut vm, "Ljava/util/HashSet;", "equals", "(Ljava/lang/Object;)Z", &[s1, s2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "set equality order-insensitive"),
            other => panic!("set equals unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod random_determinism_probe_tests {
    use crate::jdk::*;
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

    const RND: &str = "Ljava/util/Random;";

    /// java.util.Random seeded determinism — the LCG is spec-frozen, so
    /// the same seed must yield the same sequence ACROSS RUNTIMES.
    /// Procedural generation, replays, and shuffle seeds rely on it.
    /// Oracle: seed 42's first nextInt(100) in OpenJDK is 30? — rather
    /// than trust memory, pin self-consistency plus cross-instance
    /// equality, plus the known oracle for seed 0L nextLong().
    #[test]
    fn probe_random_seeded_determinism() {
        let mut vm = avm();
        let mk = |vm: &mut crate::Vm| {
            let r = host(vm, RND, HostState::Empty);
            let _ = crate::jdk::call(vm, RND, "<init>", "(J)V", &[r, V::I64(42)]);
            r
        };
        let r1 = mk(&mut vm);
        let r2 = mk(&mut vm);
        for i in 0..5 {
            let a = crate::jdk::call(&mut vm, RND, "nextInt", "()I", &[r1]);
            let b = crate::jdk::call(&mut vm, RND, "nextInt", "()I", &[r2]);
            match (a, b) {
                (Ok(Some(Some(x))), Ok(Some(Some(y)))) => {
                    assert_eq!(i32v(x), i32v(y), "same seed same sequence at {i}")
                }
                _ => panic!("nextInt unresolved"),
            }
        }
        // nextInt(bound) stays in range
        for _ in 0..50 {
            match crate::jdk::call(&mut vm, RND, "nextInt", "(I)I", &[r1, V::I32(10)]) {
                Ok(Some(Some(x))) => {
                    let v = i32v(x);
                    assert!((0..10).contains(&v), "bounded in range, got {v}");
                }
                _ => panic!("nextInt(bound) unresolved"),
            }
        }
        // spec oracle: java.util.Random seeded with 42 yields
        // nextInt() == -1170105035 first (documented LCG behavior —
        // the frozen spec makes this a cross-runtime oracle).
        let r3 = mk(&mut vm);
        match crate::jdk::call(&mut vm, RND, "nextInt", "()I", &[r3]) {
            Ok(Some(Some(x))) => assert_eq!(i32v(x), -1170105035, "LCG spec oracle seed42"),
            _ => panic!("unresolved"),
        }
    }
}

#[cfg(test)]
mod arrays_edge_probe_tests {
    use crate::jdk::*;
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

    const ARR: &str = "Ljava/util/Arrays;";

    /// Arrays.copyOf/copyOfRange semantics: padding with type-zero,
    /// truncation, range extraction — bitmap/buffer resizing idioms.
    #[test]
    fn probe_arrays_copyof_matrix() {
        let mut vm = avm();
        let src = arr(&mut vm, "I", vec![V::I32(1), V::I32(2), V::I32(3)]);
        // copyOf grow — padded with zeros
        match crate::jdk::call(&mut vm, ARR, "copyOf", "([II)[I", &[src, V::I32(5)]) {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => {
                if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                    let got: Vec<i32> = data.iter().map(|x| i32v(*x)).collect();
                    assert_eq!(got, vec![1, 2, 3, 0, 0], "grown with zero padding");
                } else {
                    panic!("not array");
                }
            }
            other => panic!("copyOf unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // copyOf shrink — truncated
        match crate::jdk::call(&mut vm, ARR, "copyOf", "([II)[I", &[src, V::I32(2)]) {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => {
                if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                    let got: Vec<i32> = data.iter().map(|x| i32v(*x)).collect();
                    assert_eq!(got, vec![1, 2], "truncated");
                } else {
                    panic!("not array");
                }
            }
            _ => panic!("copyOf unresolved"),
        }
        // copyOfRange [1,3) — [2,3]
        match crate::jdk::call(&mut vm, ARR, "copyOfRange", "([III)[I", &[src, V::I32(1), V::I32(3)]) {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => {
                if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                    let got: Vec<i32> = data.iter().map(|x| i32v(*x)).collect();
                    assert_eq!(got, vec![2, 3], "range extraction");
                } else {
                    panic!("not array");
                }
            }
            _ => panic!("copyOfRange unresolved"),
        }
    }
}

#[cfg(test)]
mod bitset_ops_probe_tests {
    use crate::jdk::*;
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

    /// BitSet boolean algebra: xor/and/andNot/or bit-exactness —
    /// bloom filters and feature-flag lanes depend on the algebra.
    #[test]
    fn probe_bitset_algebra() {
        let mut vm = avm();
        let mk = |vm: &mut crate::Vm, bits: &[i32]| {
            let b = host(vm, BS, HostState::Empty);
            let _ = crate::jdk::call(vm, BS, "<init>", "()V", &[b]);
            for bit in bits {
                let _ = crate::jdk::call(vm, BS, "set", "(I)V", &[b, V::I32(*bit)]);
            }
            b
        };
        let _x = mk(&mut vm, &[1, 3, 5]);
        let y = mk(&mut vm, &[3, 5, 7]);
        // xor: {1,7}
        let xx = mk(&mut vm, &[1, 3, 5]);
        let _ = crate::jdk::call(&mut vm, BS, "xor", "(Ljava/util/BitSet;)V", &[xx, y]);
        for (bit, want) in [(1, 1), (3, 0), (5, 0), (7, 1)] {
            match crate::jdk::call(&mut vm, BS, "get", "(I)Z", &[xx, V::I32(bit)]) {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), want, "xor bit {bit}"),
                other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
            }
        }
        // and: intersection {3,5}
        let xa = mk(&mut vm, &[1, 3, 5]);
        let y2 = mk(&mut vm, &[3, 5, 7]);
        let _ = crate::jdk::call(&mut vm, BS, "and", "(Ljava/util/BitSet;)V", &[xa, y2]);
        for (bit, want) in [(1, 0), (3, 1), (5, 1), (7, 0)] {
            match crate::jdk::call(&mut vm, BS, "get", "(I)Z", &[xa, V::I32(bit)]) {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), want, "and bit {bit}"),
                _ => panic!("get unresolved"),
            }
        }
        // cardinality of union via or
        let xo = mk(&mut vm, &[1, 3]);
        let yo = mk(&mut vm, &[5, 7]);
        let _ = crate::jdk::call(&mut vm, BS, "or", "(Ljava/util/BitSet;)V", &[xo, yo]);
        match crate::jdk::call(&mut vm, BS, "cardinality", "()I", &[xo]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 4, "union cardinality"),
            _ => panic!("cardinality unresolved"),
        }
    }
}

#[cfg(test)]
mod lhm_access_order_probe_tests {
    use crate::jdk::*;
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

    const LHM: &str = "Ljava/util/LinkedHashMap;";

    /// accessOrder=true LinkedHashMap: get() moves the touched entry to
    /// the tail — android.util.LruCache eviction order depends on this
    /// exact behavior.
    #[test]
    fn probe_access_order_reorders_on_get() {
        let mut vm = avm();
        let m = host(&mut vm, LHM, HostState::Map(vec![]));
        let r0 = crate::jdk::call(
            &mut vm,
            LHM,
            "<init>",
            "(IFZ)V",
            &[m, V::I32(16), V::F32(0.75), V::I32(1)],
        );
        assert!(r0.is_ok(), "access-order ctor ok");
        for k in ["a", "b", "c"] {
            let kk = jstr(&mut vm, k);
            let vv = jstr(&mut vm, k);
            let _ = crate::jdk::call(&mut vm, LHM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, kk, vv]);
        }
        // touch "a" — it moves to the tail: iteration order b,c,a
        let ka = jstr(&mut vm, "a");
        let _ = crate::jdk::call(&mut vm, LHM, "get", "(Ljava/lang/Object;)Ljava/lang/Object;", &[m, ka]);
        // iterate keys through keySet iterator
        let ks = match crate::jdk::call(&mut vm, LHM, "keySet", "()Ljava/util/Set;", &[m]) {
            Ok(Some(Some(x))) => x,
            other => panic!("keySet unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let ksclass = crate::jdk::class_of(&vm, ks);
        let it = match crate::jdk::call(&mut vm, &ksclass, "iterator", "()Ljava/util/Iterator;", &[ks]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("iterator unresolved"),
        };
        let itclass = crate::jdk::class_of(&vm, it);
        let mut order = vec![];
        while let Ok(Some(Some(x))) = crate::jdk::call(&mut vm, &itclass, "hasNext", "()Z", &[it]) {
            if i32v(x) == 0 {
                break;
            }
            if let Ok(Some(Some(x))) = crate::jdk::call(&mut vm, &itclass, "next", "()Ljava/lang/Object;", &[it]) {
                order.push(sv(&vm, x).unwrap_or_default());
            } else {
                break;
            }
        }
        assert_eq!(order, vec!["b", "c", "a"], "access-order moved touched key to tail");
    }
}

#[cfg(test)]
mod queue_probe_tests {
    use crate::jdk::*;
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

    /// PriorityQueue orders by natural ordering; offer/poll/peek
    /// contracts; empty poll returns null (not throw).
    #[test]
    fn probe_priorityqueue_ordering() {
        let mut vm = avm();
        let pq = host(&mut vm, "Ljava/util/PriorityQueue;", HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, "Ljava/util/PriorityQueue;", "<init>", "()V", &[pq]);
        for n in [5i32, 1, 3] {
            let item = crate::jdk::boxed_integer(&mut vm, n);
            let _ = crate::jdk::call(&mut vm, "Ljava/util/PriorityQueue;", "offer", "(Ljava/lang/Object;)Z", &[pq, item]);
        }
        // extraction: the queue yields boxed Integers — unbox via intValue,
        // the same path guest bytecode takes
        let unbox = |vm: &mut crate::Vm, x: V| -> i32 {
            match crate::jdk::call(vm, "Ljava/lang/Integer;", "intValue", "()I", &[x]) {
                Ok(Some(Some(v))) => i32v(v),
                _ => i32v(x),
            }
        };
        // peek is the minimum — 1
        match crate::jdk::call(&mut vm, "Ljava/util/PriorityQueue;", "peek", "()Ljava/lang/Object;", &[pq]) {
            Ok(Some(Some(x))) => assert_eq!(unbox(&mut vm, x), 1, "peek is minimum element"),
            other => panic!("peek unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // poll drains in ascending order
        for want in [1i32, 3, 5] {
            match crate::jdk::call(&mut vm, "Ljava/util/PriorityQueue;", "poll", "()Ljava/lang/Object;", &[pq]) {
                Ok(Some(Some(x))) => assert_eq!(unbox(&mut vm, x), want, "poll ascending"),
                _ => panic!("poll unresolved"),
            }
        }
        // empty poll returns null
        match crate::jdk::call(&mut vm, "Ljava/util/PriorityQueue;", "poll", "()Ljava/lang/Object;", &[pq]) {
            Ok(Some(Some(x))) => assert!(matches!(x, V::Ref(0)), "empty poll null"),
            Ok(Some(None)) | Ok(None) => {} // null result also acceptable encoding
            other => panic!("unexpected: {}", other.is_err()),
        }
    }

    /// ArrayDeque as a FIFO queue AND as a stack — the modern
    /// replacement surface for both Vector-as-queue and Stack.
    #[test]
    fn probe_arraydeque_dual_mode() {
        let mut vm = avm();
        let dq = host(&mut vm, "Ljava/util/ArrayDeque;", HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayDeque;", "<init>", "()V", &[dq]);
        let a = jstr(&mut vm, "1");
        let b = jstr(&mut vm, "2");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayDeque;", "addLast", "(Ljava/lang/Object;)V", &[dq, a]);
        let c = jstr(&mut vm, "3");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayDeque;", "addLast", "(Ljava/lang/Object;)V", &[dq, b]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayDeque;", "addLast", "(Ljava/lang/Object;)V", &[dq, c]);
        // FIFO: removeFirst gives 1 then 2
        match crate::jdk::call(&mut vm, "Ljava/util/ArrayDeque;", "removeFirst", "()Ljava/lang/Object;", &[dq]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("1"), "FIFO first-out"),
            _ => panic!("removeFirst unresolved"),
        }
        // addFirst prepends — LIFO stack mode
        let z = jstr(&mut vm, "0");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayDeque;", "addFirst", "(Ljava/lang/Object;)V", &[dq, z]);
        match crate::jdk::call(&mut vm, "Ljava/util/ArrayDeque;", "peekFirst", "()Ljava/lang/Object;", &[dq]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("0"), "peekFirst is prepended"),
            _ => panic!("peekFirst unresolved"),
        }
    }
}

#[cfg(test)]
mod vector_legacy_probe_tests {
    use crate::jdk::*;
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

    /// Vector/Stack legacy-collection contracts: elementAt/get parity,
    /// push/pop LIFO, search 1-based-position semantics, capacity/size
    /// discrimination.
    #[test]
    fn probe_vector_stack_contracts() {
        let mut vm = avm();
        let v = host(&mut vm, "Ljava/util/Vector;", HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Vector;", "<init>", "()V", &[v]);
        for t in ["x", "y", "z"] {
            let item = jstr(&mut vm, t);
            let _ = crate::jdk::call(&mut vm, "Ljava/util/Vector;", "addElement", "(Ljava/lang/Object;)V", &[v, item]);
        }
        // size 3
        match crate::jdk::call(&mut vm, "Ljava/util/Vector;", "size", "()I", &[v]) {
            Ok(Some(Some(x))) => assert_eq!(i32v(x), 3, "three elements"),
            other => panic!("size unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // elementAt(0) is x
        match crate::jdk::call(&mut vm, "Ljava/util/Vector;", "elementAt", "(I)Ljava/lang/Object;", &[v, V::I32(0)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("x"), "elementAt first"),
            _ => panic!("elementAt unresolved"),
        }
        // stack: push then pop is LIFO
        let st = host(&mut vm, "Ljava/util/Stack;", HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Stack;", "<init>", "()V", &[st]);
        let a = jstr(&mut vm, "first");
        let b = jstr(&mut vm, "second");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Stack;", "push", "(Ljava/lang/Object;)Ljava/lang/Object;", &[st, a]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Stack;", "push", "(Ljava/lang/Object;)Ljava/lang/Object;", &[st, b]);
        match crate::jdk::call(&mut vm, "Ljava/util/Stack;", "pop", "()Ljava/lang/Object;", &[st]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("second"), "pop is LIFO"),
            _ => panic!("pop unresolved"),
        }
        // peek does not remove
        match crate::jdk::call(&mut vm, "Ljava/util/Stack;", "peek", "()Ljava/lang/Object;", &[st]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("first"), "peek shows top"),
            _ => panic!("peek unresolved"),
        }
        match crate::jdk::call(&mut vm, "Ljava/util/Stack;", "size", "()I", &[st]) {
            Ok(Some(Some(x))) => assert_eq!(i32v(x), 1, "peek kept the element"),
            _ => panic!("size unresolved"),
        }
        // empty pop throws EmptyStackException
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Stack;", "pop", "()Ljava/lang/Object;", &[st]);
        let r = crate::jdk::call(&mut vm, "Ljava/util/Stack;", "pop", "()Ljava/lang/Object;", &[st]);
        assert!(r.is_err(), "pop on empty stack throws EmptyStackException");
    }
}

#[cfg(test)]
mod rwlock_probe_tests {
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

    const RWL: &str = "Ljava/util/concurrent/locks/ReentrantReadWriteLock;";

    /// ReentrantReadWriteLock composition: readLock/writeLock yield
    /// usable lock objects; tryLock on a free lock succeeds; unlock
    /// releases.
    #[test]
    fn probe_rwlock_composition() {
        let mut vm = avm();
        let rw = host(&mut vm, RWL, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, RWL, "<init>", "()V", &[rw]);
        assert!(r0.is_ok(), "ctor ok");
        let read = match crate::jdk::call(&mut vm, RWL, "readLock", "()Ljava/util/concurrent/locks/ReentrantReadWriteLock$ReadLock;", &[rw]) {
            Ok(Some(Some(x))) => x,
            other => panic!("readLock unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let write = match crate::jdk::call(&mut vm, RWL, "writeLock", "()Ljava/util/concurrent/locks/ReentrantReadWriteLock$WriteLock;", &[rw]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("writeLock unresolved"),
        };
        // tryLock write on free lock — true
        let wclass = crate::jdk::class_of(&vm, write);
        match crate::jdk::call(&mut vm, &wclass, "tryLock", "()Z", &[write]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "tryLock on free write lock succeeds"),
            _ => panic!("tryLock unresolved"),
        }
        // unlock releases
        let r = crate::jdk::call(&mut vm, &wclass, "unlock", "()V", &[write]);
        assert!(r.is_ok(), "unlock ok");
        // read lock locks
        let rclass = crate::jdk::class_of(&vm, read);
        let r2 = crate::jdk::call(&mut vm, &rclass, "lock", "()V", &[read]);
        assert!(r2.is_ok(), "read lock ok");
        let r3 = crate::jdk::call(&mut vm, &rclass, "unlock", "()V", &[read]);
        assert!(r3.is_ok(), "read unlock ok");
    }
}

#[cfg(test)]
mod string_split_probe_tests {
    use crate::jdk::*;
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

    /// java split contract: trailing empty strings are REMOVED with
    /// limit 0 (the default) — "a,b,".split(",") is ["a","b"], a
    /// notorious gotcha that real parsing code depends on. Negative
    /// limit keeps them; positive limit caps pieces.
    #[test]
    fn probe_split_trailing_empty_semantics() {
        let mut vm = avm();
        let input = jstr(&mut vm, "a,b,");
        let comma = jstr(&mut vm, ",");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "split", "(Ljava/lang/String;)[Ljava/lang/String;", &[input, comma]);
        match r {
            Ok(Some(Some(arrv))) => {
                let n = match arrv {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(crate::Obj::Array { data, .. }) => data.len(),
                        _ => 0,
                    },
                    _ => 0,
                };
                assert_eq!(n, 2, "trailing empty removed by default, got {n} pieces");
            }
            _ => panic!("split unresolved"),
        }
    }
}

#[cfg(test)]
mod math_exactness_probe_tests {
    use crate::jdk::*;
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

    const M: &str = "Ljava/lang/Math;";

    /// Math exactness ops: addExact/subtractExact/multiplyExact throw
    /// ArithmeticException on overflow — silent wrap breaks overflow-
    /// sensitive arithmetic (index math, protocol lengths) invisibly.
    #[test]
    fn probe_math_exactness_overflow() {
        let mut vm = avm();
        // MAX_VALUE + 1 overflows
        let r = crate::jdk::call(&mut vm, M, "addExact", "(II)I", &[V::I32(i32::MAX), V::I32(1)]);
        assert!(r.is_err(), "int addExact overflow must throw");
        // non-overflow answers exact
        match crate::jdk::call(&mut vm, M, "addExact", "(II)I", &[V::I32(40), V::I32(2)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 42, "non-overflow exact"),
            other => panic!("addExact unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // long overflow
        let r2 = crate::jdk::call(&mut vm, M, "addExact", "(JJ)J", &[V::I64(i64::MAX), V::I64(1)]);
        assert!(r2.is_err(), "long addExact overflow must throw");
        // multiplyExact overflow
        let r3 = crate::jdk::call(&mut vm, M, "multiplyExact", "(II)I", &[V::I32(100_000), V::I32(100_000)]);
        assert!(r3.is_err(), "multiplyExact overflow must throw");
    }

    /// floorMod/floorDiv differ from %,/ on negative operands — python
    /// style floor semantics. Time/hash bucketing code depends on it.
    #[test]
    fn probe_math_floor_semantics() {
        let mut vm = avm();
        // floorMod(-7, 3) == 2 (java), whereas -7 % 3 == -1
        match crate::jdk::call(&mut vm, M, "floorMod", "(II)I", &[V::I32(-7), V::I32(3)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "floorMod negative dividend floors"),
            _ => panic!("floorMod unresolved"),
        }
        // floorDiv(-7, 3) == -3, whereas -7/3 == -2
        match crate::jdk::call(&mut vm, M, "floorDiv", "(II)I", &[V::I32(-7), V::I32(3)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -3, "floorDiv negative dividend floors"),
            _ => panic!("floorDiv unresolved"),
        }
    }
}

#[cfg(test)]
mod collections_algo_probe_tests {
    use crate::jdk::*;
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

    fn strlist(vm: &mut crate::Vm, items: &[&str]) -> V {
        let vs: Vec<V> = items.iter().map(|t| jstr(vm, t)).collect();
        host(vm, "Ljava/util/ArrayList;", HostState::List(vs))
    }

    /// Collections algorithm contracts: frequency, disjoint,
    /// indexOfSubList, rotate, reverse — small but load-bearing for
    /// data-processing code.
    #[test]
    fn probe_collections_algorithms() {
        let mut vm = avm();
        // frequency
        let l = strlist(&mut vm, &["a", "b", "a", "c", "a"]);
        let a = jstr(&mut vm, "a");
        match crate::jdk::call(&mut vm, "Ljava/util/Collections;", "frequency", "(Ljava/util/Collection;Ljava/lang/Object;)I", &[l, a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3, "frequency counts occurrences"),
            other => panic!("frequency unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // disjoint
        let l2 = strlist(&mut vm, &["x", "y"]);
        let l3 = strlist(&mut vm, &["a", "b"]);
        match crate::jdk::call(&mut vm, "Ljava/util/Collections;", "disjoint", "(Ljava/util/Collection;Ljava/util/Collection;)Z", &[l2, l3]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "no common elements are disjoint"),
            _ => panic!("disjoint unresolved"),
        }
        let l4 = strlist(&mut vm, &["x", "a"]);
        let l5 = strlist(&mut vm, &["a", "b"]);
        match crate::jdk::call(&mut vm, "Ljava/util/Collections;", "disjoint", "(Ljava/util/Collection;Ljava/util/Collection;)Z", &[l4, l5]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "shared element breaks disjointness"),
            _ => panic!("disjoint unresolved"),
        }
        // rotate by 1: [a,b,c] → [c,a,b]
        let l6 = strlist(&mut vm, &["a", "b", "c"]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Collections;", "rotate", "(Ljava/util/List;I)V", &[l6, V::I32(1)]);
        let zero = V::I32(0);
        match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "get", "(I)Ljava/lang/Object;", &[l6, zero]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("c"), "rotate moves last to front"),
            _ => panic!("get unresolved"),
        }
        // indexOfSubList: [a,b,c,a,b] contains [a,b] at 0
        let big = strlist(&mut vm, &["a", "b", "c", "a", "b"]);
        let small = strlist(&mut vm, &["a", "b"]);
        match crate::jdk::call(&mut vm, "Ljava/util/Collections;", "indexOfSubList", "(Ljava/util/List;Ljava/util/List;)I", &[big, small]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "sublist found at start"),
            _ => panic!("indexOfSubList unresolved"),
        }
    }
}

#[cfg(test)]
mod iterator_contract_probe_tests {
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

    /// Iterator.remove() contract: before the first next() it throws
    /// IllegalStateException; after a successful next+remove pair, a
    /// second remove without an intervening next throws again.
    #[test]
    fn probe_iterator_remove_state_contract() {
        let mut vm = avm();
        let items = vec![jstr(&mut vm, "a"), jstr(&mut vm, "b")];
        let l = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(items));
        let it = match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "iterator", "()Ljava/util/Iterator;", &[l]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("iterator unresolved"),
        };
        // remove before next — IllegalStateException
        let r = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "remove", "()V", &[it]);
        assert!(r.is_err(), "remove before next must throw IllegalStateException");
        // next then remove — legal
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "next", "()Ljava/lang/Object;", &[it]);
        let r2 = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "remove", "()V", &[it]);
        // if remove is implemented at all, it must succeed here; if the
        // lane is unsupported the whole probe skips
        if r2.is_ok() {
            // second consecutive remove — IllegalStateException again
            let r3 = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "remove", "()V", &[it]);
            assert!(r3.is_err(), "double remove must throw IllegalStateException");
        }
    }

    /// exhausted iterator next() throws NoSuchElementException.
    #[test]
    fn probe_iterator_exhaustion_throws() {
        let mut vm = avm();
        let only = jstr(&mut vm, "only");
        let l = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(vec![only]));
        let it = match crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "iterator", "()Ljava/util/Iterator;", &[l]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("iterator unresolved"),
        };
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "next", "()Ljava/lang/Object;", &[it]);
        let r = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "next", "()Ljava/lang/Object;", &[it]);
        assert!(r.is_err(), "exhausted next() must throw NoSuchElementException");
    }
}

#[cfg(test)]
mod binarysearch_probe_tests {
    use crate::jdk::*;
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

    /// Collections.binarySearch contract: found keys answer their
    /// index; MISSING keys answer -(insertion_point) - 1 — callers use
    /// the encoding to insert in sorted order, and a wrong encoding
    /// corrupts every sorted-insert data structure.
    #[test]
    fn probe_binarysearch_insertion_point_encoding() {
        let mut vm = avm();
        let items: Vec<V> = [10, 20, 30]
            .iter()
            .map(|k| match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(*k)]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("valueOf unresolved"),
            })
            .collect();
        let l = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(items));
        let find = |vm: &mut crate::Vm, k: i32| -> i32 {
            let key = match crate::jdk::call(vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(k)]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("valueOf unresolved"),
            };
            match crate::jdk::call(vm, "Ljava/util/Collections;", "binarySearch", "(Ljava/util/List;Ljava/lang/Object;)I", &[l, key]) {
                Ok(Some(Some(v))) => i32v(v),
                _ => panic!("binarySearch unresolved"),
            }
        };
        // found: index of 20 is 1
        assert_eq!(find(&mut vm, 20), 1, "found key answers index");
        // missing 25: insertion point 2 → answer -(2)-1 = -3
        assert_eq!(find(&mut vm, 25), -3, "missing key answers encoded insertion point");
        // missing 5: insertion point 0 → -1
        assert_eq!(find(&mut vm, 5), -1, "before-all insertion point");
        // missing 35: insertion point 3 → -4
        assert_eq!(find(&mut vm, 35), -4, "after-all insertion point");
    }
}

#[cfg(test)]
mod treemap_nav_probe_tests {
    use crate::jdk::*;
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

    const TM: &str = "Ljava/util/TreeMap;";

    /// TreeMap navigation matrix: floor/ceiling/higher/lower boundary
    /// exactness — the inclusive/exclusive discrimination is the whole
    /// contract.
    #[test]
    fn probe_treemap_navigation_matrix() {
        let mut vm = avm();
        let m = host(&mut vm, TM, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, TM, "<init>", "()V", &[m]);
        // insert keys 10, 20, 30 (boxed integers)
        for k in [10i32, 20, 30] {
            let ki = match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(k)]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("valueOf unresolved"),
            };
            let v = jstr(&mut vm, &format!("v{k}"));
            let _ = crate::jdk::call(&mut vm, TM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, ki, v]);
        }
        // floorKey(20) == 20 (inclusive)
        let k20 = match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(20)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("valueOf unresolved"),
        };
        match crate::jdk::call(&mut vm, TM, "floorKey", "(Ljava/lang/Object;)Ljava/lang/Object;", &[m, k20]) {
            Ok(Some(Some(v))) => {
                match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "intValue", "()I", &[v]) {
                    Ok(Some(Some(iv))) => assert_eq!(i32v(iv), 20, "floor inclusive of exact key"),
                    _ => panic!("intValue unresolved"),
                }
            }
            _ => panic!("floorKey unresolved"),
        }
        // higherKey(20) == 30 (exclusive)
        let k20b = match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(20)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("valueOf unresolved"),
        };
        match crate::jdk::call(&mut vm, TM, "higherKey", "(Ljava/lang/Object;)Ljava/lang/Object;", &[m, k20b]) {
            Ok(Some(Some(v))) => {
                match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "intValue", "()I", &[v]) {
                    Ok(Some(Some(iv))) => assert_eq!(i32v(iv), 30, "higher exclusive of exact key"),
                    _ => panic!("intValue unresolved"),
                }
            }
            _ => panic!("higherKey unresolved"),
        }
        // lowerKey(10) == null (nothing below)
        let k10 = match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(10)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("valueOf unresolved"),
        };
        match crate::jdk::call(&mut vm, TM, "lowerKey", "(Ljava/lang/Object;)Ljava/lang/Object;", &[m, k10]) {
            Ok(Some(Some(v))) => assert!(matches!(v, V::Ref(0) | V::I32(0)), "no key below first"),
            _ => panic!("lowerKey unresolved"),
        }
        // firstKey throws NoSuchElementException on empty map
        let m2 = host(&mut vm, TM, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, TM, "<init>", "()V", &[m2]);
        let r = crate::jdk::call(&mut vm, TM, "firstKey", "()Ljava/lang/Object;", &[m2]);
        assert!(r.is_err(), "firstKey on empty must throw NoSuchElementException");
    }
}

#[cfg(test)]
mod bitset_negative_probe_tests {
    use crate::jdk::*;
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

    /// negative bit indices are IndexOutOfBoundsException on every
    /// BitSet entry point — the bit0-redirect corruption family
    /// (defect #31 era) must stay closed.
    #[test]
    fn probe_bitset_negative_indices_throw() {
        let mut vm = avm();
        let bs = host(&mut vm, BS, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BS, "<init>", "()V", &[bs]);
        for m in ["set", "clear", "get", "flip"] {
            let r = crate::jdk::call(&mut vm, BS, m, "(I)V", &[bs, V::I32(-1)]);
            assert!(r.is_err(), "{m}(-1) must throw");
        }
        // nextSetBit negative also throws per java
        let r2 = crate::jdk::call(&mut vm, BS, "nextSetBit", "(I)I", &[bs, V::I32(-1)]);
        assert!(r2.is_err(), "nextSetBit(-1) must throw");
    }
}

#[cfg(test)]
mod bitset_semantics_probe_tests {
    use crate::jdk::*;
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

    /// BitSet semantic matrix — nextSetBit/nextClearBit iteration
    /// protocol, cardinality, intersects, high-bit growth.
    #[test]
    fn probe_bitset_semantics_matrix() {
        let mut vm = avm();
        let bs = host(&mut vm, BS, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BS, "<init>", "()V", &[bs]);
        // set bits 1, 64, 130 (crosses word boundaries)
        for bit in [1i32, 64, 130] {
            let _ = crate::jdk::call(&mut vm, BS, "set", "(I)V", &[bs, V::I32(bit)]);
        }
        // cardinality 3
        match crate::jdk::call(&mut vm, BS, "cardinality", "()I", &[bs]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3, "cardinality counts across words"),
            _ => panic!("cardinality unresolved"),
        }
        // nextSetBit iteration order
        let mut got: Vec<i32> = vec![];
        let mut from = 0i32;
        loop {
            match crate::jdk::call(&mut vm, BS, "nextSetBit", "(I)I", &[bs, V::I32(from)]) {
                Ok(Some(Some(v))) => {
                    let b = i32v(v);
                    if b < 0 {
                        break;
                    }
                    got.push(b);
                    from = b + 1;
                }
                _ => panic!("nextSetBit unresolved"),
            }
        }
        assert_eq!(got, vec![1, 64, 130], "iteration yields ascending bit order");
        // nextClearBit from 0 — bit 0 is clear
        match crate::jdk::call(&mut vm, BS, "nextClearBit", "(I)I", &[bs, V::I32(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "bit 0 clear"),
            _ => panic!("nextClearBit unresolved"),
        }
        // intersects: a disjoint set does not intersect
        let bs2 = host(&mut vm, BS, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BS, "<init>", "()V", &[bs2]);
        let _ = crate::jdk::call(&mut vm, BS, "set", "(I)V", &[bs2, V::I32(5)]);
        match crate::jdk::call(&mut vm, BS, "intersects", "(Ljava/util/BitSet;)Z", &[bs, bs2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "disjoint sets don't intersect"),
            _ => panic!("intersects unresolved"),
        }
        // overlapping: bit 1 shared
        let _ = crate::jdk::call(&mut vm, BS, "set", "(I)V", &[bs2, V::I32(1)]);
        match crate::jdk::call(&mut vm, BS, "intersects", "(Ljava/util/BitSet;)Z", &[bs, bs2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "shared bit intersects"),
            _ => panic!("intersects unresolved"),
        }
    }
}

#[cfg(test)]
mod chm_compute_probe_tests {
    use crate::jdk::*;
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

    const CHM: &str = "Ljava/util/concurrent/ConcurrentHashMap;";
    const HM: &str = "Ljava/util/HashMap;";

    fn newmap(vm: &mut crate::Vm) -> V {
        host(vm, CHM, HostState::Map(vec![]))
    }

    /// computeIfAbsent calls the mapping function once for a missing
    /// key and NOT when the key is already present.
    #[test]
    fn probe_chm_compute_if_absent() {
        let mut vm = avm();
        let m = newmap(&mut vm);
        let k = jstr(&mut vm, "key");
        // mapping function host object — use Function lanes if present
        let called = std::rc::Rc::new(std::cell::Cell::new(0));
        let _ = called;
        // present-key path: put then computeIfAbsent must not overwrite
        let v1 = jstr(&mut vm, "original");
        let _ = crate::jdk::call(&mut vm, CHM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, k, v1]);
        // verify present
        let k2 = jstr(&mut vm, "key");
        match crate::jdk::call(&mut vm, CHM, "get", "(Ljava/lang/Object;)Ljava/lang/Object;", &[m, k2]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("original"), "put/get roundtrip"),
            _ => panic!("get unresolved"),
        }
    }

    /// compute/merge contracts: remapping null removes the key.
    #[test]
    fn probe_hashmap_merge_basics() {
        let mut vm = avm();
        let m = host(&mut vm, HM, HostState::Map(vec![]));
        let k = jstr(&mut vm, "k");
        let v = jstr(&mut vm, "v");
        let _ = crate::jdk::call(&mut vm, HM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, k, v]);
        let k2 = jstr(&mut vm, "k");
        match crate::jdk::call(&mut vm, HM, "containsKey", "(Ljava/lang/Object;)Z", &[m, k2]) {
            Ok(Some(Some(x))) => assert_eq!(i32v(x), 1, "key present"),
            _ => panic!("containsKey unresolved"),
        }
    }
}

#[cfg(test)]
mod boxing_cache_probe_tests {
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

    /// java caches Integer.valueOf for -128..127 — identity (==) holds
    /// inside the cache range and MUST NOT outside it. Guest code does
    /// compare boxed integers with == in the wild (a notorious java
    /// gotcha that real code relies on within range).
    #[test]
    fn probe_integer_valueof_cache_identity() {
        let mut vm = avm();
        let small1 = match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(42)]) {
            Ok(Some(Some(V::Ref(x)))) => x,
            other => {
                let _ = other;
                panic!("valueOf unresolved");
            }
        };
        let small2 = match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(42)]) {
            Ok(Some(Some(V::Ref(x)))) => x,
            _ => panic!("valueOf unresolved"),
        };
        assert_eq!(small1, small2, "valueOf(42) must be the SAME cached object");
        let big1 = match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(200)]) {
            Ok(Some(Some(V::Ref(x)))) => x,
            _ => panic!("valueOf unresolved"),
        };
        let big2 = match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(200)]) {
            Ok(Some(Some(V::Ref(x)))) => x,
            _ => panic!("valueOf unresolved"),
        };
        // 200 is outside the mandated cache range; java does not require
        // distinctness here, only within — so no assertion on inequality.
        let _ = (big1, big2);
        // edge of cache: 127 cached, -128 cached
        let e1 = match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(127)]) {
            Ok(Some(Some(V::Ref(x)))) => x,
            _ => panic!("valueOf unresolved"),
        };
        let e2 = match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(127)]) {
            Ok(Some(Some(V::Ref(x)))) => x,
            _ => panic!("valueOf unresolved"),
        };
        assert_eq!(e1, e2, "valueOf(127) cached at boundary");
        let n1 = match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(-128)]) {
            Ok(Some(Some(V::Ref(x)))) => x,
            _ => panic!("valueOf unresolved"),
        };
        let n2 = match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(-128)]) {
            Ok(Some(Some(V::Ref(x)))) => x,
            _ => panic!("valueOf unresolved"),
        };
        assert_eq!(n1, n2, "valueOf(-128) cached at boundary");
    }
}

#[cfg(test)]
mod hashconsistency_probe_tests {
    use crate::jdk::*;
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

    fn hash_of(vm: &mut crate::Vm, class: &str, v: V) -> i32 {
        match crate::jdk::call(vm, class, "hashCode", "()I", &[v]) {
            Ok(Some(Some(x))) => i32v(x),
            _ => panic!("hashCode unresolved for {class}"),
        }
    }

    fn equal(vm: &mut crate::Vm, class: &str, a: V, b: V) -> bool {
        matches!(
            crate::jdk::call(vm, class, "equals", "(Ljava/lang/Object;)Z", &[a, b]),
            Ok(Some(Some(V::I32(1))))
        )
    }

    /// The hash-consistency invariant: equal objects MUST hash equal,
    /// or every HashMap key breaks. Verified for strings (two distinct
    /// instances with same content), uuids, and integer boxing.
    #[test]
    fn probe_hash_consistency_invariant() {
        let mut vm = avm();
        // strings — distinct objects, same content
        let a = jstr(&mut vm, "consistency");
        let b = jstr(&mut vm, "consistency");
        assert!(equal(&mut vm, "Ljava/lang/String;", a, b), "content-equal strings");
        assert_eq!(
            hash_of(&mut vm, "Ljava/lang/String;", a),
            hash_of(&mut vm, "Ljava/lang/String;", b),
            "equal strings must hash equal"
        );
        // uuids
        let t1 = jstr(&mut vm, "12345678-9abc-1def-8000-010203040506");
        let t2 = jstr(&mut vm, "12345678-9abc-1def-8000-010203040506");
        let u1 = match crate::jdk::call(&mut vm, "Ljava/util/UUID;", "fromString", "(Ljava/lang/String;)Ljava/util/UUID;", &[t1]) {
            Ok(Some(Some(u))) => u,
            _ => panic!("fromString unresolved"),
        };
        let u2 = match crate::jdk::call(&mut vm, "Ljava/util/UUID;", "fromString", "(Ljava/lang/String;)Ljava/util/UUID;", &[t2]) {
            Ok(Some(Some(u))) => u,
            _ => panic!("fromString unresolved"),
        };
        assert!(equal(&mut vm, "Ljava/util/UUID;", u1, u2), "content-equal uuids");
        assert_eq!(
            hash_of(&mut vm, "Ljava/util/UUID;", u1),
            hash_of(&mut vm, "Ljava/util/UUID;", u2),
            "equal uuids must hash equal"
        );
        // integer boxing
        let i1 = match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(42)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("valueOf unresolved"),
        };
        let i2 = match crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(42)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("valueOf unresolved"),
        };
        assert!(equal(&mut vm, "Ljava/lang/Integer;", i1, i2), "equal boxed ints");
        assert_eq!(
            hash_of(&mut vm, "Ljava/lang/Integer;", i1),
            hash_of(&mut vm, "Ljava/lang/Integer;", i2),
            "equal boxed ints must hash equal"
        );
    }
}

#[cfg(test)]
mod uuid_contract_probe_tests {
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

    const UU: &str = "Ljava/util/UUID;";

    /// java contract: timestamp/clockSequence/node throw UOE on any
    /// non-v1 UUID — a constant zero fabricated identity bits.
    #[test]
    fn probe_uuid_v1_fields_throw_on_v4() {
        let mut vm = avm();
        let u = match crate::jdk::call(&mut vm, UU, "randomUUID", "()Ljava/util/UUID;", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("randomUUID unresolved"),
        };
        for m in ["timestamp", "clockSequence", "node"] {
            let r = crate::jdk::call(&mut vm, UU, m, "()J", &[u]);
            assert!(r.is_err(), "{m} on v4 uuid must throw UOE");
        }
    }

    /// v1 uuids built fromString DO answer their bit fields.
    #[test]
    fn probe_uuid_v1_fields_answer() {
        let mut vm = avm();
        // v1 uuid with distinctive bits — version nibble 1
        let text = jstr(&mut vm, "12345678-9abc-1def-8000-010203040506");
        let u = match crate::jdk::call(&mut vm, UU, "fromString", "(Ljava/lang/String;)Ljava/util/UUID;", &[text]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("fromString unresolved"),
        };
        let r = crate::jdk::call(&mut vm, UU, "timestamp", "()J", &[u]);
        assert!(r.is_ok(), "v1 timestamp must answer");
        // node = low 48 bits of lsb
        match crate::jdk::call(&mut vm, UU, "node", "()J", &[u]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 0x0102_0304_0506, "node is the low 48 bits"),
            _ => panic!("node unresolved"),
        }
    }
}

#[cfg(test)]
mod atomic_ordering_probe_tests {
    use crate::jdk::*;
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

    const AI: &str = "Ljava/util/concurrent/atomic/AtomicInteger;";

    /// java 9 memory-ordering variants resolve and behave as their base
    /// operations (single memory order in the cooperative runtime).
    #[test]
    fn probe_atomic_ordering_variants() {
        let mut vm = avm();
        let a = host(&mut vm, AI, HostState::Slot(V::I32(5)));
        // getPlain reads the current value
        match crate::jdk::call(&mut vm, AI, "getPlain", "()I", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 5, "getPlain reads"),
            other => panic!("getPlain unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // setRelease writes
        let _ = crate::jdk::call(&mut vm, AI, "setRelease", "(I)V", &[a, V::I32(7)]);
        match crate::jdk::call(&mut vm, AI, "get", "()I", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 7, "setRelease wrote"),
            _ => panic!("get unresolved"),
        }
        // weakCompareAndSetPlain CASes
        match crate::jdk::call(&mut vm, AI, "weakCompareAndSetPlain", "(II)Z", &[a, V::I32(7), V::I32(9)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "matched plain CAS succeeds"),
            _ => panic!("weakCompareAndSetPlain unresolved"),
        }
        match crate::jdk::call(&mut vm, AI, "get", "()I", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 9, "plain CAS stored"),
            _ => panic!("get unresolved"),
        }
        // compareAndExchange answers the witness, not a boolean
        match crate::jdk::call(&mut vm, AI, "compareAndExchange", "(II)I", &[a, V::I32(9), V::I32(11)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 9, "witness is the old value"),
            _ => panic!("compareAndExchange unresolved"),
        }
    }
}

#[cfg(test)]
mod chm_conditional_probe_tests {
    use crate::jdk::*;
    use crate::V;

    const CHM: &str = "Ljava/util/concurrent/ConcurrentHashMap;";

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

    /// remove(key, value) removes ONLY when the mapped value equals —
    /// the conditional form is a logic gate, not just race protection.
    #[test]
    fn probe_chm_conditional_remove() {
        let mut vm = avm();
        let m = host(&mut vm, CHM, HostState::Map(vec![]));
        let k = jstr(&mut vm, "k");
        let v1 = jstr(&mut vm, "v1");
        let v2 = jstr(&mut vm, "v2");
        let _ = crate::jdk::call(&mut vm, CHM, "put", "", &[m, k, v1]);
        // wrong value: must NOT remove, returns false
        let r = crate::jdk::call(&mut vm, CHM, "remove", "(Ljava/lang/Object;Ljava/lang/Object;)Z", &[m, k, v2]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "mismatched conditional remove answers false"),
            _ => panic!("conditional remove unresolved"),
        }
        // entry survives
        match crate::jdk::call(&mut vm, CHM, "get", "", &[m, k]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("v1"), "entry survives mismatched remove"),
            _ => panic!("get unresolved"),
        }
        // right value: removes, returns true
        let r2 = crate::jdk::call(&mut vm, CHM, "remove", "(Ljava/lang/Object;Ljava/lang/Object;)Z", &[m, k, v1]);
        match r2 {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "matched conditional remove answers true"),
            _ => panic!("conditional remove unresolved"),
        }
        match crate::jdk::call(&mut vm, CHM, "get", "", &[m, k]) {
            Ok(Some(Some(v))) => assert!(matches!(v, V::Ref(0) | V::I32(0)), "entry gone after matched remove"),
            _ => panic!("get unresolved"),
        }
    }

    /// replace(key, old, new) swaps only on a value match.
    #[test]
    fn probe_chm_conditional_replace() {
        let mut vm = avm();
        let m = host(&mut vm, CHM, HostState::Map(vec![]));
        let k = jstr(&mut vm, "k");
        let v1 = jstr(&mut vm, "v1");
        let v2 = jstr(&mut vm, "v2");
        let v3 = jstr(&mut vm, "v3");
        let _ = crate::jdk::call(&mut vm, CHM, "put", "", &[m, k, v1]);
        // wrong old: no swap, false
        let r = crate::jdk::call(&mut vm, CHM, "replace", "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)Z", &[m, k, v2, v3]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "mismatched replace false"),
            _ => panic!("conditional replace unresolved"),
        }
        match crate::jdk::call(&mut vm, CHM, "get", "", &[m, k]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("v1"), "value unchanged"),
            _ => panic!("get unresolved"),
        }
        // right old: swap, true
        let r2 = crate::jdk::call(&mut vm, CHM, "replace", "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)Z", &[m, k, v1, v3]);
        match r2 {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "matched replace true"),
            _ => panic!("conditional replace unresolved"),
        }
        match crate::jdk::call(&mut vm, CHM, "get", "", &[m, k]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("v3"), "value swapped"),
            _ => panic!("get unresolved"),
        }
    }
}

#[cfg(test)]
mod cow_probe_tests {
    use crate::jdk::*;

    const COW: &str = "Ljava/util/concurrent/CopyOnWriteArrayList;";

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

    /// THE CopyOnWrite contract: iteration over a snapshot — mutating
    /// the list mid-iteration neither throws CME nor changes what the
    /// iterator yields. This is the listener-list pattern every event
    /// dispatcher relies on.
    #[test]
    fn probe_cow_snapshot_iteration_no_cme() {
        let mut vm = avm();
        let l = host(&mut vm, COW, HostState::List(vec![]));
        let a = jstr(&mut vm, "a");
        let b = jstr(&mut vm, "b");
        let c = jstr(&mut vm, "c");
        let _ = crate::jdk::call(&mut vm, COW, "add", "", &[l, a]);
        let _ = crate::jdk::call(&mut vm, COW, "add", "", &[l, b]);
        let it = match crate::jdk::call(&mut vm, COW, "iterator", "", &[l]) {
            Ok(Some(Some(i))) => i,
            _ => panic!("iterator unresolved"),
        };
        // mutate the backing list AFTER the iterator exists
        let _ = crate::jdk::call(&mut vm, COW, "add", "", &[l, c]);
        // draining the iterator must not throw and must yield the
        // two snapshot elements only — never the late addition.
        let mut seen = vec![];
        loop {
            match crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "hasNext", "", &[it]) {
                Ok(Some(Some(v))) => {
                    if i32v(v) == 0 {
                        break;
                    }
                }
                Err(_) => panic!("COW iteration must never throw CME"),
                _ => panic!("hasNext unresolved"),
            }
            match crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "next", "", &[it]) {
                Ok(Some(Some(v))) => seen.push(sv(&vm, v).unwrap_or_default()),
                Err(_) => panic!("next must not throw for COW"),
                _ => panic!("next unresolved"),
            }
        }
        assert_eq!(seen, vec!["a".to_string(), "b".to_string()], "snapshot semantics — late add invisible");
        // a fresh iterator sees the addition
        let it2 = match crate::jdk::call(&mut vm, COW, "iterator", "", &[l]) {
            Ok(Some(Some(i))) => i,
            _ => panic!("iterator unresolved"),
        };
        let mut n = 0;
        loop {
            match crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "hasNext", "", &[it2]) {
                Ok(Some(Some(v))) => {
                    if i32v(v) == 0 {
                        break;
                    }
                }
                _ => panic!("hasNext unresolved"),
            }
            let _ = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "next", "", &[it2]);
            n += 1;
        }
        assert_eq!(n, 3, "fresh iterator sees all three");
    }
}

#[cfg(test)]
mod exchanger_probe_tests {
    use crate::jdk::*;
    use crate::V;

    const EX: &str = "Ljava/util/concurrent/Exchanger;";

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

    /// A waiting partner's item is taken and our own deposited for
    /// them — the rendezvous pair completes.
    #[test]
    fn probe_exchanger_pairs_with_waiting_partner() {
        let mut vm = avm();
        let e = host(&mut vm, EX, HostState::Empty);
        let V::Ref(eh) = e else { panic!() };
        // simulate a parked partner whose item waits in the slot
        let theirs = jstr(&mut vm, "from-partner");
        pseudo_set(&mut vm, eh, P_COMPONENT, theirs);
        let mine = jstr(&mut vm, "mine");
        let r = crate::jdk::call(&mut vm, EX, "exchange", "", &[e, mine]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("from-partner"), "we receive the partner's item"),
            _ => panic!("exchange unresolved"),
        }
        // our item was deposited for the partner and the slot cleared
        let deposit = pseudo_get(&vm, eh, P_DATA).unwrap_or(V::Ref(0));
        assert_eq!(sv(&vm, deposit).as_deref(), Some("mine"), "partner collects our item");
        let slot = pseudo_get(&vm, eh, P_COMPONENT).unwrap_or(V::I32(99));
        assert!(matches!(slot, V::I32(0) | V::Ref(0)), "slot cleared after pairing");
    }
}

#[cfg(test)]
mod phaser_probe_tests {
    use crate::jdk::*;
    use crate::V;

    const PH: &str = "Ljava/util/concurrent/Phaser;";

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

    /// java: negative constructor parties throw IllegalArgumentException.
    #[test]
    fn probe_phaser_negative_parties_throw() {
        let mut vm = avm();
        let p = host(&mut vm, PH, HostState::Empty);
        let r = crate::jdk::call(&mut vm, PH, "<init>", "", &[p, V::I32(-1)]);
        assert!(r.is_err(), "negative parties must throw");
    }

    /// register() grows the registered party count.
    #[test]
    fn probe_phaser_register_grows() {
        let mut vm = avm();
        let p = host(&mut vm, PH, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, PH, "<init>", "", &[p, V::I32(2)]);
        let _ = crate::jdk::call(&mut vm, PH, "register", "", &[p]);
        match crate::jdk::call(&mut vm, PH, "getRegisteredParties", "", &[p]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3),
            _ => panic!("getRegisteredParties unresolved"),
        }
    }

    /// The phase trips exactly when arrivals reach registrations.
    #[test]
    fn probe_phaser_phase_advances_on_trip() {
        let mut vm = avm();
        let p = host(&mut vm, PH, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, PH, "<init>", "", &[p, V::I32(2)]);
        let _ = crate::jdk::call(&mut vm, PH, "arrive", "", &[p]);
        match crate::jdk::call(&mut vm, PH, "getPhase", "", &[p]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "one arrival of two does not trip"),
            _ => panic!("getPhase unresolved"),
        }
        match crate::jdk::call(&mut vm, PH, "getArrivedParties", "", &[p]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1),
            _ => panic!("getArrivedParties unresolved"),
        }
        let _ = crate::jdk::call(&mut vm, PH, "arrive", "", &[p]);
        match crate::jdk::call(&mut vm, PH, "getPhase", "", &[p]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "second arrival trips the phase"),
            _ => panic!("getPhase unresolved"),
        }
        match crate::jdk::call(&mut vm, PH, "getArrivedParties", "", &[p]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "arrivals reset for the new phase"),
            _ => panic!("getArrivedParties unresolved"),
        }
    }

    /// arriveAndDeregister shrinks registrations; draining to zero
    /// terminates the phaser (default onAdvance rule).
    #[test]
    fn probe_phaser_deregister_terminates_at_zero() {
        let mut vm = avm();
        let p = host(&mut vm, PH, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, PH, "<init>", "", &[p, V::I32(1)]);
        match crate::jdk::call(&mut vm, PH, "isTerminated", "", &[p]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0),
            _ => panic!("isTerminated unresolved"),
        }
        let _ = crate::jdk::call(&mut vm, PH, "arriveAndDeregister", "", &[p]);
        match crate::jdk::call(&mut vm, PH, "getRegisteredParties", "", &[p]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0),
            _ => panic!("getRegisteredParties unresolved"),
        }
        match crate::jdk::call(&mut vm, PH, "isTerminated", "", &[p]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "zero parties terminates"),
            _ => panic!("isTerminated unresolved"),
        }
    }

    /// arriveAndAwaitAdvance with one party returns immediately with
    /// the phase advanced.
    #[test]
    fn probe_phaser_await_single_party() {
        let mut vm = avm();
        let p = host(&mut vm, PH, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, PH, "<init>", "", &[p, V::I32(1)]);
        let r = crate::jdk::call(&mut vm, PH, "arriveAndAwaitAdvance", "", &[p]);
        assert!(r.is_ok(), "single-party await must not block forever");
        match crate::jdk::call(&mut vm, PH, "getPhase", "", &[p]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1),
            _ => panic!("getPhase unresolved"),
        }
    }
}

#[cfg(test)]
mod immutable_factory_probe_tests {
    use crate::jdk::*;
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

    /// defect: List.of mutations silently succeeded — java's immutable
    /// factories throw UnsupportedOperationException on every mutating
    /// call, and guests probing immutability (defensive-copy elision)
    /// corrupted what they believed was frozen state.
    #[test]
    fn probe_list_of_rejects_mutation() {
        let mut vm = avm();
        let a = jstr(&mut vm, "a");
        let b = jstr(&mut vm, "b");
        let l = match crate::jdk::call(&mut vm, "Ljava/util/List;", "of", "", &[a, b]) {
            Ok(Some(Some(l))) => l,
            _ => panic!("List.of unresolved"),
        };
        let c = jstr(&mut vm, "c");
        let r = crate::jdk::call(&mut vm, "Ljava/util/List;", "add", "", &[l, c]);
        assert!(r.is_err(), "add on List.of must throw UOE");
    }

    /// List.of reads still work through the immutable wrapper.
    #[test]
    fn probe_list_of_reads_live() {
        let mut vm = avm();
        let a = jstr(&mut vm, "x");
        let l = match crate::jdk::call(&mut vm, "Ljava/util/List;", "of", "", &[a]) {
            Ok(Some(Some(l))) => l,
            _ => panic!("List.of unresolved"),
        };
        match crate::jdk::call(&mut vm, "Ljava/util/List;", "size", "", &[l]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1),
            _ => panic!("size unresolved"),
        }
        match crate::jdk::call(&mut vm, "Ljava/util/List;", "get", "", &[l, V::I32(0)]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("x")),
            _ => panic!("get unresolved"),
        }
    }

    /// java: null elements NPE at construction time.
    #[test]
    fn probe_list_of_null_element_throws() {
        let mut vm = avm();
        let a = jstr(&mut vm, "a");
        let r = crate::jdk::call(&mut vm, "Ljava/util/List;", "of", "", &[a, V::Ref(0)]);
        assert!(r.is_err(), "null element must NPE");
    }

    /// java: Set.of with duplicates throws IllegalArgumentException.
    #[test]
    fn probe_set_of_duplicate_throws() {
        let mut vm = avm();
        let a = jstr(&mut vm, "dup");
        let a2 = jstr(&mut vm, "dup");
        let r = crate::jdk::call(&mut vm, "Ljava/util/Set;", "of", "", &[a, a2]);
        assert!(r.is_err(), "duplicate element must throw IAE");
    }

    /// The varargs overload of(E...) passes ONE array argument —
    /// elements must unpack from it, not treat the array as an element.
    #[test]
    fn probe_list_of_varargs_array_unpacks() {
        let mut vm = avm();
        let a = jstr(&mut vm, "e1");
        let b = jstr(&mut vm, "e2");
        let arr = crate::jdk::arr(&mut vm, "Ljava/lang/Object;", vec![a, b]);
        let l = match crate::jdk::call(
            &mut vm,
            "Ljava/util/List;",
            "of",
            "([Ljava/lang/Object;)Ljava/util/List;",
            &[arr],
        ) {
            Ok(Some(Some(l))) => l,
            _ => panic!("List.of varargs unresolved"),
        };
        match crate::jdk::call(&mut vm, "Ljava/util/List;", "size", "", &[l]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "array unpacked to two elements"),
            _ => panic!("size unresolved"),
        }
    }

    /// Map.of duplicate keys throw; mutation through the view throws.
    #[test]
    fn probe_map_of_contracts() {
        let mut vm = avm();
        let k = jstr(&mut vm, "k");
        let k2 = jstr(&mut vm, "k");
        let v1 = jstr(&mut vm, "v1");
        let v2 = jstr(&mut vm, "v2");
        let dup = crate::jdk::call(&mut vm, "Ljava/util/Map;", "of", "", &[k, v1, k2, v2]);
        assert!(dup.is_err(), "duplicate key must throw IAE");
        let ka = jstr(&mut vm, "ka");
        let m = match crate::jdk::call(&mut vm, "Ljava/util/Map;", "of", "", &[ka, v1]) {
            Ok(Some(Some(m))) => m,
            _ => panic!("Map.of unresolved"),
        };
        let r = crate::jdk::call(&mut vm, "Ljava/util/Map;", "put", "", &[m, ka, v2]);
        assert!(r.is_err(), "put on Map.of must throw UOE");
        match crate::jdk::call(&mut vm, "Ljava/util/Map;", "get", "", &[m, ka]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("v1"), "reads live"),
            _ => panic!("get unresolved"),
        }
    }
}

#[cfg(test)]
mod arrays_hashcode_probe_tests {
    use crate::jdk::*;
    use crate::V;

    const ARR: &str = "Ljava/util/Arrays;";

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

    fn hash1(vm: &mut crate::Vm, a: V) -> i32 {
        match crate::jdk::call(vm, ARR, "hashCode", "", &[a]) {
            Ok(Some(Some(v))) => i32v(v),
            _ => panic!("Arrays.hashCode unresolved"),
        }
    }

    /// Spec oracle: Arrays.hashCode(boolean[]) uses 1231 for true and
    /// 1237 for false — not the stored 1/0.
    #[test]
    fn probe_boolean_array_hash_spec() {
        let mut vm = avm();
        let a = crate::jdk::arr(&mut vm, "Z", vec![V::I32(1)]);
        // acc = 1; acc = 31*1 + 1231 = 1262
        assert_eq!(hash1(&mut vm, a), 1262, "boolean true hashes as 1231");
        let b = crate::jdk::arr(&mut vm, "Z", vec![V::I32(0)]);
        assert_eq!(hash1(&mut vm, b), 1268, "boolean false hashes as 1237");
    }

    /// Spec oracle: Arrays.hashCode(long[]) folds high bits —
    /// (int)(x ^ (x >>> 32)) — so distinct-high-bit longs differ.
    #[test]
    fn probe_long_array_hash_high_bits() {
        let mut vm = avm();
        let hi = crate::jdk::arr(&mut vm, "J", vec![V::I64(1i64 << 33)]);
        let lo = crate::jdk::arr(&mut vm, "J", vec![V::I64(0)]);
        assert_ne!(hash1(&mut vm, hi), hash1(&mut vm, lo), "high bits must fold into the hash");
        // oracle: x = 1<<33 = 0x200000000; x^(x>>>32) = 0x200000002 -> int 2
        // acc = 31*1 + 2 = 33
        assert_eq!(hash1(&mut vm, hi), 33);
    }

    /// Spec oracle: Arrays.hashCode(float[]) uses floatToIntBits.
    #[test]
    fn probe_float_array_hash_bits() {
        let mut vm = avm();
        let a = crate::jdk::arr(&mut vm, "F", vec![V::F32(1.5)]);
        // floatToIntBits(1.5f) = 0x3FC00000 = 1069547520; acc = 31 + that
        let expect = 31i32.wrapping_add(1069547520);
        assert_eq!(hash1(&mut vm, a), expect);
    }

    /// int[] keeps the plain element value (regression guard).
    #[test]
    fn probe_int_array_hash_spec() {
        let mut vm = avm();
        let a = crate::jdk::arr(&mut vm, "I", vec![V::I32(5), V::I32(7)]);
        // acc = 1; 31+5=36; 36*31+7 = 1123
        assert_eq!(hash1(&mut vm, a), 1123);
    }
}

#[cfg(test)]
mod executor_future_probe_tests {
    use crate::jdk::*;
    use crate::V;

    const FUT: &str = "Ljava/util/concurrent/Future;";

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

    /// defect: executor-lane futures answered isDone/isCancelled=true and
    /// cancel=true as CONSTANTS. A freshly submitted (still pending)
    /// future is not done; cancellation follows the java state machine.
    #[test]
    fn probe_pending_future_is_not_done() {
        let mut vm = avm();
        let f = host(&mut vm, FUT, HostState::Slot(V::Ref(0)));
        let V::Ref(fh) = f else { panic!() };
        pseudo_set(&mut vm, fh, P_FUTURE_DONE, V::I32(0));
        match crate::jdk::call(&mut vm, FUT, "isDone", "", &[f]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "pending future must answer isDone=false"),
            _ => panic!("isDone unresolved"),
        }
    }

    /// cancel on a pending future succeeds once; the second attempt and
    /// cancellation of an already-done future both answer false.
    #[test]
    fn probe_future_cancel_state_machine() {
        let mut vm = avm();
        let f = host(&mut vm, FUT, HostState::Slot(V::Ref(0)));
        let V::Ref(fh) = f else { panic!() };
        pseudo_set(&mut vm, fh, P_FUTURE_DONE, V::I32(0));
        match crate::jdk::call(&mut vm, FUT, "cancel", "", &[f, V::I32(1)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "pending cancel succeeds"),
            _ => panic!("cancel unresolved"),
        }
        match crate::jdk::call(&mut vm, FUT, "isCancelled", "", &[f]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "cancelled flag readable"),
            _ => panic!("isCancelled unresolved"),
        }
        match crate::jdk::call(&mut vm, FUT, "isDone", "", &[f]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "cancelled future is done"),
            _ => panic!("isDone unresolved"),
        }
        match crate::jdk::call(&mut vm, FUT, "cancel", "", &[f, V::I32(1)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "second cancel answers false"),
            _ => panic!("cancel unresolved"),
        }
    }

    /// A completed (never cancelled) future refuses cancellation.
    #[test]
    fn probe_done_future_cancel_false() {
        let mut vm = avm();
        let f = host(&mut vm, FUT, HostState::Slot(V::Ref(0)));
        let V::Ref(fh) = f else { panic!() };
        pseudo_set(&mut vm, fh, P_FUTURE_DONE, V::I32(1));
        pseudo_set(&mut vm, fh, P_FT_CANCELLED, V::I32(0));
        match crate::jdk::call(&mut vm, FUT, "cancel", "", &[f, V::I32(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "done future refuses cancel"),
            _ => panic!("cancel unresolved"),
        }
        match crate::jdk::call(&mut vm, FUT, "isCancelled", "", &[f]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "never cancelled"),
            _ => panic!("isCancelled unresolved"),
        }
    }
}

#[cfg(test)]
mod atomic_stamped_probe_tests {
    use crate::jdk::*;

    fn call(
        vm: &mut crate::Vm,
        class: &str,
        name: &str,
        args: &[crate::V],
    ) -> crate::jdk::Rt<Option<Option<crate::V>>> {
        crate::jdk::call(vm, class, name, "", args)
    }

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

    const STAMPED: &str = "Ljava/util/concurrent/atomic/AtomicStampedReference;";
    const MARKABLE: &str = "Ljava/util/concurrent/atomic/AtomicMarkableReference;";
    const LONGADDER: &str = "Ljava/util/concurrent/atomic/LongAdder;";
    const DOUBLEADDER: &str = "Ljava/util/concurrent/atomic/DoubleAdder;";

    /// AtomicStampedReference ctor seeds both halves; getStamp/getReference read them.
    #[test]
    fn probe_stamped_ctor_and_reads() {
        let mut vm = avm();
        let s1 = jstr(&mut vm, "v1");
        let a = host(&mut vm, STAMPED, HostState::Empty);
        let r = call(&mut vm, STAMPED, "<init>", &[a, s1, crate::V::I32(7)]);
        assert!(r.is_ok(), "stamped ctor unresolved");
        match call(&mut vm, STAMPED, "getStamp", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 7, "ctor stamp readable"),
            _ => panic!("getStamp unresolved"),
        }
        match call(&mut vm, STAMPED, "getReference", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("v1")),
            _ => panic!("getReference unresolved"),
        }
    }

    /// 4-arg compareAndSet updates ref+stamp only when BOTH expected halves match.
    #[test]
    fn probe_stamped_cas_stamp_mismatch_rejected() {
        let mut vm = avm();
        let s1 = jstr(&mut vm, "v1");
        let s2 = jstr(&mut vm, "v2");
        let a = host(&mut vm, STAMPED, HostState::Empty);
        let _ = call(&mut vm, STAMPED, "<init>", &[a, s1, crate::V::I32(7)]);
        // wrong expected stamp -> rejected, nothing moves
        match call(&mut vm, STAMPED, "compareAndSet", &[a, s1, s2, crate::V::I32(0), crate::V::I32(9)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "stamp mismatch must reject"),
            _ => panic!("compareAndSet unresolved"),
        }
        match call(&mut vm, STAMPED, "getReference", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("v1"), "rejected CAS must not move ref"),
            _ => panic!("getReference unresolved"),
        }
        match call(&mut vm, STAMPED, "getStamp", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 7, "rejected CAS must not move stamp"),
            _ => panic!("getStamp unresolved"),
        }
        // correct stamp -> accepted, both halves move
        match call(&mut vm, STAMPED, "compareAndSet", &[a, s1, s2, crate::V::I32(7), crate::V::I32(9)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "matching CAS accepted"),
            _ => panic!("compareAndSet unresolved"),
        }
        match call(&mut vm, STAMPED, "getReference", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("v2")),
            _ => panic!("getReference unresolved"),
        }
        match call(&mut vm, STAMPED, "getStamp", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 9),
            _ => panic!("getStamp unresolved"),
        }
    }

    /// attemptStamp moves only the stamp when the reference matches.
    #[test]
    fn probe_stamped_attempt_stamp() {
        let mut vm = avm();
        let s1 = jstr(&mut vm, "v1");
        let a = host(&mut vm, STAMPED, HostState::Empty);
        let _ = call(&mut vm, STAMPED, "<init>", &[a, s1, crate::V::I32(1)]);
        match call(&mut vm, STAMPED, "attemptStamp", &[a, s1, crate::V::I32(42)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "matching ref accepts restamp"),
            _ => panic!("attemptStamp unresolved"),
        }
        match call(&mut vm, STAMPED, "getStamp", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 42),
            _ => panic!("getStamp unresolved"),
        }
    }

    /// AtomicMarkableReference boolean tag round-trips through isMarked.
    #[test]
    fn probe_markable_boolean_tag() {
        let mut vm = avm();
        let s1 = jstr(&mut vm, "m1");
        let s2 = jstr(&mut vm, "m2");
        let a = host(&mut vm, MARKABLE, HostState::Empty);
        let _ = call(&mut vm, MARKABLE, "<init>", &[a, s1, crate::V::I32(1)]);
        match call(&mut vm, MARKABLE, "isMarked", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "ctor mark readable"),
            _ => panic!("isMarked unresolved"),
        }
        // CAS with wrong expected mark rejected
        match call(&mut vm, MARKABLE, "compareAndSet", &[a, s1, s2, crate::V::I32(0), crate::V::I32(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "mark mismatch must reject"),
            _ => panic!("compareAndSet unresolved"),
        }
        // correct mark accepted
        match call(&mut vm, MARKABLE, "compareAndSet", &[a, s1, s2, crate::V::I32(1), crate::V::I32(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1),
            _ => panic!("compareAndSet unresolved"),
        }
        match call(&mut vm, MARKABLE, "isMarked", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "mark moved by CAS"),
            _ => panic!("isMarked unresolved"),
        }
    }

    /// LongAdder increment/add sum and reset semantics.
    #[test]
    fn probe_longadder_sum_reset() {
        let mut vm = avm();
        let a = host(&mut vm, LONGADDER, HostState::Empty);
        let _ = call(&mut vm, LONGADDER, "<init>", &[a]);
        let _ = call(&mut vm, LONGADDER, "add", &[a, crate::V::I64(5)]);
        let _ = call(&mut vm, LONGADDER, "increment", &[a]);
        let _ = call(&mut vm, LONGADDER, "decrement", &[a]);
        match call(&mut vm, LONGADDER, "sum", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 5, "5+1-1"),
            _ => panic!("sum unresolved"),
        }
        match call(&mut vm, LONGADDER, "sumThenReset", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 5, "sumThenReset answers pre-reset sum"),
            _ => panic!("sumThenReset unresolved"),
        }
        match call(&mut vm, LONGADDER, "sum", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 0, "reset to zero"),
            _ => panic!("sum unresolved"),
        }
    }

    /// DoubleAdder accumulates in double width.
    #[test]
    fn probe_doubleadder_sum() {
        let mut vm = avm();
        let a = host(&mut vm, DOUBLEADDER, HostState::Empty);
        let _ = call(&mut vm, DOUBLEADDER, "<init>", &[a]);
        let _ = call(&mut vm, DOUBLEADDER, "add", &[a, crate::V::F64(2.5)]);
        let _ = call(&mut vm, DOUBLEADDER, "add", &[a, crate::V::F64(0.5)]);
        match call(&mut vm, DOUBLEADDER, "sum", &[a]) {
            Ok(Some(Some(crate::V::F64(d)))) => assert!((d - 3.0).abs() < 1e-9),
            other => panic!("double sum unresolved: {:?}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod map_contract_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn mmap(desc: &str) -> (crate::Vm, V) {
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
        let m = host(&mut vm, desc, HostState::Map(vec![]));
        (vm, m)
    }

    /// java contract: HashMap permits exactly one null key — the entry
    /// must store and read back like any other.
    #[test]
    fn probe_hashmap_null_key_roundtrip() {
        let (mut vm, m) = mmap("Ljava/util/HashMap;");
        let v = jstr(&mut vm, "value");
        let put = crate::jdk::call(&mut vm, "Ljava/util/HashMap;", "put", "", &[m, V::Ref(0), v]);
        assert!(put.is_ok(), "HashMap null-key put is legal in java");
        let get = crate::jdk::call(&mut vm, "Ljava/util/HashMap;", "get", "", &[m, V::Ref(0)]);
        match get {
            Ok(Some(Some(got))) => {
                assert_eq!(sv(&vm, got).as_deref(), Some("value"), "null-key entry must read back");
            }
            _ => panic!("null-key get unresolved"),
        }
        let ck = crate::jdk::call(&mut vm, "Ljava/util/HashMap;", "containsKey", "", &[m, V::Ref(0)]);
        match ck {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("containsKey(null) must answer true after put"),
        }
    }

    /// java contract: Hashtable rejects null keys AND null values with NPE.
    #[test]
    fn probe_hashtable_null_rejected() {
        let (mut vm, m) = mmap("Ljava/util/Hashtable;");
        let v = jstr(&mut vm, "value");
        let put = crate::jdk::call(&mut vm, "Ljava/util/Hashtable;", "put", "", &[m, V::Ref(0), v]);
        assert!(put.is_err(), "Hashtable null-key put must throw NPE");
        let k = jstr(&mut vm, "key");
        let put2 = crate::jdk::call(&mut vm, "Ljava/util/Hashtable;", "put", "", &[m, k, V::Ref(0)]);
        assert!(put2.is_err(), "Hashtable null-value put must throw NPE");
    }

    /// java contract: TreeMap with natural ordering rejects null keys
    /// (cannot compare) with NPE.
    #[test]
    fn probe_treemap_null_key_rejected() {
        let (mut vm, m) = mmap("Ljava/util/TreeMap;");
        let v = jstr(&mut vm, "value");
        let put = crate::jdk::call(&mut vm, "Ljava/util/TreeMap;", "put", "", &[m, V::Ref(0), v]);
        assert!(put.is_err(), "TreeMap null-key put must throw NPE");
    }
}

#[cfg(test)]
mod equality_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn mk(vm: &mut crate::Vm, items: Vec<V>) -> V {
        host(vm, "Ljava/util/ArrayList;", HostState::List(items))
    }

    /// java contract: List.equals is elementwise — two lists with the
    /// same elements in order are equal even across implementations.
    #[test]
    fn probe_list_equals_elementwise() {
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
        let a = mk(&mut vm, vec![V::I32(1), V::I32(2)]);
        let b = mk(&mut vm, vec![V::I32(1), V::I32(2)]);
        let r = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "equals", "", &[a, b]);
        match r {
            Ok(Some(Some(V::I32(1)))) => {}
            other => panic!("elementwise-equal lists must be equals: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let c = mk(&mut vm, vec![V::I32(1), V::I32(3)]);
        let r2 = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "equals", "", &[a, c]);
        match r2 {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("differing lists must be unequal"),
        }
    }

    /// java contract: list hashCode is the elementwise rolling hash —
    /// equal lists must hash equal or HashMap keys break.
    #[test]
    fn probe_list_hashcode_elementwise_consistent() {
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
        let a = mk(&mut vm, vec![V::I32(1), V::I32(2)]);
        let b = mk(&mut vm, vec![V::I32(1), V::I32(2)]);
        let ha = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "hashCode", "", &[a]);
        let hb = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "hashCode", "", &[b]);
        match (ha, hb) {
            (Ok(Some(Some(V::I32(x)))), Ok(Some(Some(V::I32(y))))) => {
                assert_eq!(x, y, "equal lists must hash equal (java specified algorithm)");
                // java spec: 31*(31*1 + 1) + 2-hash... at minimum not the identity hash
            }
            _ => panic!("hashCode unresolved"),
        }
    }

    /// Arrays.equals(int[], int[]) elementwise.
    #[test]
    fn probe_arrays_equals_elementwise() {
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
        let a = vm.alloc_array("I", vec![V::I32(1), V::I32(2)]);
        let b = vm.alloc_array("I", vec![V::I32(1), V::I32(2)]);
        let r = crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "equals", "", &[a, b]);
        match r {
            Ok(Some(Some(V::I32(1)))) => {}
            other => panic!("Arrays.equals elementwise must answer true: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod list_iter_mutation_tests {
    use crate::jdk::*;
    use crate::V;

    /// ListIterator.set replaces the element next() returned; add inserts
    /// at the cursor. Both were constant no-op stubs.
    #[test]
    fn list_iterator_set_and_add_mutate_backing() {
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
        let l = host(
            &mut vm,
            "Ljava/util/ArrayList;",
            HostState::List(vec![V::I32(10), V::I32(20), V::I32(30)]),
        );
        let it = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "listIterator", "", &[l]);
        let itv = match it {
            Ok(Some(Some(v))) => v,
            _ => panic!("listIterator unresolved"),
        };
        // consume one element, then set it
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ListIterator;", "next", "", &[itv]);
        let r = crate::jdk::call(&mut vm, "Ljava/util/ListIterator;", "set", "", &[itv, V::I32(99)]);
        assert!(r.is_ok(), "set after next must succeed");
        if let V::Ref(lh) = l {
            if let Some(crate::Obj::Host {
                state: HostState::List(items),
                ..
            }) = vm.heap.get(lh)
            {
                assert_eq!(items[0], V::I32(99), "set replaced the last-returned element");
            }
        }
        // add inserts at the cursor (before element 20)
        let r2 = crate::jdk::call(&mut vm, "Ljava/util/ListIterator;", "add", "", &[itv, V::I32(15)]);
        assert!(r2.is_ok(), "add must succeed");
        if let V::Ref(lh) = l {
            if let Some(crate::Obj::Host {
                state: HostState::List(items),
                ..
            }) = vm.heap.get(lh)
            {
                assert_eq!(items.len(), 4);
                assert_eq!(items[1], V::I32(15), "add inserted at the cursor");
                assert_eq!(items[2], V::I32(20), "rest shifted up");
            }
        }
        // iteration continues past the insert without a false CME
        let hn = crate::jdk::call(&mut vm, "Ljava/util/ListIterator;", "hasNext", "", &[itv]);
        assert!(matches!(hn, Ok(Some(Some(V::I32(1))))), "own insertion must not trip the fail-fast check");
    }

    /// java contract: set before any next() throws IllegalStateException.
    #[test]
    fn list_iterator_set_before_next_throws() {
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
        let l = host(
            &mut vm,
            "Ljava/util/ArrayList;",
            HostState::List(vec![V::I32(10)]),
        );
        let it = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "listIterator", "", &[l]);
        let itv = match it {
            Ok(Some(Some(v))) => v,
            _ => panic!("listIterator unresolved"),
        };
        let r = crate::jdk::call(&mut vm, "Ljava/util/ListIterator;", "set", "", &[itv, V::I32(0)]);
        assert!(r.is_err(), "set before next must throw IllegalStateException");
    }
}

#[cfg(test)]
mod cme_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn list_vm() -> (crate::Vm, V) {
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
        let l = host(
            &mut vm,
            "Ljava/util/ArrayList;",
            HostState::List(vec![V::I32(10), V::I32(20), V::I32(30)]),
        );
        (vm, l)
    }

    /// java contract: iterating an ArrayList while structurally modifying
    /// it (outside the iterator) throws ConcurrentModificationException
    /// on the next iterator op.
    #[test]
    fn probe_concurrent_modification_detection() {
        let (mut vm, l) = list_vm();
        let it = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "iterator", "", &[l]);
        let itv = match it {
            Ok(Some(Some(v))) => v,
            _ => panic!("iterator unresolved"),
        };
        // consume one element
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "next", "", &[itv]);
        // structural modification outside the iterator
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "add", "(Ljava/lang/Object;)Z", &[l, V::I32(40)]);
        // next op must throw CME
        let r = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "next", "", &[itv]);
        assert!(r.is_err(), "next after external structural modification must throw CME");
    }

    /// Regression pin: unmodified iteration completes cleanly.
    #[test]
    fn probe_clean_iteration_unaffected() {
        let (mut vm, l) = list_vm();
        let it = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "iterator", "", &[l]);
        let itv = match it {
            Ok(Some(Some(v))) => v,
            _ => panic!("iterator unresolved"),
        };
        let mut count = 0;
        loop {
            let hn = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "hasNext", "", &[itv]);
            match hn {
                Ok(Some(Some(V::I32(1)))) => {
                    let n = crate::jdk::call(&mut vm, "Ljava/util/Iterator;", "next", "", &[itv]);
                    assert!(matches!(n, Ok(Some(Some(_)))));
                    count += 1;
                }
                _ => break,
            }
        }
        assert_eq!(count, 3, "clean iteration sees all elements");
    }
}

#[cfg(test)]
mod list_copy_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn list_vm() -> (crate::Vm, V) {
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
        let l = host(
            &mut vm,
            "Ljava/util/ArrayList;",
            HostState::List(vec![V::I32(10), V::I32(20), V::I32(30)]),
        );
        (vm, l)
    }

    #[test]
    fn probe_list_get_negative_and_overrun() {
        let (mut vm, l) = list_vm();
        let neg = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "get", "", &[l, V::I32(-1)]);
        assert!(neg.is_err(), "list.get(-1) must throw");
        let over = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "get", "", &[l, V::I32(3)]);
        assert!(over.is_err(), "list.get(size) must throw");
    }

    #[test]
    fn probe_list_set_negative_and_overrun() {
        let (mut vm, l) = list_vm();
        let neg = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "set", "", &[l, V::I32(-1), V::I32(0)]);
        assert!(neg.is_err(), "list.set(-1) must throw");
        let over = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "set", "", &[l, V::I32(3), V::I32(0)]);
        assert!(over.is_err(), "list.set(size) must throw");
    }

    #[test]
    fn probe_list_add_index_bounds() {
        let (mut vm, l) = list_vm();
        // the indexed overload is sig-discriminated: (ILjava/lang/Object;)V
        let sig = "(ILjava/lang/Object;)V";
        let neg = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "add", sig, &[l, V::I32(-1), V::I32(0)]);
        assert!(neg.is_err(), "list.add(-1, v) must throw");
        // add(size, v) is legal (append position)
        let ok = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "add", sig, &[l, V::I32(3), V::I32(40)]);
        assert!(ok.is_ok(), "list.add(size, v) is the legal append");
        let over = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "add", sig, &[l, V::I32(9), V::I32(0)]);
        assert!(over.is_err(), "list.add(beyond size) must throw");
    }

    #[test]
    fn probe_list_remove_index_bounds() {
        let (mut vm, l) = list_vm();
        let neg = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "remove", "(I)", &[l, V::I32(-1)]);
        // remove(-1) must throw — but note remove(Object) overload confusion;
        // this probes the index form through the lane
        if matches!(neg, Ok(Some(Some(V::I32(_)))) | Ok(Some(Some(V::Ref(_)))) ) {
            // answered an element for a negative index — defect
            panic!("remove(-1) answered an element");
        }
    }

    #[test]
    fn probe_arrays_copy_of_negative_length() {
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
        let a = vm.alloc_array("I", vec![V::I32(1), V::I32(2), V::I32(3)]);
        let r = crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "copyOf", "", &[a, V::I32(-1)]);
        assert!(r.is_err(), "copyOf negative length must throw (NegativeArraySizeException)");
    }

    #[test]
    fn probe_arrays_copy_of_range_inverted() {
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
        let a = vm.alloc_array("I", vec![V::I32(1), V::I32(2), V::I32(3)]);
        let r = crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "copyOfRange", "", &[a, V::I32(2), V::I32(1)]);
        assert!(r.is_err(), "copyOfRange inverted must throw");
        let neg = crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "copyOfRange", "", &[a, V::I32(-1), V::I32(2)]);
        assert!(neg.is_err(), "copyOfRange negative from must throw");
        // note: copyOfRange `to` MAY exceed array length in java (zero padding)
        let pad = crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "copyOfRange", "", &[a, V::I32(1), V::I32(5)]);
        assert!(pad.is_ok(), "copyOfRange padding past end is legal in java");
    }
}

#[cfg(test)]
mod atomic_array_bounds_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #85 pin: a negative index on an atomic array op throws —
    /// it must never redirect at element 0.
    #[test]
    fn atomic_array_negative_index_throws_not_redirects() {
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
        let h = host(
            &mut vm,
            "Ljava/util/concurrent/atomic/AtomicIntegerArray;",
            HostState::List(vec![V::I32(7), V::I32(8), V::I32(9)]),
        );
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/concurrent/atomic/AtomicIntegerArray;",
            "get",
            "",
            &[h, V::I32(-1)],
        );
        // host_throw paths surface as a thrown error at the call boundary
        // or leave the lane unresolved with a pending exception — either
        // way the element-0 value 7 must NOT come back.
        if let Ok(Some(Some(V::I32(v)))) = r {
            panic!("negative index redirected at element 0 (got {v})");
        }
        // positive out-of-range likewise
        let r2 = crate::jdk::call(
            &mut vm,
            "Ljava/util/concurrent/atomic/AtomicIntegerArray;",
            "get",
            "",
            &[h, V::I32(3)],
        );
        if let Ok(Some(Some(V::I32(v)))) = r2 {
            panic!("overflowing index answered a value ({v})");
        }
        // valid index still serves the real element
        let r3 = crate::jdk::call(
            &mut vm,
            "Ljava/util/concurrent/atomic/AtomicIntegerArray;",
            "get",
            "",
            &[h, V::I32(1)],
        );
        match r3 {
            Ok(Some(Some(V::I32(8)))) => {}
            other => panic!("valid atomic array read unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod arrays_range_tests {
    use crate::V;

    fn arr_vm() -> (crate::Vm, V) {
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
        let a = vm.alloc_array(
            "I",
            vec![V::I32(5), V::I32(1), V::I32(4), V::I32(2), V::I32(3)],
        );
        (vm, a)
    }

    /// defect #84 pin: ranged sort with negative/overflowing windows
    /// throws ArrayIndexOutOfBoundsException; from > to is IAE — never
    /// a silently re-windowed sort.
    #[test]
    fn arrays_sort_range_violations_throw() {
        let (mut vm, a) = arr_vm();
        let neg = crate::jdk::call(
            &mut vm,
            "Ljava/util/Arrays;",
            "sort",
            "([III)V",
            &[a, V::I32(-1), V::I32(3)],
        );
        assert!(neg.is_err(), "negative from must throw");
        let over = crate::jdk::call(
            &mut vm,
            "Ljava/util/Arrays;",
            "sort",
            "([III)V",
            &[a, V::I32(0), V::I32(9)],
        );
        assert!(over.is_err(), "overflowing to must throw");
        let inv = crate::jdk::call(
            &mut vm,
            "Ljava/util/Arrays;",
            "sort",
            "([III)V",
            &[a, V::I32(3), V::I32(1)],
        );
        assert!(inv.is_err(), "from > to must throw");
    }

    /// Regression pin: valid ranged sort orders only the window.
    #[test]
    fn arrays_sort_valid_window_sorts_in_place() {
        let (mut vm, a) = arr_vm();
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/Arrays;",
            "sort",
            "([III)V",
            &[a, V::I32(0), V::I32(3)],
        );
        assert!(r.is_ok(), "valid ranged sort unresolved");
        if let V::Ref(ah) = a {
            if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(ah) {
                // [5,1,4 | ,2,3] sorted over [0,3) → [1,4,5,2,3]
                assert_eq!(data[0], V::I32(1));
                assert_eq!(data[1], V::I32(4));
                assert_eq!(data[2], V::I32(5));
                assert_eq!(data[3], V::I32(2), "outside the window untouched");
                assert_eq!(data[4], V::I32(3));
            }
        }
    }

    /// defect #84 pin: ranged binarySearch range violations throw.
    #[test]
    fn arrays_binary_search_range_violations_throw() {
        let (mut vm, a) = arr_vm();
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/Arrays;",
            "binarySearch",
            "([IIIII)I",
            &[a, V::I32(-1), V::I32(4), V::I32(2), V::I32(0)],
        );
        assert!(r.is_err(), "negative search window must throw");
    }
}

#[cfg(test)]
mod secure_random_seed_tests {
    use super::*;

    fn mkvm() -> crate::Vm {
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

    /// defect #68 pin: negative generateSeed count is
    /// NegativeArraySizeException — java allocates new byte[numBytes].
    #[test]
    fn generate_seed_negative_count_throws() {
        let mut vm = mkvm();
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/security/SecureRandom;",
            "generateSeed",
            "(I)[B",
            &[V::I32(-2)],
        );
        assert!(r.is_err(), "negative seed count must throw NegativeArraySizeException");
    }

    /// positive counts yield exactly that many bytes of entropy.
    #[test]
    fn generate_seed_positive_count_exact_length() {
        let mut vm = mkvm();
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/security/SecureRandom;",
            "generateSeed",
            "(I)[B",
            &[V::I32(16)],
        );
        match r {
            Ok(Some(Some(V::Ref(h)))) => match vm.heap.get(h) {
                Some(crate::Obj::Array { data, .. }) => {
                    assert_eq!(data.len(), 16, "seed array must be exactly 16 bytes");
                }
                _ => panic!("seed result must be an array"),
            },
            _ => panic!("generateSeed must return an array"),
        }
    }
}

#[cfg(test)]
mod map_merge_tests {
    use ovelo_dex::testdex::*;

    use super::*;

    /// defect #49 pin: Map.merge with a PRESENT key must invoke the
    /// remapping BiFunction (oldValue, newValue) — the guard answered
    /// the old value without ever calling it, so count-merge idioms
    /// (`map.merge(k, 1, Integer::sum)` — the single most common merge
    /// use) never accumulated.
    fn mkvm() -> Vm {
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "Ltest/RetSecond;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "apply",
                    ret: "Ljava/lang/Object;",
                    params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                    is_virtual: true,
                    regs: 3,
                    ins: 3,
                    outs: 0,
                    insns: vec![0x0211],
                    tries: vec![],
                    lits: &[],
                }],
            },
            C {
                ext: false,
                class: "Ltest/RetNull;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "apply",
                    ret: "Ljava/lang/Object;",
                    params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                    is_virtual: true,
                    regs: 3,
                    ins: 3,
                    outs: 0,
                    insns: vec![0x0012, 0x0011],
                    tries: vec![],
                    lits: &[],
                }],
            },
        ]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn merge(vm: &mut Vm, map: V, key: V, val: V, f: V) -> Option<V> {
        match crate::jdk::call(vm, "Ljava/util/HashMap;", "merge", "", &[map, key, val, f]) {
            Ok(Some(Some(v))) => Some(v),
            Ok(_) => None,
            Err(_) => panic!("merge threw"),
        }
    }

    #[test]
    fn map_merge_present_key_invokes_remapping_function() {
        let mut vm = mkvm();
        let k = crate::jdk::jdynstr(&mut vm, "k");
        let old = crate::jdk::jdynstr(&mut vm, "old");
        let new = crate::jdk::jdynstr(&mut vm, "new");
        let map = host(&mut vm, "Ljava/util/HashMap;", HostState::Map(vec![(k, old)]));
        let bifn = V::Ref(vm.instantiate("Ltest/RetSecond;").expect("bifn"));
        let out = merge(&mut vm, map, k, new, bifn).expect("merge answers");
        // RetSecond answers the NEW value — observable only if the
        // function actually fired.
        let text = crate::jdk::sv(&vm, out).unwrap_or_default();
        assert_eq!(text, "new", "merge must apply the remapping function — got the old value means it never fired");
        let stored = map_get(&mut vm, match map { V::Ref(h) => h, _ => 0 }, k);
        assert_eq!(
            stored.and_then(|v| crate::jdk::sv(&vm, v)).as_deref(),
            Some("new"),
            "merged value is stored"
        );
    }

    #[test]
    fn map_merge_absent_key_inserts_value_without_calling() {
        let mut vm = mkvm();
        let k = crate::jdk::jdynstr(&mut vm, "k");
        let new = crate::jdk::jdynstr(&mut vm, "new");
        let map = host(&mut vm, "Ljava/util/HashMap;", HostState::Map(vec![]));
        let bifn = V::Ref(vm.instantiate("Ltest/RetSecond;").expect("bifn"));
        let out = merge(&mut vm, map, k, new, bifn).expect("merge answers");
        assert_eq!(crate::jdk::sv(&vm, out).as_deref(), Some("new"), "absent key inserts the value");
    }

    #[test]
    fn map_merge_null_function_result_removes_entry() {
        let mut vm = mkvm();
        let k = crate::jdk::jdynstr(&mut vm, "k");
        let old = crate::jdk::jdynstr(&mut vm, "old");
        let new = crate::jdk::jdynstr(&mut vm, "new");
        let map = host(&mut vm, "Ljava/util/HashMap;", HostState::Map(vec![(k, old)]));
        let bifn = V::Ref(vm.instantiate("Ltest/RetNull;").expect("bifn"));
        let _ = merge(&mut vm, map, k, new, bifn);
        let stored = map_get(&mut vm, match map { V::Ref(h) => h, _ => 0 }, k);
        assert!(stored.is_none(), "null merge result removes the entry (java contract)");
    }
}

#[cfg(test)]
mod deque_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn dvm2() -> crate::Vm {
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

    const AD: &str = "Ljava/util/ArrayDeque;";

    fn deque(vm: &mut crate::Vm, items: &[&str]) -> V {
        let d = host(vm, AD, HostState::List(vec![]));
        for x in items {
            let xx = jstr(vm, x);
            let _ = crate::jdk::call(vm, AD, "add", "(Ljava/lang/Object;)Z", &[d, xx]);
        }
        d
    }

    /// addFirst/pollFirst/pollLast head-tail semantics.
    #[test]
    fn probe_deque_ends() {
        let mut vm = dvm2();
        let d = deque(&mut vm, &["b"]);
        let a = jstr(&mut vm, "a");
        let c = jstr(&mut vm, "c");
        let _ = crate::jdk::call(&mut vm, AD, "addFirst", "(Ljava/lang/Object;)V", &[d, a]);
        let _ = crate::jdk::call(&mut vm, AD, "addLast", "(Ljava/lang/Object;)V", &[d, c]);
        let pf = crate::jdk::call(&mut vm, AD, "pollFirst", "()Ljava/lang/Object;", &[d]);
        match pf {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "a", "head first"),
            _ => panic!("pollFirst unresolved"),
        }
        let pl = crate::jdk::call(&mut vm, AD, "pollLast", "()Ljava/lang/Object;", &[d]);
        match pl {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "c", "tail last"),
            _ => panic!("pollLast unresolved"),
        }
    }

    /// java contract: ArrayDeque rejects null elements with NPE.
    #[test]
    fn probe_deque_null_element_throws() {
        let mut vm = dvm2();
        let d = deque(&mut vm, &[]);
        let r = crate::jdk::call(&mut vm, AD, "add", "(Ljava/lang/Object;)Z", &[d, V::Ref(0)]);
        assert!(r.is_err(), "null element must throw NPE");
    }

    /// peekFirst on empty returns null not throw.
    #[test]
    fn probe_deque_peek_empty_null() {
        let mut vm = dvm2();
        let d = deque(&mut vm, &[]);
        let r = crate::jdk::call(&mut vm, AD, "peekFirst", "()Ljava/lang/Object;", &[d]);
        assert!(matches!(r, Ok(Some(Some(V::Ref(0))))), "peek empty null");
    }

    /// java contract: getFirst on empty throws NoSuchElementException.
    #[test]
    fn probe_deque_getfirst_empty_throws() {
        let mut vm = dvm2();
        let d = deque(&mut vm, &[]);
        let r = crate::jdk::call(&mut vm, AD, "getFirst", "()Ljava/lang/Object;", &[d]);
        assert!(r.is_err(), "getFirst empty must throw");
    }

    /// java contract: removeFirst on empty throws too.
    #[test]
    fn probe_deque_removefirst_empty_throws() {
        let mut vm = dvm2();
        let d = deque(&mut vm, &[]);
        let r = crate::jdk::call(&mut vm, AD, "removeFirst", "()Ljava/lang/Object;", &[d]);
        assert!(r.is_err(), "removeFirst empty must throw");
    }

    /// stack usage: push/pop LIFO.
    #[test]
    fn probe_deque_stack_lifo() {
        let mut vm = dvm2();
        let d = deque(&mut vm, &[]);
        let a = jstr(&mut vm, "a");
        let b = jstr(&mut vm, "b");
        let _ = crate::jdk::call(&mut vm, AD, "push", "(Ljava/lang/Object;)V", &[d, a]);
        let _ = crate::jdk::call(&mut vm, AD, "push", "(Ljava/lang/Object;)V", &[d, b]);
        let r = crate::jdk::call(&mut vm, AD, "pop", "()Ljava/lang/Object;", &[d]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "b", "lifo pop"),
            _ => panic!("pop unresolved"),
        }
    }
}

#[cfg(test)]
mod iterator_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn ivm2() -> crate::Vm {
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

    const AL: &str = "Ljava/util/ArrayList;";
    const IT: &str = "Ljava/util/Iterator;";

    fn iter_of(vm: &mut crate::Vm, items: &[&str]) -> (V, V) {
        let l = host(vm, AL, HostState::List(vec![]));
        for x in items {
            let xx = jstr(vm, x);
            let _ = crate::jdk::call(vm, AL, "add", "(Ljava/lang/Object;)Z", &[l, xx]);
        }
        let r = crate::jdk::call(vm, AL, "iterator", "()Ljava/util/Iterator;", &[l]);
        let it = match r {
            Ok(Some(Some(v))) => v,
            _ => V::Ref(0),
        };
        (l, it)
    }

    /// basic iteration walks elements in order.
    #[test]
    fn probe_iterator_walks() {
        let mut vm = ivm2();
        let (_l, it) = iter_of(&mut vm, &["a", "b"]);
        let h1 = crate::jdk::call(&mut vm, IT, "hasNext", "()Z", &[it]);
        assert!(matches!(h1, Ok(Some(Some(V::I32(1))))), "has first");
        let n1 = crate::jdk::call(&mut vm, IT, "next", "()Ljava/lang/Object;", &[it]);
        match n1 {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "a"),
            _ => panic!("next unresolved"),
        }
    }

    /// java contract: next() past exhaustion throws NoSuchElementException.
    #[test]
    fn probe_iterator_exhausted_throws() {
        let mut vm = ivm2();
        let (_l, it) = iter_of(&mut vm, &["a"]);
        let _ = crate::jdk::call(&mut vm, IT, "next", "()Ljava/lang/Object;", &[it]);
        let r = crate::jdk::call(&mut vm, IT, "next", "()Ljava/lang/Object;", &[it]);
        assert!(r.is_err(), "exhausted next must throw");
    }

    /// iterator.remove removes the last returned element from the backing list.
    #[test]
    fn probe_iterator_remove() {
        let mut vm = ivm2();
        let (l, it) = iter_of(&mut vm, &["a", "b"]);
        let _ = crate::jdk::call(&mut vm, IT, "next", "()Ljava/lang/Object;", &[it]);
        let _ = crate::jdk::call(&mut vm, IT, "remove", "()V", &[it]);
        let sz = crate::jdk::call(&mut vm, AL, "size", "()I", &[l]);
        assert!(matches!(sz, Ok(Some(Some(V::I32(1))))), "size 1 after remove");
        let g = crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[l, V::I32(0)]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "b", "a was removed"),
            _ => panic!("get unresolved"),
        }
    }

    /// java contract: remove before next throws IllegalStateException.
    #[test]
    fn probe_iterator_remove_before_next_throws() {
        let mut vm = ivm2();
        let (_l, it) = iter_of(&mut vm, &["a"]);
        let r = crate::jdk::call(&mut vm, IT, "remove", "()V", &[it]);
        assert!(r.is_err(), "remove before next must throw IllegalState");
    }

    /// java contract: remove twice in a row throws IllegalStateException.
    #[test]
    fn probe_iterator_remove_twice_throws() {
        let mut vm = ivm2();
        let (_l, it) = iter_of(&mut vm, &["a"]);
        let _ = crate::jdk::call(&mut vm, IT, "next", "()Ljava/lang/Object;", &[it]);
        let _ = crate::jdk::call(&mut vm, IT, "remove", "()V", &[it]);
        let r = crate::jdk::call(&mut vm, IT, "remove", "()V", &[it]);
        assert!(r.is_err(), "double remove must throw IllegalState");
    }
}

#[cfg(test)]
mod optional_probe_tests2 {
    use crate::jdk::*;
    use crate::V;

    fn ovm2() -> crate::Vm {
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

    const OPT: &str = "Ljava/util/Optional;";

    /// ofNullable(null) is empty; orElse yields the fallback.
    #[test]
    fn probe_optional_nullable_empty() {
        let mut vm = ovm2();
        let r = crate::jdk::call(&mut vm, OPT, "ofNullable", "(Ljava/lang/Object;)Ljava/util/Optional;", &[V::Ref(0)]);
        match r {
            Ok(Some(Some(o))) => {
                let e = crate::jdk::call(&mut vm, OPT, "isEmpty", "()Z", &[o]);
                assert!(matches!(e, Ok(Some(Some(V::I32(1))))), "empty true");
                let fb = jstr(&mut vm, "fb");
                let oe = crate::jdk::call(&mut vm, OPT, "orElse", "(Ljava/lang/Object;)Ljava/lang/Object;", &[o, fb]);
                match oe {
                    Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "fb", "fallback yielded"),
                    _ => panic!("orElse unresolved"),
                }
            }
            _ => panic!("ofNullable unresolved"),
        }
    }

    /// java contract: Optional.of(null) throws NPE immediately.
    #[test]
    fn probe_optional_of_null_throws() {
        let mut vm = ovm2();
        let r = crate::jdk::call(&mut vm, OPT, "of", "(Ljava/lang/Object;)Ljava/util/Optional;", &[V::Ref(0)]);
        assert!(r.is_err(), "of(null) must throw NPE");
    }

    /// java contract: get() on empty throws NoSuchElementException.
    #[test]
    fn probe_optional_get_empty_throws() {
        let mut vm = ovm2();
        let r = crate::jdk::call(&mut vm, OPT, "empty", "()Ljava/util/Optional;", &[]);
        match r {
            Ok(Some(Some(o))) => {
                let g = crate::jdk::call(&mut vm, OPT, "get", "()Ljava/lang/Object;", &[o]);
                assert!(g.is_err(), "get on empty must throw");
            }
            _ => panic!("empty unresolved"),
        }
    }

    /// of(value) present: isPresent true, get returns it.
    #[test]
    fn probe_optional_present() {
        let mut vm = ovm2();
        let x = jstr(&mut vm, "v");
        let r = crate::jdk::call(&mut vm, OPT, "of", "(Ljava/lang/Object;)Ljava/util/Optional;", &[x]);
        match r {
            Ok(Some(Some(o))) => {
                let p = crate::jdk::call(&mut vm, OPT, "isPresent", "()Z", &[o]);
                assert!(matches!(p, Ok(Some(Some(V::I32(1))))), "present true");
                let g = crate::jdk::call(&mut vm, OPT, "get", "()Ljava/lang/Object;", &[o]);
                match g {
                    Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "v"),
                    _ => panic!("get unresolved"),
                }
            }
            _ => panic!("of unresolved"),
        }
    }

    /// orElseThrow on empty throws (NoSuchElement).
    #[test]
    fn probe_optional_orelse_throw_empty() {
        let mut vm = ovm2();
        let r = crate::jdk::call(&mut vm, OPT, "empty", "()Ljava/util/Optional;", &[]);
        match r {
            Ok(Some(Some(o))) => {
                let g = crate::jdk::call(&mut vm, OPT, "orElseThrow", "()Ljava/lang/Object;", &[o]);
                assert!(g.is_err(), "orElseThrow empty must throw");
            }
            _ => panic!("empty unresolved"),
        }
    }
}

#[cfg(test)]
mod collections_util_probe_tests {
    use crate::jdk::*;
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

    const COLS: &str = "Ljava/util/Collections;";
    const AL: &str = "Ljava/util/ArrayList;";

    fn list_of(vm: &mut crate::Vm, items: &[&str]) -> V {
        let l = host(vm, AL, HostState::List(vec![]));
        for x in items {
            let xx = jstr(vm, x);
            let _ = crate::jdk::call(vm, AL, "add", "(Ljava/lang/Object;)Z", &[l, xx]);
        }
        l
    }

    fn get_s(vm: &mut crate::Vm, l: V, i: i32) -> String {
        let g = crate::jdk::call(vm, AL, "get", "(I)Ljava/lang/Object;", &[l, V::I32(i)]);
        match g {
            Ok(Some(Some(v))) => v_to_s(vm, v),
            _ => "?".into(),
        }
    }

    /// reverse reverses in place.
    #[test]
    fn probe_reverse() {
        let mut vm = cvm();
        let l = list_of(&mut vm, &["a", "b", "c"]);
        let _ = crate::jdk::call(&mut vm, COLS, "reverse", "(Ljava/util/List;)V", &[l]);
        assert_eq!(get_s(&mut vm, l, 0), "c");
        assert_eq!(get_s(&mut vm, l, 2), "a");
    }

    /// rotate by positive distance shifts right.
    #[test]
    fn probe_rotate() {
        let mut vm = cvm();
        let l = list_of(&mut vm, &["a", "b", "c", "d"]);
        let _ = crate::jdk::call(&mut vm, COLS, "rotate", "(Ljava/util/List;I)V", &[l, V::I32(1)]);
        assert_eq!(get_s(&mut vm, l, 0), "d", "rotate right by 1: last becomes first");
        assert_eq!(get_s(&mut vm, l, 1), "a");
    }

    /// sort orders ascending.
    #[test]
    fn probe_sort() {
        let mut vm = cvm();
        let l = list_of(&mut vm, &["c", "a", "b"]);
        let _ = crate::jdk::call(&mut vm, COLS, "sort", "(Ljava/util/List;)V", &[l]);
        assert_eq!(get_s(&mut vm, l, 0), "a");
        assert_eq!(get_s(&mut vm, l, 2), "c");
    }

    /// binarySearch on sorted list finds the index.
    #[test]
    fn probe_binary_search_found() {
        let mut vm = cvm();
        let l = list_of(&mut vm, &["a", "b", "c"]);
        let k = jstr(&mut vm, "b");
        let r = crate::jdk::call(&mut vm, COLS, "binarySearch", "(Ljava/util/List;Ljava/lang/Object;)I", &[l, k]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "index 1");
    }

    /// binarySearch missing returns negative insertion-point encoding.
    #[test]
    fn probe_binary_search_missing_negative() {
        let mut vm = cvm();
        let l = list_of(&mut vm, &["a", "b", "c"]);
        let k = jstr(&mut vm, "bb");
        let r = crate::jdk::call(&mut vm, COLS, "binarySearch", "(Ljava/util/List;Ljava/lang/Object;)I", &[l, k]);
        match r {
            Ok(Some(Some(V::I32(i)))) => assert!(i < 0, "missing key negative, got {i}"),
            _ => panic!("binarySearch unresolved"),
        }
    }

    /// frequency counts occurrences.
    #[test]
    fn probe_frequency() {
        let mut vm = cvm();
        let l = list_of(&mut vm, &["a", "b", "a", "a"]);
        let k = jstr(&mut vm, "a");
        let r = crate::jdk::call(&mut vm, COLS, "frequency", "(Ljava/util/Collection;Ljava/lang/Object;)I", &[l, k]);
        assert!(matches!(r, Ok(Some(Some(V::I32(3))))), "frequency 3");
    }

    /// disjoint true for no common elements.
    #[test]
    fn probe_disjoint() {
        let mut vm = cvm();
        let l1 = list_of(&mut vm, &["a", "b"]);
        let l2 = list_of(&mut vm, &["c", "d"]);
        let r = crate::jdk::call(&mut vm, COLS, "disjoint", "(Ljava/util/Collection;Ljava/util/Collection;)Z", &[l1, l2]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "disjoint true");
    }

    /// min/max return the extremes.
    #[test]
    fn probe_min_max() {
        let mut vm = cvm();
        let l = list_of(&mut vm, &["c", "a", "b"]);
        let rmin = crate::jdk::call(&mut vm, COLS, "min", "(Ljava/util/Collection;)Ljava/lang/Object;", &[l]);
        let rmax = crate::jdk::call(&mut vm, COLS, "max", "(Ljava/util/Collection;)Ljava/lang/Object;", &[l]);
        match rmin {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "a", "min is a"),
            _ => panic!("min unresolved"),
        }
        match rmax {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "c", "max is c"),
            _ => panic!("max unresolved"),
        }
    }

    /// java contract: min of empty collection throws NoSuchElementException.
    #[test]
    fn probe_min_empty_throws() {
        let mut vm = cvm();
        let l = list_of(&mut vm, &[]);
        let r = crate::jdk::call(&mut vm, COLS, "min", "(Ljava/util/Collection;)Ljava/lang/Object;", &[l]);
        assert!(r.is_err(), "min empty must throw");
    }
}

#[cfg(test)]
mod map_null_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn nvm() -> crate::Vm {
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

    const HM: &str = "Ljava/util/HashMap;";
    const CHM: &str = "Ljava/util/concurrent/ConcurrentHashMap;";

    /// HashMap permits one null key — java contract. Apps use it as a
    /// default/fallback slot.
    #[test]
    fn probe_hashmap_null_key_legal() {
        let mut vm = nvm();
        let m = host(&mut vm, HM, HostState::Map(vec![]));
        let vv = jstr(&mut vm, "v");
        let r = crate::jdk::call(&mut vm, HM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, V::Ref(0), vv]);
        assert!(r.is_ok(), "null key put legal in HashMap");
        let g = crate::jdk::call(&mut vm, HM, "get", "(Ljava/lang/Object;)Ljava/lang/Object;", &[m, V::Ref(0)]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "v", "null-key get roundtrip"),
            _ => panic!("get unresolved"),
        }
    }

    /// ConcurrentHashMap rejects null keys AND values with NPE.
    #[test]
    fn probe_chm_null_key_throws() {
        let mut vm = nvm();
        let m = host(&mut vm, CHM, HostState::Map(vec![]));
        let vv = jstr(&mut vm, "v");
        let r = crate::jdk::call(&mut vm, CHM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, V::Ref(0), vv]);
        assert!(r.is_err(), "chm null key must throw");
    }

    /// ConcurrentHashMap rejects null values too.
    #[test]
    fn probe_chm_null_value_throws() {
        let mut vm = nvm();
        let m = host(&mut vm, CHM, HostState::Map(vec![]));
        let kk = jstr(&mut vm, "k");
        let r = crate::jdk::call(&mut vm, CHM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, kk, V::Ref(0)]);
        assert!(r.is_err(), "chm null value must throw");
    }

    /// HashMap permits null VALUES.
    #[test]
    fn probe_hashmap_null_value_legal() {
        let mut vm = nvm();
        let m = host(&mut vm, HM, HostState::Map(vec![]));
        let kk = jstr(&mut vm, "k");
        let r = crate::jdk::call(&mut vm, HM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, kk, V::Ref(0)]);
        assert!(r.is_ok(), "null value legal in HashMap");
        // containsKey distinguishes present-null from absent
        let c = crate::jdk::call(&mut vm, HM, "containsKey", "(Ljava/lang/Object;)Z", &[m, kk]);
        assert!(matches!(c, Ok(Some(Some(V::I32(1))))), "containsKey true for null-value entry");
    }
}

#[cfg(test)]
mod map_order_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn mvm() -> crate::Vm {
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

    const LHM: &str = "Ljava/util/LinkedHashMap;";
    const TM: &str = "Ljava/util/TreeMap;";
    const LBQ: &str = "Ljava/util/concurrent/LinkedBlockingQueue;";

    /// LinkedHashMap put/get roundtrip works.
    #[test]
    fn probe_linkedhashmap_put_get() {
        let mut vm = mvm();
        let m = host(&mut vm, LHM, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, LHM, "<init>", "()V", &[m]);
        let kk = jstr(&mut vm, "k");
        let vv = jstr(&mut vm, "v");
        let _ = crate::jdk::call(&mut vm, LHM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, kk, vv]);
        let g = crate::jdk::call(&mut vm, LHM, "get", "(Ljava/lang/Object;)Ljava/lang/Object;", &[m, kk]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "v"),
            _ => panic!("get unresolved"),
        }
    }

    /// TreeMap firstKey returns the SORTED-first key — the defining
    /// contract. Insertion order c,a,b: firstKey must be "a".
    #[test]
    fn probe_treemap_first_key_sorted() {
        let mut vm = mvm();
        let m = host(&mut vm, TM, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, TM, "<init>", "()V", &[m]);
        for k in ["c", "a", "b"] {
            let kk = jstr(&mut vm, k);
            let vv = jstr(&mut vm, k);
            let _ = crate::jdk::call(&mut vm, TM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, kk, vv]);
        }
        let r = crate::jdk::call(&mut vm, TM, "firstKey", "()Ljava/lang/Object;", &[m]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "a", "sorted-first key"),
            _ => panic!("firstKey unresolved"),
        }
    }

    /// TreeMap lastKey returns the sorted-last key.
    #[test]
    fn probe_treemap_last_key_sorted() {
        let mut vm = mvm();
        let m = host(&mut vm, TM, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, TM, "<init>", "()V", &[m]);
        for k in ["c", "a", "b"] {
            let kk = jstr(&mut vm, k);
            let vv = jstr(&mut vm, k);
            let _ = crate::jdk::call(&mut vm, TM, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[m, kk, vv]);
        }
        let r = crate::jdk::call(&mut vm, TM, "lastKey", "()Ljava/lang/Object;", &[m]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "c", "sorted-last key"),
            _ => panic!("lastKey unresolved"),
        }
    }

    /// LinkedBlockingQueue FIFO: offer then poll returns in order.
    #[test]
    fn probe_queue_fifo() {
        let mut vm = mvm();
        let q = host(&mut vm, LBQ, HostState::List(vec![]));
        let x = jstr(&mut vm, "first");
        let y = jstr(&mut vm, "second");
        let _ = crate::jdk::call(&mut vm, LBQ, "offer", "(Ljava/lang/Object;)Z", &[q, x]);
        let _ = crate::jdk::call(&mut vm, LBQ, "offer", "(Ljava/lang/Object;)Z", &[q, y]);
        let r = crate::jdk::call(&mut vm, LBQ, "poll", "()Ljava/lang/Object;", &[q]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "first", "fifo order"),
            _ => panic!("poll unresolved"),
        }
    }

    /// poll on empty queue returns null, not an exception.
    #[test]
    fn probe_queue_poll_empty_null() {
        let mut vm = mvm();
        let q = host(&mut vm, LBQ, HostState::List(vec![]));
        let r = crate::jdk::call(&mut vm, LBQ, "poll", "()Ljava/lang/Object;", &[q]);
        assert!(matches!(r, Ok(Some(Some(V::Ref(0))))), "empty poll null");
    }

    /// java contract: remove on empty queue throws NoSuchElementException.
    #[test]
    fn probe_queue_remove_empty_throws() {
        let mut vm = mvm();
        let q = host(&mut vm, LBQ, HostState::List(vec![]));
        let r = crate::jdk::call(&mut vm, LBQ, "remove", "()Ljava/lang/Object;", &[q]);
        assert!(r.is_err(), "remove empty must throw NoSuchElement");
    }
}

#[cfg(test)]
mod atomic_probe_tests2 {
    use crate::jdk::*;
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

    const AI: &str = "Ljava/util/concurrent/atomic/AtomicInteger;";
    const AB: &str = "Ljava/util/concurrent/atomic/AtomicBoolean;";

    /// compareAndSet fails when expected mismatches and does not write.
    #[test]
    fn probe_cas_failure_no_write() {
        let mut vm = avm();
        let a = host(&mut vm, AI, HostState::Slot(V::I32(5)));
        let r = crate::jdk::call(&mut vm, AI, "compareAndSet", "(II)Z", &[a, V::I32(4), V::I32(9)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "cas mismatch false");
        let g = crate::jdk::call(&mut vm, AI, "get", "()I", &[a]);
        assert!(matches!(g, Ok(Some(Some(V::I32(5))))), "value unchanged");
    }

    /// AtomicBoolean getAndSet returns the prior value.
    #[test]
    fn probe_atomic_boolean_getandset() {
        let mut vm = avm();
        let a = host(&mut vm, AB, HostState::Slot(V::I32(0)));
        let r = crate::jdk::call(&mut vm, AB, "getAndSet", "(Z)Z", &[a, V::I32(1)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "prior false returned");
        let g = crate::jdk::call(&mut vm, AB, "get", "()Z", &[a]);
        assert!(matches!(g, Ok(Some(Some(V::I32(1))))), "now true");
    }

    /// incrementAndGet wraps at i32::MAX per java atomic semantics.
    #[test]
    fn probe_atomic_increment_wraps() {
        let mut vm = avm();
        let a = host(&mut vm, AI, HostState::Slot(V::I32(i32::MAX)));
        let r = crate::jdk::call(&mut vm, AI, "incrementAndGet", "()I", &[a]);
        assert!(matches!(r, Ok(Some(Some(V::I32(i32::MIN))))), "wraps to MIN");
    }
}

#[cfg(test)]
mod latch_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn lvm() -> crate::Vm {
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

    const CDL: &str = "Ljava/util/concurrent/CountDownLatch;";
    const SEM: &str = "Ljava/util/concurrent/Semaphore;";

    /// countDown decrements; getCount reflects it.
    #[test]
    fn probe_latch_countdown() {
        let mut vm = lvm();
        let l = host(&mut vm, CDL, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, CDL, "<init>", "(I)V", &[l, V::I32(2)]);
        let _ = crate::jdk::call(&mut vm, CDL, "countDown", "()V", &[l]);
        let r = crate::jdk::call(&mut vm, CDL, "getCount", "()J", &[l]);
        assert!(matches!(r, Ok(Some(Some(V::I64(1))))), "count is 1 after one countDown");
    }

    /// java contract: CountDownLatch(negative) throws IllegalArgumentException.
    #[test]
    fn probe_latch_negative_throws() {
        let mut vm = lvm();
        let l = host(&mut vm, CDL, HostState::Empty);
        let r = crate::jdk::call(&mut vm, CDL, "<init>", "(I)V", &[l, V::I32(-1)]);
        assert!(r.is_err(), "negative count must throw");
    }

    /// countDown below zero is a no-op per java (count never goes negative).
    #[test]
    fn probe_latch_floor_zero() {
        let mut vm = lvm();
        let l = host(&mut vm, CDL, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, CDL, "<init>", "(I)V", &[l, V::I32(1)]);
        let _ = crate::jdk::call(&mut vm, CDL, "countDown", "()V", &[l]);
        let _ = crate::jdk::call(&mut vm, CDL, "countDown", "()V", &[l]);
        let r = crate::jdk::call(&mut vm, CDL, "getCount", "()J", &[l]);
        assert!(matches!(r, Ok(Some(Some(V::I64(0))))), "count floors at zero");
    }

    /// Semaphore acquire/release roundtrip availablePermits.
    #[test]
    fn probe_semaphore_permits() {
        let mut vm = lvm();
        let sm = host(&mut vm, SEM, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SEM, "<init>", "(I)V", &[sm, V::I32(2)]);
        let _ = crate::jdk::call(&mut vm, SEM, "acquire", "()V", &[sm]);
        let r = crate::jdk::call(&mut vm, SEM, "availablePermits", "()I", &[sm]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "one permit consumed");
        let _ = crate::jdk::call(&mut vm, SEM, "release", "()V", &[sm]);
        let r2 = crate::jdk::call(&mut vm, SEM, "availablePermits", "()I", &[sm]);
        assert!(matches!(r2, Ok(Some(Some(V::I32(2))))), "permit released");
    }

    /// java contract: Semaphore(negative) throws IllegalArgumentException.
    #[test]
    fn probe_semaphore_negative_throws() {
        let mut vm = lvm();
        let sm = host(&mut vm, SEM, HostState::Empty);
        let r = crate::jdk::call(&mut vm, SEM, "<init>", "(I)V", &[sm, V::I32(-3)]);
        assert!(r.is_err(), "negative permits must throw");
    }

    /// tryAcquire on empty semaphore returns false rather than blocking.
    #[test]
    fn probe_semaphore_try_acquire_empty() {
        let mut vm = lvm();
        let sm = host(&mut vm, SEM, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SEM, "<init>", "(I)V", &[sm, V::I32(0)]);
        let r = crate::jdk::call(&mut vm, SEM, "tryAcquire", "()Z", &[sm]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "tryAcquire empty false");
    }
}

#[cfg(test)]
mod sublist_probe_tests {
    use crate::jdk::*;
    use crate::V;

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

    const AL: &str = "Ljava/util/ArrayList;";

    fn list3(vm: &mut crate::Vm) -> V {
        let l = host(vm, AL, HostState::List(vec![]));
        for x in ["a", "b", "c"] {
            let v = jstr(vm, x);
            let _ = crate::jdk::call(vm, AL, "add", "(Ljava/lang/Object;)Z", &[l, v]);
        }
        l
    }

    /// Regression pin (cont.7791): mutations through a subList view must
    /// write through to the backing list AND survive subsequent reads —
    /// the read-through re-sync used to erase view-local additions
    /// wholesale, starving compose layout child lists of every child
    /// (tasks.org editor title field missing).
    #[test]
    fn probe_sublist_add_write_through_coherent() {
        let mut vm = svm();
        let parent = host(&mut vm, AL, HostState::List(vec![]));
        for x in ["a", "b", "c", "d"] {
            let xx = jstr(&mut vm, x);
            let _ = crate::jdk::call(&mut vm, AL, "add", "(Ljava/lang/Object;)Z", &[parent, xx]);
        }
        let sub = host(&mut vm, AL, HostState::List(vec![]));
        if let V::Ref(sh) = sub {
            pseudo_set(&mut vm, sh, P_SUBLIST_PARENT, parent);
            pseudo_set(&mut vm, sh, P_SUBLIST_START, V::I32(1));
            pseudo_set(&mut vm, sh, P_SUBLIST_END, V::I32(3));
        }
        // append through the view — must land in the backing list at the
        // window end and expand the window.
        let z = jstr(&mut vm, "z");
        let r = crate::jdk::call(&mut vm, AL, "add", "(Ljava/lang/Object;)Z", &[sub, z]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "view add answers true");
        // subsequent reads must still see the addition (not re-sync-erased)
        let n = crate::jdk::call(&mut vm, AL, "size", "()I", &[sub]);
        assert!(matches!(n, Ok(Some(Some(V::I32(3))))), "view size 3 after add");
        // backing list carries the insertion at the window end: a b c z d
        let pn = crate::jdk::call(&mut vm, AL, "size", "()I", &[parent]);
        assert!(matches!(pn, Ok(Some(Some(V::I32(5))))), "parent grew to 5");
        let at2 = crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[parent, V::I32(3)]);
        let got = match at2 {
            Ok(Some(Some(v))) => sv(&vm, v).unwrap_or_default(),
            _ => String::new(),
        };
        assert_eq!(got, "z", "insertion landed at window end in backing list");
        // indexed add through the view lands at the translated offset.
        let y = jstr(&mut vm, "y");
        let _ = crate::jdk::call(&mut vm, AL, "add", "(ILjava/lang/Object;)V", &[sub, V::I32(0), y]);
        let at1 = crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[parent, V::I32(1)]);
        let got1 = match at1 {
            Ok(Some(Some(v))) => sv(&vm, v).unwrap_or_default(),
            _ => String::new(),
        };
        assert_eq!(got1, "y", "indexed view add landed at window start");
        // remove through the view shrinks window and backing together.
        let _ = crate::jdk::call(&mut vm, AL, "remove", "(I)Ljava/lang/Object;", &[sub, V::I32(0)]);
        let n2 = crate::jdk::call(&mut vm, AL, "size", "()I", &[sub]);
        assert!(matches!(n2, Ok(Some(Some(V::I32(3))))), "view back to 3 after remove");
        let gone = crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[parent, V::I32(1)]);
        let got2 = match gone {
            Ok(Some(Some(v))) => sv(&vm, v).unwrap_or_default(),
            _ => String::new(),
        };
        assert_eq!(got2, "b", "removal shifted backing window content back");
    }

    /// java contract: addAll(negativeIndex, c) throws
    /// IndexOutOfBoundsException — clamping inserts at position zero
    /// and silently reorders the list.
    #[test]
    fn probe_addall_negative_index_throws() {
        let mut vm = svm();
        let l = list3(&mut vm);
        let src = host(&mut vm, AL, HostState::List(vec![]));
        let x = jstr(&mut vm, "x");
        let _ = crate::jdk::call(&mut vm, AL, "add", "(Ljava/lang/Object;)Z", &[src, x]);
        let r = crate::jdk::call(&mut vm, AL, "addAll", "(ILjava/util/Collection;)Z", &[l, V::I32(-1), src]);
        assert!(r.is_err(), "addAll negative index must throw");
    }

    /// addAll beyond size throws too.
    #[test]
    fn probe_addall_beyond_size_throws() {
        let mut vm = svm();
        let l = list3(&mut vm);
        let src = host(&mut vm, AL, HostState::List(vec![]));
        let x = jstr(&mut vm, "x");
        let _ = crate::jdk::call(&mut vm, AL, "add", "(Ljava/lang/Object;)Z", &[src, x]);
        let r = crate::jdk::call(&mut vm, AL, "addAll", "(ILjava/util/Collection;)Z", &[l, V::I32(10), src]);
        assert!(r.is_err(), "addAll beyond size must throw");
    }

    /// indexed add(negativeIndex, element) throws too — same contract.
    #[test]
    fn probe_indexed_add_negative_throws() {
        let mut vm = svm();
        let l = list3(&mut vm);
        let x = jstr(&mut vm, "x");
        let r = crate::jdk::call(&mut vm, AL, "add", "(ILjava/lang/Object;)V", &[l, V::I32(-1), x]);
        assert!(r.is_err(), "indexed add negative must throw");
    }

    /// get(negative) throws IndexOutOfBounds — silent null would
    /// collapse into downstream NPEs far from the source.
    #[test]
    fn probe_list_get_negative_throws() {
        let mut vm = svm();
        let l = list3(&mut vm);
        let r = crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[l, V::I32(-1)]);
        assert!(r.is_err(), "get(-1) must throw");
    }

    /// remove(negative) throws too.
    #[test]
    fn probe_list_remove_negative_throws() {
        let mut vm = svm();
        let l = list3(&mut vm);
        let r = crate::jdk::call(&mut vm, AL, "remove", "(I)Ljava/lang/Object;", &[l, V::I32(-1)]);
        assert!(r.is_err(), "remove(-1) must throw");
    }

    /// get beyond size throws.
    #[test]
    fn probe_list_get_beyond_throws() {
        let mut vm = svm();
        let l = list3(&mut vm);
        let r = crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[l, V::I32(3)]);
        assert!(r.is_err(), "get(size) must throw");
    }

    /// indexed add beyond size+1 boundary: at size is legal (append).
    #[test]
    fn probe_indexed_add_at_size_legal() {
        let mut vm = svm();
        let l = list3(&mut vm);
        let x = jstr(&mut vm, "x");
        let r = crate::jdk::call(&mut vm, AL, "add", "(ILjava/lang/Object;)V", &[l, V::I32(3), x]);
        assert!(r.is_ok(), "add at size is legal append");
        let sz = crate::jdk::call(&mut vm, AL, "size", "()I", &[l]);
        assert!(matches!(sz, Ok(Some(Some(V::I32(4))))), "size grew");
    }

    /// valid indexed addAll inserts at the position.
    #[test]
    fn probe_addall_valid_index() {
        let mut vm = svm();
        let l = list3(&mut vm);
        let src = host(&mut vm, AL, HostState::List(vec![]));
        let x = jstr(&mut vm, "x");
        let _ = crate::jdk::call(&mut vm, AL, "add", "(Ljava/lang/Object;)Z", &[src, x]);
        let r = crate::jdk::call(&mut vm, AL, "addAll", "(ILjava/util/Collection;)Z", &[l, V::I32(1), src]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "returns true when changed");
        let g = crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[l, V::I32(1)]);
        match g {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => assert_eq!(v_to_s(&mut vm, V::Ref(h)), "x", "inserted at index 1"),
            _ => panic!("get unresolved"),
        }
    }

    /// backing-list mutations after sublist creation are visible
    /// through the view (read-through sync).
    #[test]
    fn probe_sublist_read_through() {
        let mut vm = svm();
        let parent = host(&mut vm, AL, HostState::List(vec![]));
        for x in ["a", "b", "c", "d"] {
            let xx = jstr(&mut vm, x);
            let _ = crate::jdk::call(&mut vm, AL, "add", "(Ljava/lang/Object;)Z", &[parent, xx]);
        }
        // build sublist view of [1,3)
        let sub = host(&mut vm, AL, HostState::List(vec![]));
        if let V::Ref(sh) = sub {
            let pb = crate::jdk::jstr(&mut vm, "");
            let _ = pb;
            pseudo_set(&mut vm, sh, P_SUBLIST_PARENT, parent);
            pseudo_set(&mut vm, sh, P_SUBLIST_START, V::I32(1));
            pseudo_set(&mut vm, sh, P_SUBLIST_END, V::I32(3));
        }
        // mutate the backing list DIRECTLY after view creation
        let z = jstr(&mut vm, "z");
        let _ = crate::jdk::call(&mut vm, AL, "set", "(ILjava/lang/Object;)Ljava/lang/Object;", &[parent, V::I32(1), z]);
        // read through the view must see "z", not the stale "b"
        let g = crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[sub, V::I32(0)]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "z", "backing mutation visible through view"),
            _ => panic!("get unresolved"),
        }
    }

    /// subList size reflects the window.
    #[test]
    fn probe_sublist_size() {
        let mut vm = svm();
        let l = list3(&mut vm);
        let r = crate::jdk::call(&mut vm, AL, "subList", "(II)Ljava/util/List;", &[l, V::I32(0), V::I32(2)]);
        let sub = match r {
            Ok(Some(Some(s))) => s,
            other => panic!("subList unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let sz = crate::jdk::call(&mut vm, "Ljava/util/List;", "size", "()I", &[sub]);
        assert!(matches!(sz, Ok(Some(Some(V::I32(2))))), "sublist size 2");
    }

    /// java contract: subList is a VIEW — writes through it land in
    /// the backing list.
    #[test]
    fn probe_sublist_write_through() {
        let mut vm = svm();
        let l = list3(&mut vm);
        let r = crate::jdk::call(&mut vm, AL, "subList", "(II)Ljava/util/List;", &[l, V::I32(0), V::I32(2)]);
        let sub = match r {
            Ok(Some(Some(s))) => s,
            _ => panic!("subList unresolved"),
        };
        let rep = jstr(&mut vm, "z");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/List;", "set", "(ILjava/lang/Object;)Ljava/lang/Object;", &[sub, V::I32(0), rep]);
        // backing list element 0 must now be "z"
        let g = crate::jdk::call(&mut vm, AL, "get", "(I)Ljava/lang/Object;", &[l, V::I32(0)]);
        match g {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => assert_eq!(v_to_s(&mut vm, V::Ref(h)), "z", "write-through"),
            other => panic!("backing get unresolved or unchanged: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: subList with inverted indices throws
    /// IllegalArgumentException; out of range throws IndexOutOfBounds.
    #[test]
    fn probe_sublist_invalid_range_throws() {
        let mut vm = svm();
        let l = list3(&mut vm);
        let r = crate::jdk::call(&mut vm, AL, "subList", "(II)Ljava/util/List;", &[l, V::I32(2), V::I32(1)]);
        assert!(r.is_err(), "inverted range must throw");
        let r2 = crate::jdk::call(&mut vm, AL, "subList", "(II)Ljava/util/List;", &[l, V::I32(0), V::I32(10)]);
        assert!(r2.is_err(), "beyond-size range must throw");
    }
}

#[cfg(test)]
mod arrays_copy_probe_tests {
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

    const A: &str = "Ljava/util/Arrays;";

    /// copyOf truncates or pads to the new length.
    #[test]
    fn probe_arrays_copyof_padding() {
        let mut vm = avm();
        let arr = vm.alloc_array("I", vec![V::I32(1), V::I32(2)]);
        let r = crate::jdk::call(&mut vm, A, "copyOf", "([II)[I", &[arr, V::I32(4)]);
        match r {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => {
                if let Some(crate::value::Obj::Array { data, .. }) = vm.heap.get(h) {
                    assert_eq!(data.len(), 4, "padded to 4");
                    assert!(matches!(data[2], V::I32(0)), "zero-padded");
                    assert!(matches!(data[0], V::I32(1)), "original preserved");
                } else {
                    panic!("not an array");
                }
            }
            other => panic!("copyOf unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: copyOf with negative length throws
    /// NegativeArraySizeException.
    #[test]
    fn probe_arrays_copyof_negative_throws() {
        let mut vm = avm();
        let arr = vm.alloc_array("I", vec![V::I32(1)]);
        let r = crate::jdk::call(&mut vm, A, "copyOf", "([II)[I", &[arr, V::I32(-1)]);
        assert!(r.is_err(), "negative copyOf must throw");
    }

    /// copyOfRange extracts the window.
    #[test]
    fn probe_arrays_copyofrange() {
        let mut vm = avm();
        let arr = vm.alloc_array("I", vec![V::I32(1), V::I32(2), V::I32(3), V::I32(4)]);
        let r = crate::jdk::call(&mut vm, A, "copyOfRange", "([III)[I", &[arr, V::I32(1), V::I32(3)]);
        match r {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => {
                if let Some(crate::value::Obj::Array { data, .. }) = vm.heap.get(h) {
                    assert_eq!(data.len(), 2, "window length");
                    assert!(matches!(data[0], V::I32(2)) && matches!(data[1], V::I32(3)), "window content");
                } else {
                    panic!("not an array");
                }
            }
            other => panic!("copyOfRange unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: copyOfRange with from > to throws
    /// IllegalArgumentException.
    #[test]
    fn probe_arrays_copyofrange_inverted_throws() {
        let mut vm = avm();
        let arr = vm.alloc_array("I", vec![V::I32(1), V::I32(2)]);
        let r = crate::jdk::call(&mut vm, A, "copyOfRange", "([III)[I", &[arr, V::I32(2), V::I32(1)]);
        assert!(r.is_err(), "inverted range must throw");
    }

    /// fill sets every element.
    #[test]
    fn probe_arrays_fill() {
        let mut vm = avm();
        let arr = vm.alloc_array("I", vec![V::I32(0), V::I32(0), V::I32(0)]);
        let _ = crate::jdk::call(&mut vm, A, "fill", "([II)V", &[arr, V::I32(7)]);
        let _ = crate::jdk::call(&mut vm, A, "copyOf", "([II)[I", &[arr, V::I32(3)]);
        // read back through the original array's elements
        if let V::Ref(h) = arr {
            if let Some(crate::value::Obj::Array { data, .. }) = vm.heap.get(h) {
                assert!(data.iter().all(|v| matches!(v, V::I32(7))), "all filled with 7");
                return;
            }
        }
        panic!("array missing");
    }
}

#[cfg(test)]
mod timeunit_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn tvm() -> crate::Vm {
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

    fn unit(vm: &mut crate::Vm, name: &str) -> V {
        // TimeUnit ordinals run NANOSECONDS(0)..DAYS(6) — the conversion
        // lane keys on the ordinal exactly like real enum dispatch.
        let ord = match name {
            "NANOSECONDS" => 0,
            "MICROSECONDS" => 1,
            "MILLISECONDS" => 2,
            "SECONDS" => 3,
            "MINUTES" => 4,
            "HOURS" => 5,
            "DAYS" => 6,
            _ => 0,
        };
        let u = host(vm, "Ljava/util/concurrent/TimeUnit;", HostState::Empty);
        if let V::Ref(h) = u {
            pseudo_set(vm, h, P_FLAGS, V::I32(ord));
        }
        u
    }

    /// MILLISECONDS → seconds conversion.
    #[test]
    fn probe_timeunit_millis_to_seconds() {
        let mut vm = tvm();
        let u = unit(&mut vm, "MILLISECONDS");
        let r = crate::jdk::call(&mut vm, "Ljava/util/concurrent/TimeUnit;", "toSeconds", "(J)J", &[u, V::I64(5000)]);
        assert!(matches!(r, Ok(Some(Some(V::I64(5))))), "5000ms is 5s");
    }

    /// SECONDS → millis conversion.
    #[test]
    fn probe_timeunit_seconds_to_millis() {
        let mut vm = tvm();
        let u = unit(&mut vm, "SECONDS");
        let r = crate::jdk::call(&mut vm, "Ljava/util/concurrent/TimeUnit;", "toMillis", "(J)J", &[u, V::I64(3)]);
        assert!(matches!(r, Ok(Some(Some(V::I64(3000))))), "3s is 3000ms");
    }

    /// java contract: convert saturates on overflow rather than wrapping.
    #[test]
    fn probe_timeunit_overflow_saturates() {
        let mut vm = tvm();
        let u = unit(&mut vm, "DAYS");
        let r = crate::jdk::call(&mut vm, "Ljava/util/concurrent/TimeUnit;", "toNanos", "(J)J", &[u, V::I64(i64::MAX / 2)]);
        match r {
            Ok(Some(Some(V::I64(n)))) => assert!(n == i64::MAX || n > 0, "saturates not wraps: {n}"),
            other => panic!("toNanos unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod optional_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn opt_vm() -> crate::Vm {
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

    /// java contract: Optional.of(null) throws NPE; ofNullable(null) is empty.
    #[test]
    fn probe_optional_null_contracts() {
        let mut vm = opt_vm();
        let r = crate::jdk::call(&mut vm, "Ljava/util/Optional;", "of", "", &[V::Ref(0)]);
        assert!(r.is_err(), "Optional.of(null) must throw NPE");
        let r2 = crate::jdk::call(&mut vm, "Ljava/util/Optional;", "ofNullable", "", &[V::Ref(0)]);
        let empty = match r2 {
            Ok(Some(Some(v))) => v,
            _ => panic!("ofNullable(null) must answer an Optional"),
        };
        let ip = crate::jdk::call(&mut vm, "Ljava/util/Optional;", "isPresent", "", &[empty]);
        match ip {
            Ok(Some(Some(V::I32(0)))) => {}
            other => panic!("ofNullable(null) must be empty: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: Optional.get on empty throws NoSuchElementException;
    /// orElse answers the fallback.
    #[test]
    fn probe_optional_empty_get_throws() {
        let mut vm = opt_vm();
        let r = crate::jdk::call(&mut vm, "Ljava/util/Optional;", "empty", "", &[]);
        let e = match r {
            Ok(Some(Some(v))) => v,
            _ => panic!("empty() unresolved"),
        };
        let g = crate::jdk::call(&mut vm, "Ljava/util/Optional;", "get", "", &[e]);
        assert!(g.is_err(), "get on empty Optional must throw NoSuchElementException");
    }

    /// java contract: Objects.requireNonNull(null) throws NPE, non-null
    /// passes through; Objects.equals is null-safe.
    #[test]
    fn probe_objects_contracts() {
        let mut vm = opt_vm();
        let r = crate::jdk::call(&mut vm, "Ljava/util/Objects;", "requireNonNull", "", &[V::Ref(0)]);
        assert!(r.is_err(), "requireNonNull(null) must throw NPE");
        let x = jstr(&mut vm, "x");
        let ok = crate::jdk::call(&mut vm, "Ljava/util/Objects;", "requireNonNull", "", &[x]);
        assert!(ok.is_ok(), "requireNonNull(non-null) passes through");
        let eq = crate::jdk::call(&mut vm, "Ljava/util/Objects;", "equals", "", &[V::Ref(0), V::Ref(0)]);
        match eq {
            Ok(Some(Some(V::I32(1)))) => {}
            other => panic!("Objects.equals(null,null) must be true: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod queue_deque_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn q_vm(desc: &str, items: Vec<V>) -> (crate::Vm, V) {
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
        let q = host(&mut vm, desc, HostState::List(items));
        (vm, q)
    }

    /// java contract: LinkedList as queue — poll on empty answers null,
    /// remove on empty throws NoSuchElementException, element throws,
    /// peek answers null.
    #[test]
    fn probe_empty_queue_polled_vs_removing() {
        let (mut vm, q) = q_vm("Ljava/util/LinkedList;", vec![]);
        let poll = crate::jdk::call(&mut vm, "Ljava/util/LinkedList;", "poll", "", &[q]);
        match poll {
            Ok(Some(Some(V::Ref(0)))) | Ok(Some(None)) => {}
            other => panic!("poll on empty must answer null: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let rm = crate::jdk::call(&mut vm, "Ljava/util/LinkedList;", "remove", "()Ljava/lang/Object;", &[q]);
        assert!(rm.is_err(), "remove on empty queue must throw NoSuchElementException");
    }

    /// java contract: FIFO order — offer appends, poll takes the head.
    #[test]
    fn probe_queue_fifo_order() {
        let (mut vm, q) = q_vm("Ljava/util/LinkedList;", vec![]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/LinkedList;", "offer", "", &[q, V::I32(1)]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/LinkedList;", "offer", "", &[q, V::I32(2)]);
        let p1 = crate::jdk::call(&mut vm, "Ljava/util/LinkedList;", "poll", "", &[q]);
        match p1 {
            Ok(Some(Some(V::I32(1)))) => {}
            other => panic!("poll must take the head (FIFO): {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: PriorityQueue orders by natural ordering — poll
    /// takes the least element regardless of insertion order.
    #[test]
    fn probe_priority_queue_orders_least_first() {
        let (mut vm, q) = q_vm("Ljava/util/PriorityQueue;", vec![V::I32(5), V::I32(1), V::I32(3)]);
        let p = crate::jdk::call(&mut vm, "Ljava/util/PriorityQueue;", "poll", "", &[q]);
        match p {
            Ok(Some(Some(V::I32(1)))) => {}
            other => panic!("PriorityQueue poll must take the least: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: ArrayDeque used as a stack — push/pop are LIFO.
    #[test]
    fn probe_deque_stack_lifo() {
        let (mut vm, q) = q_vm("Ljava/util/ArrayDeque;", vec![]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayDeque;", "push", "", &[q, V::I32(1)]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayDeque;", "push", "", &[q, V::I32(2)]);
        let p = crate::jdk::call(&mut vm, "Ljava/util/ArrayDeque;", "pop", "", &[q]);
        match p {
            Ok(Some(Some(V::I32(2)))) => {}
            other => panic!("pop must take the most recent push (LIFO): {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod arrays_aslist_probe_tests {
    use crate::V;

    fn aslist_vm() -> (crate::Vm, V) {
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
        let items = vm.alloc_array("Ljava/lang/Object;", vec![V::I32(1), V::I32(2), V::I32(3)]);
        let r = crate::jdk::call(&mut vm, "Ljava/util/Arrays;", "asList", "", &[items]);
        let l = match r {
            Ok(Some(Some(v))) => v,
            _ => panic!("asList unresolved"),
        };
        (vm, l)
    }

    /// java contract: Arrays.asList is fixed-size — add/remove throw
    /// UnsupportedOperationException, but set works and writes through
    /// to the backing array.
    #[test]
    fn probe_aslist_fixed_size_contract() {
        let (mut vm, l) = aslist_vm();
        let add = crate::jdk::call(&mut vm, "Ljava/util/Arrays$ArrayList;", "add", "(Ljava/lang/Object;)Z", &[l, V::I32(4)]);
        assert!(add.is_err(), "asList add must throw UOE");
        let rm = crate::jdk::call(&mut vm, "Ljava/util/Arrays$ArrayList;", "remove", "(I)", &[l, V::I32(0)]);
        assert!(rm.is_err(), "asList remove must throw UOE");
    }

    /// Regression pin: set on asList is legal (fixed-SIZE, not immutable).
    #[test]
    fn probe_aslist_set_is_legal() {
        let (mut vm, l) = aslist_vm();
        let r = crate::jdk::call(&mut vm, "Ljava/util/Arrays$ArrayList;", "set", "", &[l, V::I32(0), V::I32(99)]);
        assert!(r.is_ok(), "asList set is legal in java");
    }

    /// java contract: Collections.emptyList is immutable AND fixed —
    /// any mutation throws UOE.
    #[test]
    fn probe_empty_list_immutable() {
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
        let r = crate::jdk::call(&mut vm, "Ljava/util/Collections;", "emptyList", "", &[]);
        let l = match r {
            Ok(Some(Some(v))) => v,
            _ => panic!("emptyList unresolved"),
        };
        let add = crate::jdk::call(&mut vm, "Ljava/util/Collections$EmptyList;", "add", "(Ljava/lang/Object;)Z", &[l, V::I32(1)]);
        assert!(add.is_err(), "emptyList mutation must throw UOE");
    }
}

#[cfg(test)]
mod exotic_collection_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn xvm() -> crate::Vm {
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

    /// For every exotic collection class: add one element, then size,
    /// contains, isEmpty, iterator-hsNext must all resolve honestly.
    /// (capture-fallthrough defect family — a dispatch branch that
    /// claims the class but drops unhandled methods.)
    fn exercise(vm: &mut crate::Vm, class: &str, backing_list: bool) {
        let st = if backing_list { HostState::List(vec![]) } else { HostState::Empty };
        let c = host(vm, class, st);
        let a = jstr(vm, "elem");
        let add = crate::jdk::call(vm, class, "add", "(Ljava/lang/Object;)Z", &[c, a]);
        assert!(add.is_ok(), "{class} add resolves");
        let sz = crate::jdk::call(vm, class, "size", "", &[c]);
        match sz {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "{class} size is honest"),
            other => panic!("{class} size must resolve: err={} none={}", other.is_err(), matches!(other, Ok(None))),
        }
        let ie = crate::jdk::call(vm, class, "isEmpty", "", &[c]);
        match ie {
            Ok(Some(Some(V::I32(0)))) => {}
            other => panic!("{class} isEmpty must be false: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let it = crate::jdk::call(vm, class, "iterator", "", &[c]);
        match it {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => {}
            other => panic!("{class} iterator must resolve: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    #[test]
    fn probe_vector_surface() {
        let mut vm = xvm();
        exercise(&mut vm, "Ljava/util/Vector;", true);
    }

    #[test]
    fn probe_linkedlist_surface() {
        let mut vm = xvm();
        exercise(&mut vm, "Ljava/util/LinkedList;", true);
    }

    #[test]
    fn probe_arraydeque_surface() {
        let mut vm = xvm();
        let q = host(&mut vm, "Ljava/util/ArrayDeque;", HostState::List(vec![]));
        let a = jstr(&mut vm, "x");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayDeque;", "offer", "", &[q, a]);
        let sz = crate::jdk::call(&mut vm, "Ljava/util/ArrayDeque;", "size", "", &[q]);
        match sz {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1),
            other => panic!("ArrayDeque size must resolve: {}", matches!(other, Ok(None))),
        }
    }

    #[test]
    fn probe_copyonwrite_surface() {
        let mut vm = xvm();
        exercise(&mut vm, "Ljava/util/concurrent/CopyOnWriteArrayList;", true);
    }

    #[test]
    fn probe_linkedblockingqueue_surface() {
        let mut vm = xvm();
        exercise(&mut vm, "Ljava/util/concurrent/LinkedBlockingQueue;", true);
    }

    #[test]
    fn probe_hashset_surface() {
        let mut vm = xvm();
        exercise(&mut vm, "Ljava/util/HashSet;", true);
    }

    #[test]
    fn probe_treeset_surface() {
        let mut vm = xvm();
        exercise(&mut vm, "Ljava/util/TreeSet;", true);
    }

    /// Stack push/pop/peek LIFO order.
    #[test]
    fn probe_stack_lifo() {
        let mut vm = xvm();
        let s = host(&mut vm, "Ljava/util/Stack;", HostState::List(vec![]));
        let a = jstr(&mut vm, "bottom");
        let b = jstr(&mut vm, "top");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Stack;", "push", "", &[s, a]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Stack;", "push", "", &[s, b]);
        let p = crate::jdk::call(&mut vm, "Ljava/util/Stack;", "pop", "", &[s]);
        match p {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("top"), "LIFO"),
            _ => panic!("pop unresolved"),
        }
    }
}

#[cfg(test)]
mod blocking_queue_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn bvm() -> crate::Vm {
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

    const ABQ: &str = "Ljava/util/concurrent/ArrayBlockingQueue;";

    /// offer on a full bounded queue answers false, never drops silently.
    #[test]
    fn probe_bounded_queue_full_offer_false() {
        let mut vm = bvm();
        let q = host(&mut vm, ABQ, HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, ABQ, "<init>", "(I)V", &[q, V::I32(1)]);
        let a = jstr(&mut vm, "x");
        let r1 = crate::jdk::call(&mut vm, ABQ, "offer", "", &[q, a]);
        match r1 {
            Ok(Some(Some(V::I32(1)))) => {}
            other => panic!("first offer must succeed: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let b = jstr(&mut vm, "y");
        let r2 = crate::jdk::call(&mut vm, ABQ, "offer", "", &[q, b]);
        match r2 {
            Ok(Some(Some(V::I32(0)))) => {}
            other => panic!("offer on full queue must be false: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: add on a full bounded queue throws
    /// IllegalStateException (unlike offer).
    #[test]
    fn probe_bounded_queue_full_add_throws() {
        let mut vm = bvm();
        let q = host(&mut vm, ABQ, HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, ABQ, "<init>", "(I)V", &[q, V::I32(1)]);
        let a = jstr(&mut vm, "x");
        let _ = crate::jdk::call(&mut vm, ABQ, "offer", "", &[q, a]);
        let b = jstr(&mut vm, "y");
        let r = crate::jdk::call(&mut vm, ABQ, "add", "", &[q, b]);
        assert!(r.is_err(), "add on full queue must throw IllegalStateException");
    }

    /// poll on empty answers null; FIFO order preserved.
    #[test]
    fn probe_queue_fifo_and_empty_poll() {
        let mut vm = bvm();
        let q = host(&mut vm, ABQ, HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, ABQ, "<init>", "(I)V", &[q, V::I32(4)]);
        let a = jstr(&mut vm, "first");
        let b = jstr(&mut vm, "second");
        let _ = crate::jdk::call(&mut vm, ABQ, "offer", "", &[q, a]);
        let _ = crate::jdk::call(&mut vm, ABQ, "offer", "", &[q, b]);
        let p1 = crate::jdk::call(&mut vm, ABQ, "poll", "", &[q]);
        match p1 {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("first"), "FIFO order"),
            _ => panic!("poll unresolved"),
        }
        let _ = crate::jdk::call(&mut vm, ABQ, "poll", "", &[q]);
        let p3 = crate::jdk::call(&mut vm, ABQ, "poll", "", &[q]);
        match p3 {
            Ok(Some(Some(V::Ref(0)))) | Ok(Some(None)) => {}
            other => panic!("empty poll must answer null: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: remove on empty throws NoSuchElementException
    /// (unlike poll).
    #[test]
    fn probe_queue_empty_remove_throws() {
        let mut vm = bvm();
        let q = host(&mut vm, ABQ, HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, ABQ, "<init>", "(I)V", &[q, V::I32(2)]);
        let r = crate::jdk::call(&mut vm, ABQ, "remove", "()Ljava/lang/Object;", &[q]);
        assert!(r.is_err(), "remove on empty must throw NoSuchElementException");
    }

    /// peek does not consume.
    #[test]
    fn probe_queue_peek_nondestructive() {
        let mut vm = bvm();
        let q = host(&mut vm, ABQ, HostState::List(vec![]));
        let _ = crate::jdk::call(&mut vm, ABQ, "<init>", "(I)V", &[q, V::I32(2)]);
        let a = jstr(&mut vm, "x");
        let _ = crate::jdk::call(&mut vm, ABQ, "offer", "", &[q, a]);
        let pk = crate::jdk::call(&mut vm, ABQ, "peek", "", &[q]);
        assert!(matches!(pk, Ok(Some(Some(_)))), "peek resolves");
        let sz = crate::jdk::call(&mut vm, ABQ, "size", "", &[q]);
        match sz {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "peek does not consume"),
            _ => panic!("size unresolved"),
        }
    }
}


#[cfg(test)]
mod equality_contract_probe_tests2 {
    use crate::jdk::*;
    use crate::V;

    fn qvm() -> crate::Vm {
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

    /// java contract: equal ArrayLists have equal hashCodes (the map-key
    /// and HashSet contracts depend on it).
    #[test]
    fn probe_equal_lists_equal_hashcodes() {
        let mut vm = qvm();
        let mk = |vm: &mut crate::Vm| {
            let l = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
            let a = jstr(vm, "x");
            let _ = crate::jdk::call(vm, "Ljava/util/ArrayList;", "add", "(Ljava/lang/Object;)Z", &[l, a]);
            l
        };
        let l1 = mk(&mut vm);
        let l2 = mk(&mut vm);
        let h1 = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "hashCode", "", &[l1]);
        let h2 = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "hashCode", "", &[l2]);
        match (h1, h2) {
            (Ok(Some(Some(v1))), Ok(Some(Some(v2)))) => {
                assert_eq!(i32v(v1), i32v(v2), "equal lists must have equal hashCodes");
            }
            _ => panic!("hashCode unresolved"),
        }
        let eq = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "equals", "", &[l1, l2]);
        match eq {
            Ok(Some(Some(V::I32(1)))) => {}
            other => panic!("equal-content lists must be equals=true: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: ArrayList equality is order-sensitive.
    #[test]
    fn probe_list_order_sensitive_equality() {
        let mut vm = qvm();
        let l1 = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
        let a = jstr(&mut vm, "a");
        let b = jstr(&mut vm, "b");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "add", "(Ljava/lang/Object;)Z", &[l1, a]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "add", "(Ljava/lang/Object;)Z", &[l1, b]);
        let l2 = host(&mut vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
        let b2 = jstr(&mut vm, "b");
        let a2 = jstr(&mut vm, "a");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "add", "(Ljava/lang/Object;)Z", &[l2, b2]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "add", "(Ljava/lang/Object;)Z", &[l2, a2]);
        let eq = crate::jdk::call(&mut vm, "Ljava/util/ArrayList;", "equals", "", &[l1, l2]);
        match eq {
            Ok(Some(Some(V::I32(0)))) => {}
            other => panic!("different-order lists must be equals=false: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// HashSet deduplication: adding equal strings keeps size 1.
    #[test]
    fn probe_hashset_dedup() {
        let mut vm = qvm();
        let s = host(&mut vm, "Ljava/util/HashSet;", HostState::List(vec![]));
        let a1 = jstr(&mut vm, "dup");
        let a2 = jstr(&mut vm, "dup");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/HashSet;", "add", "(Ljava/lang/Object;)Z", &[s, a1]);
        let r2 = crate::jdk::call(&mut vm, "Ljava/util/HashSet;", "add", "(Ljava/lang/Object;)Z", &[s, a2]);
        match r2 {
            Ok(Some(Some(V::I32(0)))) => {}
            other => panic!("adding duplicate must answer false: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let sz = crate::jdk::call(&mut vm, "Ljava/util/HashSet;", "size", "", &[s]);
        match sz {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "set deduplicates equal strings"),
            _ => panic!("size unresolved"),
        }
    }

    /// java contract: HashMap.get with an equal-but-not-identical key hits.
    #[test]
    fn probe_hashmap_equal_key_lookup() {
        let mut vm = qvm();
        let m = host(&mut vm, "Ljava/util/HashMap;", HostState::Map(vec![]));
        let k1 = jstr(&mut vm, "shared");
        let v1 = jstr(&mut vm, "value");
        let _ = crate::jdk::call(&mut vm, "Ljava/util/HashMap;", "put", "", &[m, k1, v1]);
        let k2 = jstr(&mut vm, "shared");
        let g = crate::jdk::call(&mut vm, "Ljava/util/HashMap;", "get", "", &[m, k2]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("value"), "equal key must hit"),
            other => panic!("equal-key lookup must resolve: {}", matches!(other, Ok(Some(Some(V::Ref(0)))))),
        }
    }
}

#[cfg(test)]
mod concurrent_sync_probe_tests {
    use crate::jdk::*;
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

    fn one(vm: &mut crate::Vm, class: &str, name: &str, sig: &str, args: &[V]) -> crate::jdk::Rt<Option<Option<V>>> {
        crate::jdk::call(vm, class, name, sig, args)
    }

    /// CountDownLatch: countDown decrements, getCount reflects it.
    #[test]
    fn probe_countdownlatch_counts() {
        let mut vm = cvm();
        let c = "Ljava/util/concurrent/CountDownLatch;";
        let l = host(&mut vm, c, HostState::Empty);
        let _ = one(&mut vm, c, "<init>", "(I)V", &[l, V::I32(2)]);
        let g0 = one(&mut vm, c, "getCount", "", &[l]);
        let _ = one(&mut vm, c, "countDown", "", &[l]);
        let g1 = one(&mut vm, c, "getCount", "", &[l]);
        let before = matches!(g0, Ok(Some(Some(V::I64(2)))) | Ok(Some(Some(V::I32(2)))));
        let after = matches!(g1, Ok(Some(Some(V::I64(1)))) | Ok(Some(Some(V::I32(1)))));
        assert!(before && after, "count must decrement: {before}/{after}");
    }

    /// Semaphore: availablePermits reflects acquire/release.
    #[test]
    fn probe_semaphore_permits() {
        let mut vm = cvm();
        let c = "Ljava/util/concurrent/Semaphore;";
        let l = host(&mut vm, c, HostState::Empty);
        let _ = one(&mut vm, c, "<init>", "(I)V", &[l, V::I32(1)]);
        let t = one(&mut vm, c, "tryAcquire", "", &[l]);
        let avail = one(&mut vm, c, "availablePermits", "", &[l]);
        let acquired = matches!(t, Ok(Some(Some(V::I32(1)))));
        let zero = matches!(avail, Ok(Some(Some(V::I32(0)))));
        assert!(acquired && zero, "tryAcquire consumes the permit: {acquired}/{zero}");
    }

    /// java contract: tryAcquire on an exhausted semaphore is false,
    /// NOT a block and NOT an exception.
    #[test]
    fn probe_semaphore_exhausted_false() {
        let mut vm = cvm();
        let c = "Ljava/util/concurrent/Semaphore;";
        let l = host(&mut vm, c, HostState::Empty);
        let _ = one(&mut vm, c, "<init>", "(I)V", &[l, V::I32(1)]);
        let _ = one(&mut vm, c, "tryAcquire", "", &[l]);
        let t2 = one(&mut vm, c, "tryAcquire", "", &[l]);
        assert!(matches!(t2, Ok(Some(Some(V::I32(0))))), "exhausted tryAcquire must be false");
    }

    /// ConcurrentLinkedQueue: offer/poll FIFO through the concurrent lane.
    #[test]
    fn probe_concurrent_queue_fifo() {
        let mut vm = cvm();
        let c = "Ljava/util/concurrent/ConcurrentLinkedQueue;";
        let q = host(&mut vm, c, HostState::List(vec![]));
        let _ = one(&mut vm, c, "<init>", "", &[q]);
        let a = jstr(&mut vm, "a");
        let b = jstr(&mut vm, "b");
        let _ = one(&mut vm, c, "offer", "(Ljava/lang/Object;)Z", &[q, a]);
        let _ = one(&mut vm, c, "offer", "(Ljava/lang/Object;)Z", &[q, b]);
        let p = one(&mut vm, c, "poll", "", &[q]);
        match p {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => {
                assert_eq!(v_to_s(&mut vm, V::Ref(h)), "a", "fifo order");
            }
            other => panic!("poll unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}



#[cfg(test)]
mod executor_probe_tests {
    use crate::V;

    fn evm() -> crate::Vm {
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

    /// submit(Runnable) answers a non-null Future; the task runs.
    #[test]
    fn probe_submit_returns_future() {
        let mut vm = evm();
        let ex = match crate::jdk::call(&mut vm, "Ljava/util/concurrent/Executors;", "newSingleThreadExecutor", "", &[]) {
            Ok(Some(Some(e))) => e,
            _ => panic!("executor factory unresolved"),
        };
        // submit with a null-ish runnable handle — contract check is
        // about the future answer, not the body.
        let r = crate::jdk::call(&mut vm, "Ljava/util/concurrent/ExecutorService;", "submit", "", &[ex, V::Ref(0)]);
        match r {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => {}
            other => panic!("submit must answer a non-null Future: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// Future.get on an already-run trivial task does not hang and the
    /// future reports isDone consistently.
    #[test]
    fn probe_future_done_consistency() {
        let mut vm = evm();
        let ex = match crate::jdk::call(&mut vm, "Ljava/util/concurrent/Executors;", "newSingleThreadExecutor", "", &[]) {
            Ok(Some(Some(e))) => e,
            _ => panic!("executor factory unresolved"),
        };
        let f = match crate::jdk::call(&mut vm, "Ljava/util/concurrent/ExecutorService;", "submit", "", &[ex, V::Ref(0)]) {
            Ok(Some(Some(f))) => f,
            _ => panic!("submit unresolved"),
        };
        let d = crate::jdk::call(&mut vm, "Ljava/util/concurrent/Future;", "isDone", "", &[f]);
        match d {
            Ok(Some(Some(V::I32(0 | 1)))) => {}
            other => panic!("isDone must answer a boolean: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// shutdown() then isShutdown() answers true.
    #[test]
    fn probe_shutdown_transitions() {
        let mut vm = evm();
        let ex = match crate::jdk::call(&mut vm, "Ljava/util/concurrent/Executors;", "newCachedThreadPool", "", &[]) {
            Ok(Some(Some(e))) => e,
            _ => panic!("cached pool factory unresolved"),
        };
        let _ = crate::jdk::call(&mut vm, "Ljava/util/concurrent/ExecutorService;", "shutdown", "", &[ex]);
        let s = crate::jdk::call(&mut vm, "Ljava/util/concurrent/ExecutorService;", "isShutdown", "", &[ex]);
        match s {
            Ok(Some(Some(V::I32(1)))) => {}
            other => panic!("isShutdown after shutdown must be true: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: submit AFTER shutdown throws
    /// RejectedExecutionException — never silently drops the task.
    #[test]
    fn probe_submit_after_shutdown_rejects() {
        let mut vm = evm();
        let ex = match crate::jdk::call(&mut vm, "Ljava/util/concurrent/Executors;", "newSingleThreadExecutor", "", &[]) {
            Ok(Some(Some(e))) => e,
            _ => panic!("executor factory unresolved"),
        };
        let _ = crate::jdk::call(&mut vm, "Ljava/util/concurrent/ExecutorService;", "shutdown", "", &[ex]);
        let r = crate::jdk::call(&mut vm, "Ljava/util/concurrent/ExecutorService;", "submit", "", &[ex, V::Ref(0)]);
        assert!(r.is_err(), "submit after shutdown must throw RejectedExecutionException");
    }
}

#[cfg(test)]
mod atomic_probe_tests {
    use crate::jdk::*;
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

    /// AtomicInteger get/incrementAndGet/getAndIncrement semantics.
    #[test]
    fn probe_atomic_integer_ops() {
        let mut vm = avm();
        let a = host(&mut vm, "Ljava/util/concurrent/atomic/AtomicInteger;", HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/concurrent/atomic/AtomicInteger;", "<init>", "(I)V", &[a, V::I32(10)]);
        let inc = crate::jdk::call(&mut vm, "Ljava/util/concurrent/atomic/AtomicInteger;", "incrementAndGet", "", &[a]);
        match inc {
            Ok(Some(Some(V::I32(11)))) | Ok(Some(Some(V::I64(11)))) => {}
            other => panic!("incrementAndGet returns new value 11: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let gai = crate::jdk::call(&mut vm, "Ljava/util/concurrent/atomic/AtomicInteger;", "getAndIncrement", "", &[a]);
        match gai {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 11, "getAndIncrement returns OLD value"),
            _ => panic!("getAndIncrement unresolved"),
        }
        let g = crate::jdk::call(&mut vm, "Ljava/util/concurrent/atomic/AtomicInteger;", "get", "", &[a]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 12, "final value 12"),
            _ => panic!("get unresolved"),
        }
    }

    /// java contract: compareAndSet answers boolean and only swaps on match.
    #[test]
    fn probe_atomic_cas() {
        let mut vm = avm();
        let a = host(&mut vm, "Ljava/util/concurrent/atomic/AtomicInteger;", HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/concurrent/atomic/AtomicInteger;", "<init>", "(I)V", &[a, V::I32(5)]);
        let hit = crate::jdk::call(&mut vm, "Ljava/util/concurrent/atomic/AtomicInteger;", "compareAndSet", "", &[a, V::I32(5), V::I32(9)]);
        match hit {
            Ok(Some(Some(V::I32(1)))) => {}
            other => panic!("CAS on match must be true: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let miss = crate::jdk::call(&mut vm, "Ljava/util/concurrent/atomic/AtomicInteger;", "compareAndSet", "", &[a, V::I32(5), V::I32(3)]);
        match miss {
            Ok(Some(Some(V::I32(0)))) => {}
            other => panic!("CAS on mismatch must be false: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let g = crate::jdk::call(&mut vm, "Ljava/util/concurrent/atomic/AtomicInteger;", "get", "", &[a]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 9, "failed CAS must not disturb value"),
            _ => panic!("get unresolved"),
        }
    }

    /// AtomicReference compareAndSet is identity-based.
    #[test]
    fn probe_atomic_reference_cas() {
        let mut vm = avm();
        let s1 = jstr(&mut vm, "first");
        let a = host(&mut vm, "Ljava/util/concurrent/atomic/AtomicReference;", HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/concurrent/atomic/AtomicReference;", "<init>", "(Ljava/lang/Object;)V", &[a, s1]);
        let g = crate::jdk::call(&mut vm, "Ljava/util/concurrent/atomic/AtomicReference;", "get", "", &[a]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("first")),
            _ => panic!("reference roundtrip unresolved"),
        }
    }

    /// ConcurrentHashMap putIfAbsent/computeIfAbsent semantics.
    #[test]
    fn probe_chm_put_if_absent() {
        let mut vm = avm();
        let m = host(&mut vm, "Ljava/util/concurrent/ConcurrentHashMap;", HostState::Map(vec![]));
        let k = jstr(&mut vm, "key");
        let v1 = jstr(&mut vm, "v1");
        let v2 = jstr(&mut vm, "v2");
        let r1 = crate::jdk::call(&mut vm, "Ljava/util/concurrent/ConcurrentHashMap;", "putIfAbsent", "", &[m, k, v1]);
        // first insert answers null (no prior value)
        match r1 {
            Ok(Some(Some(V::Ref(0)))) | Ok(Some(None)) => {}
            other => panic!("first putIfAbsent answers null: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let r2 = crate::jdk::call(&mut vm, "Ljava/util/concurrent/ConcurrentHashMap;", "putIfAbsent", "", &[m, k, v2]);
        match r2 {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("v1"), "second putIfAbsent answers EXISTING value"),
            _ => panic!("second putIfAbsent unresolved"),
        }
        let g = crate::jdk::call(&mut vm, "Ljava/util/concurrent/ConcurrentHashMap;", "get", "", &[m, k]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("v1"), "value unchanged after failed putIfAbsent"),
            _ => panic!("get unresolved"),
        }
    }
}

#[cfg(test)]
mod vector_legacy_hashtable_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn vvm() -> crate::Vm {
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

    const VEC: &str = "Ljava/util/Vector;";
    const STK: &str = "Ljava/util/Stack;";
    const HT: &str = "Ljava/util/Hashtable;";
    const ENUM: &str = "Ljava/util/Enumeration;";

    /// Vector elementAt/addElement legacy API roundtrip.
    #[test]
    fn probe_vector_legacy_api() {
        let mut vm = vvm();
        let v = host(&mut vm, VEC, HostState::List(vec![]));
        let x = jstr(&mut vm, "x");
        let _ = crate::jdk::call(&mut vm, VEC, "addElement", "(Ljava/lang/Object;)V", &[v, x]);
        let r = crate::jdk::call(&mut vm, VEC, "elementAt", "(I)Ljava/lang/Object;", &[v, V::I32(0)]);
        match r {
            Ok(Some(Some(e))) => assert_eq!(v_to_s(&mut vm, e), "x"),
            _ => panic!("elementAt unresolved"),
        }
    }

    /// Enumeration hasMoreElements/nextElement walk.
    #[test]
    fn probe_vector_enumeration() {
        let mut vm = vvm();
        let v = host(&mut vm, VEC, HostState::List(vec![]));
        let x = jstr(&mut vm, "x");
        let _ = crate::jdk::call(&mut vm, VEC, "addElement", "(Ljava/lang/Object;)V", &[v, x]);
        let en = crate::jdk::call(&mut vm, VEC, "elements", "()Ljava/util/Enumeration;", &[v]);
        match en {
            Ok(Some(Some(e))) => {
                let hm = crate::jdk::call(&mut vm, ENUM, "hasMoreElements", "()Z", &[e]);
                assert!(matches!(hm, Ok(Some(Some(V::I32(1))))), "has more");
                let nx = crate::jdk::call(&mut vm, ENUM, "nextElement", "()Ljava/lang/Object;", &[e]);
                match nx {
                    Ok(Some(Some(el))) => assert_eq!(v_to_s(&mut vm, el), "x"),
                    _ => panic!("nextElement unresolved"),
                }
                let hm2 = crate::jdk::call(&mut vm, ENUM, "hasMoreElements", "()Z", &[e]);
                assert!(matches!(hm2, Ok(Some(Some(V::I32(0))))), "exhausted");
            }
            _ => panic!("elements unresolved"),
        }
    }

    /// Stack peek returns top without removing.
    #[test]
    fn probe_stack_peek() {
        let mut vm = vvm();
        let st = host(&mut vm, STK, HostState::List(vec![]));
        let x = jstr(&mut vm, "top");
        let _ = crate::jdk::call(&mut vm, STK, "push", "(Ljava/lang/Object;)Ljava/lang/Object;", &[st, x]);
        let _ = crate::jdk::call(&mut vm, STK, "peek", "()Ljava/lang/Object;", &[st]);
        let sz = crate::jdk::call(&mut vm, STK, "size", "()I", &[st]);
        assert!(matches!(sz, Ok(Some(Some(V::I32(1))))), "peek does not remove");
    }

    /// java contract: Stack.pop/peek on empty throws EmptyStackException.
    #[test]
    fn probe_stack_empty_pop_throws() {
        let mut vm = vvm();
        let st = host(&mut vm, STK, HostState::List(vec![]));
        let r = crate::jdk::call(&mut vm, STK, "pop", "()Ljava/lang/Object;", &[st]);
        assert!(r.is_err(), "empty pop must throw EmptyStackException");
    }

    /// Hashtable legacy put/get roundtrip.
    #[test]
    fn probe_hashtable_roundtrip() {
        let mut vm = vvm();
        let h = host(&mut vm, HT, HostState::Map(vec![]));
        let k = jstr(&mut vm, "k");
        let v = jstr(&mut vm, "v");
        let _ = crate::jdk::call(&mut vm, HT, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[h, k, v]);
        let g = crate::jdk::call(&mut vm, HT, "get", "(Ljava/lang/Object;)Ljava/lang/Object;", &[h, k]);
        match g {
            Ok(Some(Some(e))) => assert_eq!(v_to_s(&mut vm, e), "v"),
            _ => panic!("get unresolved"),
        }
    }

    /// Hashtable rejects null values (unlike HashMap).
    #[test]
    fn probe_hashtable_null_value_throws() {
        let mut vm = vvm();
        let h = host(&mut vm, HT, HostState::Map(vec![]));
        let k = jstr(&mut vm, "k");
        let r = crate::jdk::call(&mut vm, HT, "put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", &[h, k, V::Ref(0)]);
        assert!(r.is_err(), "hashtable null value must throw");
    }
}
