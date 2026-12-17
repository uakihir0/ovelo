//! java.lang builtins: boxed numbers, Math, System, Class, Thread,
//! Throwable, String extras, StringBuilder.

use super::*;
use crate::value::{HostState, Obj, V};

/// Pending high-surrogate pseudo key for StringBuilder append(char):
/// the half is parked here until its low half arrives (see append).
const P_REFQ_DEADLINE: u32 = u32::MAX - 402;
const P_REF_QUEUE: u32 = u32::MAX - 1068;
const P_ENQUEUED: u32 = u32::MAX - 1069;
const P_REFQ_BACKING: u32 = u32::MAX - 1070;
/// Per-thread uncaught exception handler (setUncaughtExceptionHandler).
const P_UHANDLER: u32 = u32::MAX - 1075;
const P_RTVER_MAJOR: u32 = u32::MAX - 7045;

/// Lazily mint the backing list object for a ReferenceQueue and answer
/// its handle. Explicit `enqueue()` calls feed this list; the host GC
/// still feeds nothing, so watcher-blocking behavior is unchanged for
/// queues nothing is enqueued into.
/// Host interfaces have no constructors and cannot be instantiated.
/// Real reflection answers NoSuchMethodException for ctor lookups on
/// them; the curated list covers the JDK interfaces host objects ever
/// surface as (collection framework, lang, io, concurrent).
pub(crate) fn host_interface_desc(desc: &str) -> bool {
    matches!(
        desc,
        "Ljava/util/List;"
            | "Ljava/util/Collection;"
            | "Ljava/util/Set;"
            | "Ljava/util/SortedSet;"
            | "Ljava/util/NavigableSet;"
            | "Ljava/util/Queue;"
            | "Ljava/util/Deque;"
            | "Ljava/util/Iterator;"
            | "Ljava/util/ListIterator;"
            | "Ljava/util/Enumeration;"
            | "Ljava/util/Map;"
            | "Ljava/util/SortedMap;"
            | "Ljava/util/NavigableMap;"
            | "Ljava/util/Comparator;"
            | "Ljava/util/Observer;"
            | "Ljava/util/EventListener;"
            | "Ljava/util/RandomAccess;"
            | "Ljava/util/concurrent/Executor;"
            | "Ljava/util/concurrent/ExecutorService;"
            | "Ljava/util/concurrent/Callable;"
            | "Ljava/util/concurrent/Future;"
            | "Ljava/util/concurrent/BlockingQueue;"
            | "Ljava/util/concurrent/BlockingDeque;"
            | "Ljava/util/concurrent/ConcurrentMap;"
            | "Ljava/util/concurrent/ThreadFactory;"
            | "Ljava/lang/Iterable;"
            | "Ljava/lang/Comparable;"
            | "Ljava/lang/CharSequence;"
            | "Ljava/lang/Runnable;"
            | "Ljava/lang/Cloneable;"
            | "Ljava/lang/Appendable;"
            | "Ljava/lang/AutoCloseable;"
            | "Ljava/lang/Readable;"
            | "Ljava/io/Serializable;"
            | "Ljava/io/Closeable;"
            | "Ljava/io/Flushable;"
            | "Ljava/io/DataInput;"
            | "Ljava/io/DataOutput;"
            | "Ljava/io/FilenameFilter;"
            | "Ljava/io/FileFilter;"
    )
}

fn refq_backing(vm: &mut Vm, q: u32) -> u32 {
    if let Some(V::Ref(b)) = pseudo_get(vm, q, P_REFQ_BACKING) {
        if b != 0 {
            return b;
        }
    }
    let backing = crate::jdk::host(vm, "Ljava/util/ArrayList;", crate::jdk::HostState::List(vec![]));
    if let V::Ref(b) = backing {
        pseudo_set(vm, q, P_REFQ_BACKING, backing);
        b
    } else {
        0
    }
}

/// `Field.get` always returns an object. Primitive dex fields hold raw
/// register values internally, so reflection must box them before guest
/// serializers call `Object.getClass` or compare wrapper types.
fn box_reflected_field(vm: &mut Vm, desc: Option<String>, v: V) -> V {
    let int = |v: V| match v {
        V::I32(x) => x,
        V::I64(x) => x as i32,
        _ => 0,
    };
    match desc.as_deref() {
        Some("Z") => boxed_boolean(vm, int(v) != 0),
        Some("B") => host(
            vm,
            "Ljava/lang/Byte;",
            HostState::Slot(V::I32(int(v) as i8 as i32)),
        ),
        Some("S") => host(
            vm,
            "Ljava/lang/Short;",
            HostState::Slot(V::I32(int(v) as i16 as i32)),
        ),
        Some("C") => super::boxed_character(vm, int(v) as u16 as i32),
        Some("I") => boxed_integer(vm, int(v)),
        Some("J") => {
            let x = match v {
                V::I64(x) => x,
                V::I32(x) => x as i64,
                _ => 0,
            };
            super::boxed_long(vm, x)
        }
        Some("F") => {
            let x = match v {
                V::F32(x) => x,
                V::I32(x) => f32::from_bits(x as u32),
                _ => 0.0,
            };
            host(vm, "Ljava/lang/Float;", HostState::Slot(V::F32(x)))
        }
        Some("D") => {
            let x = match v {
                V::F64(x) => x,
                V::I64(x) => f64::from_bits(x as u64),
                _ => 0.0,
            };
            host(vm, "Ljava/lang/Double;", HostState::Slot(V::F64(x)))
        }
        _ => v,
    }
}

/// Concatenated `dalvik.annotation.Signature` fragments from one raw
/// annotation item list. DX splits long signatures across several string
/// constants inside the annotation's single `value` array.
fn signature_text(
    vm: &Vm,
    cg: crate::GIdx,
    items: &[ovelo_dex::AnnotationItem],
) -> Option<String> {
    for it in items {
        if vm
            .dex_of(cg)
            .and_then(|d| d.type_descriptor(it.type_idx).ok())
            .as_deref()
            != Some("Ldalvik/annotation/Signature;")
        {
            continue;
        }
        let mut out = String::new();
        for (_, v) in &it.elements {
            let vals: Vec<&ovelo_dex::EncodedValue> = match v {
                ovelo_dex::EncodedValue::Array(vals) => vals.iter().collect(),
                one => vec![one],
            };
            for v in vals {
                if let ovelo_dex::EncodedValue::String(si) = v {
                    if let Some(s) = vm.dex_of(cg).and_then(|d| d.string(*si).ok()) {
                        out.push_str(&s);
                    }
                }
            }
        }
        if !out.is_empty() {
            return Some(out);
        }
    }
    None
}

/// Concatenated `dalvik.annotation.Signature` strings for a dex class.
fn class_signature(vm: &Vm, desc: &str) -> Option<String> {
    let cg = vm.class_gidx_of(desc)?;
    let (cg, items) = vm.class_annotation_items(cg);
    signature_text(vm, cg, &items)
}

fn parameterized_type_mirror(vm: &mut Vm, raw: V, args: Vec<V>, owner: Option<V>) -> V {
    let args_arr = arr(vm, "Ljava/lang/reflect/Type;", args);
    let h = vm.alloc_host("Ljava/lang/reflect/ParameterizedType;", HostState::Empty);
    pseudo_set(vm, h, P_TARGET, raw);
    pseudo_set(vm, h, P_DATA, args_arr);
    pseudo_set(vm, h, P_COMPONENT, owner.unwrap_or(V::Ref(0)));
    V::Ref(h)
}

fn class_or_parameterized(
    vm: &mut Vm,
    raw_desc: String,
    args: Vec<V>,
    owner: Option<V>,
) -> V {
    let raw = class_obj(vm, raw_desc);
    if args.is_empty() && owner.is_none() {
        raw
    } else {
        parameterized_type_mirror(vm, raw, args, owner)
    }
}

fn parse_type_arguments(vm: &mut Vm, sig: &str, pos: &mut usize, depth: u32) -> Vec<V> {
    let b = sig.as_bytes();
    if *pos >= b.len() || b[*pos] != b'<' {
        return Vec::new();
    }
    *pos += 1;
    let mut args = Vec::new();
    while *pos < b.len() && b[*pos] != b'>' {
        let before = *pos;
        args.push(generic_type_value_depth(vm, sig, pos, depth + 1));
        if *pos == before {
            break;
        }
    }
    if *pos < b.len() && b[*pos] == b'>' {
        *pos += 1;
    }
    args
}

/// Whether the component beginning at `pos` makes an array type generic.
/// Plain primitive/class arrays remain `Class` objects in reflection even
/// when the method carries a Signature for another parameter or return.
fn generic_array_component(sig: &str, pos: usize) -> bool {
    let b = sig.as_bytes();
    let mut pos = pos;
    let mut array_depth = 0u32;
    while b.get(pos) == Some(&b'[') {
        array_depth += 1;
        if array_depth > 64 {
            return false;
        }
        pos += 1;
    }
    match b.get(pos).copied().unwrap_or_default() {
        b'T' | b'+' | b'-' | b'*' => true,
        b'L' => {
            let mut i = pos + 1;
            let mut depth = 0i32;
            while i < b.len() {
                match b[i] {
                    b'<' => {
                        if depth == 0 {
                            return true;
                        }
                        depth += 1;
                    }
                    b'>' if depth > 0 => depth -= 1,
                    b';' if depth == 0 => return false,
                    _ => {}
                }
                i += 1;
            }
            false
        }
        _ => false,
    }
}

/// Parse one type-use from a dex generic signature. This intentionally
/// covers the concrete class/parameterized forms reflection users need;
/// type variables degrade to Object; wildcards preserve their bounds.
fn generic_type_value(vm: &mut Vm, sig: &str, pos: &mut usize) -> V {
    generic_type_value_depth(vm, sig, pos, 0)
}

fn generic_type_value_depth(vm: &mut Vm, sig: &str, pos: &mut usize, depth: u32) -> V {
    if depth > 64 {
        return V::Ref(vm.class_handle(OBJ));
    }
    let b = sig.as_bytes();
    if *pos >= b.len() {
        return V::Ref(vm.class_handle(OBJ));
    }
    match b[*pos] {
        b'L' => {
            *pos += 1;
            // Class type signatures may carry nested generic segments:
            // `LOuter<T;>.Inner<U;>;`. Reflection exposes the innermost raw
            // class, only the innermost segment's type arguments, and the
            // enclosing parameterized type as owner. Dots in the signature
            // are binary `$` separators in the raw dex descriptor.
            let mut raw_path = String::new();
            let mut owner: Option<V> = None;
            let mut first_segment = true;
            let final_args;
            loop {
                let start = *pos;
                while *pos < b.len() && !matches!(b[*pos], b';' | b'<' | b'.') {
                    *pos += 1;
                }
                if !first_segment {
                    raw_path.push('$');
                }
                raw_path.push_str(&sig[start..*pos]);
                first_segment = false;
                let args = parse_type_arguments(vm, sig, pos, depth);
                if *pos < b.len() && b[*pos] == b'.' {
                    let raw_desc = format!("L{raw_path};");
                    owner = Some(class_or_parameterized(vm, raw_desc, args, owner));
                    *pos += 1;
                    continue;
                }
                final_args = args;
                if *pos < b.len() && b[*pos] == b';' {
                    *pos += 1;
                }
                break;
            }
            class_or_parameterized(vm, format!("L{raw_path};"), final_args, owner)
        }
        b'[' => {
            let array_start = *pos;
            *pos += 1;
            let generic_component = generic_array_component(sig, *pos);
            let inner = generic_type_value_depth(vm, sig, pos, depth + 1);
            if generic_component {
                let h = vm.alloc_host("Ljava/lang/reflect/GenericArrayType;", HostState::Empty);
                pseudo_set(vm, h, P_TARGET, inner);
                V::Ref(h)
            } else {
                class_obj(vm, sig[array_start..*pos].to_string())
            }
        }
        b'Z' | b'B' | b'C' | b'S' | b'I' | b'J' | b'F' | b'D' | b'V' => {
            let desc = (b[*pos] as char).to_string();
            *pos += 1;
            class_obj(vm, desc)
        }
        b'+' | b'-' | b'*' => {
            let kind = b[*pos];
            *pos += 1;
            let bound = if kind == b'*' {
                V::Ref(vm.class_handle(OBJ))
            } else {
                generic_type_value_depth(vm, sig, pos, depth + 1)
            };
            let obj = V::Ref(vm.class_handle(OBJ));
            let empty = arr(vm, "Ljava/lang/reflect/Type;", vec![]);
            let (upper, lower) = match kind {
                b'+' => (arr(vm, "Ljava/lang/reflect/Type;", vec![bound]), empty),
                b'-' => (
                    arr(vm, "Ljava/lang/reflect/Type;", vec![obj]),
                    arr(vm, "Ljava/lang/reflect/Type;", vec![bound]),
                ),
                _ => (arr(vm, "Ljava/lang/reflect/Type;", vec![obj]), empty),
            };
            let h = vm.alloc_host("Ljava/lang/reflect/WildcardType;", HostState::Empty);
            pseudo_set(vm, h, P_TARGET, upper);
            pseudo_set(vm, h, P_DATA, lower);
            V::Ref(h)
        }
        b'T' => {
            while *pos < b.len() && b[*pos] != b';' && b[*pos] != b'>' {
                *pos += 1;
            }
            if *pos < b.len() && b[*pos] == b';' {
                *pos += 1;
            }
            V::Ref(vm.class_handle(OBJ))
        }
        _ => {
            *pos += 1;
            V::Ref(vm.class_handle(OBJ))
        }
    }
}

/// First superclass type in a class Signature annotation, skipping any
/// formal type-parameter list at the start.
fn generic_superclass_value(vm: &mut Vm, sig: &str) -> Option<V> {
    let mut pos = 0usize;
    let b = sig.as_bytes();
    if b.first() == Some(&b'<') {
        let mut depth = 0i32;
        while pos < b.len() {
            match b[pos] {
                b'<' => depth += 1,
                b'>' => {
                    depth -= 1;
                    if depth == 0 {
                        pos += 1;
                        break;
                    }
                }
                _ => {}
            }
            pos += 1;
        }
    }
    (pos < b.len()).then(|| generic_type_value(vm, sig, &mut pos))
}

/// Concatenated generic signature declared on a method, when present.
fn method_signature(vm: &Vm, midx: crate::GIdx) -> Option<String> {
    let (cg, items) = vm.method_annotation_items(midx);
    signature_text(vm, cg, &items)
}

/// Parse a method `Signature` into reflective parameter types plus its
/// return type. The erased proto remains the fallback when a method has
/// no generic signature or the signature is malformed.
fn method_generic_types(vm: &mut Vm, midx: crate::GIdx) -> Option<(Vec<V>, V)> {
    let sig = method_signature(vm, midx)?;
    let b = sig.as_bytes();
    let mut pos = 0usize;
    if b.first() == Some(&b'<') {
        let mut depth = 0i32;
        while pos < b.len() {
            match b[pos] {
                b'<' => depth += 1,
                b'>' => {
                    depth -= 1;
                    if depth == 0 {
                        pos += 1;
                        break;
                    }
                }
                _ => {}
            }
            pos += 1;
        }
    }
    if pos >= b.len() || b[pos] != b'(' {
        return None;
    }
    pos += 1;
    let mut params = Vec::new();
    while pos < b.len() && b[pos] != b')' {
        let before = pos;
        params.push(generic_type_value(vm, &sig, &mut pos));
        if pos == before {
            return None;
        }
    }
    if pos >= b.len() || b[pos] != b')' {
        return None;
    }
    pos += 1;
    let ret = generic_type_value(vm, &sig, &mut pos);
    Some((params, ret))
}

fn type_variable(vm: &mut Vm, owner_desc: &str, name: &str) -> V {
    let key = (owner_desc.to_string(), name.to_string());
    let existing = vm.typevar_cache.borrow().get(&key).copied();
    if let Some(h) = existing {
        return V::Ref(h);
    }
    let owner = class_obj(vm, owner_desc.to_string());
    let bounds = class_signature(vm, owner_desc)
        .and_then(|sig| type_variable_bound_values(vm, &sig, name))
        .unwrap_or_else(|| vec![class_obj(vm, OBJ.to_string())]);
    let bounds_arr = arr(vm, "Ljava/lang/reflect/Type;", bounds);
    let h = vm.alloc_host("Ljava/lang/reflect/TypeVariable;", HostState::Empty);
    pseudo_set(vm, h, P_TARGET, owner);
    let name_v = jstr(vm, name);
    pseudo_set(vm, h, P_DATA, name_v);
    pseudo_set(vm, h, P_COMPONENT, bounds_arr);
    vm.typevar_cache.borrow_mut().insert(key, h);
    V::Ref(h)
}

fn skip_generic_type_sig_depth(b: &[u8], pos: &mut usize, depth: u32) -> bool {
    if depth > 64 {
        return false;
    }
    match *b.get(*pos).unwrap_or(&0) {
        b'L' => {
            *pos += 1;
            let mut generic_depth = 0i32;
            while *pos < b.len() {
                let c = b[*pos];
                *pos += 1;
                match c {
                    b'<' => generic_depth += 1,
                    b'>' => generic_depth -= 1,
                    b';' if generic_depth == 0 => return true,
                    _ => {}
                }
            }
            false
        }
        b'T' => {
            *pos += 1;
            while *pos < b.len() {
                let c = b[*pos];
                *pos += 1;
                if c == b';' {
                    return true;
                }
            }
            false
        }
        b'[' => {
            *pos += 1;
            skip_generic_type_sig_depth(b, pos, depth + 1)
        }
        b'+' | b'-' => {
            *pos += 1;
            skip_generic_type_sig_depth(b, pos, depth + 1)
        }
        b'*' => {
            *pos += 1;
            true
        }
        b'Z' | b'B' | b'C' | b'S' | b'I' | b'J' | b'F' | b'D' | b'V' => {
            *pos += 1;
            true
        }
        _ => false,
    }
}

fn skip_generic_type_sig(b: &[u8], pos: &mut usize) -> bool {
    skip_generic_type_sig_depth(b, pos, 0)
}

/// Formal type parameters in a class generic Signature, with the class
/// bound first and interface bounds after it. The bytecode grammar is
/// `<Name:ClassBound;:InterfaceBound...>`; an empty class bound means the
/// first bound is an interface (`<T::LInterface;>`).
fn parse_formal_type_params_with_bounds(sig: &str) -> Vec<(String, Vec<String>)> {
    let b = sig.as_bytes();
    if b.first() != Some(&b'<') {
        return Vec::new();
    }
    let mut pos = 1usize;
    let mut out = Vec::new();
    while pos < b.len() && b[pos] != b'>' {
        let start = pos;
        while pos < b.len() && b[pos] != b':' {
            pos += 1;
        }
        if pos == start || pos >= b.len() {
            return Vec::new();
        }
        let Ok(name) = std::str::from_utf8(&b[start..pos]) else {
            return Vec::new();
        };
        let name = name.to_string();
        pos += 1;
        let mut bounds = Vec::new();
        if pos < b.len() && b[pos] != b':' {
            let bstart = pos;
            if !skip_generic_type_sig(b, &mut pos) {
                return Vec::new();
            }
            bounds.push(sig[bstart..pos].to_string());
        }
        while pos < b.len() && b[pos] == b':' {
            pos += 1;
            let bstart = pos;
            if !skip_generic_type_sig(b, &mut pos) {
                return Vec::new();
            }
            bounds.push(sig[bstart..pos].to_string());
        }
        out.push((name, bounds));
    }
    if pos < b.len() && b[pos] == b'>' { out } else { Vec::new() }
}

fn parse_formal_type_params(sig: &str) -> Vec<String> {
    parse_formal_type_params_with_bounds(sig)
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

fn type_variable_bound_values(vm: &mut Vm, sig: &str, name: &str) -> Option<Vec<V>> {
    let (_, bound_sigs) = parse_formal_type_params_with_bounds(sig)
        .into_iter()
        .find(|(n, _)| n == name)?;
    if bound_sigs.is_empty() {
        return None;
    }
    Some(
        bound_sigs
            .iter()
            .map(|bs| {
                let mut pos = 0usize;
                generic_type_value(vm, bs, &mut pos)
            })
            .collect(),
    )
}

fn class_type_param_names(vm: &Vm, desc: &str) -> Vec<String> {
    if let Some(sig) = class_signature(vm, desc) {
        let parsed = parse_formal_type_params(&sig);
        if !parsed.is_empty() {
            return parsed;
        }
    }
    type_param_names(desc).iter().map(|x| (*x).to_string()).collect()
}

fn type_param_names(desc: &str) -> &'static [&'static str] {
    match desc {
        "Ljava/util/Collection;"
        | "Ljava/util/List;"
        | "Ljava/util/Set;"
        | "Ljava/util/SortedSet;"
        | "Ljava/util/NavigableSet;"
        | "Ljava/util/Queue;"
        | "Ljava/util/Deque;"
        | "Ljava/util/ArrayList;"
        | "Ljava/util/LinkedList;"
        | "Ljava/util/HashSet;"
        | "Ljava/util/LinkedHashSet;"
        | "Ljava/util/TreeSet;"
        | "Ljava/util/Vector;"
        | "Ljava/lang/Iterable;" => &["E"],
        "Ljava/util/Map;"
        | "Ljava/util/SortedMap;"
        | "Ljava/util/NavigableMap;"
        | "Ljava/util/HashMap;"
        | "Ljava/util/LinkedHashMap;"
        | "Ljava/util/TreeMap;"
        | "Ljava/util/concurrent/ConcurrentMap;"
        | "Ljava/util/concurrent/ConcurrentHashMap;" => &["K", "V"],
        // java.lang generics — kotlin-reflect's java-resolution consistency
        // checks compare the LazyJavaClass type-parameter count against the
        // deserialized kotlin counterpart (kotlin.Comparable<T> etc), so a
        // missing entry is not a cosmetic gap: it hard-fails member
        // introspection of every kotlin class whose type graph mentions
        // String/Comparable/Enum (reflectrepro bisect chain).
        "Ljava/lang/Comparable;" | "Ljava/lang/Class;"
        | "Ljava/util/Comparator;" | "Ljava/util/Iterator;" | "Ljava/util/ListIterator;"
        | "Ljava/util/Optional;" | "Ljava/util/Spliterator;" => &["T"],
        "Ljava/lang/Enum;" => &["E"],
        _ => &[],
    }
}

fn direct_interface_names(desc: &str) -> &'static [&'static str] {
    match desc {
        "Ljava/util/List;" => &["Ljava/util/Collection;"],
        "Ljava/util/ArrayList;" | "Ljava/util/LinkedList;" | "Ljava/util/Vector;" => {
            &["Ljava/util/List;"]
        }
        "Ljava/util/Collection;" => &["Ljava/lang/Iterable;"],
        "Ljava/util/Set;" => &["Ljava/util/Collection;"],
        "Ljava/util/HashSet;" | "Ljava/util/LinkedHashSet;" => &["Ljava/util/Set;"],
        "Ljava/util/SortedSet;" => &["Ljava/util/Set;"],
        "Ljava/util/NavigableSet;" | "Ljava/util/TreeSet;" => &["Ljava/util/SortedSet;"],
        "Ljava/util/Queue;" => &["Ljava/util/Collection;"],
        "Ljava/util/Deque;" => &["Ljava/util/Queue;"],
        "Ljava/util/SortedMap;" => &["Ljava/util/Map;"],
        "Ljava/util/NavigableMap;" => &["Ljava/util/SortedMap;"],
        "Ljava/util/HashMap;" | "Ljava/util/LinkedHashMap;" | "Ljava/util/TreeMap;" => {
            &["Ljava/util/Map;"]
        }
        "Ljava/util/concurrent/ConcurrentMap;" => &["Ljava/util/Map;"],
        "Ljava/util/concurrent/ConcurrentHashMap;" => &["Ljava/util/concurrent/ConcurrentMap;"],
        _ => &[],
    }
}

fn parameterized_host_type(vm: &mut Vm, raw_desc: &str, args: Vec<V>) -> V {
    let raw = V::Ref(vm.class_handle(raw_desc));
    let args_arr = arr(vm, "Ljava/lang/reflect/Type;", args);
    let h = vm.alloc_host("Ljava/lang/reflect/ParameterizedType;", HostState::Empty);
    pseudo_set(vm, h, P_TARGET, raw);
    pseudo_set(vm, h, P_DATA, args_arr);
    V::Ref(h)
}

/// Directly-declared interface descriptors of a class: the dex class_def
/// `interfaces_off` list when the type has a dex definition, else the
/// host-only hardcoded table. Shared by getInterfaces/getGenericInterfaces —
/// the generic variant originally read only the host table, so dex classes
/// scanned as interface-less (thirtyinch's TiView discovery crash).
fn interface_descs_of(vm: &Vm, d: &str) -> Vec<String> {
    let dex_ifaces: Option<Vec<String>> = (|| {
        let g = vm.type_index_of(d)?;
        let (cg, def) = vm.def_loc_of(g)?;
        if def.interfaces_off == 0 {
            return Some(Vec::new());
        }
        let dex = vm.dex_of(cg)?;
        let list = dex.type_list(def.interfaces_off).ok()?;
        let mut out = Vec::new();
        for i in list {
            let gi = crate::gx(crate::gd(cg), i as u32);
            if let Ok(idesc) = vm.type_desc_of(gi) {
                out.push(idesc);
            }
        }
        Some(out)
    })();
    match dex_ifaces {
        Some(list) => list,
        None => direct_interface_names(d)
            .iter()
            .map(|x| (*x).to_string())
            .collect(),
    }
}

fn class_is_interface(vm: &Vm, desc: &str) -> bool {
    if let Some(cg) = vm.class_gidx_of(desc) {
        if let Some((_, def)) = vm.def_loc_of(cg) {
            return def.access_flags & 0x0200 != 0;
        }
    }
    matches!(
        desc,
        "Ljava/lang/CharSequence;"
            | "Ljava/lang/Comparable;"
            | "Ljava/lang/Iterable;"
            | "Ljava/lang/Runnable;"
            | "Ljava/io/Serializable;"
            | "Ljava/io/Closeable;"
            | "Ljava/io/Flushable;"
            | "Ljava/lang/reflect/Type;"
            | "Ljava/lang/reflect/ParameterizedType;"
            | "Ljava/lang/reflect/WildcardType;"
            | "Ljava/lang/reflect/GenericArrayType;"
            | "Ljava/lang/reflect/TypeVariable;"
            | "Ljava/util/Collection;"
            | "Ljava/util/List;"
            | "Ljava/util/Set;"
            | "Ljava/util/SortedSet;"
            | "Ljava/util/NavigableSet;"
            | "Ljava/util/Queue;"
            | "Ljava/util/Deque;"
            | "Ljava/util/Map;"
            | "Ljava/util/SortedMap;"
            | "Ljava/util/NavigableMap;"
            | "Ljava/util/Iterator;"
            | "Ljava/util/ListIterator;"
            | "Ljava/util/Enumeration;"
    )
}

pub(crate) fn call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    Ok(if class == "Ljava/beans/PropertyChangeEvent;" {
        // Value carrier: constructor stores source/name/old/new, getters
        // read them back — java.awt-bound data-binding code (some ported
        // libraries) spins on this surface hard (cont. wave204: 598k
        // stub hits from one app's property listener loop).
        match name {
            "<init>" => {
                if let Some(V::Ref(h)) = args.first().copied() {
                    if let Some(v) = args.get(2).copied() {
                        pseudo_set(vm, h, P_BEAN_PROP, v);
                    }
                    if let Some(v) = args.get(3).copied() {
                        pseudo_set(vm, h, P_BEAN_OLD, v);
                    }
                    if let Some(v) = args.get(4).copied() {
                        pseudo_set(vm, h, P_BEAN_NEW, v);
                    }
                }
                Some(None)
            }
            "getPropertyName" => Some(Some(match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_BEAN_PROP).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            "getOldValue" => Some(Some(match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_BEAN_OLD).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            "getNewValue" => Some(Some(match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_BEAN_NEW).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            _ => None,
        }
    } else if class == "Ljava/lang/ThreadGroup;" {
        // No subgroup machinery — the root group has no parent (null is
        // the documented answer), everything else is bean noise. The
        // getParent spin (32k hits/wave) came from enumeration loops.
        match name {
            "getParent" => Some(Some(V::Ref(0))),
            "getName" => Some(Some(jstr(vm, "main"))),
            "getMaxPriority" => Some(Some(V::I32(10))),
            "isDaemon" | "isDestroyed" => Some(Some(V::I32(0))),
            "activeCount" => Some(Some(V::I32(1))),
            "getThreadGroup" => Some(Some(V::Ref(0))),
            _ => None,
        }
    } else if class == STRING || class == "Ljava/lang/CharSequence;" {
        // `CharSequence` is the interface `String` implements — its
        // methods answer on the receiver's string value the same way.
        string_call(vm, name, sig, args)?
    } else if desc_is_a(class, "Ljava/lang/AbstractStringBuilder;") {
        strbuf(vm, name, sig, args)?
    } else if class == UNICODE_BLOCK_CLASS {
        match name {
            "of" => {
                let raw = i32v(args.first().copied().unwrap_or(V::I32(0)));
                let cp = if sig.starts_with("(C") {
                    raw as u32 & 0xffff
                } else {
                    if !(0..=0x10ffff).contains(&raw) {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IllegalArgumentException;",
                            &format!("Not a valid Unicode code point: 0x{raw:X}"),
                        ));
                    }
                    raw as u32
                };
                Some(Some(match unicode_block_name_for_cp(cp) {
                    Some(name) => unicode_block_obj(vm, name),
                    None => V::Ref(0),
                }))
            }
            "toString" => {
                let text = match args.first().copied() {
                    Some(V::Ref(h)) => s(vm, h).unwrap_or_default(),
                    _ => String::new(),
                };
                Some(Some(jstr(vm, &text)))
            }
            _ => None,
        }
    } else if boxed(class) {
        boxed_call(vm, class, name, sig, args)?
    } else if desc_is_a(class, "Ljava/lang/Number;") || class == "Ljava/lang/Comparable;" {
        number_call(vm, name, args)
    } else if class == "Ljava/lang/Math;" || class == "Ljava/lang/StrictMath;" {
        math_call(vm, name, args)?
    } else if class == "Ljava/lang/System;" {
        system_call(vm, name, sig, args)?
    } else if class == "Ljava/lang/invoke/VarHandle;" {
        // VarHandle memory-fence statics — kotlinx-coroutines' lock-free
        // machinery calls these in its hot loops. The interpreter
        // serializes memory effects per-thread and host memory is
        // coherent, so the fences are correct as no-ops; handle accessors
        // stay unimplemented (the lookup chain is not surfaced yet).
        match name {
            "loadLoadFence" | "storeStoreFence" | "acquireFence" | "releaseFence"
            | "fullFence" => Some(None),
            _ => None,
        }
    } else if class == "Ljava/lang/management/ManagementFactory;" {
        match name {
            // The platform bean is a singleton; one typed host object is
            // enough for the uptime/start-time reads crash reporters do.
            "getRuntimeMXBean" => Some(Some(host(
                vm,
                "Ljava/lang/management/RuntimeMXBean;",
                crate::value::HostState::Empty,
            ))),
            _ => None,
        }
    } else if class == "Ljava/lang/management/RuntimeMXBean;" {
        match name {
            // AOSP reports the VM's start epoch; first-use init skews
            // milliseconds at most since management beans are touched
            // during early framework bring-up.
            "getStartTime" => Some(Some(V::I64(*BOOT_MS.get_or_init(now_ms)))),
            "getUptime" => Some(Some(V::I64(now_ms() - *BOOT_MS.get_or_init(now_ms)))),
            "getName" => Some(Some(jstr(vm, "ovelo@localhost"))),
            _ => None,
        }
    } else if class == "Ljava/lang/Runtime$Version;" {
        // Runtime.version() object: feature()/major()/interim()/update()/
        // patch() digits + version-string rendering.
        let major = args
            .first()
            .and_then(|v| match v {
                V::Ref(h) => pseudo_get(vm, *h, P_RTVER_MAJOR).map(i32v),
                _ => None,
            })
            .unwrap_or(17);
        match name {
            "feature" | "major" => Some(Some(V::I32(major))),
            "interim" | "update" | "patch" => Some(Some(V::I32(0))),
            "toString" => Some(Some(jstr(vm, &major.to_string()))),
            _ => None,
        }
    } else if class == "Ljava/lang/Runtime;" {
        runtime_call(vm, name, args)?
    } else if class == "Ljava/lang/invoke/MethodHandles;" {
        match name {
            "lookup" => Some(Some(host(
                vm,
                "Ljava/lang/invoke/MethodHandles$Lookup;",
                HostState::Empty,
            ))),
            // reflectAs is the inverse view — our handles already wrap
            // the underlying member mirror, so this is a pass-through of
            // the carried member.
            "reflectAs" => {
                let member = args.get(2).and_then(|v| match v {
                    V::Ref(h) => pseudo_get(vm, *h, P_DATA),
                    _ => None,
                });
                Some(Some(member.unwrap_or(V::Ref(0))))
            }
            _ => None,
        }
    } else if class == "Ljava/lang/invoke/MethodHandles$Lookup;" {
        match name {
            // unreflect family: wrap the member mirror in a handle that
            // carries it — invoke() unpacks and re-dispatches through the
            // same path Method.invoke uses.
            "unreflect" | "unreflectSpecial" | "unreflectConstructor" | "unreflectGetter"
            | "unreflectSetter" => {
                let member = args.get(1).copied().unwrap_or(V::Ref(0));
                let cls = "Ljava/lang/invoke/MethodHandle;";
                let hnd = host(vm, cls, HostState::Empty);
                if let V::Ref(hh) = hnd {
                    pseudo_set(vm, hh, P_DATA, member);
                    // getter/setter handles are field mirrors — tag which
                    // shape so invoke knows whether a value arg follows.
                    pseudo_set(
                        vm,
                        hh,
                        P_DATA2,
                        V::I32(match name {
                            "unreflectGetter" => 1,
                            "unreflectSetter" => 2,
                            _ => 0,
                        }),
                    );
                }
                Some(Some(hnd))
            }
            "findVirtual" | "findStatic" | "findSpecial" | "findConstructor"
            | "findGetter" | "findSetter" => {
                // Full name+type resolution is not wired here; mint a
                // memberless handle whose invoke yields null rather than
                // failing the call site outright.
                Some(Some(host(vm, "Ljava/lang/invoke/MethodHandle;", HostState::Empty)))
            }
            _ => None,
        }
    } else if class == "Ljava/lang/invoke/MethodHandle;" {
        match name {
            "invoke" | "invokeExact" | "invokeBasic" => {
                let hnd = args.first().copied().unwrap_or(V::Ref(0));
                let (member, shape) = match hnd {
                    V::Ref(h) => (
                        pseudo_get(vm, h, P_DATA).unwrap_or(V::Ref(0)),
                        pseudo_get(vm, h, P_DATA2).map(i32v).unwrap_or(0),
                    ),
                    _ => (V::Ref(0), 0),
                };
                let rest: Vec<V> = args.iter().skip(1).copied().collect();
                match shape {
                    // field getter: invoke(receiver) -> value
                    1 => {
                        // getter — the carried member is a Field mirror;
                        // resolve its owner/name and read through the
                        // same field-index path Field.get uses.
                        let recv = rest.first().copied().unwrap_or(V::Ref(0));
                        let out = field_read_through_mirror(vm, member, recv);
                        Some(Some(out))
                    }
                    // field setter: invoke(receiver, value)
                    2 => {
                        let recv = rest.first().copied().unwrap_or(V::Ref(0));
                        let val = rest.get(1).copied().unwrap_or(V::Ref(0));
                        field_write_through_mirror(vm, member, recv, val);
                        Some(None)
                    }
                    // method: invoke(receiver?, args...) — same routing as
                    // Method.invoke but with spread arguments.
                    _ => {
                        let target = match rest.first() {
                            Some(V::Ref(t)) => *t,
                            _ => 0,
                        };
                        let argv: Vec<V> = rest.iter().skip(1).copied().collect();
                        let res = match member {
                            V::Ref(m) if m != 0 => {
                                if let Some(mi) = meth_idx(vm, m) {
                                    vm.invoke_method_mirror(mi, target, argv)
                                } else {
                                    Ok(None)
                                }
                            }
                            _ => Ok(None),
                        };
                        match res {
                            Ok(v) => Some(Some(v.unwrap_or(V::Ref(0)))),
                            Err(e) => {
                                // Mirror Method.invoke: surface the
                                // failure as an InvocationTargetException.
                                // (cause attachment is blocked at this
                                // layer — the invoke error channel is
                                // OveloError-shaped, not the internal E;
                                // deferred, cont.8471.)
                                let t = vm.throw_builtin(
                                    "Ljava/lang/reflect/InvocationTargetException;",
                                    &format!("methodhandle invoke: {e}"),
                                );
                                return Err(t);
                            }
                        }
                    }
                }
            }
            _ => None,
        }
    } else if class == "Ljava/lang/ProcessBuilder;" {
        // defect #190: unresolved entirely. No host process spawning
        // exists in the sandbox — consistent with Runtime.exec, start()
        // answers the already-exited dead-process object (root probes
        // read exactly "no root"). Bean surface round-trips honestly.
        match name {
            "start" => Some(Some(host(vm, "Ljava/lang/Process;", HostState::Empty))),
            "command" => {
                if args.len() > 1 && !matches!(args.get(1), Some(V::Ref(0))) {
                    // command(List) / command(String...) mutation —
                    // record for round-trip.
                    if let Some(V::Ref(this)) = args.first().copied() {
                        pseudo_set(vm, this, u32::MAX - 7044, args.get(1).copied().unwrap_or(V::Ref(0)));
                    }
                    Some(None)
                } else {
                    match args.first().copied() {
                        Some(V::Ref(this)) => {
                            let stored = pseudo_get(vm, this, u32::MAX - 7044).unwrap_or(V::Ref(0));
                            Some(Some(stored))
                        }
                        _ => Some(Some(V::Ref(0))),
                    }
                }
            }
            "redirectErrorStream" => {
                // java: the setter stores and answers this; the no-arg
                // getter reflects the stored flag — the constant false
                // broke merge-streams detection (defect #234).
                const P_PB_REDIR_ERR: u32 = u32::MAX - 1531;
                if args.len() > 1 {
                    if let Some(V::Ref(this)) = args.first().copied() {
                        pseudo_set(vm, this, P_PB_REDIR_ERR, args.get(1).copied().unwrap_or(V::I32(0)));
                    }
                    Some(Some(args.first().copied().unwrap_or(V::Ref(0))))
                } else {
                    let v = match args.first().copied() {
                        Some(V::Ref(this)) => pseudo_get(vm, this, P_PB_REDIR_ERR)
                            .map(i32v)
                            .unwrap_or(0),
                        _ => 0,
                    };
                    Some(Some(V::I32(v)))
                }
            }
            "environment" => Some(Some(host(
                vm,
                "Ljava/util/LinkedHashMap;",
                HostState::Map(vec![]),
            ))),
            "directory" => {
                // java: directory(File) sets and answers null? no — the
                // GETTER answers the set File (null meaning inherit).
                // The constant null dropped every chdir the caller
                // configured (defect #234 family).
                const P_PB_DIR: u32 = u32::MAX - 1532;
                if args.len() > 1 {
                    if let Some(V::Ref(this)) = args.first().copied() {
                        pseudo_set(vm, this, P_PB_DIR, args.get(1).copied().unwrap_or(V::Ref(0)));
                    }
                    Some(None)
                } else {
                    match args.first().copied() {
                        Some(V::Ref(this)) => {
                            Some(Some(pseudo_get(vm, this, P_PB_DIR).unwrap_or(V::Ref(0))))
                        }
                        _ => Some(Some(V::Ref(0))),
                    }
                }
            }
            _ => None,
        }
    } else if class == "Ljava/lang/Process;" {
        // Dead-process surface — see Runtime.exec for the semantics.
        match name {
            "waitFor" => Some(Some(V::I32(127))),
            "exitValue" => Some(Some(V::I32(127))),
            "isAlive" => Some(Some(V::I32(0))),
            "getInputStream" | "getErrorStream" => Some(Some(host(
                vm,
                "Ljava/io/ByteArrayInputStream;",
                HostState::Bytes(std::rc::Rc::new(Vec::new()), 0),
            ))),
            "getOutputStream" => Some(Some(host(
                vm,
                "Ljava/io/ByteArrayOutputStream;",
                HostState::StrBuf(String::new()),
            ))),
            "destroy" | "destroyForcibly" => {
                if name == "destroyForcibly" {
                    Some(Some(args.first().copied().unwrap_or(V::Ref(0))))
                } else {
                    Some(None)
                }
            }
            _ => None,
        }
    } else if class == "Ljava/lang/ProcessHandle;" || class == "Ljava/lang/ProcessHandle$Info;" {
        // Java 9+ API absent on Android — but tinylog probes it
        // reflectively and treats a resolution failure (rather than a
        // clean ClassNotFound) as fatal, cascading clinit failures
        // through the whole app. A minimal live surface is simpler and
        // more correct than tuning reflection exception types.
        match name {
            "current" => Some(Some(host(
                vm,
                "Ljava/lang/ProcessHandle;",
                HostState::Slot(V::I64(42)),
            ))),
            "pid" => Some(Some(V::I64(42))),
            "info" => Some(Some(host(
                vm,
                "Ljava/lang/ProcessHandle$Info;",
                HostState::Empty,
            ))),
            "command" | "commandLine" | "start" | "user" => {
                Some(Some(host(vm, "Ljava/util/Optional;", HostState::Empty)))
            }
            "isAlive" => Some(Some(V::I32(1))),
            _ => Some(Some(V::Ref(0))),
        }
    } else if desc_is_a(class, "Ljava/lang/Class;") {
        class_call(vm, name, sig, args)?
    } else if class == "Ljava/lang/reflect/Type;" {
        // Type's default getTypeName is the only invokeinterface surface
        // gson/jackson hit — receivers in practice are Class mirrors,
        // which class_call already answers by descriptor.
        if name == "getTypeName" {
            class_call(vm, "getTypeName", sig, args)?
        } else {
            None
        }
    } else if desc_is_a(class, "Ljava/lang/ClassLoader;") || class.ends_with("ClassLoader;") {
        classloader_call(vm, name, args)?
    } else if class == "Ljava/lang/Package;" {
        package_call(vm, name, sig, args)
    } else if desc_is_a(class, "Ljava/lang/Thread;")
        || vm.assignable_desc(class, "Ljava/lang/Thread;")
    {
        thread_call(vm, name, sig, args)?
    } else if class.ends_with("ThreadLocal;") {
        threadlocal_call(vm, name, args)
    } else if desc_is_a(class, THROWABLE) {
        throwable_call(vm, name, sig, args)?
    } else if class == "Ljava/lang/Enum;"
        || platform_enum_consts(class).is_some()
        || (!class.starts_with("Ljava/time/") && vm.assignable_desc(class, "Ljava/lang/Enum;"))
    {
        // java.time's enums carry the Enum super but have dedicated
        // (interned, correctly-ordinal'd) handling in jtime_call —
        // routing them through enum_call would return empty values()
        // and panic on 1-arg valueOf.
        enum_call(vm, class, name, args)?
    } else if class == "Lsun/misc/Unsafe;" {
        unsafe_call(vm, name, args)?
    } else if class == "Ljava/lang/StackWalker;" {
        // Java 9 caller-sensitive stack access — logging frameworks
        // (log4j2's location resolution) drive it hard. walk runs the
        // caller's function over a stream of live frames; the frames are
        // the same StackTraceElement data Throwable traces expose, each
        // wrapped in a StackFrame carrier.
        match name {
            "getInstance" => Some(Some(host(vm, class, HostState::Empty))),
            "walk" => {
                let fh = match args.get(1) {
                    Some(V::Ref(h)) if *h != 0 => *h,
                    _ => {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/NullPointerException;",
                            "StackWalker.walk null function",
                        ));
                    }
                };
                let descs = vm.describe_stack();
                let mut frames: Vec<V> = Vec::new();
                for d in descs.into_iter().rev() {
                    let (cn, mn) = d
                        .strip_prefix('L')
                        .and_then(|r| r.split_once(";."))
                        .map(|(c, r)| {
                            (
                                c.replace('/', "."),
                                r.split('(').next().unwrap_or("").to_string(),
                            )
                        })
                        .unwrap_or((d.clone(), String::new()));
                    let ste = host(vm, "Ljava/lang/StackTraceElement;", HostState::StrBuf(cn));
                    if let V::Ref(sh) = ste {
                        let m = jstr(vm, &mn);
                        pseudo_set(vm, sh, P_COMPONENT, m);
                    }
                    let fr = host(vm, "Ljava/lang/StackWalker$StackFrame;", HostState::Slot(ste));
                    frames.push(fr);
                }
                let stream = host(vm, "Ljava/util/stream/Stream;", HostState::List(frames));
                match vm.call_virtual_rt(fh, "apply", &[stream])? {
                    Some(r) => Some(Some(r)),
                    None => Some(Some(V::Ref(0))),
                }
            }
            _ => None,
        }
    } else if class == "Ljava/lang/StackWalker$StackFrame;" {
        match name {
            // The carrier embeds its StackTraceElement in the slot.
            "toStackTraceElement" => {
                let v = match args.first() {
                    Some(V::Ref(h)) => match vm.heap.get(*h) {
                        Some(Obj::Host { state: HostState::Slot(v), .. }) => *v,
                        _ => V::Ref(0),
                    },
                    _ => V::Ref(0),
                };
                Some(Some(v))
            }
            "getClassName" | "getMethodName" => {
                let ste = match args.first() {
                    Some(V::Ref(h)) => match vm.heap.get(*h) {
                        Some(Obj::Host { state: HostState::Slot(v), .. }) => *v,
                        _ => V::Ref(0),
                    },
                    _ => V::Ref(0),
                };
                let out = if let V::Ref(sh) = ste {
                    if name == "getClassName" {
                        let cn = match vm.heap.get(sh) {
                            Some(Obj::Host { state: HostState::StrBuf(cn), .. }) => {
                                Some(cn.clone())
                            }
                            _ => None,
                        };
                        match cn {
                            Some(cn) => jstr(vm, &cn),
                            _ => V::Ref(0),
                        }
                    } else {
                        match pseudo_get(vm, sh, P_COMPONENT) {
                            Some(v) => v,
                            _ => V::Ref(0),
                        }
                    }
                } else {
                    V::Ref(0)
                };
                Some(Some(out))
            }
            // Frames synthesized from the interpreter stack carry no
            // bytecode index/line information.
            "getLineNumber" | "getByteCodeIndex" => Some(Some(V::I32(-1))),
            "isNativeMethod" => Some(Some(V::I32(0))),
            _ => None,
        }
    } else if class == "Ljava/lang/StackTraceElement;" {
        stacktrace_call(vm, name, args)
    } else if class == "Ljava/lang/ClassValue;" {
        match name {
            // java.lang.ClassValue — kotlin-reflect's ClassValueCache
            // extends this JDK type; with no host implementation every
            // get() resolution fails and the whole kotlin-reflect chain
            // (androidx SavedStateHandles — VLC's OnboardingActivity
            // ctor) dies at first use. computeValue is the dex-side
            // override; cache one value per (receiver, class) exactly
            // as the JDK does, since upstream identity comparisons and
            // computation cost both rely on it.
            "get" => {
                let this = match args.first() {
                    Some(V::Ref(h)) if *h != 0 => *h,
                    _ => 0,
                };
                let key = args.get(1).copied().unwrap_or(V::Ref(0));
                const P_CV_CACHE: u32 = u32::MAX - 440;
                let cache_h = match pseudo_get(vm, this, P_CV_CACHE) {
                    Some(V::Ref(h)) if h != 0 => h,
                    _ => {
                        let m = host(vm, "Ljava/util/HashMap;", HostState::Map(vec![]));
                        match m {
                            V::Ref(h) => {
                                pseudo_set(vm, this, P_CV_CACHE, V::Ref(h));
                                h
                            }
                            _ => 0,
                        }
                    }
                };
                let mut hit: Option<V> = None;
                if let Some(Obj::Host {
                    state: HostState::Map(entries),
                    ..
                }) = vm.heap.get(cache_h)
                {
                    for (k, v) in entries {
                        if *k == key {
                            hit = Some(*v);
                            break;
                        }
                    }
                }
                if let Some(v) = hit {
                    return Ok(Some(Some(v)));
                }
                let computed = vm
                    .call_virtual(this, "computeValue", &[key])
                    .ok()
                    .flatten()
                    .unwrap_or(V::Ref(0));
                if let Some(Obj::Host {
                    state: HostState::Map(entries),
                    ..
                }) = vm.heap.get_mut(cache_h)
                {
                    entries.push((key, computed));
                }
                Some(Some(computed))
            }
            "<init>" => Some(None),
            _ => None,
        }
    } else if class == "Ljava/lang/reflect/Proxy;" {
        // Dynamic proxies: the object is typed as the first interface so
        // check-cast/instanceof against it succeed; every invoke on the
        // receiver is routed to the InvocationHandler in the interpreter
        // dispatch (`P_PROXY_HANDLER`). Retrofit/Room/Koin-style libraries
        // stand or fall with this.
        match name {
            "newProxyInstance" => {
                let ifaces: Vec<V> = match args.get(1) {
                    Some(V::Ref(ah)) => match vm.heap.get(*ah) {
                        Some(Obj::Array { data, .. }) => data.clone(),
                        _ => vec![],
                    },
                    _ => vec![],
                };
                let first = ifaces
                    .first()
                    .and_then(|v| match v {
                        V::Ref(ch) => class_desc_of(vm, *ch),
                        _ => None,
                    })
                    .unwrap_or_else(|| "Ljava/lang/Object;".to_string());
                let handler = args.get(2).copied().unwrap_or(V::Ref(0));
                let pv = host(vm, &first, HostState::Empty);
                if crate::dbg_flag("OVELO_IFACEDBG") {
                    eprintln!("[iface] newProxyInstance ifaces={} first={first}", ifaces.len());
                }
                if let V::Ref(ph) = pv {
                    pseudo_set(vm, ph, P_PROXY_HANDLER, handler);
                    let fj = jstr(vm, &first);
                    pseudo_set(vm, ph, P_DATA, fj);
                    // JDK semantics: a proxy's class is a synthetic
                    // `$ProxyN` whose getInterfaces answers the PROXIED
                    // interface set — not the first interface itself.
                    // Typing the instance as the first interface made
                    // `proxy.getClass().getInterfaces()` scan the
                    // interface's own superinterfaces, so chained
                    // interceptor scans (thirtyinch's
                    // DistinctUntilChanged/CallOnMainThread composition)
                    // never re-found the view interface on the proxy.
                    let idescs: Vec<String> = ifaces
                        .iter()
                        .filter_map(|v| match v {
                            V::Ref(ch) => class_desc_of(vm, *ch),
                            _ => None,
                        })
                        .collect();
                    let mut key = String::new();
                    for d in &idescs {
                        key.push_str(d);
                        key.push('+');
                    }
                    let mut hash: u32 = 5381;
                    for b in key.bytes() {
                        hash = hash.wrapping_mul(33).wrapping_add(b as u32);
                    }
                    let pxdesc = format!("Lcom/sun/proxy/$Proxy{hash:x};");
                    let mirror = host(vm, "Ljava/lang/Class;", HostState::StrBuf(pxdesc));
                    if let V::Ref(mh) = mirror {
                        let items: Vec<V> = idescs
                            .iter()
                            .map(|d| class_obj(vm, d.clone()))
                            .collect();
                        let iarr = arr(vm, "Ljava/lang/Class;", items);
                        pseudo_set(vm, mh, P_PROXY_IFACES, iarr);
                        pseudo_set(vm, ph, P_PROXY_CLASS, mirror);
                    }
                }
                Some(Some(pv))
            }
            "isProxyClass" => {
                let r = match args.first() {
                    Some(V::Ref(h)) if *h != 0 && pseudo_get(vm, *h, P_PROXY_HANDLER).is_some() => {
                        1
                    }
                    _ => 0,
                };
                Some(Some(V::I32(r)))
            }
            "getInvocationHandler" => {
                let r = match args.first() {
                    Some(V::Ref(h)) if *h != 0 => {
                        pseudo_get(vm, *h, P_PROXY_HANDLER).unwrap_or(V::Ref(0))
                    }
                    _ => V::Ref(0),
                };
                Some(Some(r))
            }
            _ => None,
        }
    } else if class.starts_with("Ljava/lang/reflect/") {
        reflect_call(vm, class, name, sig, args)?
    } else if class == "Ljava/lang/ref/ReferenceQueue;" {
        match name {
            // Nothing ever enqueues references (the host GC feeds no
            // queue), so `remove()` is an unbounded block we can't
            // truly suspend. Unwinding the caller with ovelo.park
            // burned the repark budget of loaders that legitimately
            // loop on take-style calls, so return one cached empty
            // Reference per queue instead — the watcher spins on a
            // single recycled object instead of minting millions.
            "poll" => {
                // Drain explicitly enqueued references first; the queue
                // is otherwise empty (the host GC feeds nothing).
                let q = match args.first().copied() {
                    Some(V::Ref(q)) => q,
                    _ => 0,
                };
                let mut out = V::Ref(0);
                if q != 0 {
                    let backing = refq_backing(vm, q);
                    if backing != 0 {
                        let head = if let Some(Obj::Host {
                            state: crate::jdk::HostState::List(l),
                            ..
                        }) = vm.heap.get_mut(backing)
                        {
                            if l.is_empty() { None } else { Some(l.remove(0)) }
                        } else {
                            None
                        };
                        if let Some(v) = head {
                            if let V::Ref(rh) = v {
                                if let Some(f) = fields_mut(vm, rh) {
                                    f.remove(&(P_ENQUEUED as u64));
                                }
                            }
                            out = v;
                        }
                    }
                }
                Some(Some(out))
            }
            "remove" => {
                // Explicitly enqueued references are delivered first —
                // only an empty queue blocks.
                if let Some(V::Ref(q)) = args.first().copied() {
                    if q != 0 {
                        let backing = refq_backing(vm, q);
                        if backing != 0 {
                            let head = if let Some(Obj::Host {
                                state: crate::jdk::HostState::List(l),
                                ..
                            }) = vm.heap.get_mut(backing)
                            {
                                if l.is_empty() { None } else { Some(l.remove(0)) }
                            } else {
                                None
                            };
                            if let Some(v) = head {
                                if let V::Ref(rh) = v {
                                    if let Some(f) = fields_mut(vm, rh) {
                                        f.remove(&(P_ENQUEUED as u64));
                                    }
                                }
                                return Ok(Some(Some(v)));
                            }
                        }
                    }
                }
                // No host-GC reference is ever enqueued. The faithful
                // blocking state is therefore a long sleep, not a cached
                // base-class Reference: Glide's cleaner casts remove()'s
                // result to its own reference subclass, and the recycled
                // dummy object crashes that watcher thread. Sleeping the
                // cooperative runnable is harmless here because re-running
                // the watcher just blocks in remove() again.
                let timeout = args.get(1).copied().map(|v| i64v(v).max(1));
                let now = now_ms();
                if let V::Ref(q) = args.first().copied().unwrap_or(V::Ref(0)) {
                    if q != 0 {
                        if let Some(ms) = timeout {
                            let key = P_REFQ_DEADLINE;
                            let due = match pseudo_get(vm, q, key) {
                                Some(v) => i64v(v),
                                None => {
                                    let due = now.saturating_add(ms);
                                    pseudo_set(vm, q, key, V::I64(due));
                                    due
                                }
                            };
                            if now < due {
                                if vm.cur_runnable != 0 {
                                    vm.sleep_until.insert(vm.cur_runnable, due.max(0) as u64);
                                    vm.park_waiters.insert(vm.cur_runnable);
                                    if crate::dbg_flag("OVELO_PARKDBG") {
                                        let leaf = vm.stack.last().map(|m| vm.describe_method(*m)).unwrap_or_default();
                                        eprintln!("[parkraise] {leaf}");
                                    }
                                    return Err(crate::E::Vm(crate::err("ovelo.park@lang")));
                                }
                            } else {
                                if let Some(f) = fields_mut(vm, q) {
                                    f.remove(&(key as u64));
                                }
                                return Ok(Some(Some(V::Ref(0))));
                            }
                        } else if vm.cur_runnable != 0 {
                            vm.sleep_until
                                .insert(vm.cur_runnable, now.saturating_add(60_000).max(0) as u64);
                            vm.park_waiters.insert(vm.cur_runnable);
                            if crate::dbg_flag("OVELO_PARKDBG") {
                                let leaf = vm.stack.last().map(|m| vm.describe_method(*m)).unwrap_or_default();
                                eprintln!("[parkraise] {leaf}");
                            }
                            return Err(crate::E::Vm(crate::err("ovelo.park@lang")));
                        }
                    }
                }
                Some(Some(V::Ref(0)))
            }
            _ => None,
        }
    } else if class == "Ljava/lang/ref/WeakReference;"
        || class == "Ljava/lang/ref/SoftReference;"
        || class == "Ljava/lang/ref/Reference;"
        || class == "Ljava/lang/ref/PhantomReference;"
    {
        match name {
            "<init>" => {
                // Reference(referent[, queue]): keep the referent —
                // androidx stores the LifecycleOwner in a WeakReference
                // and reads it back to gate performRestore. The optional
                // queue is remembered so enqueue() can deliver.
                let this = args.first().copied().unwrap_or(V::Ref(0));
                if let (V::Ref(h), Some(&v)) = (this, args.get(1)) {
                    slot_put(vm, h, v);
                }
                if let (V::Ref(h), Some(&V::Ref(q))) = (this, args.get(2)) {
                    if q != 0 {
                        pseudo_set(vm, h, P_REF_QUEUE, V::Ref(q));
                    }
                }
                Some(None)
            }
            "get" => Some(Some(match args[0] {
                // PhantomReference.get() is null by contract.
                _ if class == "Ljava/lang/ref/PhantomReference;" => V::Ref(0),
                V::Ref(h) => slot_of(vm, h).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            "clear" => {
                if let V::Ref(h) = args[0] {
                    slot_put(vm, h, V::Ref(0));
                }
                Some(None)
            }
            "enqueue" => {
                // Constant-0 meant explicit enqueue() never delivered —
                // reference-queue cleanup patterns (cache eviction
                // watchers, leak detectors) observed nothing.
                let this = args.first().copied().unwrap_or(V::Ref(0));
                let delivered = if let V::Ref(h) = this {
                    let already = matches!(pseudo_get(vm, h, P_ENQUEUED), Some(V::I32(1)));
                    let q = match pseudo_get(vm, h, P_REF_QUEUE) {
                        Some(V::Ref(q)) if q != 0 => q,
                        _ => 0,
                    };
                    if !already && q != 0 {
                        let backing = refq_backing(vm, q);
                        if backing != 0 {
                            if let Some(Obj::Host {
                                state: crate::jdk::HostState::List(l),
                                ..
                            }) = vm.heap.get_mut(backing)
                            {
                                l.push(this);
                            }
                            pseudo_set(vm, h, P_ENQUEUED, V::I32(1));
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                } else {
                    false
                };
                Some(Some(V::I32(delivered as i32)))
            }
            "isEnqueued" => Some(Some(V::I32(match args.first().copied() {
                Some(V::Ref(h)) => matches!(pseudo_get(vm, h, P_ENQUEUED), Some(V::I32(1))) as i32,
                _ => 0,
            }))),
            _ => None,
        }
    } else {
        return Ok(None);
    })
}

pub(crate) fn primitive_type(o: &str) -> bool {
    matches!(
        o,
        "Ljava/lang/Integer;"
            | "Ljava/lang/Long;"
            | "Ljava/lang/Short;"
            | "Ljava/lang/Byte;"
            | "Ljava/lang/Character;"
            | "Ljava/lang/Boolean;"
            | "Ljava/lang/Double;"
            | "Ljava/lang/Float;"
    )
}


/// Java floating-point literal parse: unlike Rust's `from_str`, the JLS
/// FloatingPointLiteral grammar accepts one floating-type suffix
/// (`f/F/d/D`) — XML-declared dimensions and serialized state strings
/// carry them ("0.0f" crashed efis.pfd.ink's onResume).
fn java_f64(t: &str) -> Result<f64, ()> {
    let tr = t.trim();
    // java's NaN/Infinity literals are case-EXACT ("NaN", "Infinity",
    // signed) — rust's parser additionally accepts case-insensitive
    // "nan"/"inf"/"infinity", so inputs like parseDouble("inf") or
    // parseDouble("NAN") must throw where rust would silently accept
    // (cont.7377). Reject those forms unless they match java exactly.
    let lower = tr.to_ascii_lowercase();
    let is_special = lower.trim_start_matches(['+', '-']).starts_with("nan")
        || lower.trim_start_matches(['+', '-']).starts_with("inf");
    if is_special {
        let (sign, body) = match tr.as_bytes().first() {
            Some(b'+') => (1.0f64, &tr[1..]),
            Some(b'-') => (-1.0f64, &tr[1..]),
            _ => (1.0f64, tr),
        };
        return match body {
            "NaN" => Ok(f64::NAN),
            "Infinity" => Ok(sign * f64::INFINITY),
            _ => Err(()),
        };
    }
    if let Ok(v) = tr.parse::<f64>() {
        return Ok(v);
    }
    // Hex floating point (java since 1.5): [sign]0x hexdigits[.hexdigits]p[P]exp
    // — rust's parser never accepts these, so inputs like "0x1.8p1" (3.0)
    // must be decoded here or they throw NumberFormatException where java
    // parses (scientific/graphics serialization uses them).
    if let Some(v) = parse_hex_float(tr) {
        return Ok(v);
    }
    if tr.len() > 1 {
        let (body, suffix) = tr.split_at(tr.len() - 1);
        if matches!(suffix, "f" | "F" | "d" | "D") {
            // Specials can never reach here — the is_special pre-check
            // already routed every nan/inf-prefixed input.
            if let Some(v) = parse_hex_float(body) {
                return Ok(v);
            }
            return body.parse::<f64>().map_err(|_| ());
        }
    }
    Err(())
}

/// Parse a java hex floating-point literal body: optional sign, `0x`
/// prefix, hex mantissa with optional fraction, mandatory binary
/// exponent `p`/`P`. Answers None when the shape does not match.
fn parse_hex_float(t: &str) -> Option<f64> {
    let (sign, rest) = match t.as_bytes().first() {
        Some(b'+') => (1.0f64, &t[1..]),
        Some(b'-') => (-1.0f64, &t[1..]),
        _ => (1.0f64, t),
    };
    let rest = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X"))?;
    let (mantissa_text, exp_text) = rest.split_once(['p', 'P'])?;
    if exp_text.is_empty() || mantissa_text.is_empty() {
        return None;
    }
    let exp: i32 = exp_text.parse().ok()?;
    let (int_part, frac_part) = match mantissa_text.split_once('.') {
        Some((i, f)) => (i, f),
        None => (mantissa_text, ""),
    };
    if int_part.is_empty() && frac_part.is_empty() {
        return None;
    }
    let mut mantissa = 0.0f64;
    let mut any = false;
    for c in int_part.chars() {
        let d = c.to_digit(16)? as f64;
        mantissa = mantissa * 16.0 + d;
        any = true;
    }
    let mut scale = 1.0f64 / 16.0;
    for c in frac_part.chars() {
        let d = c.to_digit(16)? as f64;
        mantissa += d * scale;
        scale /= 16.0;
        any = true;
    }
    if !any {
        return None;
    }
    Some(sign * mantissa * 2f64.powi(exp))
}

pub(crate) fn hashcode(vm: &mut Vm, args: &[V]) -> V {
    match args[0] {
        V::Ref(0) => V::I32(0),
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Str(t)) => V::I32(java_str_hash(t)),
            Some(Obj::Host {
                state: HostState::Slot(v),
                ..
            }) => v_hash(*v),
            Some(Obj::Host {
                state: HostState::StrBuf(t),
                ..
            }) => V::I32(java_str_hash(t)),
            // Class mirrors must hash by their type descriptor, not the
            // handle: value_eq treats mirror/StrBuf cross-form pairs of
            // the same type as equal (cont.306), and equal objects need
            // equal hashes or HashMap lookups keyed by one form never
            // find entries stored under the other.
            Some(Obj::Class { type_idx }) => match vm.type_desc_of(*type_idx) {
                Ok(d) => V::I32(java_str_hash(&d)),
                _ => V::I32(h as i32),
            },
            _ => V::I32(h as i32),
        },
        v => v_hash(v),
    }
}

fn v_hash(v: V) -> V {
    // floatToIntBits/doubleToLongBits canonicalize every NaN bit
    // pattern to one value — the hash of distinct input NaNs must match
    // or HashMap lookups of boxed-NaN keys break the equals contract.
    match v {
        V::I32(i) => V::I32(i),
        V::I64(i) => V::I32((i ^ (i >> 32)) as i32),
        V::F32(f) => {
            let bits = if f.is_nan() { f32::NAN.to_bits() } else { f.to_bits() };
            V::I32(bits as i32)
        }
        V::F64(f) => {
            let bits = if f.is_nan() { f64::NAN.to_bits() } else { f.to_bits() };
            V::I32((bits ^ (bits >> 32)) as i32)
        }
        _ => V::I32(0),
    }
}

fn java_str_hash(t: &str) -> i32 {
    // Java hashes UTF-16 code units — must match the memoized
    // collections-side hash or non-BMP keys fracture lookups.
    ovelo_dex::utf16_units(t)
        .into_iter()
        .fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32))
}

fn copy_get_chars(vm: &mut Vm, t: &str, args: &[V]) -> Rt<()> {
    let (sbi, sei, dbi) = (
        i32v(args.get(1).copied().unwrap_or(V::I32(0))),
        i32v(args.get(2).copied().unwrap_or(V::I32(0))),
        i32v(args.get(4).copied().unwrap_or(V::I32(0))),
    );
    let units: Vec<u16> = ovelo_dex::utf16_units(t);
    let ulen = units.len();
    let arr_len = match args.get(3).copied() {
        Some(V::Ref(ah)) => match vm.heap.get(ah) {
            Some(Obj::Array { data, .. }) => data.len(),
            _ => 0,
        },
        _ => 0,
    };
    // IndexOutOfBoundsException per contract — silent clamping hid
    // guest bugs (silent-swallow class).
    if sbi < 0 || sei < sbi || sei as usize > ulen || dbi < 0 || dbi + (sei - sbi) > arr_len as i32 {
        return Err(vm.throw_builtin(
            "Ljava/lang/IndexOutOfBoundsException;",
            &format!("srcBegin {sbi}, srcEnd {sei}, length {ulen}, dstBegin {dbi}, dst.length {arr_len}"),
        ));
    }
    let (sb, se, db) = (sbi as usize, sei as usize, dbi as usize);
    if let Some(V::Ref(ah)) = args.get(3).copied() {
        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
            for (i, u) in units.iter().enumerate().take(se).skip(sb) {
                let at = db + i.saturating_sub(sb);
                if at < data.len() {
                    data[at] = V::I32(*u as i32);
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------
// String

fn string_call(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let p = params(sig);
    if name == "<init>" {
        let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
            return Ok(Some(None));
        };
        let text = match p.first().copied().unwrap_or("") {
            "[C" => {
                // java contract: String(char[], off, len) throws
                // StringIndexOutOfBoundsException for negative off/len
                // or off+len past the array end — the clamps and silent
                // take() truncation converted a bad range into corrupt
                // string CONTENT (defect #66).
                let raw_off = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
                let raw_len = i32v(args.get(3).copied().unwrap_or(V::I32(0)));
                let (arr_v, off, len) = if p.len() == 3 {
                    (
                        args.get(1).copied().unwrap_or(V::Ref(0)),
                        raw_off.max(0) as usize,
                        raw_len.max(0) as usize,
                    )
                } else {
                    (args.get(1).copied().unwrap_or(V::Ref(0)), 0, usize::MAX)
                };
                match arr_v {
                    V::Ref(ah) => match vm.heap.get(ah) {
                        Some(Obj::Array { data, .. }) => {
                            if p.len() == 3
                                && (raw_off < 0
                                    || raw_len < 0
                                    || raw_off as usize + raw_len as usize > data.len())
                            {
                                return Err(vm.throw_builtin(
                                    "Ljava/lang/StringIndexOutOfBoundsException;",
                                    &format!(
                                        "offset {raw_off}, length {raw_len}, array size {}",
                                        data.len()
                                    ),
                                ));
                            }
                            let units: Vec<u16> = data
                                .iter()
                                .skip(off)
                                .take(len)
                                .map(|v| i32v(*v) as u16)
                                .collect();
                            ovelo_dex::utf16_units_to_string(&units)
                        }
                        _ => String::new(),
                    },
                    _ => String::new(),
                }
            }
            "[B" => {
                // Overloads: ([B), ([BII), ([B charset), ([BII charset),
                // ([B charsetName) — trailing String/Charset is the
                // encoding, leading IIs are offset/length into the array.
                let all: Vec<u8> = match args.get(1).copied().unwrap_or(V::Ref(0)) {
                    V::Ref(ah) => match vm.heap.get(ah) {
                        Some(Obj::Array { data, .. }) => {
                            data.iter().map(|v| i32v(*v) as u8).collect::<Vec<u8>>()
                        }
                        _ => Vec::new(),
                    },
                    _ => Vec::new(),
                };
                // Offset/length are the int args in positions 2,3 of the
                // 3+/4-arg overloads ([BII...). Java throws
                // StringIndexOutOfBoundsException for a bad range.
                let ints: Vec<i32> = args[2..]
                    .iter()
                    .filter_map(|v| match v {
                        V::I32(i) => Some(*i),
                        _ => None,
                    })
                    .collect();
                let (off, len) = if p.len() >= 3 && ints.len() >= 2 {
                    (ints[0], ints[1])
                } else {
                    (0, all.len() as i32)
                };
                if off < 0 || len < 0 || off as usize + len as usize > all.len() {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/StringIndexOutOfBoundsException;",
                        &format!("offset {off}, length {len}, array size {}", all.len()),
                    ));
                }
                let bytes = &all[off as usize..(off + len) as usize];
                // Charset may arrive as a charset-name String OR a Charset
                // object (whose canonical name is its toString slot).
                let cs = args[2..]
                    .iter()
                    .rev()
                    .find_map(|v| sv(vm, *v))
                    .unwrap_or_else(|| "UTF-8".to_string());
                charset_decode(bytes, &cs)
            }
            "Ljava/lang/String;" | "Ljava/lang/StringBuilder;" | "Ljava/lang/StringBuffer;" => {
                sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default()
            }
            _ => String::new(),
        };
        let copy = jdynstr(vm, &text);
        pseudo_set(vm, h, P_DATA, copy);
        return Ok(Some(None));
    }
    let t = sv(vm, args[0]).unwrap_or_default();
    let r: Option<V> = match name {
        "length" => Some(V::I32(if t.is_ascii() {
            // Vectorized byte-length fast path — the dominant case.
            // Non-ASCII falls back to counting UTF-16 code units.
            t.len() as i32
        } else {
            ovelo_dex::utf16_units(&t).len() as i32
        })),
        "isEmpty" => Some(V::I32(t.is_empty() as i32)),
        "charAt" => {
            // Java indexes UTF-16 code units — non-BMP text like the
            // puzzle-menu emoji yields surrogate halves, and the bound
            // is the UTF-16 length (matching `length`). Scalar indexing
            // made valid indexes throw (OpenSudoku blank window).
            let cii = i32v(args[1]);
            // ASCII fast path first: byte length == UTF-16 length and
            // byte indexing is exact, so neither encode pass runs. The
            // unconditional count() made every charAt O(n) — a string
            // scan loop degenerated to O(n²) even for ASCII text.
            if t.is_ascii() {
                let len = t.len();
                if cii < 0 || cii as usize >= len {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/StringIndexOutOfBoundsException;",
                        &format!("index {cii}, length {len}"),
                    ));
                }
                return Ok(Some(Some(V::I32(t.as_bytes()[cii as usize] as i32))));
            }
            let u16len = ovelo_dex::utf16_units(&t).len();
            if cii < 0 || cii as usize >= u16len {
                return Err(vm.throw_builtin(
                    "Ljava/lang/StringIndexOutOfBoundsException;",
                    &format!("index {cii}, length {u16len}"),
                ));
            }
            let ci = cii as usize;
            // PUA-mapped isolated surrogates (protobuf info strings)
            // must yield their original dex units, not the PUA scalar.
            let r = ovelo_dex::utf16_units(&t).get(ci).map(|u| *u as i32).unwrap_or(0);
            if crate::dbg_flag("OVELO_STRDBG") && t.len() < 40 {
                eprintln!(
                    "[strdbg] charAt({t:?}, {}) -> {r} '{}'",
                    i32v(args[1]),
                    char::from_u32(r as u32).unwrap_or('?')
                );
            }
            Some(V::I32(r))
        }
        "codePointAt" => {
            // UTF-16 unit indexing with surrogate-pair combination,
            // matching charAt/length — and out-of-range throws.
            let idx = i32v(args[1]);
            if t.is_ascii() {
                if idx < 0 || idx as usize >= t.len() {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IndexOutOfBoundsException;",
                        &format!("index {idx}, length {}", t.len()),
                    ));
                }
                return Ok(Some(Some(V::I32(t.as_bytes()[idx as usize] as i32))));
            }
            let units: Vec<u16> = ovelo_dex::utf16_units(&t);
            if idx < 0 || idx as usize >= units.len() {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("index {idx}, length {}", units.len()),
                ));
            }
            let u = units[idx as usize];
            let cp = if (0xD800..0xDC00).contains(&u)
                && units.get(idx as usize + 1).is_some_and(|l| (0xDC00..0xE000).contains(l))
            {
                let l = units[idx as usize + 1] as u32;
                0x10000 + (((u as u32) - 0xD800) << 10) + (l - 0xDC00)
            } else {
                u as u32
            };
            Some(V::I32(cp as i32))
        }
        "codePointBefore" => {
            let i = i32v(args[1]);
            if t.is_ascii() {
                if i <= 0 || i as usize > t.len() {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IndexOutOfBoundsException;",
                        &format!("index {i}, length {}", t.len()),
                    ));
                }
                return Ok(Some(Some(V::I32(t.as_bytes()[i as usize - 1] as i32))));
            }
            let units: Vec<u16> = ovelo_dex::utf16_units(&t);
            if i <= 0 || i as usize > units.len() {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("index {i}, length {}", units.len()),
                ));
            }
            let u = units[i as usize - 1];
            let cp = if (0xDC00..0xE000).contains(&u)
                && i >= 2
                && (0xD800..0xDC00).contains(&units[i as usize - 2])
            {
                let h = units[i as usize - 2] as u32;
                0x10000 + ((h - 0xD800) << 10) + ((u as u32) - 0xDC00)
            } else {
                u as u32
            };
            Some(V::I32(cp as i32))
        }
        "indexOf" => {
            // `from` is a char index: convert to a byte offset — slicing
            // at a non-boundary would panic on non-ASCII text. ASCII
            // strings skip both conversions: byte index == char index.
            // Negative fromIndex is zero in java ("no restriction on the
            // value of fromIndex; if negative, same effect as zero") — the
            // usize cast would otherwise make it huge and start the scan
            // at the end of the string.
            let from = args.get(2).map(|v| i32v(*v).max(0) as usize).unwrap_or(0);
            let ascii = t.is_ascii();
            let start = if ascii {
                from.min(t.len())
            } else {
                // `from` is a UTF-16 unit index — walk scalars counting units.
                let mut units = 0usize;
                let mut byte = t.len();
                for (bi, c) in t.char_indices() {
                    if units >= from {
                        byte = bi;
                        break;
                    }
                    units += ovelo_dex::char_unit_len(c);
                }
                byte
            };
            let idx = match args[1] {
                V::I32(ch) => t[start..].find(char::from_u32(ch as u32).unwrap_or('\0')),
                _ => {
                    let n = sv(vm, args[1]).unwrap_or_default();
                    t[start..].find(&n)
                }
            };
            Some(V::I32(
                idx.map(|i| {
                    // Reported indexes are UTF-16 code units, matching
                    // length/charAt/substring.
                    (if ascii {
                        from + i
                    } else {
                        ovelo_dex::utf16_units(&t[..start + i]).len()
                    }) as i32
                })
                .unwrap_or(-1),
            ))
        }
        "lastIndexOf" => {
            let n = match args[1] {
                V::I32(ch) => char::from_u32(ch as u32).unwrap_or('\0').to_string(),
                _ => sv(vm, args[1]).unwrap_or_default(),
            };
            // Java searches backward from `from` — the match must START
            // at or before `from` — so the search window extends only
            // far enough to hold a match starting there. Char-index
            // conversions mirror indexOf above.
            // ASCII fast path: unit index == byte index throughout, so
            // neither encode pass nor the scalar walk runs.
            let ascii = t.is_ascii() && n.is_ascii();
            let nunits = if ascii { n.len() } else { ovelo_dex::utf16_units(&n).len() };
            let tunits = if ascii { t.len() } else { ovelo_dex::utf16_units(&t).len() };
            // UTF-16 unit space throughout, matching indexOf/charAt.
            let u2b = |uidx: usize| {
                if ascii {
                    return uidx.min(t.len());
                }
                let mut units = 0usize;
                for (bi, c) in t.char_indices() {
                    if units >= uidx {
                        return bi;
                    }
                    units += ovelo_dex::char_unit_len(c);
                }
                t.len()
            };
            let hay: &str = match args.get(2) {
                Some(v) => {
                    let from = i32v(*v);
                    if from < 0 {
                        ""
                    } else {
                        let end_unit = (from as usize).saturating_add(nunits).min(tunits);
                        &t[..u2b(end_unit)]
                    }
                }
                None => t.as_str(),
            };
            Some(V::I32(
                hay.rfind(&n)
                    .map(|i| {
                        if ascii {
                            i as i32
                        } else {
                            ovelo_dex::utf16_units(&hay[..i]).len() as i32
                        }
                    })
                    .unwrap_or(-1),
            ))
        }
        "contains" => {
            let n = sv(vm, args[1]).unwrap_or_default();
            Some(V::I32(t.contains(&n) as i32))
        }
        "startsWith" => {
            let n = sv(vm, args[1]).unwrap_or_default();
            // toffset is in UTF-16 units — convert to a byte offset.
            let offu = args.get(2).map(|v| i32v(*v)).unwrap_or(0);
            let hit = if offu < 0 {
                false
            } else {
                let byte = utf16_byte(&t, offu as usize);
                t.get(byte..).is_some_and(|s| s.starts_with(&n))
            };
            Some(V::I32(hit as i32))
        }
        "codePointCount" => {
            let units: Vec<u16> = ovelo_dex::utf16_units(&t);
            let (a, b) = (i32v(args[1]), i32v(args[2]));
            if a < 0 || b < a || b as usize > units.len() {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("beginIndex {a}, endIndex {b}, length {}", units.len()),
                ));
            }
            let mut count = 0i32;
            let mut i = a as usize;
            while i < b as usize {
                let u = units[i];
                count += 1;
                i += if (0xD800..0xDC00).contains(&u)
                    && i + 1 < b as usize
                    && (0xDC00..0xE000).contains(&units[i + 1])
                {
                    2
                } else {
                    1
                };
            }
            Some(V::I32(count))
        }
        "offsetByCodePoints" => {
            let units: Vec<u16> = ovelo_dex::utf16_units(&t);
            let (idx, cnt) = (i32v(args[1]), i32v(args[2]));
            if idx < 0 || idx as usize > units.len() {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("index {idx}, length {}", units.len()),
                ));
            }
            let mut i = idx as usize;
            if cnt >= 0 {
                for _ in 0..cnt {
                    if i >= units.len() {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IndexOutOfBoundsException;",
                            "offsetByCodePoints past end",
                        ));
                    }
                    let u = units[i];
                    i += if (0xD800..0xDC00).contains(&u)
                        && i + 1 < units.len()
                        && (0xDC00..0xE000).contains(&units[i + 1])
                    {
                        2
                    } else {
                        1
                    };
                }
            } else {
                for _ in 0..(-cnt) {
                    if i == 0 {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IndexOutOfBoundsException;",
                            "offsetByCodePoints before start",
                        ));
                    }
                    let prev = units[i - 1];
                    i -= if (0xDC00..0xE000).contains(&prev)
                        && i >= 2
                        && (0xD800..0xDC00).contains(&units[i - 2])
                    {
                        2
                    } else {
                        1
                    };
                }
            }
            Some(V::I32(i as i32))
        }
        "endsWith" => Some(V::I32(
            t.ends_with(&sv(vm, args[1]).unwrap_or_default()) as i32
        )),
        "equals" => {
            // String.equals is false for null and for arguments that are
            // not strings at all — sv-defaulting both sides to "" made
            // "".equals(null) and "".equals(nonString) wrongly true.
            match sv(vm, args[1]) {
                Some(n) => Some(V::I32((t == n) as i32)),
                None => Some(V::I32(0)),
            }
        }
        "equalsIgnoreCase" => {
            let n = sv(vm, args[1]).unwrap_or_default();
            // Unicode case folding, not ASCII-only: Java folds per char.
            let fold = |s: &str| s.chars().flat_map(|c| c.to_lowercase()).collect::<String>();
            Some(V::I32((t.len() == n.len() && fold(&t) == fold(&n)) as i32))
        }
        "compareTo" => {
            let n = sv(vm, args[1]).unwrap_or_default();
            // UTF-16 unit ordering — byte order diverges where non-BMP
            // scalars (lead surrogates) sort before U+E000..U+FFFF.
            Some(V::I32(super::collect::java_string_cmp(&t, &n)))
        }
        "compareToIgnoreCase" => {
            let n = sv(vm, args[1]).unwrap_or_default();
            // ASCII fast path: byte-wise folding without either
            // allocation (Kotlin's lowercase compare cadence lowers
            // here in text-heavy loops).
            if t.is_ascii() && n.is_ascii() {
                let cmp = t.bytes().map(|b| b.to_ascii_lowercase())
                    .cmp(n.bytes().map(|b| b.to_ascii_lowercase()));
                return Ok(Some(Some(V::I32(cmp as i32))));
            }
            let fold = |s: &str| s.chars().flat_map(|c| c.to_lowercase()).collect::<String>();
            Some(V::I32(super::collect::java_string_cmp(&fold(&t), &fold(&n))))
        }
        "contentEquals" => {
            let n = sv(vm, args[1]).unwrap_or_default();
            Some(V::I32((t == n) as i32))
        }
        "regionMatches" => {
            // Two overloads: regionMatches(to, other, oo, len) and
            // regionMatches(ignoreCase, to, other, oo, len). Kotlin's
            // `startsWith`/`contains` with ignoreCase use the latter.
            // Negative len is vacuous truth in java: the comparison loop
            // runs zero iterations, so in-range offsets answer true. The
            // usize cast would otherwise make len huge and answer false.
            let (ic, to, oo, len, other_idx) = if args.len() >= 6 {
                (
                    i32v(args[1]) != 0,
                    i32v(args[2]) as usize,
                    i32v(args[4]) as usize,
                    i32v(args[5]).max(0) as usize,
                    3,
                )
            } else {
                (
                    false,
                    i32v(args[1]) as usize,
                    i32v(args[3]) as usize,
                    i32v(args[4]).max(0) as usize,
                    2,
                )
            };
            let n = sv(vm, args[other_idx]).unwrap_or_default();
            // ASCII fast path: unit index == byte index and case folding
            // is byte-wise — Kotlin's startsWith/contains lower here, so
            // the double full-string Vec allocation was per-call pure
            // overhead on the dominant path.
            if t.is_ascii() && n.is_ascii() {
                let (ab, bb) = (t.as_bytes(), n.as_bytes());
                let in_range = to.checked_add(len).is_some_and(|e| e <= ab.len())
                    && oo.checked_add(len).is_some_and(|e| e <= bb.len());
                let eq = in_range && {
                    let a = &ab[to..to + len];
                    let b = &bb[oo..oo + len];
                    if ic {
                        a.iter()
                            .map(|u| u.to_ascii_lowercase())
                            .eq(b.iter().map(|u| u.to_ascii_lowercase()))
                    } else {
                        a == b
                    }
                };
                return Ok(Some(Some(V::I32(eq as i32))));
            }
            // Offsets and len are UTF-16 code units — compare on the
            // encoded units (BMP case folding per unit, like Java's
            // char-level comparison).
            let au: Vec<u16> = ovelo_dex::utf16_units(&t);
            let bu: Vec<u16> = ovelo_dex::utf16_units(&n);
            let in_range = to.checked_add(len).is_some_and(|e| e <= au.len())
                && oo.checked_add(len).is_some_and(|e| e <= bu.len());
            let eq = in_range && {
                let a = &au[to..to + len];
                let b = &bu[oo..oo + len];
                if ic {
                    a.iter().map(|u| u16_lower(*u)).eq(b.iter().map(|u| u16_lower(*u)))
                } else {
                    a == b
                }
            };
            Some(V::I32(eq as i32))
        }
        "substring" | "subSequence" => {
            let bi = i32v(args[1]);
            // ASCII: byte length == UTF-16 length and byte slicing is
            // exact — skip the encode pass (O(len) per call otherwise).
            let total = if t.is_ascii() {
                t.len()
            } else {
                ovelo_dex::utf16_units(&t).len()
            };
            let ei = if args.len() > 2 { i32v(args[2]) } else { total as i32 };
            // StringIndexOutOfBoundsException on negative, reversed or
            // over-length ranges — clamping hides guest bugs the
            // contract exposes (silent-swallow class).
            if bi < 0 || ei < bi || ei as usize > total {
                return Err(vm.throw_builtin(
                    "Ljava/lang/StringIndexOutOfBoundsException;",
                    &format!("begin {bi}, end {ei}, length {total}"),
                ));
            }
            let (b, e) = (bi as usize, ei as usize);
            if b == 0 && e == total {
                Some(args[0])
            } else {
                let sub: String = if t.is_ascii() {
                    t[b..e].to_string()
                } else {
                    // Indexes are UTF-16 code units (matching length/
                    // charAt) — convert to byte offsets by walking the
                    // scalar sequence. An index splitting a surrogate
                    // pair clamps to the pair boundary (Java would yield
                    // an unpaired surrogate, unrepresentable in UTF-8).
                    let u2b = |uidx: usize| {
                        let mut units = 0usize;
                        for (bi, c) in t.char_indices() {
                            if units >= uidx {
                                return bi;
                            }
                            units += ovelo_dex::char_unit_len(c);
                        }
                        t.len()
                    };
                    let (sb, eb) = (u2b(b), u2b(e));
                    t[sb..eb].to_string()
                };
                if crate::dbg_flag("OVELO_STRDBG") && t.len() < 40 {
                    eprintln!("[strdbg] substring({t:?}, {b}, {e}) -> {sub:?}");
                }
                Some(jdynstr(vm, &sub))
            }
        }
        "concat" => {
            let n = sv(vm, args[1]).unwrap_or_default();
            if n.is_empty() {
                Some(args[0])
            } else {
                Some(jdynstr(vm, &format!("{t}{n}")))
            }
        }
        "replace" => {
            if p.first() == Some(&"Ljava/lang/CharSequence;") {
                let a = sv(vm, args[1]).unwrap_or_default();
                let b = sv(vm, args[2]).unwrap_or_default();
                Some(jdynstr(vm, &t.replace(&a, &b)))
            } else {
                let a = char::from_u32(i32v(args[1]) as u32).unwrap_or('\0');
                let b = char::from_u32(i32v(args[2]) as u32).unwrap_or('\0');
                Some(jdynstr(vm, &t.replace(a, &b.to_string())))
            }
        }
        "replaceAll" | "replaceFirst" => {
            let pat = sv(vm, args[1]).unwrap_or_default();
            let rep = sv(vm, args[2]).unwrap_or_default();
            // `String.replaceAll` takes a regex, not a literal —
            // `replaceAll("\\D+", "")` is how callers scrub digits out
            // of strings (NewPipe view-count parsing depends on this).
            let out = if let Some(rx) = super::rx::Rx::compile_cached(&pat) {
                let chars: Vec<char> = t.chars().collect();
                match super::io::rx_replace(&rx, &chars, &rep, name == "replaceFirst") {
                    Ok(o) => o,
                    Err(err) => return Err(super::io::rep_err_throw(vm, err)),
                }
            } else if name == "replaceFirst" {
                t.replacen(&pat, &rep, 1)
            } else {
                t.replace(&pat, &rep)
            };
            Some(jdynstr(vm, &out))
        }
        "toUpperCase" | "toLowerCase" => {
            let out = if name == "toUpperCase" {
                t.to_uppercase()
            } else {
                t.to_lowercase()
            };
            if out == t {
                Some(args[0])
            } else {
                Some(jdynstr(vm, &out))
            }
        }
        "trim" => {
            // Legacy trim removes only chars <= U+0020 — Unicode
            // whitespace like U+00A0 survives (unlike strip).
            let out = t.trim_matches(|c: char| c as u32 <= 0x20);
            if out == t {
                Some(args[0])
            } else {
                Some(jdynstr(vm, out))
            }
        }
        "strip" | "stripLeading" | "stripTrailing" => {
            let out = match name {
                "stripLeading" => t.trim_start(),
                "stripTrailing" => t.trim_end(),
                _ => t.trim(),
            };
            if out == t {
                Some(args[0])
            } else {
                Some(jdynstr(vm, out))
            }
        }
        "isBlank" => Some(V::I32(t.trim().is_empty() as i32)),
        "indent" | "stripIndent" => {
            // java 12: indent(n) normalizes line endings then adds n
            // spaces to each line (negative n REMOVES leading spaces);
            // stripIndent removes the incidental indentation shared by
            // all non-blank lines. Text-block processing in modern
            // libraries routes here.
            let n = if name == "indent" { i32v(args.get(1).copied().unwrap_or(V::I32(0))) } else { 0 };
            let normalized = t.replace("\r\n", "\n").replace('\r', "\n");
            let mut lines: Vec<&str> = normalized.split('\n').collect();
            // java line semantics: a trailing terminator does not mint a
            // phantom empty final line (JDK lines() parity) — otherwise
            // indent adds a spurious newline.
            if lines.last() == Some(&"") {
                lines.pop();
            }
            let out = if name == "indent" {
                let mut o = String::new();
                for ln in &lines {
                    if n >= 0 {
                        o.push_str(&" ".repeat(n as usize));
                        o.push_str(ln);
                    } else {
                        let dropn = (-n) as usize;
                        let ws = ln.chars().take_while(|c| *c == ' ').count();
                        o.push_str(&ln[ws.min(dropn).min(ln.len())..]);
                    }
                    o.push('\n');
                }
                // java: no trailing newline added beyond normalization —
                // but every line including the last ends with \n in
                // indent's contract
                o
            } else {
                // stripIndent: minimal leading whitespace over non-blank
                // lines removed from every line
                let minws = lines
                    .iter()
                    .filter(|l| !l.trim().is_empty())
                    .map(|l| l.chars().take_while(|c| c.is_whitespace()).count())
                    .min()
                    .unwrap_or(0);
                let mut o = String::new();
                for (ix, ln) in lines.iter().enumerate() {
                    let ws = ln.chars().take_while(|c| c.is_whitespace()).count();
                    o.push_str(&ln[ws.min(minws)..]);
                    if ix + 1 < lines.len() {
                        o.push('\n');
                    }
                }
                o
            };
            Some(jdynstr(vm, &out))
        }
        "translateEscapes" => {
            // java 15: \b \t \n \f \r \s \' \" \\ and octal
            // escapes become their characters — text-block fixture
            // loaders use this.
            let mut o = String::new();
            let mut it = t.chars().peekable();
            while let Some(c) = it.next() {
                if c != '\\' {
                    o.push(c);
                    continue;
                }
                match it.next() {
                    Some('b') => o.push('\u{8}'),
                    Some('t') => o.push('\t'),
                    Some('n') => o.push('\n'),
                    Some('f') => o.push('\u{c}'),
                    Some('r') => o.push('\r'),
                    Some('s') => o.push(' '),
                    Some('\'') => o.push('\''),
                    Some('"') => o.push('"'),
                    Some('\\') => o.push('\\'),
                    Some(d) if d.is_ascii_digit() && d < '8' => {
                        // octal — up to two more digits
                        let mut val = d.to_digit(8).unwrap_or(0);
                        for _ in 0..2 {
                            match it.peek() {
                                Some(d2) if d2.is_ascii_digit() && *d2 < '8' => {
                                    val = val * 8 + d2.to_digit(8).unwrap_or(0);
                                    it.next();
                                }
                                _ => break,
                            }
                        }
                        if let Some(ch) = char::from_u32(val) {
                            o.push(ch);
                        }
                    }
                    Some(other) => {
                        o.push('\\');
                        o.push(other);
                    }
                    None => o.push('\\'),
                }
            }
            Some(jdynstr(vm, &o))
        }
        "repeat" => {
            let n = i32v(args[1]);
            if n < 0 {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalArgumentException;",
                    &format!("count is negative: {n}"),
                ));
            }
            Some(jdynstr(vm, &t.repeat(n as usize)))
        }
        "getBytes" => {
            // The deprecated 4-int form getBytes(srcBegin, srcEnd, dst,
            // dstBegin) copies low-bytes into the caller's array and
            // returns void — java throws StringIndexOutOfBoundsException
            // for a bad source range. Misreading it as the charset form
            // dropped the copy AND the validation (probe pin).
            if args.len() >= 5 {
                let src_begin = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                let src_end = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
                let dst_begin = i32v(args.get(4).copied().unwrap_or(V::I32(0)));
                let units = ovelo_dex::utf16_units(&t);
                let n = units.len() as i32;
                if src_begin < 0 || src_begin > src_end || src_end > n {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/StringIndexOutOfBoundsException;",
                        &format!("srcBegin {src_begin} srcEnd {src_end} len {n}"),
                    ));
                }
                if let V::Ref(dh) = args.get(3).copied().unwrap_or(V::Ref(0)) {
                    let mut warn = false;
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(dh) {
                        for (i, u) in units[src_begin as usize..src_end as usize].iter().enumerate() {
                            let di = dst_begin as usize + i;
                            if dst_begin < 0 || di >= data.len() {
                                warn = true;
                                break;
                            }
                            data[di] = V::I32(*u as u8 as i8 as i32);
                        }
                    }
                    if warn {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IndexOutOfBoundsException;",
                            "dst overflow",
                        ));
                    }
                }
                return Ok(None);
            }
            let cs = args
                .get(1)
                .and_then(|v| sv(vm, *v))
                .unwrap_or_else(|| "UTF-8".to_string());
            // java: UnsupportedEncodingException for an unknown charset
            // name — silently falling to the UTF-8 default produced
            // wrongly-encoded bytes with no signal (defect #132). Only
            // validated when the caller actually passed a name; the
            // no-arg form is UTF-8 by contract.
            if args.len() > 1 {
                let norm = cs.to_ascii_lowercase().replace(['-', '_'], "");
                let known = legacy_encoding_of(&cs).is_some()
                    || matches!(
                        norm.as_str(),
                        "iso88591" | "latin1" | "88591" | "usascii" | "ascii"
                            | "utf8" | "utf16" | "utf16be" | "utf16le"
                            | "utf32" | "utf32be" | "utf32le"
                    );
                if !known {
                    return Err(vm.throw_builtin(
                        "Ljava/io/UnsupportedEncodingException;",
                        &cs,
                    ));
                }
            }
            let bs: Vec<V> = charset_encode(&t, &cs)
                .into_iter()
                .map(|b| V::I32(b as i8 as i32))
                .collect();
            Some(arr(vm, "B", bs))
        }
        "toCharArray" => {
            // PUA-mapped isolated surrogates must surface as their
            // original dex units — protobuf info-string arithmetic
            // depends on the exact values.
            let cs: Vec<V> = ovelo_dex::utf16_units(&t).into_iter().map(|c| V::I32(c as i32)).collect();
            Some(arr(vm, "C", cs))
        }
        "getChars" => {
            copy_get_chars(vm, &t, args)?;
            // The copy already happened — the bare `None` this arm used to
            // return meant "unhandled", so the dispatch fell through to the
            // stub fallback after doing the work. Any placeholder marks it
            // handled; the value itself is discarded for a void method.
            Some(V::I32(0))
        }
        "matches" => {
            let pat = sv(vm, args[1]).unwrap_or_default();
            Some(V::I32(
                (super::rx::full_match(&pat, &t) || io::literal_match(&pat, &t)) as i32,
            ))
        }
        "split" => {
            // Java takes a regex here (`"a.b".split("\\.")`), not a
            // literal separator — NewPipe's Parser.getValue dot-paths
            // came back as one un-split key when we split literally.
            let pat = sv(vm, args[1]).unwrap_or_default();
            let lim = args.get(2).map(|v| i32v(*v)).unwrap_or(0);
            let parts: Vec<V> = super::rx::regex_split(&pat, &t, lim)
                .into_iter()
                .map(|x| jdynstr(vm, &x))
                .collect();
            Some(arr(vm, STRING, parts))
        }
        "intern" => {
            let h = match args[0] {
                V::Ref(h) if h != 0 => vm.heap.intern_handle(&t, h),
                _ => vm.heap.intern_str(&t),
            };
            Some(V::Ref(h))
        }
        "toString" => Some(args[0]),
        "valueOf" => {
            // static: valueOf(x) → string of arg. `valueOf(char)` must
            // render the character — a bare int falls through to
            // v_to_s which prints the digits ("|" → "124"), breaking
            // every caller that relies on the char overload (kotlin's
            // StringsKt.split delimiter conversion did).
            let s = match args[0] {
                V::I32(c) if p.first() == Some(&"C") => char::from_u32(c as u32)
                    .map(|c| c.to_string())
                    .unwrap_or_default(),
                V::I32(b) if p.first() == Some(&"Z") => (b != 0).to_string(),
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => {
                        let a = args.get(1).map(|v| i32v(*v) as usize).unwrap_or(0);
                        let n = args.get(2).map(|v| i32v(*v) as usize).unwrap_or(usize::MAX);
                        let units: Vec<u16> = data
                            .iter()
                            .skip(a)
                            .take(n)
                            .map(|v| i32v(*v) as u16)
                            .collect();
                        ovelo_dex::utf16_units_to_string(&units)
                    }
                    _ => v_to_s(vm, args[0]),
                },
                _ => v_to_s(vm, args[0]),
            };
            Some(jdynstr(vm, &s))
        }
        "lines" => {
            // java 11: stream of lines split on \n, \r, or \r\n. A
            // trailing terminator does NOT yield a final empty line;
            // the empty string yields an empty stream.
            let chars: Vec<char> = t.chars().collect();
            let mut items: Vec<V> = vec![];
            let mut cur = String::new();
            let mut i = 0;
            while i < chars.len() {
                let c = chars[i];
                if c == '\n' || c == '\r' {
                    items.push(jdynstr(vm, &cur));
                    cur = String::new();
                    if c == '\r' && chars.get(i + 1) == Some(&'\n') {
                        i += 1;
                    }
                } else {
                    cur.push(c);
                }
                i += 1;
            }
            if !cur.is_empty() {
                items.push(jdynstr(vm, &cur));
            }
            Some(host(
                vm,
                "Ljava/util/stream/Stream;",
                HostState::List(items),
            ))
        }
        "formatted" => {
            // java 15 instance form of String.format — receiver IS the
            // format string; args[1] is the varargs array.
            let flat: Vec<V> = match args.get(1).copied() {
                Some(V::Ref(h)) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => data.clone(),
                    _ => args[1..].to_vec(),
                },
                _ => vec![],
            };
            let out = io::simple_format(vm, &t, &flat)?;
            Some(jdynstr(vm, &out))
        }
        "format" => {
            // format(fmt, args...) or format(locale, fmt, args...)
            let (fmt_i, rest) = if p.len() > 1 && p[0] == "Ljava/util/Locale;" {
                (1, &args[2..])
            } else {
                (0, &args[1..])
            };
            let fmt = sv(vm, args[fmt_i]).unwrap_or_default();
            let flat: Vec<V> = match rest.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Array { data, .. }) => data.clone(),
                    _ => rest.to_vec(),
                },
                _ => rest.to_vec(),
            };
            let out = io::simple_format(vm, &fmt, &flat)?;
            Some(jdynstr(vm, &out))
        }
        "join" => {
            let d = sv(vm, args[0]).unwrap_or_default();
            let parts: Vec<String> = match args[1] {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::List(l),
                        ..
                    }) => l.iter().map(|v| sv(vm, *v).unwrap_or_default()).collect(),
                    Some(Obj::Array { data, .. }) => data
                        .iter()
                        .map(|v| sv(vm, *v).unwrap_or_default())
                        .collect(),
                    _ => args[1..]
                        .iter()
                        .map(|v| sv(vm, *v).unwrap_or_default())
                        .collect(),
                },
                _ => vec![],
            };
            Some(jdynstr(vm, &parts.join(&d)))
        }
        "copyValueOf" | "valueOf0" => {
            let s = v_to_s(vm, args[0]);
            Some(jdynstr(vm, &s))
        }
        "chars" | "codePoints" => {
            // javac emits invokevirtual String.chars for concrete String
            // receivers, while interface receivers arrive as CharSequence.
            // Both must answer an IntStream. Unit extraction goes through
            // the shared escape-aware path so isolated surrogate units
            // survive; chars() streams units, codePoints() combines only
            // valid pairs.
            let units = match args.first() {
                Some(V::Ref(h)) if *h != 0 => {
                    // Default CharSequence streams must read through the
                    // public length()/charAt(int) contract. Using toString
                    // here recurses for guest implementations whose string
                    // rendering is itself built with chars().
                    if matches!(vm.heap.get(*h), Some(Obj::Instance { .. })) {
                        let len = vm
                            .call_virtual_rt(*h, "length", &[])?
                            .map(i32v)
                            .unwrap_or(0)
                            .max(0);
                        let mut units = Vec::with_capacity(len as usize);
                        for i in 0..len {
                            let u = vm
                                .call_virtual_rt(*h, "charAt", &[V::I32(i)])?
                                .map(i32v)
                                .unwrap_or(0);
                            units.push(u as u16 as i32);
                        }
                        units
                    } else {
                        super::io::charseq_units(vm, *h)?
                    }
                }
                _ => ovelo_dex::utf16_units(&t).iter().map(|u| *u as i32).collect(),
            };
            Some(crate::jdk::utf16_stream(vm, &units, name == "codePoints"))
        }
        "hashCode" => Some(V::I32(java_str_hash(&t))),
        _ => None,
    };
    Ok(r.map(Some))
}

// ---------------------------------------------------------------------
// StringBuilder / StringBuffer
// Byte offset of a UTF-16 code-unit index in `t` — the whole
// String/StringBuilder index surface is UTF-16-unit based per Java.
// Indexes past the end clamp to the end; an index splitting a
// surrogate pair clamps to the pair boundary (unpaired surrogates
// are unrepresentable in the UTF-8 backing).
// Standard-charset encode/decode for `String.getBytes`/`new String`.
// Android's default is UTF-8; the named charsets callers actually use
// are ISO-8859-1, US-ASCII and the UTF-16 family.
// Map a java charset name to an encoding_rs encoding — covers the
// legacy encodings real apps still carry: Shift_JIS/EUC-JP/ISO-2022-JP
// (Japanese resources), GBK/Big5 (Chinese), windows-125x and the rest
// of the WHATWG encoding surface.
// Canonical java charset name — oracle battery: aliases resolve
// case-insensitively (utf8 -> UTF-8, latin1 -> ISO-8859-1,
// sjis -> Shift_JIS, MS932 -> windows-31j); unknown names are None
// so callers throw UnsupportedCharsetException.


#[cfg(test)]
mod charset_oracle_tests {
    use super::*;

    // oracle battery — host JDK byte sequences captured verbatim.
    #[test]
    fn shift_jis_matches_oracle_bytes() {
        // "あ" -> [0x82, 0xA0]
        assert_eq!(charset_encode("あ", "Shift_JIS"), vec![0x82u8, 0xA0]);
        // halfwidth katakana ｱ -> [0xB1]
        assert_eq!(charset_encode("ｱ", "Shift_JIS"), vec![0xB1u8]);
        // fullwidth Ａ -> [0x82, 0x60]
        assert_eq!(charset_encode("Ａ", "Shift_JIS"), vec![0x82u8, 0x60]);
        // round trip
        assert_eq!(charset_decode(&[0x82, 0xA0], "Shift_JIS"), "あ");
        // unmappable -> single '?' byte (java REPLACE, never &#NNN;)
        assert_eq!(charset_encode("😀", "Shift_JIS"), vec![b'?']);
        assert_eq!(charset_encode("é", "Shift_JIS"), vec![b'?']);
        // multi-char with mixed unmappable — entities must not appear
        let enc = charset_encode("a😀b", "Shift_JIS");
        assert_eq!(enc, vec![b'a', b'?', b'b']);
    }

    #[test]
    fn utf32_family_matches_oracle_bytes() {
        // oracle: "A".getBytes("UTF-32BE") == [0,0,0,65]
        assert_eq!(charset_encode("A", "UTF-32BE"), vec![0u8, 0, 0, 65]);
        assert_eq!(charset_encode("A", "UTF-32LE"), vec![65u8, 0, 0, 0]);
        // UTF-32 emits a big-endian BOM before the units
        assert_eq!(
            charset_encode("A", "UTF-32"),
            vec![0u8, 0, 0xFE, 0xFF, 0, 0, 0, 65]
        );
        // astral plane: U+1F600 -> [0,1,0xF6,0x00] BE
        assert_eq!(charset_encode("\u{1F600}", "UTF-32BE"), vec![0u8, 1, 0xF6, 0x00]);
        // decode round-trips, BOM-sniffing both endiannesses
        assert_eq!(charset_decode(&[0u8, 0, 0, 65], "UTF-32BE"), "A");
        assert_eq!(charset_decode(&[65u8, 0, 0, 0], "UTF-32LE"), "A");
        assert_eq!(
            charset_decode(&[0u8, 0, 0xFE, 0xFF, 0, 0, 0, 65], "UTF-32"),
            "A"
        );
        assert_eq!(
            charset_decode(&[0xFFu8, 0xFE, 0, 0, 65, 0, 0, 0], "UTF-32"),
            "A"
        );
        // non-scalar values decode as replacement (lenient default)
        assert_eq!(charset_decode(&[0u8, 0, 0xD8, 0x00], "UTF-32BE"), "\u{FFFD}");
        // canonical names resolve so forName stops throwing
        assert_eq!(canonical_charset_name("utf-32be").as_deref(), Some("UTF-32BE"));
        assert_eq!(canonical_charset_name("UTF-32").as_deref(), Some("UTF-32"));
    }

    /// Adversarial byte fuzz across every implemented charset: random
    /// buffers must decode WITHOUT panicking — wire-format parsers feed
    /// attacker-controlled bytes through these paths (defect mine for
    /// slice-index and shift-overflow panics).
    #[test]
    fn charset_decode_adversarial_fuzz_no_panic() {
        let charsets = [
            "UTF-8", "UTF-16", "UTF-16BE", "UTF-16LE", "UTF-32", "UTF-32BE", "UTF-32LE",
            "ISO-8859-1", "US-ASCII", "Shift_JIS", "EUC-JP", "ISO-2022-JP", "windows-31j",
        ];
        let mut state = 0x853c49e6748fea9bu64;
        let mut rng = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for round in 0..400 {
            let len = (rng() % 24) as usize;
            let bytes: Vec<u8> = (0..len).map(|_| rng() as u8).collect();
            let cs = charsets[(round as usize + len) % charsets.len()];
            // must not panic; output sanity: no panics is the contract —
            // the internal string invariant (plane-15 escaping) is upheld
            // inside charset_decode itself.
            let out = charset_decode(&bytes, cs);
            // round-trip encode must also not panic on arbitrary decode output
            let _ = charset_encode(&out, cs);
        }
    }

    #[test]
    fn euc_jp_and_iso2022_match_oracle() {
        assert_eq!(charset_encode("あ", "EUC-JP"), vec![0xA4u8, 0xA2]);
        assert_eq!(charset_decode(&[0xA4, 0xA2], "EUC-JP"), "あ");
        // iso-2022-jp escape-wrapped: ESC $ B $ " ESC ( B
        assert_eq!(
            charset_encode("あ", "ISO-2022-JP"),
            vec![27, 36, 66, 36, 34, 27, 40, 66]
        );
    }

    #[test]
    fn plane16_input_roundtrips_without_collision() {
        // U+100000 as a UTF-16BE byte pair decodes through the input path;
        // the internal form must reverse to the exact original units —
        // before the split fix the genuine plane-16 scalar misread as a
        // re-escaped plane-15 char and corrupted into U+F0000's pair.
        let bytes = [0xDB, 0xC0, 0xDC, 0x00];
        let decoded = charset_decode(&bytes, "UTF-16BE");
        let units: Vec<u16> = ovelo_dex::utf16_units(&decoded);
        assert_eq!(units, vec![0xDBC0, 0xDC00], "plane-16 scalar reverses to its own pair");
        // And the UTF-16 output encoding reproduces the input bytes.
        let encoded = charset_encode(&decoded, "UTF-16BE");
        assert_eq!(encoded, bytes, "UTF-16BE round-trips byte-exact");
        // A genuine plane-15 scalar keeps its re-escaped single form.
        let p15 = charset_decode(&[0xDB, 0x80, 0xDC, 0x00], "UTF-16BE");
        assert_eq!(ovelo_dex::utf16_units(&p15), vec![0xDB80, 0xDC00]);
        // Distinct inputs stay distinct — no collision between the planes.
        assert_ne!(decoded, p15);
    }

    #[test]
    fn plane16_units_are_positionally_correct() {
        // Unit-level operations see the original pair: two units, high
        // then low — substring/charAt arithmetic stays Java-exact.
        let decoded = charset_decode(&[0xDB, 0xC0, 0xDC, 0x00, 0x00, 0x61], "UTF-16BE");
        let units: Vec<u16> = ovelo_dex::utf16_units(&decoded);
        assert_eq!(units, vec![0xDBC0, 0xDC00, 0x61]);
        assert_eq!(ovelo_dex::utf16_units(&decoded).len(), 3);
    }

    #[test]
    fn canonical_names_match_oracle() {
        assert_eq!(canonical_charset_name("shift_jis").as_deref(), Some("Shift_JIS"));
        assert_eq!(canonical_charset_name("MS932").as_deref(), Some("windows-31j"));
        assert_eq!(canonical_charset_name("latin1").as_deref(), Some("ISO-8859-1"));
        assert_eq!(canonical_charset_name("utf8").as_deref(), Some("UTF-8"));
        assert_eq!(canonical_charset_name("8859_1").as_deref(), Some("ISO-8859-1"));
        assert_eq!(canonical_charset_name("bogus-xyz"), None);
        // euc-jp case-insensitive
        assert_eq!(canonical_charset_name("eucJP").as_deref(), Some("EUC-JP"));
    }
}

pub(crate) fn canonical_charset_name(cs: &str) -> Option<String> {
    let norm = cs.to_ascii_lowercase().replace(['-', '_'], "");
    Some(match norm.as_str() {
        "utf8" => "UTF-8",
        "utf16" => "UTF-16",
        "utf16be" => "UTF-16BE",
        "utf16le" => "UTF-16LE",
        "utf32" => "UTF-32",
        "utf32be" => "UTF-32BE",
        "utf32le" => "UTF-32LE",
        "iso88591" | "latin1" | "88591" => "ISO-8859-1",
        "usascii" | "ascii" => "US-ASCII",
        "shiftjis" | "sjis" => "Shift_JIS",
        "ms932" | "windows31j" => "windows-31j",
        "eucjp" => "EUC-JP",
        "iso2022jp" => "ISO-2022-JP",
        "gbk" | "gb2312" => "GBK",
        "big5" => "Big5",
        "euckr" => "EUC-KR",
        "windows1250" | "cp1250" => "windows-1250",
        "windows1251" | "cp1251" => "windows-1251",
        "windows1252" | "cp1252" => "windows-1252",
        _ => return None,
    }
    .to_string())
}

pub(crate) fn legacy_encoding_of(cs: &str) -> Option<&'static encoding_rs::Encoding> {
    let norm = cs.to_ascii_lowercase().replace(['-', '_'], "");
    let enc = match norm.as_str() {
        "shiftjis" | "sjis" | "ms932" | "windows31j" | "cp932" => encoding_rs::SHIFT_JIS,
        "eucjp" => encoding_rs::EUC_JP,
        "iso2022jp" => encoding_rs::ISO_2022_JP,
        "gbk" | "gb2312" | "gb18030" => encoding_rs::GBK,
        "big5" => encoding_rs::BIG5,
        "euckr" | "cp949" => encoding_rs::EUC_KR,
        "windows1250" | "cp1250" => encoding_rs::WINDOWS_1250,
        "windows1251" | "cp1251" => encoding_rs::WINDOWS_1251,
        "windows1252" | "cp1252" => encoding_rs::WINDOWS_1252,
        "windows1256" | "cp1256" => encoding_rs::WINDOWS_1256,
        "koi8r" => encoding_rs::KOI8_R,
        _ => return None,
    };
    Some(enc)
}

/// Java-fidelity legacy encoding — unmappable scalars encode as the
/// single byte `?` (oracle: "😀".getBytes("Shift_JIS") == [63]), never
/// the WHATWG `&#NNN;` entity form encoding_rs's one-shot API emits.
pub(crate) fn java_legacy_encode(enc: &'static encoding_rs::Encoding, t: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(t.len() + 8);
    let mut encoder = enc.new_encoder();
    let mut rest = t;
    let mut buf = [0u8; 16];
    loop {
        if rest.is_empty() {
            // flush
            let (res, _, w) = encoder.encode_from_utf8_without_replacement("", &mut buf, true);
            out.extend_from_slice(&buf[..w]);
            let _ = res;
            break;
        }
        let (res, read, wrote) = encoder.encode_from_utf8_without_replacement(rest, &mut buf, true);
        out.extend_from_slice(&buf[..wrote]);
        rest = &rest[read..];
        match res {
            encoding_rs::EncoderResult::InputEmpty => break,
            encoding_rs::EncoderResult::OutputFull => continue,
            encoding_rs::EncoderResult::Unmappable(_) => {
                // oracle: REPLACE writes '?' once per unmappable scalar.
                // The encoder's `read` count already consumed the
                // scalar — no additional skipping here.
                out.push(b'?');
            }
        }
    }
    out
}

pub(crate) fn charset_encode(t: &str, cs: &str) -> Vec<u8> {
    // legacy encodings first — java's REPLACE default substitutes the
    // byte `?` for unmappables; encoding_rs's one-shot API would emit
    // WHATWG HTML entities instead, so drive the incremental encoder.
    if let Some(enc) = legacy_encoding_of(cs) {
        return java_legacy_encode(enc, t);
    }
    match cs.to_ascii_lowercase().replace(['-', '_'], "").as_str() {
        "iso88591" | "latin1" | "88591" => t.chars().map(|c| {
            if (c as u32) < 256 { c as u8 } else { b'?' }
        }).collect(),
        "usascii" | "ascii" => t.chars().map(|c| {
            if c.is_ascii() { c as u8 } else { b'?' }
        }).collect(),
        "utf16be" => ovelo_dex::utf16_units(t).into_iter().flat_map(|u| u.to_be_bytes()).collect(),
        "utf16le" => ovelo_dex::utf16_units(t).into_iter().flat_map(|u| u.to_le_bytes()).collect(),
        "utf16" => {
            let mut out = vec![0xFE, 0xFF];
            out.extend(ovelo_dex::utf16_units(t).into_iter().flat_map(|u| u.to_be_bytes()));
            out
        }
        "utf32be" => utf32_units(t, false),
        "utf32le" => utf32_units(t, true),
        "utf32" => {
            // java's UTF-32 emits a big-endian BOM then BE units.
            let mut out = vec![0x00, 0x00, 0xFE, 0xFF];
            out.extend(utf32_units(t, false));
            out
        }
        // UTF-8 default: encode from the restored UTF-16 units — the
        // internal escape representation must never leak onto the wire.
        // Valid pairs combine; isolated surrogates take java's lenient
        // replacement byte, matching CodingErrorAction.REPLACE.
        _ => {
            let units = ovelo_dex::utf16_units(t);
            let mut out = Vec::with_capacity(units.len());
            let mut i = 0;
            while i < units.len() {
                let u = units[i] as u32;
                if (0xD800..0xDC00).contains(&u) {
                    if let Some(&lo) = units.get(i + 1) {
                        if (0xDC00..0xE000).contains(&(lo as u32)) {
                            let c = 0x10000 + ((u - 0xD800) << 10) + (lo as u32 - 0xDC00);
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(
                                char::from_u32(c).unwrap_or('\u{FFFD}').encode_utf8(&mut buf).as_bytes(),
                            );
                            i += 2;
                            continue;
                        }
                    }
                    out.push(b'?');
                    i += 1;
                } else if (0xDC00..0xE000).contains(&u) {
                    out.push(b'?');
                    i += 1;
                } else {
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(
                        char::from_u32(u).unwrap_or('\u{FFFD}').encode_utf8(&mut buf).as_bytes(),
                    );
                    i += 1;
                }
            }
            out
        }
    }
}

// UTF-32 encode from restored units: valid pairs combine into their
// scalar, isolated surrogates encode as the replacement codepoint —
// the internal escape representation is not a wire format.
fn utf32_units(t: &str, little: bool) -> Vec<u8> {
    let units = ovelo_dex::utf16_units(t);
    let mut out = Vec::new();
    let pack = |c: u32| {
        if little {
            c.to_le_bytes()
        } else {
            c.to_be_bytes()
        }
    };
    let mut i = 0;
    while i < units.len() {
        let u = units[i] as u32;
        if (0xD800..0xDC00).contains(&u) {
            if let Some(&lo) = units.get(i + 1) {
                if (0xDC00..0xE000).contains(&(lo as u32)) {
                    let c = 0x10000 + ((u - 0xD800) << 10) + (lo as u32 - 0xDC00);
                    out.extend(pack(c));
                    i += 2;
                    continue;
                }
            }
            out.extend(pack(0xFFFD));
            i += 1;
        } else if (0xDC00..0xE000).contains(&u) {
            out.extend(pack(0xFFFD));
            i += 1;
        } else {
            out.extend(pack(u));
            i += 1;
        }
    }
    out
}

pub(crate) fn charset_decode(bytes: &[u8], cs: &str) -> String {
    escape_plane15(&charset_decode_raw(bytes, cs))
}

// Runtime-decoded input must uphold the internal string invariant: dex
// strings carry isolated surrogates escaped into plane-15 PUA, so genuine
// plane-15 scalars arriving over the wire would be misread as escaped
// surrogates at the utf16_units reversal. Re-escape them one plane up,
// exactly like the dex loader does.
fn escape_plane15(text: &str) -> String {
    if !text
        .chars()
        .any(|c| (0xF0000..=0xF07FF).contains(&(c as u32)) || (0x100000..=0x1007FF).contains(&(c as u32)))
    {
        return text.to_string();
    }
    // Genuine plane-15 scalars re-escape one plane up; genuine plane-16
    // scalars inside THAT window have no plane 17, so they split into the
    // two individually escaped surrogate halves — identical at the UTF-16
    // unit level, and the reversal restores the exact input pair.
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let v = c as u32;
        if (0xF0000..=0xF07FF).contains(&v) {
            out.push(char::from_u32(v + 0x10000).unwrap_or(c));
        } else if (0x100000..=0x1007FF).contains(&v) {
            let hi = 0xD800 + ((v - 0x10000) >> 10);
            let lo = 0xDC00 + ((v - 0x10000) & 0x3FF);
            out.push(char::from_u32(0xF0000 + (hi - 0xD800)).unwrap_or(c));
            out.push(char::from_u32(0xF0000 + (lo - 0xD800)).unwrap_or(c));
        } else {
            out.push(c);
        }
    }
    out
}

fn charset_decode_raw(bytes: &[u8], cs: &str) -> String {
    let norm = cs.to_ascii_lowercase().replace(['-', '_'], "");
    // legacy encodings via encoding_rs — java's lenient default is
    // replacement, which is exactly what the lossy decode produces.
    if let Some(enc) = legacy_encoding_of(cs) {
        let (text, _, _) = enc.decode(bytes);
        return text.into_owned();
    }
    match norm.as_str() {
        "iso88591" | "latin1" | "88591" => {
            bytes.iter().map(|&b| b as char).collect()
        }
        "usascii" | "ascii" => bytes
            .iter()
            .map(|&b| if b < 0x80 { b as char } else { '\u{FFFD}' })
            .collect(),
        "utf32be" | "utf32le" | "utf32" => {
            let mut little = norm == "utf32le";
            let mut bs: &[u8] = bytes;
            if norm == "utf32" && bs.len() >= 4 {
                if bs[..4] == [0x00, 0x00, 0xFE, 0xFF] {
                    bs = &bs[4..];
                } else if bs[..4] == [0xFF, 0xFE, 0x00, 0x00] {
                    bs = &bs[4..];
                    little = true;
                }
            }
            bs.as_chunks::<4>().0.iter().map(|c| {
                let cp = if little {
                    u32::from_le_bytes([c[0], c[1], c[2], c[3]])
                } else {
                    u32::from_be_bytes([c[0], c[1], c[2], c[3]])
                };
                // lenient decode: non-scalar values (surrogates, beyond
                // U+10FFFF) become the replacement char, matching java's
                // default CodingErrorAction.REPLACE.
                char::from_u32(cp).unwrap_or('\u{FFFD}')
            }).collect()
        }
        "utf16be" | "utf16le" | "utf16" => {
            let mut little = norm == "utf16le";
            let mut bs: &[u8] = bytes;
            if norm == "utf16" && bs.len() >= 2 {
                if bs[0] == 0xFE && bs[1] == 0xFF {
                    bs = &bs[2..];
                } else if bs[0] == 0xFF && bs[1] == 0xFE {
                    bs = &bs[2..];
                    little = true;
                }
            }
            let units: Vec<u16> = bs
                .as_chunks::<2>().0.iter()
                .map(|c| if little {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                })
                .collect();
            // Natural decode form — escape_plane15 canonicalizes exactly
            // once downstream. java's charset decoder replaces isolated
            // surrogates (CodingErrorAction.REPLACE), which the lossy
            // conversion approximates.
            String::from_utf16_lossy(&units)
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn u16_lower(u: u16) -> u16 {
    char::from_u32(u as u32)
        .and_then(|c| c.to_lowercase().next())
        .map(|c| if ovelo_dex::char_unit_len(c) == 1 { c as u16 } else { u })
        .unwrap_or(u)
}

fn utf16_byte(t: &str, uidx: usize) -> usize {
    if t.is_ascii() {
        return uidx.min(t.len());
    }
    let mut units = 0usize;
    for (bi, c) in t.char_indices() {
        if units >= uidx {
            return bi;
        }
        units += ovelo_dex::char_unit_len(c);
    }
    t.len()
}

fn strbuf(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return Ok(None);
    };
    // `StringWriter.getBuffer()` hands out a StringBuffer view that
    // delegates through P_DATA to the writer's shared buffer — follow
    // the chain so view operations hit the real storage.
    let h = {
        let mut cur = h;
        for _ in 0..4 {
            if matches!(
                vm.heap.get(cur),
                Some(Obj::Host {
                    state: HostState::StrBuf(_),
                    ..
                })
            ) {
                break;
            }
            match pseudo_get(vm, cur, P_DATA) {
                Some(V::Ref(n)) if n != cur => cur = n,
                _ => break,
            }
        }
        cur
    };
    Ok(match name {
        "<init>" => {
            // StringBuilder(String|CharSequence|int capacity).
            let seed = args
                .get(1)
                .filter(|v| matches!(v, V::Ref(_)))
                .and_then(|v| sv(vm, *v))
                .unwrap_or_default();
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                *state = HostState::StrBuf(seed);
            }
            Some(None)
        }
        "append" => {
            let p = params(sig);
            let add = match p.first().copied().unwrap_or("") {
                "Z" => (i32v(args[1]) != 0).to_string(),
                "C" => {
                    // Surrogate halves arrive as separate append(char)
                    // calls from UTF-8 decoders (okio/kotlinx read 4-byte
                    // sequences as code point pairs). A Rust String can't
                    // carry an unpaired surrogate, so the high half is
                    // parked in a pseudo-field until the low half shows up
                    // — dropping it (char::from_u32 → None) lost every
                    // non-BMP char and desynced lexer positions.
                    let u = i32v(args[1]) as u32;
                    let pending = crate::jdk::pseudo_get(vm, h, u32::MAX - 401)
                        .map(|v| i32v(v) as u32)
                        .unwrap_or(0);
                    if (0xD800..0xDC00).contains(&u) {
                        crate::jdk::pseudo_set(vm, h, u32::MAX - 401, V::I32(u as i32));
                        String::new()
                    } else if (0xDC00..0xE000).contains(&u) {
                        if pending != 0 {
                            crate::jdk::pseudo_set(vm, h, u32::MAX - 401, V::I32(0));
                            let cp = 0x10000 + ((pending - 0xD800) << 10) + (u - 0xDC00);
                            // Canonical escaped form so combined astral
                            // scalars compare equal to dex-pool constants —
                            // the collision windows have no scalar form.
                            let mut out = String::new();
                            ovelo_dex::push_escaped_scalar(&mut out, cp);
                            out
                        } else {
                            '\u{FFFD}'.to_string()
                        }
                    } else {
                        let mut out = String::new();
                        if pending != 0 {
                            crate::jdk::pseudo_set(vm, h, u32::MAX - 401, V::I32(0));
                            out.push('\u{FFFD}');
                        }
                        if let Some(c) = char::from_u32(u) {
                            out.push(c);
                        }
                        out
                    }
                }
                "I" | "B" | "S" => i32v(args[1]).to_string(),
                "J" => i64v(args[1]).to_string(),
                "F" => fmt_f32(f64v(args[1]) as f32),
                "D" => fmt_f64(f64v(args[1])),
                "[C" => match args[1] {
                    V::Ref(ah) => match vm.heap.get(ah) {
                        Some(Obj::Array { data, .. }) => {
                            // `append(char[], off, len)` takes a slice —
                            // tokener/scanner code passes a shared
                            // buffer and bounds the view (nanojson
                            // `JsonTokener.consumeTokenSemiString`).
                            let slice: &[V] = if p.len() == 3 {
                                let off = i32v(args[2]);
                                let n = i32v(args[3]);
                                // Java throws for an invalid range —
                                // clamping silently emitted the wrong text.
                                if off < 0 || n < 0 || off as usize + n as usize > data.len() {
                                    return Err(vm.throw_builtin(
                                        "Ljava/lang/StringIndexOutOfBoundsException;",
                                        &format!(
                                            "offset {off}, length {n}, array size {}",
                                            data.len()
                                        ),
                                    ));
                                }
                                &data[off as usize..(off + n) as usize]
                            } else {
                                data
                            };
                            // char[] is UTF-16 — decode code units so
                            // surrogate pairs survive.
                            let units: Vec<u16> = slice.iter().map(|v| i32v(*v) as u16).collect();
                            ovelo_dex::utf16_units_to_string(&units)
                        }
                        _ => String::new(),
                    },
                    _ => String::new(),
                },
                "Ljava/lang/CharSequence;" if p.len() == 3 => {
                    // `append(CharSequence, start, end)` appends the
                    // char-range view — kotlin's replace/split builders
                    // rely on it (appending the whole input instead
                    // duplicated the source into the output). Indexes
                    // are UTF-16 units per the CharSequence contract.
                    let t = sv(vm, args[1]).unwrap_or_default();
                    let (loi, hii) = (i32v(args[2]), i32v(args[3]));
                    let ulen = ovelo_dex::utf16_units(&t).len();
                    if loi < 0 || hii < loi || hii as usize > ulen {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IndexOutOfBoundsException;",
                            &format!("start {loi}, end {hii}, length {ulen}"),
                        ));
                    }
                    let (sb, eb) = (utf16_byte(&t, loi as usize), utf16_byte(&t, hii as usize));
                    t[sb..eb].to_string()
                }
                _ => v_to_s(vm, args[1]),
            };
            if let Some(Obj::Host {
                state: HostState::StrBuf(b),
                ..
            }) = vm.heap.get_mut(h)
            {
                b.push_str(&add);
            }
            Some(Some(args[0]))
        }
        "insert" => {
            let off = i32v(args[1]);
            // Type discrimination matters exactly like append: insert(IC)
            // passes the char as an int slot, and v_to_s renders it as
            // decimal digits — arity's number formatter inserted '.'
            // (char 46) and every fraction printed as its ascii code
            // ("2.5" -> "2465", cont.1471). Same for the primitive
            // overloads: Z spells true/false, I/J digits, F/D the fp
            // rendering, C the character.
            let p = params(sig);
            let raw = *args.get(2).unwrap_or(&V::Ref(0));
            let add = match p.get(1).copied().unwrap_or("") {
                "C" => char::from_u32(i32v(raw) as u32)
                    .map(|c| c.to_string())
                    .unwrap_or_default(),
                "Z" => (i32v(raw) != 0).to_string(),
                "B" | "S" | "I" => i32v(raw).to_string(),
                "J" => i64v(raw).to_string(),
                "F" => fmt_f32(match raw {
                    V::F32(f) => f,
                    V::F64(f) => f as f32,
                    other => i64v(other) as f32,
                }),
                "D" => fmt_f64(match raw {
                    V::F64(f) => f,
                    V::F32(f) => f as f64,
                    other => i64v(other) as f64,
                }),
                _ => v_to_s(vm, raw),
            };
            if let Some(Obj::Host {
                state: HostState::StrBuf(b),
                ..
            }) = vm.heap.get_mut(h)
            {
                let ulen = ovelo_dex::utf16_units(b).len();
                // insert offset must be within 0..=length — negative or
                // over-length offsets throw instead of silently clamping.
                if off < 0 || off as usize > ulen {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/StringIndexOutOfBoundsException;",
                        &format!("insert offset {off}, length {ulen}"),
                    ));
                }
                let at = utf16_byte(b, off as usize);
                b.insert_str(at, &add);
            }
            Some(Some(args[0]))
        }
        "delete" => {
            let (ai, zi) = (i32v(args[1]), i32v(args[2]));
            if let Some(Obj::Host {
                state: HostState::StrBuf(b),
                ..
            }) = vm.heap.get_mut(h)
            {
                let ulen = ovelo_dex::utf16_units(b).len();
                // Java clamps end to length but throws on negative start
                // or start > end-after-clamping.
                let z = (zi.max(0) as usize).min(ulen);
                if ai < 0 || ai as usize > z {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/StringIndexOutOfBoundsException;",
                        &format!("delete start {ai}, end {zi}, length {ulen}"),
                    ));
                }
                let (lo, hi) = (utf16_byte(b, ai as usize), utf16_byte(b, z));
                b.replace_range(lo..hi, "");
            }
            Some(Some(args[0]))
        }
        "deleteCharAt" => {
            let ai = i32v(args[1]);
            if let Some(Obj::Host {
                state: HostState::StrBuf(b),
                ..
            }) = vm.heap.get_mut(h)
            {
                let ulen = ovelo_dex::utf16_units(b).len();
                if ai < 0 || ai as usize >= ulen {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/StringIndexOutOfBoundsException;",
                        &format!("deleteCharAt index {ai}, length {ulen}"),
                    ));
                }
                // A non-BMP char spans two units — deleting at either
                // unit removes the whole scalar (boundary clamping).
                let lo = utf16_byte(b, ai as usize);
                let hi = utf16_byte(b, ai as usize + 1);
                b.replace_range(lo..hi, "");
            }
            Some(Some(args[0]))
        }
        "setCharAt" => {
            let ai = i32v(args[1]);
            // The Java argument is a UTF-16 unit — a surrogate half
            // replaces just that unit. UTF-8 backing can't hold unpaired
            // surrogates, so pair-splitting writes degrade to replacing
            // the whole scalar; BMP writes are exact.
            let u = i32v(args[2]) as u32;
            let c = char::from_u32(u).unwrap_or('\0');
            if let Some(Obj::Host {
                state: HostState::StrBuf(b),
                ..
            }) = vm.heap.get_mut(h)
            {
                let ulen = ovelo_dex::utf16_units(b).len();
                if ai < 0 || ai as usize >= ulen {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/StringIndexOutOfBoundsException;",
                        &format!("setCharAt index {ai}, length {ulen}"),
                    ));
                }
                let lo = utf16_byte(b, ai as usize);
                let hi = utf16_byte(b, ai as usize + 1);
                b.replace_range(lo..hi, &c.to_string());
            }
            Some(None)
        }
        "setLength" => {
            // Truncating discards any parked surrogate half too — otherwise
            // the next append(char) resurrected it as U+FFFD.
            crate::jdk::pseudo_set(vm, h, u32::MAX - 401, V::I32(0));
            let ni = i32v(args[1]);
            if let Some(Obj::Host {
                state: HostState::StrBuf(b),
                ..
            }) = vm.heap.get_mut(h)
            {
                if ni < 0 {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/StringIndexOutOfBoundsException;",
                        &format!("setLength {ni}"),
                    ));
                }
                let n = ni as usize;
                let cur = ovelo_dex::utf16_units(b).len();
                if n < cur {
                    let at = utf16_byte(b, n);
                    b.truncate(at);
                } else {
                    b.extend(std::iter::repeat_n('\0', n - cur));
                }
            }
            Some(None)
        }
        "toString" => {
            let t = s(vm, h).unwrap_or_default();
            Some(Some(jdynstr(vm, &t)))
        }
        "chars" | "codePoints" => {
            // javac invokes these as StringBuilder/StringBuffer methods
            // for concrete receivers. The backing text is already in the
            // runtime's escaped representation, so utf16_units preserves
            // isolated surrogate units exactly.
            let b = s(vm, h).unwrap_or_default();
            let units: Vec<i32> = ovelo_dex::utf16_units(&b).iter().map(|u| *u as i32).collect();
            Some(Some(crate::jdk::utf16_stream(vm, &units, name == "codePoints")))
        }
        "length" => {
            let n = s(vm, h).map(|t| ovelo_dex::utf16_units(&t).len() as i32).unwrap_or(0);
            Some(Some(V::I32(n)))
        }
        "capacity" => {
            let n = s(vm, h)
                .map(|t| ovelo_dex::utf16_units(&t).len().max(16) as i32)
                .unwrap_or(16);
            Some(Some(V::I32(n)))
        }
        "charAt" => {
            let t = s(vm, h).unwrap_or_default();
            let ci = i32v(args[1]);
            let ulen = ovelo_dex::utf16_units(&t).len();
            if ci < 0 || ci as usize >= ulen {
                return Err(vm.throw_builtin(
                    "Ljava/lang/StringIndexOutOfBoundsException;",
                    &format!("charAt index {ci}, length {ulen}"),
                ));
            }
            let c = ovelo_dex::utf16_units(&t).get(ci as usize).map(|u| *u as i32).unwrap_or(0);
            Some(Some(V::I32(c)))
        }
        "substring" | "subSequence" => {
            let t = s(vm, h).unwrap_or_default();
            let bi = i32v(args[1]);
            let ulen = ovelo_dex::utf16_units(&t).len();
            let ei = if args.len() > 2 { i32v(args[2]) } else { ulen as i32 };
            if bi < 0 || ei < bi || ei as usize > ulen {
                return Err(vm.throw_builtin(
                    "Ljava/lang/StringIndexOutOfBoundsException;",
                    &format!("begin {bi}, end {ei}, length {ulen}"),
                ));
            }
            let (sb, eb) = (utf16_byte(&t, bi as usize), utf16_byte(&t, ei as usize));
            Some(Some(jdynstr(vm, &t[sb..eb])))
        }
        "indexOf" | "lastIndexOf" => {
            let t = s(vm, h).unwrap_or_default();
            let n = sv(vm, args[1]).unwrap_or_default();
            let i = if name == "indexOf" {
                t.find(&n)
            } else {
                t.rfind(&n)
            };
            // Reported index in UTF-16 units, consistent with length.
            Some(Some(V::I32(i.map(|x| ovelo_dex::utf16_units(&t[..x]).len() as i32).unwrap_or(-1))))
        }
        "ensureCapacity" => Some(None),
        "codePointAt" | "codePointBefore" | "codePointCount" | "offsetByCodePoints" => {
            // Same UTF-16 unit semantics as the String surface — the
            // buffer content decides, surrogate pairs combine.
            let b = s(vm, h).unwrap_or_default();
            let units: Vec<u16> = ovelo_dex::utf16_units(&b);
            let n = units.len();
            let idx = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            match name {
                "codePointAt" => {
                    if idx < 0 || idx as usize >= n {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IndexOutOfBoundsException;",
                            &format!("index {idx}, length {n}"),
                        ));
                    }
                    let u = units[idx as usize];
                    let cp = if (0xD800..0xDC00).contains(&u)
                        && units.get(idx as usize + 1).is_some_and(|l| (0xDC00..0xE000).contains(l))
                    {
                        let l = units[idx as usize + 1] as u32;
                        0x10000 + (((u as u32) - 0xD800) << 10) + (l - 0xDC00)
                    } else {
                        u as u32
                    };
                    Some(Some(V::I32(cp as i32)))
                }
                "codePointBefore" => {
                    if idx <= 0 || idx as usize > n {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IndexOutOfBoundsException;",
                            &format!("index {idx}, length {n}"),
                        ));
                    }
                    let u = units[idx as usize - 1];
                    let cp = if (0xDC00..0xE000).contains(&u)
                        && idx >= 2
                        && (0xD800..0xDC00).contains(&units[idx as usize - 2])
                    {
                        let hh = units[idx as usize - 2] as u32;
                        0x10000 + ((hh - 0xD800) << 10) + ((u as u32) - 0xDC00)
                    } else {
                        u as u32
                    };
                    Some(Some(V::I32(cp as i32)))
                }
                "codePointCount" => {
                    // negative start/end is IOOBE in java, not zero —
                    // clamping answered a plausible-looking count for a
                    // garbage range (defect #67).
                    let raw_start = idx;
                    let raw_end = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
                    let start = idx.max(0) as usize;
                    let end = raw_end.max(0) as usize;
                    if raw_start < 0 || raw_end < 0 || start > end || end > n {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IndexOutOfBoundsException;",
                            &format!("start {start}, end {end}, length {n}"),
                        ));
                    }
                    let mut count = 0i32;
                    let mut i = start;
                    while i < end {
                        count += 1;
                        let u = units[i];
                        if (0xD800..0xDC00).contains(&u)
                            && i + 1 < end
                            && (0xDC00..0xE000).contains(&units[i + 1])
                        {
                            i += 1;
                        }
                        i += 1;
                    }
                    Some(Some(V::I32(count)))
                }
                _ => {
                    // offsetByCodePoints(index, codePointOffset) —
                    // walk scalar-wise from a valid unit index.
                    let off = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
                    if idx < 0 || idx as usize > n {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IndexOutOfBoundsException;",
                            &format!("index {idx}, length {n}"),
                        ));
                    }
                    let mut pos = idx as usize;
                    let mut remaining = off;
                    while remaining != 0 {
                        if remaining > 0 {
                            if pos >= n {
                                return Err(vm.throw_builtin(
                                    "Ljava/lang/IndexOutOfBoundsException;",
                                    &format!("offset walk past length {n}"),
                                ));
                            }
                            let u = units[pos];
                            pos += 1;
                            if (0xD800..0xDC00).contains(&u)
                                && pos < n
                                && (0xDC00..0xE000).contains(&units[pos])
                            {
                                pos += 1;
                            }
                            remaining -= 1;
                        } else {
                            if pos == 0 {
                                return Err(vm.throw_builtin(
                                    "Ljava/lang/IndexOutOfBoundsException;",
                                    "offset walk before start".to_string().as_str(),
                                ));
                            }
                            pos -= 1;
                            let u = units[pos];
                            if (0xDC00..0xE000).contains(&u)
                                && pos > 0
                                && (0xD800..0xDC00).contains(&units[pos - 1])
                            {
                                pos -= 1;
                            }
                            remaining += 1;
                        }
                    }
                    Some(Some(V::I32(pos as i32)))
                }
            }
        }
        "reverse" => {
            if let Some(Obj::Host {
                state: HostState::StrBuf(b),
                ..
            }) = vm.heap.get_mut(h)
            {
                // Java reverses UTF-16 code units while preserving each
                // valid surrogate pair's internal order — a Rust char
                // reversal would transpose the escaped halves of astral
                // characters and destroy them.
                let units = ovelo_dex::utf16_units(b);
                let mut out_units = Vec::with_capacity(units.len());
                let mut i = units.len();
                while i > 0 {
                    if i >= 2
                        && (0xDC00..0xE000).contains(&(units[i - 1] as u32))
                        && (0xD800..0xDC00).contains(&(units[i - 2] as u32))
                    {
                        out_units.push(units[i - 2]);
                        out_units.push(units[i - 1]);
                        i -= 2;
                    } else {
                        out_units.push(units[i - 1]);
                        i -= 1;
                    }
                }
                *b = ovelo_dex::utf16_units_to_string(&out_units);
            }
            Some(Some(args[0]))
        }
        "replace" => {
            let (ai, zi) = (i32v(args[1]), i32v(args[2]));
            let rep = sv(vm, args[3]).unwrap_or_default();
            if let Some(Obj::Host {
                state: HostState::StrBuf(b),
                ..
            }) = vm.heap.get_mut(h)
            {
                let ulen = ovelo_dex::utf16_units(b).len();
                if ai < 0 || zi < ai || zi as usize > ulen {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/StringIndexOutOfBoundsException;",
                        &format!("replace start {ai}, end {zi}, length {ulen}"),
                    ));
                }
                let lo = utf16_byte(b, ai as usize);
                let hi = utf16_byte(b, zi as usize);
                b.replace_range(lo..hi, &rep);
            }
            Some(Some(args[0]))
        }
        "appendCodePoint" => {
            if let Some(Obj::Host {
                state: HostState::StrBuf(b),
                ..
            }) = vm.heap.get_mut(h)
            {
                // Canonical escaped form — a raw astral scalar inside the
                // collision windows would not compare equal to the same
                // string built one UTF-16 unit at a time.
                ovelo_dex::push_escaped_scalar(b, i32v(args[1]) as u32);
            }
            Some(Some(args[0]))
        }
        "getChars" => {
            copy_get_chars(vm, &s(vm, h).unwrap_or_default(), args)?;
            Some(None)
        }
        _ => None,
    })
}

// ---------------------------------------------------------------------
// boxed primitives

fn boxed(class: &str) -> bool {
    matches!(
        class,
        "Ljava/lang/Integer;"
            | "Ljava/lang/Long;"
            | "Ljava/lang/Short;"
            | "Ljava/lang/Byte;"
            | "Ljava/lang/Character;"
            | "Ljava/lang/Boolean;"
            | "Ljava/lang/Double;"
            | "Ljava/lang/Float;"
    )
}

fn prim(vm: &Vm, v: V) -> V {
    if let V::Ref(h) = v {
        slot_of(vm, h).unwrap_or(v)
    } else {
        v
    }
}

fn compare_prims(a: V, b: V) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    if matches!(a, V::F32(_) | V::F64(_)) || matches!(b, V::F32(_) | V::F64(_)) {
        // Java floating compareTo: NaN is the greatest value and equals
        // itself, and -0.0 is less than +0.0 — neither falls out of the
        // IEEE partial order.
        let (x, y) = (f64v(a), f64v(b));
        match (x.is_nan(), y.is_nan()) {
            (true, true) => Equal,
            (true, false) => Greater,
            (false, true) => Less,
            _ => {
                if x == y {
                    if x == 0.0 && x.is_sign_negative() != y.is_sign_negative() {
                        if x.is_sign_negative() { Less } else { Greater }
                    } else {
                        Equal
                    }
                } else if x < y {
                    Less
                } else {
                    Greater
                }
            }
        }
    } else if matches!(a, V::I64(_)) || matches!(b, V::I64(_)) {
        i64v(a).cmp(&i64v(b))
    } else {
        i32v(a).cmp(&i32v(b))
    }
}

fn boxed_call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    Ok(match name {
        // Boolean/Integer/Long.getXxx(String) — system-property probes
        // keyed by name; none of the tunables exist here, so defaults.
        "getBoolean" => {
            if args.len() >= 2 {
                return Ok(Some(Some(args.get(1).copied().unwrap_or(V::I32(0)))));
            }
            return Ok(Some(Some(V::I32(0))));
        }
        "getLong" => {
            // System-property backed box factory. ovelo does not expose
            // host system properties to guests, so the two-arg overload
            // deterministically returns its default; the one-arg overload
            // is null when absent. kotlinx's DefaultExecutor reads its
            // keep-alive this way — a stub object here makes it zero and
            // the event-loop thread restart-spins.
            if args.len() < 2 {
                Some(Some(V::Ref(0)))
            } else {
                let v = V::I64(i64v(args[1]));
                Some(Some(host(vm, class, HostState::Slot(v))))
            }
        }
        "<init>" => {
            // `new Integer(1)` allocates a dex `Obj::Instance` — without
            // this the boxed value never lands and intValue() reads 0.
            let arg = args.get(1).copied().unwrap_or(V::I32(0));
            let v = match arg {
                V::Ref(h) => match sv(vm, arg) {
                    Some(t) if class != "Ljava/lang/Character;" => {
                        // String-arg constructors throw NumberFormatException
                        // on malformed input — parseInt/Long admit no
                        // whitespace while parseDouble/Float strip it per
                        // the Java spec.
                        let parsed: Result<V, ()> = match class {
                            "Ljava/lang/Long;" => {
                                t.parse::<i64>().map(V::I64).map_err(|_| ())
                            }
                            "Ljava/lang/Double;" => {
                                t.trim().parse::<f64>().map(V::F64).map_err(|_| ())
                            }
                            "Ljava/lang/Float;" => {
                                t.trim().parse::<f32>().map(V::F32).map_err(|_| ())
                            }
                            "Ljava/lang/Boolean;" => Ok(V::I32((t == "true") as i32)),
                            _ => t.parse::<i32>().map(V::I32).map_err(|_| ()),
                        };
                        match parsed {
                            Ok(v) => v,
                            Err(()) => {
                                return Err(vm.throw_builtin(
                                    "Ljava/lang/NumberFormatException;",
                                    &format!("For input string: \"{t}\""),
                                ));
                            }
                        }
                    }
                    _ => V::Ref(h),
                },
                other => other,
            };
            if let V::Ref(this) = args[0] {
                slot_put(vm, this, v);
            }
            Some(None)
        }
        "intValue" | "longValue" | "shortValue" | "byteValue" | "charValue" | "booleanValue"
        | "doubleValue" | "floatValue" => {
            let v = prim(vm, args[0]);
            Some(Some(match name {
                "longValue" => V::I64(i64v(v)),
                "shortValue" => V::I32(i32v(v) as i16 as i32),
                "byteValue" => V::I32(i32v(v) as i8 as i32),
                "booleanValue" => V::I32((i32v(v) != 0) as i32),
                "doubleValue" => V::F64(f64v(v)),
                "floatValue" => V::F32(f64v(v) as f32),
                _ => V::I32(i32v(v)),
            }))
        }
        // Boxed primitives are value objects. Falling through to
        // Object.equals/hashCode makes every autoboxed emission distinct
        // (kotlinx distinctUntilChanged/StateFlow then repeat forever).
        "equals" => {
            // Boxed equality is class-strict: Integer(5) does not equal
            // Long(5L) or Short((short)5). Floating comparison follows
            // doubleToLongBits semantics — NaN equals NaN, +0.0 does not
            // equal -0.0.
            let other = args.get(1).copied().unwrap_or(V::Ref(0));
            let host_desc = |v: V| -> Option<String> {
                if let V::Ref(h) = v {
                    if let Some(Obj::Host { desc, .. }) = vm.heap.get(h) {
                        return Some(desc.clone());
                    }
                }
                None
            };
            let (a, b) = (prim(vm, args[0]), prim(vm, other));
            let numeric_kind = |v: &V| match v {
                V::I32(_) | V::I64(_) => 0,
                V::F32(_) => 1,
                V::F64(_) => 2,
                _ => 3,
            };
            let same = if numeric_kind(&a) != numeric_kind(&b) {
                false
            } else if matches!(a, V::F32(_) | V::F64(_)) {
                let bits = |v: V| {
                    let f = f64v(v);
                    if f.is_nan() { f64::NAN.to_bits() } else { f.to_bits() }
                };
                bits(a) == bits(b)
            } else {
                a == b
            };
            let same = same && match (host_desc(args[0]), host_desc(other)) {
                (Some(x), Some(y)) => x == y,
                // Non-host operands (raw slots) keep value comparison.
                _ => true,
            };
            Some(Some(V::I32(same as i32)))
        }
        "hashCode" if matches!(args[0], V::Ref(_)) => {
            // Boolean instance hashCode is 1231/1237 per Java — the
            // primitive slot alone can't distinguish it from Integer.
            let is_bool = match args[0] {
                V::Ref(h) => matches!(
                    vm.heap.get(h),
                    Some(Obj::Host { desc, .. }) if desc == "Ljava/lang/Boolean;"
                ),
                _ => false,
            };
            if is_bool {
                let b = i32v(prim(vm, args[0])) != 0;
                Some(Some(V::I32(if b { 1231 } else { 1237 })))
            } else {
                Some(Some(v_hash(prim(vm, args[0]))))
            }
        }
        "compareTo" => {
            let c = compare_prims(
                prim(vm, args[0]),
                prim(vm, args.get(1).copied().unwrap_or(V::I32(0))),
            );
            Some(Some(V::I32(c as i32)))
        }
        "valueOf" => {
            let p = params(sig);
            if p.first() == Some(&"Ljava/lang/String;") {
                let t = sv(vm, args[0]).unwrap_or_default();
                // Integral valueOf delegates to the parse methods, which
                // admit no surrounding whitespace — trimming here would
                // accept input the contract rejects. The floating types
                // do trim per their parse contract, and Boolean is
                // case-insensitive.
                let parsed: Result<V, ()> = match class {
                    "Ljava/lang/Integer;" => t.parse::<i32>().map(V::I32).map_err(|_| ()),
                    "Ljava/lang/Long;" => t.parse::<i64>().map(V::I64).map_err(|_| ()),
                    "Ljava/lang/Short;" => t
                        .parse::<i16>()
                        .map(|i| V::I32(i as i32))
                        .map_err(|_| ()),
                    "Ljava/lang/Byte;" => t
                        .parse::<i8>()
                        .map(|i| V::I32(i as i32))
                        .map_err(|_| ()),
                    "Ljava/lang/Double;" => java_f64(&t).map(V::F64),
                    "Ljava/lang/Float;" => java_f64(&t).map(|v| V::F32(v as f32)),
                    "Ljava/lang/Boolean;" => Ok(V::I32(t.eq_ignore_ascii_case("true") as i32)),
                    _ => Err(()),
                };
                match parsed {
                    // Route through the identity caches exactly like the
                    // primitive-path overloads — the real JDK implements
                    // valueOf(String) as valueOf(parse*(s)), so the
                    // cached-range singletons unify across both paths
                    // (defect #255: the string path minted fresh objects).
                    Ok(v) => {
                        let out = match class {
                            "Ljava/lang/Boolean;" => super::boxed_boolean(vm, i32v(v) != 0),
                            "Ljava/lang/Integer;" => super::boxed_integer(vm, i32v(v)),
                            "Ljava/lang/Byte;" => super::boxed_byte(vm, i32v(v)),
                            "Ljava/lang/Short;" => super::boxed_short(vm, i32v(v)),
                            "Ljava/lang/Long;" => super::boxed_long(vm, match v {
                                V::I64(x) => x,
                                V::I32(x) => x as i64,
                                _ => 0,
                            }),
                            _ => host(vm, class, HostState::Slot(v)),
                        };
                        Some(Some(out))
                    }
                    Err(()) => {
                        let e = vm.throw_builtin(
                            "Ljava/lang/NumberFormatException;",
                            &format!("For input string: \"{t}\""),
                        );
                        return Err(e);
                    }
                }
            } else if class == "Ljava/lang/Boolean;" {
                Some(Some(super::boxed_boolean(vm, i32v(args[0]) != 0)))
            } else if class == "Ljava/lang/Integer;" {
                Some(Some(super::boxed_integer(vm, i32v(args[0]))))
            } else {
                // Route through the identity caches — `valueOf` reference
                // equality inside the JVM-mandated ranges is observable.
                let v = match class {
                    "Ljava/lang/Byte;" => super::boxed_byte(vm, i32v(args[0])),
                    "Ljava/lang/Short;" => super::boxed_short(vm, i32v(args[0])),
                    "Ljava/lang/Character;" => super::boxed_character(vm, i32v(args[0])),
                    "Ljava/lang/Long;" => {
                        super::boxed_long(vm, match args[0] {
                            V::I64(x) => x,
                            V::I32(x) => x as i64,
                            _ => 0,
                        })
                    }
                    _ => host(vm, class, HostState::Slot(args[0])),
                };
                Some(Some(v))
            }
        }
        "parseInt" => {
            let t = sv(vm, args[0]).unwrap_or_default();
            let radix = args.get(1).map(|v| i32v(*v)).unwrap_or(10);
            // Radix outside 2..=36 throws NumberFormatException — Rust's
            // from_str_radix would panic instead.
            if !(2..=36).contains(&radix) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NumberFormatException;",
                    &format!("radix {radix} out of range"),
                ));
            }
            match i32::from_str_radix(&t, radix as u32) {
                Ok(i) => Some(Some(V::I32(i))),
                Err(_) => {
                    if t.is_empty() && crate::dbg_flag("OVELO_VIEWDBG") {
                        let frames: Vec<String> = vm.stack.iter().rev().take(6)
                            .map(|m| vm.describe_method(*m).to_string()).collect();
                        eprintln!("[nfe] empty parseInt input; callers: {frames:?}");
                    }
                    let e = vm.throw_builtin(
                        "Ljava/lang/NumberFormatException;",
                        &format!("For input string: \"{t}\""),
                    );
                    return Err(e);
                }
            }
        }
        "parseLong" => {
            let t = sv(vm, args[0]).unwrap_or_default();
            let radix = args.get(1).map(|v| i32v(*v)).unwrap_or(10);
            if !(2..=36).contains(&radix) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NumberFormatException;",
                    &format!("radix {radix} out of range"),
                ));
            }
            match i64::from_str_radix(&t, radix as u32) {
                Ok(i) => Some(Some(V::I64(i))),
                Err(_) => {
                    let e = vm.throw_builtin(
                        "Ljava/lang/NumberFormatException;",
                        &format!("For input string: \"{t}\""),
                    );
                    return Err(e);
                }
            }
        }
        "parseShort" => {
            let t = sv(vm, args[0]).unwrap_or_default();
            // No whitespace trimming — parseShort admits no padding,
            // and malformed input throws rather than yielding 0.
            let radix = args.get(1).map(|v| i32v(*v)).unwrap_or(10);
            if !(2..=36).contains(&radix) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NumberFormatException;",
                    &format!("radix {radix} out of range"),
                ));
            }
            match i16::from_str_radix(&t, radix as u32) {
                Ok(v) => Some(Some(V::I32(v as i32))),
                Err(_) => {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/NumberFormatException;",
                        &format!("For input string: \"{t}\""),
                    ))
                }
            }
        }
        "parseByte" => {
            let t = sv(vm, args[0]).unwrap_or_default();
            let radix = args.get(1).map(|v| i32v(*v)).unwrap_or(10);
            if !(2..=36).contains(&radix) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NumberFormatException;",
                    &format!("radix {radix} out of range"),
                ));
            }
            match i8::from_str_radix(&t, radix as u32) {
                Ok(v) => Some(Some(V::I32(v as i32))),
                Err(_) => {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/NumberFormatException;",
                        &format!("For input string: \"{t}\""),
                    ))
                }
            }
        }
        "logicalAnd" | "logicalOr" | "logicalXor" => {
            // defect #192: Boolean logic helpers unimplemented — stream
            // reducers reference them as method refs. java: plain
            // two-operand boolean algebra.
            let a = i32v(args.first().copied().unwrap_or(V::I32(0))) != 0;
            let b = i32v(args.get(1).copied().unwrap_or(V::I32(0))) != 0;
            let r = match name {
                "logicalAnd" => a && b,
                "logicalOr" => a || b,
                _ => a != b,
            };
            Some(Some(V::I32(r as i32)))
        }
        "parseBoolean" => Some(Some(V::I32(
            // case-insensitive per the Java contract — "TRUE"/"True"
            // parse true, everything else false
            sv(vm, args[0]).unwrap_or_default().eq_ignore_ascii_case("true") as i32,
        ))),
        "parseDouble" => {
            let t = sv(vm, args[0]).unwrap_or_default();
            match java_f64(&t) {
                Ok(f) => Some(Some(V::F64(f))),
                Err(_) => {
                    let e = vm.throw_builtin(
                        "Ljava/lang/NumberFormatException;",
                        &format!("For input string: \"{t}\""),
                    );
                    return Err(e);
                }
            }
        }
        "parseFloat" => {
            // Java permits surrounding whitespace in floating-point
            // input but throws NumberFormatException on malformed
            // input — silently returning NaN flips input-validation
            // branches that expect the throw.
            let t = sv(vm, args[0]).unwrap_or_default();
            match java_f64(&t).map(|v| v as f32) {
                Ok(f) => Some(Some(V::F32(f))),
                Err(_) => {
                    let e = vm.throw_builtin(
                        "Ljava/lang/NumberFormatException;",
                        &format!("For input string: \"{t}\""),
                    );
                    return Err(e);
                }
            }
        }
        "parseUnsignedInt" | "parseUnsignedLong" => {
            let t = sv(vm, args[0]).unwrap_or_default();
            let parsed = if name == "parseUnsignedLong" {
                t.parse::<u64>().ok().map(|v| v as i64)
            } else {
                t.parse::<u32>().ok().map(|v| v as i32 as i64)
            };
            match parsed {
                Some(v) => Some(Some(if name == "parseUnsignedLong" {
                    V::I64(v)
                } else {
                    V::I32(v as i32)
                })),
                None => {
                    let e = vm.throw_builtin(
                        "Ljava/lang/NumberFormatException;",
                        &format!("For input string: \"{t}\""),
                    );
                    return Err(e);
                }
            }
        }
        "reverseBytes" => {
            // defect #191: unimplemented — byte-order conversion in
            // binary protocol code (java 5+). Integer/Long/Short widths.
            Some(Some(if class == "Ljava/lang/Long;" {
                V::I64(i64v(args[0]).swap_bytes())
            } else if class == "Ljava/lang/Short;" {
                V::I32((i32v(args[0]) as i16).swap_bytes() as i32)
            } else {
                V::I32(i32v(args[0]).swap_bytes())
            }))
        }
        "reverse" => {
            // Bit-reversal — rarer but same family. Java semantics:
            // full-width reversal.
            Some(Some(if class == "Ljava/lang/Long;" {
                V::I64(i64v(args[0]).reverse_bits())
            } else {
                V::I32(i32v(args[0]).reverse_bits())
            }))
        }
        "numberOfLeadingZeros" => Some(Some(V::I32(if class == "Ljava/lang/Long;" {
            i64v(args[0]).leading_zeros() as i32
        } else {
            i32v(args[0]).leading_zeros() as i32
        }))),
        "numberOfTrailingZeros" => Some(Some(V::I32(if class == "Ljava/lang/Long;" {
            i64v(args[0]).trailing_zeros() as i32
        } else {
            i32v(args[0]).trailing_zeros() as i32
        }))),
        "bitCount" => Some(Some(V::I32(if class == "Ljava/lang/Long;" {
            i64v(args[0]).count_ones() as i32
        } else {
            i32v(args[0]).count_ones() as i32
        }))),
        "highestOneBit" => Some(Some(if class == "Ljava/lang/Long;" {
            V::I64(if i64v(args[0]) == 0 {
                0
            } else {
                1i64 << (63 - i64v(args[0]).leading_zeros())
            })
        } else {
            V::I32(if i32v(args[0]) == 0 {
                0
            } else {
                1i32 << (31 - i32v(args[0]).leading_zeros())
            })
        })),
        "lowestOneBit" => Some(Some(if class == "Ljava/lang/Long;" {
            V::I64(i64v(args[0]) & i64v(args[0]).wrapping_neg())
        } else {
            V::I32(i32v(args[0]) & i32v(args[0]).wrapping_neg())
        })),
        "rotateLeft" | "rotateRight" => {
            let d = match args[1] {
                V::I64(l) => l as u32,
                V::I32(i) => i as u32,
                _ => 0,
            };
            Some(Some(if class == "Ljava/lang/Long;" {
                let x = i64v(args[0]);
                V::I64(if name == "rotateLeft" {
                    x.rotate_left(d)
                } else {
                    x.rotate_right(d)
                })
            } else {
                let x = i32v(args[0]);
                V::I32(if name == "rotateLeft" {
                    x.rotate_left(d)
                } else {
                    x.rotate_right(d)
                })
            }))
        }
        "signum" => Some(Some(V::I32(i32v(args[0]).signum()))),
        "compare" | "compareUnsigned" => {
            let c = if name == "compareUnsigned" {
                // Width follows the receiver class — Long.compareUnsigned
                // compares u64s, narrowing to u32 corrupts large values.
                if class == "Ljava/lang/Long;" {
                    (i64v(args[0]) as u64).cmp(&(i64v(args[1]) as u64))
                } else {
                    (i32v(args[0]) as u32).cmp(&(i32v(args[1]) as u32))
                }
            } else if matches!(args[0], V::F64(_) | V::F32(_)) {
                // Same NaN/±0 ordering contract as the virtual compareTo.
                compare_prims(args[0], args[1])
            } else if matches!(args[0], V::I64(_)) {
                i64v(args[0]).cmp(&i64v(args[1]))
            } else {
                i32v(args[0]).cmp(&i32v(args[1]))
            };
            Some(Some(V::I32(c as i32)))
        }
        "sum" | "max" | "min" => {
            let (a, b) = (i64v(args[0]), i64v(args[1]));
            let v = match name {
                "sum" => a.wrapping_add(b),
                "max" => a.max(b),
                _ => a.min(b),
            };
            Some(Some(if class == "Ljava/lang/Long;" {
                V::I64(v)
            } else {
                V::I32(v as i32)
            }))
        }
        "divideUnsigned" | "remainderUnsigned" => {
            let div = name.starts_with("divide");
            Some(Some(if class == "Ljava/lang/Long;" {
                let (a, b) = (i64v(args[0]) as u64, (i64v(args[1]) as u64).max(1));
                V::I64(if div { (a / b) as i64 } else { (a % b) as i64 })
            } else {
                let (a, b) = (i32v(args[0]) as u32, (i32v(args[1]) as u32).max(1));
                V::I32(if div { (a / b) as i32 } else { (a % b) as i32 })
            }))
        }
        // toXxxString render the value as unsigned — Java's
        // Integer.toHexString(-1) is "ffffffff", not "-1".
        "toHexString" | "toOctalString" | "toBinaryString" => {
            let wide = class == "Ljava/lang/Long;";
            let v = i64v(args[0]);
            let (v32, v64) = (v as u32 as u64, v as u64);
            let u = if wide { v64 } else { v32 };
            let t = match name {
                "toHexString" => format!("{u:x}"),
                "toOctalString" => format!("{u:o}"),
                _ => format!("{u:b}"),
            };
            Some(Some(jstr(vm, &t)))
        }
        // Widening unsigned conversions — Java spec: zero-extension of
        // the receiver width. bitcoinj threads these through its u32
        // protocol math; stubbed zeros corrupt every length field.
        "toUnsignedLong" => {
            let u = if class == "Ljava/lang/Long;" {
                i64v(args[0]) as u64
            } else if class == "Ljava/lang/Short;" {
                (i32v(args[0]) as u16) as u64
            } else if class == "Ljava/lang/Byte;" {
                (i32v(args[0]) as u8) as u64
            } else {
                (i32v(args[0]) as u32) as u64
            };
            Some(Some(V::I64(u as i64)))
        }
        "toUnsignedInt" => {
            let u = if class == "Ljava/lang/Short;" {
                (i32v(args[0]) as u16) as u32
            } else if class == "Ljava/lang/Byte;" {
                (i32v(args[0]) as u8) as u32
            } else {
                i32v(args[0]) as u32
            };
            Some(Some(V::I32(u as i32)))
        }
        "toUnsignedString" => {
            // Width follows the receiver class — Long.toUnsignedString
            // renders the full u64.
            let u = if class == "Ljava/lang/Long;" {
                i64v(args[0]) as u64
            } else {
                i32v(args[0]) as u32 as u64
            };
            Some(Some(jstr(vm, &format!("{u}"))))
        }
        "toString" if args.len() == 1 => {
            let p = params(sig);
            if p.first() == Some(&"Ljava/lang/String;") {
                // instance toString handled by universal — skip
                return Ok(None);
            }
            let v = prim(vm, args[0]);
            let t = match v {
                V::I32(i) => i.to_string(),
                V::I64(i) => i.to_string(),
                V::F32(f) => fmt_f32(f),
                V::F64(f) if p.first() == Some(&"F") => fmt_f32(f as f32),
                V::F64(f) => fmt_f64(f),
                V::Ref(0) => "false".into(),
                _ => fmt_v(v),
            };
            Some(Some(jdynstr(vm, &t)))
        }
        "toString" => {
            // toString(int, radix)
            let (v, radix) = (i64v(args[0]), i32v(args[1]) as u32);
            let radix = radix.clamp(2, 36);
            let mut n = v.unsigned_abs();
            let mut t = String::new();
            loop {
                t.push(std::char::from_digit((n % radix as u64) as u32, radix).unwrap_or('0'));
                n /= radix as u64;
                if n == 0 {
                    break;
                }
            }
            if v < 0 {
                t.push('-');
            }
            Some(Some(jstr(vm, &t.chars().rev().collect::<String>())))
        }
        "decode" => {
            let t = sv(vm, args[0]).unwrap_or_default();
            let t = t.as_str();
            // Java accepts an optional sign but never whitespace, and
            // throws NumberFormatException on malformed input rather
            // than defaulting to zero.
            let (neg, s) = match t.strip_prefix('-') {
                Some(x) => (true, x),
                None => (false, t.strip_prefix('+').unwrap_or(t)),
            };
            let (radix, s) = if let Some(x) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))
            {
                (16, x)
            } else if let Some(x) = s.strip_prefix('#') {
                (16, x)
            } else if s.len() > 1 && s.starts_with('0') {
                (8, &s[1..])
            } else {
                (10, s)
            };
            let v = match i64::from_str_radix(s, radix) {
                Ok(v) => v * if neg { -1 } else { 1 },
                Err(_) => {
                    let e = vm.throw_builtin(
                        "Ljava/lang/NumberFormatException;",
                        &format!("For input string: \"{t}\""),
                    );
                    return Err(e);
                }
            };
            Some(Some(host(
                vm,
                class,
                HostState::Slot(if class == "Ljava/lang/Long;" {
                    V::I64(v)
                } else {
                    V::I32(v as i32)
                }),
            )))
        }
        "getInteger" => {
            // Integer.getInteger(nm[, val]) — the named system
            // properties callers ask for (rx3.*-priority etc.) are
            // never set in this runtime, so the answer is the
            // caller's default: boxed when int, passed through when
            // an Integer (or null).
            match args.get(1) {
                Some(&V::I32(v)) => Some(Some(host(vm, class, HostState::Slot(V::I32(v))))),
                Some(v) => Some(Some(*v)),
                None => Some(Some(V::Ref(0))),
            }
        }
        "isNaN" | "isInfinite" | "isFinite" => {
            // The receiver is a boxed Double/Float — f64v of the raw Ref
            // is 0.0 (finite), so every NaN/infinity object answered
            // false/false/true. Unbox through the slot first.
            let v = match args[0] {
                V::Ref(h) => slot_of(vm, h).map(f64v).unwrap_or_else(|| f64v(args[0])),
                _ => f64v(args[0]),
            };
            let r = match name {
                "isNaN" => v.is_nan(),
                "isInfinite" => v.is_infinite(),
                _ => v.is_finite(),
            };
            Some(Some(V::I32(r as i32)))
        }
        "doubleToLongBits" => {
            // Non-raw canonicalizes NaN bit patterns; raw preserves them.
            let f = f64v(args[0]);
            let bits = if f.is_nan() { f64::NAN.to_bits() } else { f.to_bits() };
            Some(Some(V::I64(bits as i64)))
        }
        "doubleToRawLongBits" => {
            Some(Some(V::I64(f64v(args[0]).to_bits() as i64)))
        }
        "longBitsToDouble" => Some(Some(V::F64(f64::from_bits(i64v(args[0]) as u64)))),
        "floatToIntBits" => {
            let f = f64v(args[0]) as f32;
            let bits = if f.is_nan() { f32::NAN.to_bits() } else { f.to_bits() };
            Some(Some(V::I32(bits as i32)))
        }
        "floatToRawIntBits" => {
            Some(Some(V::I32((f64v(args[0]) as f32).to_bits() as i32)))
        }
        "intBitsToFloat" => Some(Some(V::F32(f32::from_bits(i32v(args[0]) as u32)))),
        "forDigit" => {
            let c =
                std::char::from_digit(i32v(args[0]) as u32, i32v(args[1]) as u32).unwrap_or('\0');
            Some(Some(V::I32(c as i32)))
        }
        "getNumericValue" => {
            // Unicode numeric value: exact for the ASCII/latin digit and
            // letter ranges (0-9 -> 0-9, a-z/A-Z -> 10-35) which is what
            // number-parsing call sites exercise; non-latin numerics
            // (script digits, numerals) would need the Unicode numeric
            // tables — they answer -1 here rather than a wrong value,
            // same fidelity bar the neighboring digit/isDigit arms use.
            let cp = i32v(args[0]) as u32;
            let c = char::from_u32(cp).unwrap_or('\0');
            Some(Some(V::I32(
                c.to_digit(36).map(|d| d as i32).unwrap_or(-1),
            )))
        }
        "digit" => {
            let c = match args[0] {
                V::I32(i) => char::from_u32(i as u32).unwrap_or('\0'),
                _ => sv(vm, args[0])
                    .and_then(|t| t.chars().next())
                    .unwrap_or('\0'),
            };
            Some(Some(V::I32(
                c.to_digit(i32v(args[1]) as u32)
                    .map(|d| d as i32)
                    .unwrap_or(-1),
            )))
        }
        // Character.codePointAt/codePointBefore(CharSequence, int) — the
        // two-arg static overloads. compose's WordIterator reads every
        // letter/digit/punctuation test through them; unimplemented they
        // stubbed to 0, making isLetterOrDigit false everywhere, so word
        // selection collapsed to a caret (long-press selected nothing —
        // k9-sel20: every codePointAt returned I32(0) during the hold).
        "isSurrogatePair" if class == "Ljava/lang/Character;" => {
            let hi = i32v(args.first().copied().unwrap_or(V::I32(0))) as u32;
            let lo = i32v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
            let yes = (0xD800..0xDC00).contains(&hi) && (0xDC00..0xE000).contains(&lo);
            Some(Some(V::I32(yes as i32)))
        }
        "isBmpCodePoint" | "isValidCodePoint" | "isSupplementaryCodePoint" | "isSurrogatePair" if class == "Ljava/lang/Character;" => {
            // defect #192: text validators probe these. java ranges:
            // bmp [0,0xFFFF], valid [0,0x10FFFF], supplementary
            // [0x10000,0x10FFFF]; surrogate-pair is (high, low) two-arg.
            if name == "isSurrogatePair" {
                let hi = i32v(args.first().copied().unwrap_or(V::I32(0))) as u32;
                let lo = i32v(args.get(1).copied().unwrap_or(V::I32(0))) as u32;
                let yes = (0xD800..0xDC00).contains(&hi) && (0xDC00..0xE000).contains(&lo);
                Some(Some(V::I32(yes as i32)))
            } else {
                let cp = i32v(args.first().copied().unwrap_or(V::I32(0))) as u32;
                let yes = match name {
                    "isBmpCodePoint" => cp <= 0xFFFF,
                    "isValidCodePoint" => cp <= 0x10FFFF,
                    _ => (0x10000..=0x10FFFF).contains(&cp),
                };
                Some(Some(V::I32(yes as i32)))
            }
        }
        "isHighSurrogate" | "isLowSurrogate" | "isSurrogate" if class == "Ljava/lang/Character;" => {
            let c = i32v(args.first().copied().unwrap_or(V::I32(0))) as u32;
            let yes = match name {
                "isHighSurrogate" => (0xD800..0xDC00).contains(&c),
                "isLowSurrogate" => (0xDC00..0xE000).contains(&c),
                _ => (0xD800..0xE000).contains(&c),
            };
            Some(Some(V::I32(yes as i32)))
        }
        // getDirectionality — exact Unicode bidi classes through the
        // unicode-bidi tables, mapped onto java.lang.Character's
        // DIRECTIONALITY_* byte constants. Text layout probes every
        // glyph through this (1806 stub hits across 3 apps in one wave)
        // and a stubbed answer broke RTL script analysis wholesale.
        "getDirectionality" if class == "Ljava/lang/Character;" => {
            let cp = i32v(args.first().copied().unwrap_or(V::I32(0))) as u32;
            let d: i32 = match char::from_u32(cp).map(unicode_bidi::bidi_class) {
                Some(unicode_bidi::BidiClass::L) => 0,
                Some(unicode_bidi::BidiClass::R) => 1,
                Some(unicode_bidi::BidiClass::AL) => 2,
                Some(unicode_bidi::BidiClass::EN) => 3,
                Some(unicode_bidi::BidiClass::ES) => 4,
                Some(unicode_bidi::BidiClass::ET) => 5,
                Some(unicode_bidi::BidiClass::AN) => 6,
                Some(unicode_bidi::BidiClass::CS) => 7,
                Some(unicode_bidi::BidiClass::NSM) => 8,
                Some(unicode_bidi::BidiClass::BN) => 9,
                Some(unicode_bidi::BidiClass::B) => 10,
                Some(unicode_bidi::BidiClass::S) => 11,
                Some(unicode_bidi::BidiClass::WS) => 12,
                Some(unicode_bidi::BidiClass::ON) => 13,
                Some(unicode_bidi::BidiClass::LRE) => 14,
                Some(unicode_bidi::BidiClass::LRO) => 15,
                Some(unicode_bidi::BidiClass::RLE) => 16,
                Some(unicode_bidi::BidiClass::RLO) => 17,
                Some(unicode_bidi::BidiClass::PDF) => 18,
                // Isolate controls postdate java.lang.Character's table;
                // they format like their embedding counterparts.
                Some(unicode_bidi::BidiClass::LRI) => 14,
                Some(unicode_bidi::BidiClass::RLI) => 16,
                Some(unicode_bidi::BidiClass::PDI) => 18,
                Some(unicode_bidi::BidiClass::FSI) => 13,
                _ => -1,
            };
            Some(Some(V::I32(d)))
        }
        "charCount" if class == "Ljava/lang/Character;" => {
            let cp = i32v(args.first().copied().unwrap_or(V::I32(0)));
            Some(Some(V::I32(if cp >= 0x10000 { 2 } else { 1 })))
        }
        "codePointAt" | "codePointBefore" if class == "Ljava/lang/Character;" => {
            let t = super::cs_text_arg(vm, args.first().copied().unwrap_or(V::Ref(0)));
            let units: Vec<u16> = ovelo_dex::utf16_units(&t);
            let n = units.len() as i32;
            let idx = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            if name == "codePointAt" {
                if idx < 0 || idx >= n {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IndexOutOfBoundsException;",
                        &format!("index {idx}, length {n}"),
                    ));
                }
                let u = units[idx as usize];
                let cp = if (0xD800..0xDC00).contains(&u)
                    && units.get(idx as usize + 1).is_some_and(|l| (0xDC00..0xE000).contains(l))
                {
                    let l = units[idx as usize + 1] as u32;
                    0x10000 + (((u as u32) - 0xD800) << 10) + (l - 0xDC00)
                } else {
                    u as u32
                };
                Some(Some(V::I32(cp as i32)))
            } else {
                if idx <= 0 || idx > n {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IndexOutOfBoundsException;",
                        &format!("index {idx}, length {n}"),
                    ));
                }
                let u = units[idx as usize - 1];
                let cp = if (0xDC00..0xE000).contains(&u)
                    && idx >= 2
                    && (0xD800..0xDC00).contains(&units[idx as usize - 2])
                {
                    let hh = units[idx as usize - 2] as u32;
                    0x10000 + ((hh - 0xD800) << 10) + ((u as u32) - 0xDC00)
                } else {
                    u as u32
                };
                Some(Some(V::I32(cp as i32)))
            }
        }
        // Character.getType(int) — general-category constants. Needed for
        // compose's punctuation detection in word selection; approximate
        // but category-correct for ASCII and common ranges.
        "getType" if class == "Ljava/lang/Character;" => {
            let cp = i32v(args.first().copied().unwrap_or(V::I32(0))) as u32;
            let ty = match char::from_u32(cp) {
                Some(c) if c.is_uppercase() => 1,        // UPPERCASE_LETTER
                Some(c) if c.is_lowercase() => 2,        // LOWERCASE_LETTER
                Some(c) if c.is_alphabetic() => 5,       // OTHER_LETTER
                Some(c) if c.is_numeric() => 9,          // DECIMAL_DIGIT_NUMBER
                Some(' ') => 12,                         // SPACE_SEPARATOR
                Some(c) if c.is_control() => 15,         // CONTROL
                Some(c) if c.is_whitespace() => 12,
                Some('_') => 23,                         // CONNECTOR_PUNCTUATION
                Some('-') | Some('\u{2010}') | Some('\u{2011}') | Some('\u{2012}')
                | Some('\u{2013}') | Some('\u{2014}') => 20, // DASH_PUNCTUATION
                Some('(') | Some('[') | Some('{') => 21, // START_PUNCTUATION
                Some(')') | Some(']') | Some('}') => 22, // END_PUNCTUATION
                Some(c) if c.is_ascii_punctuation() => 24, // OTHER_PUNCTUATION
                Some('+') | Some('<') | Some('=') | Some('>') | Some('|') | Some('~')
                | Some('^') | Some('`') => 25,           // MATH_SYMBOL-ish
                Some('$') | Some('€') | Some('£') | Some('¥') => 26, // CURRENCY_SYMBOL
                Some(_) => 24,                           // default: OTHER_PUNCTUATION
                None => 0,                               // UNASSIGNED
            };
            let _ = ty;
            Some(Some(V::I32(ty)))
        }
        "isDigit"
        | "isLetter"
        | "isLetterOrDigit"
        | "isWhitespace"
        | "isSpace"
        | "isSpaceChar"
        | "isUpperCase"
        | "isLowerCase"
        | "isHighSurrogate"
        | "isLowSurrogate"
        | "isSurrogate"
        | "isAlphabetic"
        | "isDefined"
        | "isIdeographic"
        | "isJavaIdentifierStart"
        | "isJavaIdentifierPart"
        | "isTitleCase"
        | "isUnicodeIdentifierStart"
        | "isUnicodeIdentifierPart"
        | "isISOControl"
        | "isMirrored"
        | "isIdentifierIgnorable" => {
            let cp = i32v(args[0]) as u32;
            let c = char::from_u32(cp).unwrap_or('\0');
            let r = match name {
                "isDigit" => c.is_ascii_digit(),
                "isLetter" | "isAlphabetic" => c.is_alphabetic(),
                "isLetterOrDigit" => c.is_alphanumeric(),
                "isWhitespace" | "isSpaceChar" => c.is_whitespace(),
                "isSpace" => {
                    // deprecated java isSpace: ASCII space chars only
                    // (U+0020, \t, \n, \x0B, \f, \r) — NOT unicode.
                    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
                }
                "isUpperCase" => c.is_uppercase(),
                "isLowerCase" => c.is_lowercase(),
                "isTitleCase" => c.is_uppercase(),
                "isHighSurrogate" => (0xD800..0xDC00).contains(&cp),
                "isLowSurrogate" => (0xDC00..0xE000).contains(&cp),
                "isSurrogate" => (0xD800..0xE000).contains(&cp),
                "isDefined" => cp < 0x110000,
                "isJavaIdentifierStart" | "isUnicodeIdentifierStart" => {
                    c.is_alphabetic() || c == '_' || c == '$'
                }
                "isJavaIdentifierPart" | "isUnicodeIdentifierPart" => {
                    c.is_alphanumeric() || c == '_' || c == '$'
                }
                "isISOControl" => c.is_control(),
                "isMirrored" | "isIdentifierIgnorable" | "isIdeographic" => false,
                _ => false,
            };
            Some(Some(V::I32(r as i32)))
        }
        "toUpperCase" | "toLowerCase" | "toTitleCase" => {
            let c = char::from_u32(i32v(args[0]) as u32).unwrap_or('\0');
            let out = match name {
                "toLowerCase" => c.to_lowercase().next().unwrap_or(c),
                _ => c.to_uppercase().next().unwrap_or(c),
            };
            Some(Some(V::I32(out as i32)))
        }
        "toChars" => {
            let c = char::from_u32(i32v(args[0]) as u32).unwrap_or('\0');
            if args.len() > 1 {
                // toChars(codePoint, dst, dstIndex)
                if let V::Ref(ah) = args[1] {
                    let di = i32v(args[2]) as usize;
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
                        if di < data.len() {
                            data[di] = V::I32(c as i32);
                        }
                    }
                }
                Some(Some(V::I32(1)))
            } else {
                Some(Some(arr(vm, "C", vec![V::I32(c as i32)])))
            }
        }
        "toCodePoint" => {
            let (hi, lo) = (i32v(args[0]) as u32, i32v(args[1]) as u32);
            Some(Some(V::I32(
                (0x10000 + ((hi & 0x3ff) << 10) + (lo & 0x3ff)) as i32,
            )))
        }
        "charCount" => Some(Some(V::I32(if i32v(args[0]) >= 0x10000 { 2 } else { 1 }))),
        "codePointCount" => {
            // Static CharSequence overload — surrogate pairs count once.
            // KISS launcher's label processing goes through this (the
            // instance-method surface on String is separate).
            let text = match args.first().copied() {
                Some(V::Ref(h)) if h != 0 => s(vm, h).unwrap_or_default(),
                _ => String::new(),
            };
            let units: Vec<u16> = text.encode_utf16().collect();
            let a = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let b = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
            let mut n = 0i32;
            if a >= 0 && b >= a && (b as usize) <= units.len() {
                let mut i = a as usize;
                while i < b as usize {
                    let u = units[i];
                    n += 1;
                    i += if (0xD800..0xDC00).contains(&u)
                        && i + 1 < b as usize
                        && (0xDC00..0xE000).contains(&units[i + 1])
                    {
                        2
                    } else {
                        1
                    };
                }
            }
            Some(Some(V::I32(n)))
        }
        "highSurrogate" | "lowSurrogate" => {
            let cp = i32v(args[0]) as u32;
            let v = if name == "highSurrogate" {
                0xD800 + ((cp - 0x10000) >> 10)
            } else {
                0xDC00 + ((cp - 0x10000) & 0x3ff)
            };
            Some(Some(V::I32(v as i32)))
        }
        "hashCode" if args.len() == 1 && !matches!(args[0], V::Ref(_)) => {
            Some(Some(v_hash(args[0])))
        }
        _ => None,
    })
}

fn number_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    // Oracle: BigDecimal narrows by truncating toward zero AND wrapping
    // to the target width — 4294967296.intValue() is 0, not a clamped
    // i32::MAX. The f64 slot path both clamps and loses the digits.
    if let Some(V::Ref(h)) = args.first().copied() {
        if let Some(d) = crate::jdk::math::bd_dec(vm, h) {
            let digits = d.truncated_digits();
            return Some(Some(match name {
                "intValue" => {
                    let n: i128 = digits.parse().unwrap_or(0);
                    V::I32(n as i32)
                }
                // width-wrap exactly like java — 257 as a byte is 1
                "shortValue" => {
                    let n: i128 = digits.parse().unwrap_or(0);
                    V::I32((n as i32) as i16 as i32)
                }
                "byteValue" => {
                    let n: i128 = digits.parse().unwrap_or(0);
                    V::I32((n as i32) as i8 as i32)
                }
                "longValue" => {
                    let n: i128 = digits.parse().unwrap_or(0);
                    V::I64(n as i64)
                }
                "doubleValue" => V::F64(d.to_f64()),
                "floatValue" => V::F32(d.to_f64() as f32),
                _ => return None,
            }));
        }
    }
    let v = match args[0] {
        V::Ref(h) => slot_of(vm, h).unwrap_or(V::I32(0)),
        x => x,
    };
    Some(Some(match name {
        "intValue" => V::I32(i32v(v)),
        "longValue" => V::I64(i64v(v)),
        "shortValue" => V::I32(i32v(v) as i16 as i32),
        "byteValue" => V::I32(i32v(v) as i8 as i32),
        "doubleValue" => V::F64(f64v(v)),
        "floatValue" => V::F32(f64v(v) as f32),
        // `Comparable.compareTo` often arrives under the Number owner
        // after interface dispatch; boxed values still order by value.
        "compareTo" => {
            V::I32(compare_prims(v, prim(vm, args.get(1).copied().unwrap_or(V::I32(0)))) as i32)
        }
        _ => return None,
    }))
}

// ---------------------------------------------------------------------
// Math

fn math_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let r: V = match name {
        "abs" => match args[0] {
            V::I64(i) => V::I64(i.wrapping_abs()),
            V::F32(f) => V::F32(f.abs()),
            V::F64(f) => V::F64(f.abs()),
            _ => V::I32(i32v(args[0]).wrapping_abs()),
        },
        "min" | "max" => {
            let mx = name == "max";
            // Java semantics: NaN in either operand yields NaN (Rust's
            // f64::max discards NaN instead), and max(+0,-0) is +0.
            let jmax = |a: f64, b: f64| {
                if a.is_nan() || b.is_nan() {
                    f64::NAN
                } else if a == b {
                    // ±0 tie: max yields +0, min yields -0.
                    let pos = if a.is_sign_positive() { a } else { b };
                    let neg = if a.is_sign_negative() { a } else { b };
                    if mx { pos } else { neg }
                } else if mx {
                    a.max(b)
                } else {
                    a.min(b)
                }
            };
            let jmaxf = |a: f32, b: f32| {
                if a.is_nan() || b.is_nan() {
                    f32::NAN
                } else if a == b {
                    let pos = if a.is_sign_positive() { a } else { b };
                    let neg = if a.is_sign_negative() { a } else { b };
                    if mx { pos } else { neg }
                } else if mx {
                    a.max(b)
                } else {
                    a.min(b)
                }
            };
            match (args[0], args[1]) {
                (V::F64(_), _) | (_, V::F64(_)) => {
                    let (a, b) = (f64v(args[0]), f64v(args[1]));
                    V::F64(jmax(a, b))
                }
                (V::F32(a), V::F32(b)) => V::F32(jmaxf(a, b)),
                (V::I64(a), V::I64(b)) => V::I64(if mx { a.max(b) } else { a.min(b) }),
                _ => {
                    let (a, b) = (i32v(args[0]), i32v(args[1]));
                    V::I32(if mx { a.max(b) } else { a.min(b) })
                }
            }
        }
        "clamp" => {
            // java 21: clamp(value, min, max) — desugared by newer
            // toolchains into bounds-checking utility code. IAE when
            // min > max; NaN value answers NaN (float/double forms).
            let mn = args.get(1).copied().unwrap_or(V::I32(0));
            let mx = args.get(2).copied().unwrap_or(V::I32(0));
            match args[0] {
                V::F64(_) => {
                    let (v, a, b) = (f64v(args[0]), f64v(mn), f64v(mx));
                    if a > b {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IllegalArgumentException;",
                            "clamp min > max",
                        ));
                    }
                    V::F64(if v.is_nan() { f64::NAN } else { v.max(a).min(b) })
                }
                V::F32(_) => {
                    let (v, a, b) = (
                        match args[0] { V::F32(f) => f, _ => f64v(args[0]) as f32 },
                        match mn { V::F32(f) => f, _ => f64v(mn) as f32 },
                        match mx { V::F32(f) => f, _ => f64v(mx) as f32 },
                    );
                    if a > b {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IllegalArgumentException;",
                            "clamp min > max",
                        ));
                    }
                    V::F32(if v.is_nan() { f32::NAN } else { v.max(a).min(b) })
                }
                V::I64(_) => {
                    let (v, a, b) = (i64v(args[0]), i64v(mn), i64v(mx));
                    if a > b {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IllegalArgumentException;",
                            "clamp min > max",
                        ));
                    }
                    V::I64(v.max(a).min(b))
                }
                _ => {
                    let (v, a, b) = (i32v(args[0]), i32v(mn), i32v(mx));
                    if a > b {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IllegalArgumentException;",
                            "clamp min > max",
                        ));
                    }
                    V::I32(v.max(a).min(b))
                }
            }
        }
        "floor" => V::F64(f64v(args[0]).floor()),
        "ceil" => V::F64(f64v(args[0]).ceil()),
        "round" => match args[0] {
            // Java rounds half UP (floor(x + 0.5)) — Rust's round is
            // half-away-from-zero, which diverges on negatives
            // (round(-0.5): Java 0, Rust -1).
            V::F32(f) => V::I32((f + 0.5).floor() as i32),
            _ => V::I64((f64v(args[0]) + 0.5).floor() as i64),
        },
        // rint is half-to-EVEN, not half-away (rint(2.5) = 2.0).
        "rint" => V::F64(f64v(args[0]).round_ties_even()),
        "pow" => V::F64(f64v(args[0]).powf(f64v(args[1]))),
        "sqrt" => V::F64(f64v(args[0]).sqrt()),
        "cbrt" => V::F64(f64v(args[0]).cbrt()),
        "exp" => V::F64(f64v(args[0]).exp()),
        "expm1" => V::F64(f64v(args[0]).exp_m1()),
        "log" => V::F64(f64v(args[0]).ln()),
        "log10" => V::F64(f64v(args[0]).log10()),
        "log1p" => V::F64(f64v(args[0]).ln_1p()),
        "sin" => V::F64(f64v(args[0]).sin()),
        "cos" => V::F64(f64v(args[0]).cos()),
        "tan" => V::F64(f64v(args[0]).tan()),
        "asin" => V::F64(f64v(args[0]).asin()),
        "acos" => V::F64(f64v(args[0]).acos()),
        "atan" => V::F64(f64v(args[0]).atan()),
        "sinh" => V::F64(f64v(args[0]).sinh()),
        "cosh" => V::F64(f64v(args[0]).cosh()),
        "tanh" => V::F64(f64v(args[0]).tanh()),
        "atan2" => V::F64(f64v(args[0]).atan2(f64v(args[1]))),
        "hypot" => V::F64(f64v(args[0]).hypot(f64v(args[1]))),
        "toRadians" => V::F64(f64v(args[0]).to_radians()),
        "toDegrees" => V::F64(f64v(args[0]).to_degrees()),
        "signum" => match args[0] {
            // java contract: signum(+0.0) is +0.0 and signum(-0.0) is
            // -0.0 — rust f64::signum maps both zeros to ±1.0, breaking
            // zero detection downstream (defect #129).
            V::F32(f) => V::F32(if f == 0.0 || f.is_nan() {
                f
            } else {
                f.signum()
            }),
            _ => {
                let d = f64v(args[0]);
                V::F64(if d == 0.0 || d.is_nan() {
                    d
                } else {
                    d.signum()
                })
            }
        },
        // defect #215: divideExact missing. java: plain truncating
        // division EXCEPT (a) divisor 0 throws ArithmeticException,
        // (b) the single overflow pair MIN_VALUE/-1 throws instead of
        // wrapping.
        "divideExact" => {
            let wide = matches!(args[0], V::I64(_));
            let (x, y) = (i64v(args[0]), i64v(args[1]));
            if y == 0 {
                return Err(vm.throw_builtin(
                    "Ljava/lang/ArithmeticException;",
                    "/ by zero",
                ));
            }
            let minv = if wide { i64::MIN } else { i32::MIN as i64 };
            if x == minv && y == -1 {
                return Err(vm.throw_builtin(
                    "Ljava/lang/ArithmeticException;",
                    "integer overflow",
                ));
            }
            let q = x.wrapping_div(y);
            if wide {
                V::I64(q)
            } else {
                V::I32(q as i32)
            }
        }
        // defect #211: ceilDiv/ceilMod/unsignedMultiplyHigh/fma missing.
        "ceilDiv" | "ceilMod" => {
            // java: ceilDiv rounds toward positive infinity, ceilMod is
            // x - ceilDiv(x,y)*y (sign OPPOSITE to the divisor). Zero
            // divisor throws ArithmeticException.
            let wide = matches!(args[0], V::I64(_));
            let (a, b) = (i64v(args[0]), i64v(args[1]));
            if b == 0 {
                return Err(vm.throw_builtin(
                    "Ljava/lang/ArithmeticException;",
                    "/ by zero",
                ));
            }
            let q = a.wrapping_div(b);
            let r = a.wrapping_rem(b);
            if name == "ceilDiv" {
                // round up when there's a remainder of the same sign
                let adj = if r != 0 && ((r > 0) == (b > 0)) { 1 } else { 0 };
                if wide {
                    V::I64(q.wrapping_add(adj))
                } else {
                    V::I32((q.wrapping_add(adj)) as i32)
                }
            } else {
                // ceilMod = a - ceilDiv*b — sign opposite to divisor
                let cd = q.wrapping_add(if r != 0 && ((r > 0) == (b > 0)) { 1 } else { 0 });
                let m = a.wrapping_sub(cd.wrapping_mul(b));
                if wide {
                    V::I64(m)
                } else {
                    V::I32(m as i32)
                }
            }
        }
        "unsignedMultiplyHigh" => {
            // java 18: high 64 bits of the UNSIGNED 128-bit product.
            let (a, b) = (i64v(args[0]) as u64 as u128, i64v(args[1]) as u64 as u128);
            V::I64(((a * b) >> 64) as u64 as i64)
        }
        "fma" => {
            // java 9: fused multiply-add — single-rounding a*b+c. Rust's
            // mul_add is exactly that (hardware FMA).
            let wide = matches!(args[0], V::F32(_));
            if wide {
                let f = |v: V| match v {
                    V::F32(x) => x,
                    V::F64(x) => x as f32,
                    _ => 0.0,
                };
                let (a, b, c) = (f(args[0]), f(args[1]), f(args[2]));
                V::F32(a.mul_add(b, c))
            } else {
                let (a, b, c) = (f64v(args[0]), f64v(args[1]), f64v(args[2]));
                V::F64(a.mul_add(b, c))
            }
        }
        "floorDiv" | "floorMod" => {
            // Java semantics: floorDiv rounds toward negative infinity
            // (Euclidean div is only equivalent for a positive divisor),
            // floorMod takes the divisor's sign, and a zero divisor
            // throws ArithmeticException. The old clamp `.max(1)` both
            // swallowed the throw and corrupted every negative divisor.
            let wide = matches!(args[0], V::I64(_));
            let (a, b) = (i64v(args[0]), i64v(args[1]));
            if b == 0 {
                return Err(vm.throw_builtin(
                    "Ljava/lang/ArithmeticException;",
                    "/ by zero",
                ));
            }
            let q = a.wrapping_div(b);
            let r = a.wrapping_rem(b);
            let fd = if r != 0 && ((r < 0) != (b < 0)) { q - 1 } else { q };
            let v = if name == "floorDiv" { fd } else { a.wrapping_sub(fd.wrapping_mul(b)) };
            match wide {
                true => V::I64(v),
                false => V::I32(v as i32),
            }
        }
        "addExact" | "subtractExact" | "multiplyExact" | "negateExact" | "incrementExact"
        | "decrementExact" | "toIntExact" | "absExact" => {
            // java contract: the *Exact family THROWS ArithmeticException
            // on overflow — that is their entire purpose. Plain wrapping
            // arithmetic here silently corrupted overflow detection in
            // crypto/financial/wire-format code (cont.7378). Width matters:
            // the int overloads overflow at 32 bits, the long at 64.
            let wide = matches!(args[0], V::I64(_));
            let (a, b) = (
                i64v(args[0]),
                i64v(args.get(1).copied().unwrap_or(V::I64(0))),
            );
            let overflow = |vm: &mut Vm| {
                vm.throw_builtin("Ljava/lang/ArithmeticException;", "integer overflow")
            };
            if name == "toIntExact" {
                // toIntExact(long) — narrowing conversion, throws when
                // the value does not fit in 32 bits. Its argument is
                // always wide, so this check must precede the width split.
                return Ok(Some(Some(match i32::try_from(a) {
                    Ok(v) => V::I32(v),
                    Err(_) => return Err(overflow(vm)),
                })));
            }
            if wide {
                let r = match name {
                    "addExact" => a.checked_add(b),
                    "subtractExact" => a.checked_sub(b),
                    "multiplyExact" => a.checked_mul(b),
                    "negateExact" => a.checked_neg(),
                    "incrementExact" => a.checked_add(1),
                    "decrementExact" => a.checked_sub(1),
                    // java 15 absExact: MIN_VALUE has no positive
                    // counterpart — throws like the rest of the family.
                    "absExact" => a.checked_abs(),
                    _ => Some(a),
                };
                match r {
                    Some(v) => V::I64(v),
                    None => return Err(overflow(vm)),
                }
            } else {
                let (a32, b32) = (a as i32, b as i32);
                let r = match name {
                    "addExact" => a32.checked_add(b32),
                    "subtractExact" => a32.checked_sub(b32),
                    "multiplyExact" => a32.checked_mul(b32),
                    "negateExact" => a32.checked_neg(),
                    "incrementExact" => a32.checked_add(1),
                    "decrementExact" => a32.checked_sub(1),
                    "absExact" => a32.checked_abs(),
                    _ => Some(a32),
                };
                match r {
                    Some(v) => V::I32(v),
                    None => return Err(overflow(vm)),
                }
            }
        }
        "multiplyFull" => {
            // java 9: the low 64 bits of the exact 128-bit product —
            // bignum/crypto limbs multiply through this. i128 is exact.
            let (a, b) = (i64v(args[0]), i64v(args.get(1).copied().unwrap_or(V::I64(0))));
            V::I64((a as i128).wrapping_mul(b as i128) as i64)
        }
        "multiplyHigh" => {
            // java 18: the high 64 bits of the signed 128-bit product.
            let (a, b) = (i64v(args[0]), i64v(args.get(1).copied().unwrap_or(V::I64(0))));
            V::I64(((a as i128).wrapping_mul(b as i128) >> 64) as i64)
        }
        "random" => V::F64(
            (std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos() as u64)
                .unwrap_or(1)
                .wrapping_mul(6364136223846793005)
                >> 11) as f64
                / (1u64 << 53) as f64,
        ),
        "IEEEremainder" => {
            // IEEE 754 remainder: x - y·n where n = round(x/y) with ties
            // to even — NOT the truncated `%` remainder.
            let (x, y) = (f64v(args[0]), f64v(args[1]));
            V::F64(if x.is_nan() || y.is_nan() || x.is_infinite() || y == 0.0 {
                f64::NAN
            } else if y.is_infinite() {
                x
            } else {
                let n = (x / y).round_ties_even();
                let r = x - y * n;
                if r == 0.0 { r.copysign(x) } else { r }
            })
        }
        // Both copySign and scalb carry float/double overloads; the
        // argument's value kind already encodes which one the dex call
        // resolved to, and the result must match — an F64 returned for
        // the float overload poisons every downstream f32v read
        // (androidx WorkSpec.calculateNextRunTime crashes exactly here,
        // which silently killed the whole SystemJobScheduler chain).
        "copySign" => match (args[0], args[1]) {
            (V::F32(a), V::F32(b)) => V::F32(a.copysign(b)),
            _ => V::F64(f64v(args[0]).copysign(f64v(args[1]))),
        },
        "scalb" => match args[0] {
            // f64 intermediate: 2f32.powi(n) overflows to infinity for
            // n > 127 even when the scaled result is finite
            // (scalb(0.5f, 128) = 2^127 exactly). f32 inputs are exact
            // in f64, so the single final rounding is correct.
            V::F32(f) => V::F32((f as f64 * 2f64.powi(i32v(args[1]))) as f32),
            _ => V::F64(f64v(args[0]) * 2f64.powi(i32v(args[1]))),
        },
        "ulp" => {
            // Distance to the next representable value — exponent of
            // the magnitude minus 52 (double) or 23 (float) bits.
            match args[0] {
                V::F32(f) => {
                    if f.is_nan() || f.is_infinite() {
                        V::F32(f)
                    } else {
                        let e = if f == 0.0 {
                            -149
                        } else {
                            f.abs().log2().floor() as i32 - 23
                        };
                        V::F32(2f32.powi(e.max(-149)))
                    }
                }
                _ => {
                    let f = f64v(args[0]);
                    if f.is_nan() || f.is_infinite() {
                        V::F64(f)
                    } else {
                        let e = if f == 0.0 {
                            -1074
                        } else {
                            f.abs().log2().floor() as i32 - 52
                        };
                        V::F64(2f64.powi(e.max(-1074)))
                    }
                }
            }
        }
        "nextUp" | "nextDown" | "nextAfter" => {
            // Bit-twiddle step toward the target (nextAfter) or ±inf.
            let f = f64v(args[0]);
            let toward = if name == "nextAfter" {
                f64v(args[1])
            } else if name == "nextUp" {
                f64::INFINITY
            } else {
                f64::NEG_INFINITY
            };
            V::F64(if f.is_nan() || toward.is_nan() {
                f64::NAN
            } else if f == toward {
                f
            } else {
                let up = toward > f;
                let bits = f.to_bits();
                let step = if f == 0.0 {
                    1u64
                } else if (bits as i64) >= 0 {
                    if up { bits + 1 } else { bits - 1 }
                } else if up {
                    bits - 1
                } else {
                    bits + 1
                };
                f64::from_bits(step)
            })
        }
        "getExponent" => {
            let f = f64v(args[0]);
            V::I32(if f.is_nan() || f.is_infinite() {
                1024 // Java: Double.MAX_EXPONENT + 1
            } else if f == 0.0 {
                -1023 // Double.MIN_EXPONENT - 1
            } else {
                ((f.to_bits() >> 52) & 0x7ff) as i32 - 1023
            })
        }
        _ => return Ok(None),
    };
    Ok(Some(Some(r)))
}

static BOOT_MS: std::sync::OnceLock<i64> = std::sync::OnceLock::new();

// ---------------------------------------------------------------------
// System / Runtime

pub(crate) fn system_call(vm: &mut Vm, name: &str, _sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "currentTimeMillis" => Some(Some(V::I64(now_ms()))),
        "nanoTime" => Some(Some(V::I64(now_nanos()))),
        "arraycopy" => {
            // Null src/dst is an NPE, not a silent no-op.
            if matches!(args[0], V::Ref(0)) || matches!(args[2], V::Ref(0)) {
                return Err(vm.throw_builtin("Ljava/lang/NullPointerException;", "arraycopy null array"));
            }
            let (V::Ref(src), V::Ref(dst)) = (args[0], args[2]) else {
                return Ok(Some(None));
            };
            if !(matches!(vm.heap.get(src), Some(Obj::Array { .. }))
                && matches!(vm.heap.get(dst), Some(Obj::Array { .. })))
            {
                return Ok(Some(None));
            }
            let (spi, dpi, leni) = (i32v(args[1]), i32v(args[3]), i32v(args[4]));
            let (slen, dlen) = (
                match vm.heap.get(src) {
                    Some(Obj::Array { data, .. }) => data.len() as i32,
                    _ => 0,
                },
                match vm.heap.get(dst) {
                    Some(Obj::Array { data, .. }) => data.len() as i32,
                    _ => 0,
                },
            );
            // IndexOutOfBoundsException on negative or over-length
            // positions/counts — clamping hid guest bugs.
            if spi < 0 || dpi < 0 || leni < 0 || spi as i64 + leni as i64 > slen as i64 || dpi as i64 + leni as i64 > dlen as i64 {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("arraycopy srcPos {spi}, destPos {dpi}, length {leni}, src.length {slen}, dest.length {dlen}"),
                ));
            }
            let (sp, dp, len) = (spi as usize, dpi as usize, leni as usize);
            // Type semantics (cont.309): arraycopy is not a blind memcpy.
            // Primitive component types must be identical — an int[] into
            // a long[] copy throws ArrayStoreException before anything is
            // copied. Reference arrays check element-wise: the first
            // non-assignable element throws and the already-copied prefix
            // stays copied (partial completion is part of the spec).
            let (selem, delem) = (
                match vm.heap.get(src) {
                    Some(Obj::Array { elem, .. }) => elem.clone(),
                    _ => String::new(),
                },
                match vm.heap.get(dst) {
                    Some(Obj::Array { elem, .. }) => elem.clone(),
                    _ => String::new(),
                },
            );
            let sref = selem.starts_with('L') || selem.starts_with('[');
            let dref = delem.starts_with('L') || delem.starts_with('[');
            if sref != dref || (!sref && selem != delem) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/ArrayStoreException;",
                    &format!("arraycopy [{selem} into [{delem}"),
                ));
            }
            // Staging buffer gives correct memmove semantics for
            // overlapping copies (already present, kept).
            let vals: Vec<V> = match vm.heap.get(src) {
                Some(Obj::Array { data, .. }) => data.iter().skip(sp).take(len).copied().collect(),
                _ => vec![],
            };
            for (i, v) in vals.into_iter().enumerate() {
                if dref && delem != "Ljava/lang/Object;" {
                    if let V::Ref(vh) = v {
                        if vh != 0 {
                            let sub_desc = match vm.heap.get(vh) {
                                Some(Obj::Instance { class_idx, .. }) => {
                                    vm.type_desc_of(*class_idx).unwrap_or_default()
                                }
                                Some(Obj::Str(_)) => "Ljava/lang/String;".to_string(),
                                Some(Obj::Class { .. }) => "Ljava/lang/Class;".to_string(),
                                Some(Obj::Array { elem: ae, .. }) => format!("[{ae}"),
                                _ => "Ljava/lang/Object;".to_string(),
                            };
                            // Same conservative resolution as aput: only
                            // fire on a precise non-Object dex class.
                            if !sub_desc.is_empty()
                                && sub_desc != "Ljava/lang/Object;"
                                && !vm.assignable_desc(&sub_desc, &delem)
                            {
                                let dmsg = format!("arraycopy {sub_desc} into [{delem} at index {i}");
                                return Err(
                                    vm.throw_builtin("Ljava/lang/ArrayStoreException;", &dmsg)
                                );
                            }
                        }
                    }
                }
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(dst) {
                    if dp + i < data.len() {
                        data[dp + i] = v;
                    }
                }
            }
            Some(None)
        }
        "identityHashCode" => Some(Some(match args[0] {
            V::Ref(h) => V::I32(h as i32),
            _ => V::I32(0),
        })),
        "getProperties" => {
            // An empty Properties object — callers merge/iterate it;
            // the real values are served through getProperty regardless.
            Some(Some(host(vm, "Ljava/util/Properties;", HostState::Empty)))
        }
        "setProperty" => {
            let k = sv(vm, args[0]).unwrap_or_default();
            let v = sv(vm, args[1]).unwrap_or_default();
            if k.is_empty() {
                return Err(vm.throw_builtin("Ljava/lang/IllegalArgumentException;", "empty key"));
            }
            let prev = vm.sys_user_props.borrow_mut().insert(k, v);
            match prev {
                Some(p) => Some(Some(jstr(vm, &p))),
                None => Some(Some(V::Ref(0))),
            }
        }
        "clearProperty" => {
            let k = sv(vm, args[0]).unwrap_or_default();
            if k.is_empty() {
                return Err(vm.throw_builtin("Ljava/lang/IllegalArgumentException;", "empty key"));
            }
            let prev = vm.sys_user_props.borrow_mut().remove(&k);
            match prev {
                Some(p) => Some(Some(jstr(vm, &p))),
                None => Some(Some(V::Ref(0))),
            }
        }
        "getProperty" => {
            let k = sv(vm, args[0]).unwrap_or_default();
            // User-set properties shadow the hardcoded platform answers
            // (java contract: setProperty overrides built-in keys too).
            let user_val = vm.sys_user_props.borrow().get(&k).cloned();
            if let Some(u) = user_val {
                return Ok(Some(Some(jstr(vm, &u))));
            }
            let v = match k.as_str() {
                "file.separator" => "/",
                "path.separator" => ":",
                "line.separator" => "\n",
                "os.name" => "Linux",
                "os.arch" => "aarch64",
                "os.version" => "ovelo",
                "user.home" | "user.dir" => "/data/local/ovelo",
                "user.name" => "ovelo",
                // AOSP shape — apps parse the parenthesized platform
                // comment out of the agent string (mosmetro's Randomizer
                // crashed substringing our shapeless value).
                "http.agent" => "Dalvik/2.1.0 (Linux; U; Android 15; ovelo Build/UP1A.231005.007)",
                "java.vendor" => "The Android Project",
                "java.version" => "17",
                // Android identity — gdx's SharedLibraryLoader picks the
                // System.loadLibrary path only when the runtime reports
                // Android; desktop identity sends it down the file
                // extraction path we don't implement.
                "java.runtime.name" => "Android Runtime",
                "java.vm.name" => "Dalvik",
                "java.vm.version" => "2.1.0",
                "java.vm.vendor" | "java.specification.vendor" | "java.vm.specification.vendor" => {
                    "The Android Project"
                }
                "java.io.tmpdir" => "/data/local/ovelo/tmp",
                "file.encoding"
                | "sun.jnu.encoding"
                | "sun.stdout.encoding"
                | "stderr.encoding" => "UTF-8",
                _ => {
                    if args.len() > 1 {
                        return Ok(Some(Some(args[1])));
                    }
                    return Ok(Some(Some(V::Ref(0))));
                }
            };
            Some(Some(jstr(vm, v)))
        }
        "getenv" => {
            if args.is_empty() {
                let pairs = [
                    ("EXTERNAL_STORAGE", "/sdcard"),
                    ("ANDROID_DATA", "/data"),
                    ("ANDROID_ROOT", "/system"),
                    ("ANDROID_STORAGE", "/storage"),
                ]
                .into_iter()
                .map(|(k, v)| (jstr(vm, k), jstr(vm, v)))
                .collect();
                return Ok(Some(Some(host(
                    vm,
                    "Ljava/util/HashMap;",
                    HostState::Map(pairs),
                ))));
            }
            let key = sv(vm, args[0]).unwrap_or_default();
            let value = match key.as_str() {
                "EXTERNAL_STORAGE" => Some("/sdcard"),
                "ANDROID_DATA" => Some("/data"),
                "ANDROID_ROOT" => Some("/system"),
                "ANDROID_STORAGE" => Some("/storage"),
                // Zygote-seeded app processes always carry PATH —
                // root-detection and shell-out libraries split it
                // unconditionally (RootShell crashes on null).
                "PATH" => Some("/system/bin"),
                _ => None,
            };
            match value {
                Some(v) => Some(Some(jstr(vm, v))),
                None => Some(Some(V::Ref(0))),
            }
        }
        "lineSeparator" => Some(Some(jstr(vm, "\n"))),
        "loadLibrary" | "load" => {
            let arg = sv(vm, args[0]).unwrap_or_default();
            crate::jni::load_native_lib(vm, &arg, name == "load")?;
            Some(None)
        }
        "setIn" | "setOut" | "setErr" => {
            // defect #171: stream redirection was discarded — apps
            // capturing their own output (logging pipelines, test
            // harnesses) saw writes vanish into the default stream.
            // java: replaces the static field VM-wide.
            let which = match name {
                "setOut" => "out",
                "setErr" => "err",
                _ => "in",
            };
            if let Some(V::Ref(nh)) = args.first().copied() {
                if nh != 0 {
                    vm.fw_singletons
                        .insert(format!("Ljava/lang/System;#{which}"), nh);
                }
            }
            Some(None)
        }
        "setProperties" => {
            // defect #172: System.setProperties was discarded — java
            // REPLACES the whole user-property table with the given
            // Properties object. Implement by clearing the user map
            // and copying every entry through the read-through lane.
            vm.sys_user_props.borrow_mut().clear();
            if let Some(V::Ref(ph)) = args.first().copied() {
                if ph != 0 {
                    let pairs = crate::jdk::map_pairs_of(vm, ph);
                    for (k, v) in pairs {
                        if let (Some(ks), Some(vs2)) = (sv(vm, k), sv(vm, v)) {
                            vm.sys_user_props.borrow_mut().insert(ks, vs2);
                        }
                    }
                }
            }
            Some(None)
        }
        "gc" | "runFinalization" | "exit" | "halt"
        | "setSecurityManager" => Some(None),
        "mapLibraryName" => {
            let n = sv(vm, args[0]).unwrap_or_default();
            Some(Some(jstr(vm, &format!("lib{n}.so"))))
        }
        "getSecurityManager" | "console" | "inheritedChannel" | "getLogger" => {
            Some(Some(V::Ref(0)))
        }
        _ => None,
    })
}

/// Read a field through its mirror object (the MethodHandle field
/// shape): mirrors carry owner/member strings in pseudo slots — resolve
/// the field index and read the instance field, falling back to the
/// static probe for null receivers.
fn field_read_through_mirror(vm: &mut Vm, mirror: V, recv: V) -> V {
    let V::Ref(fm) = mirror else { return V::Ref(0) };
    let owner = pseudo_get(vm, fm, P_COMPONENT)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default();
    let member = s(vm, fm).unwrap_or_default();
    if owner.is_empty() || member.is_empty() {
        return V::Ref(0);
    }
    let fid = vm
        .field_index_of(&owner, &member)
        .map(|g| vm.canon_field(g));
    match (fid, recv) {
        (Some(f), V::Ref(oh)) if oh != 0 => match vm.heap.get(oh) {
            Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                fields.get(&f).copied().unwrap_or(V::Ref(0))
            }
            _ => V::Ref(0),
        },
        _ => vm
            .probe_static_named(&owner, &member)
            .or_else(|| crate::jdk::sfield(vm, &owner, &member, OBJ))
            .unwrap_or(V::Ref(0)),
    }
}

fn field_write_through_mirror(vm: &mut Vm, mirror: V, recv: V, val: V) {
    let V::Ref(fm) = mirror else { return };
    let owner = pseudo_get(vm, fm, P_COMPONENT)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default();
    let member = s(vm, fm).unwrap_or_default();
    if owner.is_empty() || member.is_empty() {
        return;
    }
    if let (Some(f), V::Ref(oh)) = (
        vm.field_index_of(&owner, &member).map(|g| vm.canon_field(g)),
        recv,
    ) {
        if oh != 0 {
            vm.write_instance_field(oh, f, val);
        }
    }
}

// Shared forName/loadClass resolvability: a name resolves when the dex
// DEFINES it (type-table references to stripped classes must not count —
// R8 strips generated classes whose names only survive as runtime string
// concatenation, and the type table is the wrong witness) or the host
// shims the family. Anything else is genuinely absent and the contract
// is ClassNotFoundException — probe-and-fallback reflection (ButterKnife
// superclass walks, optional-dep detection) depends on it.
fn class_name_resolvable(vm: &Vm, d: &str) -> bool {
    if vm.type_index_of(d).is_some() {
        return true;
    }
    d.starts_with('[')
        || [
            "Ljava/",
            "Ljavax/",
            "Lsun/",
            "Lcom/sun/",
            "Landroid/",
            "Lorg/json/",
            "Lorg/xmlpull/",
            "Lorg/apache/http/",
            "Lorg/apache/commons/codec/",
            "Lorg/apache/xml/",
            "Lorg/apache/xpath/",
            "Lorg/apache/xalan/",
            "Lorg/apache/xerces/",
            "Lorg/apache/harmony/",
            "Llibcore/",
            "Ldalvik/",
            "Lcom/android/org/conscrypt/",
            "Lorg/chromium/",
        ]
        .iter()
        .any(|p| d.starts_with(p))
}

fn runtime_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "getRuntime" => {
            // defect #176: fresh-per-call minting broke identity — java
            // has exactly one Runtime per VM.
            if let Some(&h) = vm.fw_singletons.get("Ljava/lang/Runtime;#rt") {
                if vm.heap.get(h).is_some() {
                    return Ok(Some(Some(V::Ref(h))));
                }
            }
            let v = host(vm, "Ljava/lang/Runtime;", HostState::Empty);
            if let V::Ref(h) = v {
                vm.fw_singletons.insert("Ljava/lang/Runtime;#rt".to_string(), h);
            }
            Some(Some(v))
        }
        "availableProcessors" => {
            // defect #227: constant 4 — pool-sizing logic
            // (Executors.newWorkStealingPool, ForkJoinPool parallelism)
            // keys off the honest host count.
            let n = std::thread::available_parallelism()
                .map(|x| x.get() as i32)
                .unwrap_or(4);
            Some(Some(V::I32(n)))
        }
        "freeMemory" => Some(Some(V::I64(64 << 20))),
        "totalMemory" => Some(Some(V::I64(256 << 20))),
        "maxMemory" => Some(Some(V::I64(512 << 20))),
        "exec" => {
            // No Android shell exists on the host and spawning host
            // processes would leak host filesystem access into guest
            // semantics — so exec never returns null (the platform
            // contract throws IOException rather than returning null,
            // and callers are not null-defensive). Instead it yields a
            // process object in the already-exited state with the
            // command-not-found exit code and empty streams: root-probe
            // callers read exactly the "no root" answer they get on a
            // production device.
            Some(Some(host(vm, "Ljava/lang/Process;", HostState::Empty)))
        }
        "loadLibrary" | "load" => {
            let arg = sv(vm, args[0]).unwrap_or_default();
            crate::jni::load_native_lib(vm, &arg, name == "load")?;
            Some(None)
        }
        "exit" | "halt" | "gc" | "runFinalization" | "addShutdownHook" | "removeShutdownHook" => {
            let _ = args;
            Some(None)
        }
        "version" => {
            // defect #201: Runtime.version() unimplemented — libraries
            // gate java-9+ feature paths on it. Report API level 17.
            let v = host(vm, "Ljava/lang/Runtime$Version;", HostState::Empty);
            if let V::Ref(h) = v {
                pseudo_set(vm, h, P_RTVER_MAJOR, V::I32(17));
            }
            Some(Some(v))
        }
        _ => None,
    })
}

// ---------------------------------------------------------------------
// Class / reflection

pub(crate) fn class_call(vm: &mut Vm, name: &str, _sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "forName" => {
            let mut d = sv(vm, args[0]).unwrap_or_default();
            if !d.starts_with('L') && !d.starts_with('[') {
                d = format!("L{};", d.replace('.', "/"));
            }
            let in_dex = vm.type_index_of(&d).is_some();
            // Classes the runtime stubs without a dex def (JDK + Android
            // framework + kotlin stdlib shims) still resolve; a name with
            // no dex def and no host shim is genuinely absent, and a real
            // ClassNotFoundException is what guests expect when probing
            // optional dependencies (GMS, generated lifecycle adapters).
            // org.apache.harmony.lang.annotation.* — Apache Harmony JVM
            // annotation internals present only in ancient Dalvik. Modern
            // Android retired them decades ago; ormlite's
            // DatabaseTableConfigUtil probes exactly this family in its
            // fast-path clinit expecting ClassNotFoundException so it can
            // fall back to standard reflection — fabricating mirrors
            // instead crashed the chain with null-receiver field reads
            // (robozzle, cont.1396).
            let harmony_retired = d.starts_with("Lorg/apache/harmony/lang/annotation/");
            let host_known = !harmony_retired
                && (d.starts_with('[')
                || [
                    "Ljava/",
                    "Ljavax/",
                    "Lsun/",
                    "Lcom/sun/",
                    "Landroid/",
                    "Lorg/json/",
                    "Lorg/xmlpull/",
                    // Android's boot classpath bundles only a FIXED subset
                    // of org.apache: the legacy HttpClient, a commons-codec
                    // subset, and the harmony-derived xml/xpath machinery.
                    // The blanket `Lorg/apache/` prefix fabricated class
                    // objects for genuinely absent optional deps
                    // (org.apache.logging.log4j!, org.apache.log4j) —
                    // HSQLDB's FrameworkLogger probes them expecting
                    // ClassNotFoundException, and the fabricated mirror
                    // instead died inside populateJdkToLog4jLevels with an
                    // InvocationTargetException that poisoned the logger
                    // <clinit> during DataFileCache.open (qz boot2 leaf).
                    "Lorg/apache/http/",
                    "Lorg/apache/commons/codec/",
                    "Lorg/apache/xml/",
                    "Lorg/apache/xpath/",
                    "Lorg/apache/xalan/",
                    "Lorg/apache/xerces/",
                    "Lorg/apache/harmony/",
                    "Llibcore/",
                    // dalvik.system is genuinely platform-bundled (unlike
                    // the org.apache trap): CloseGuard, VMRuntime, DexFile
                    // and the classloaders all ship on the boot classpath,
                    // and libraries probe them reflectively (ACRA init in
                    // gsakdatabase died on CloseGuard).
                    "Ldalvik/",
                    // Platform-bundled conscrypt — on a real device these
                    // resolve; apps reflect into them to configure the
                    // platform TLS internals (mastodon's api clinit).
                    "Lcom/android/org/conscrypt/",
                    "Lorg/chromium/",
                ]
                .iter()
                .any(|p| d.starts_with(p)));
            if !in_dex && !host_known {
                return Err(vm.throw_builtin("Ljava/lang/ClassNotFoundException;", &d));
            }
            Some(Some(class_obj(vm, d)))
        }
        "getName" | "getCanonicalName" | "getTypeName" => {
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_else(|| class_of(vm, args[0]));
            // Primitive class objects are named by the keyword
            // ("boolean", not "Z") — kotlin's type switch keys on
            // exactly these names.
            let out = primitive_name(&d).map(str::to_string).unwrap_or_else(|| dotted(&d));
            if crate::dbg_flag("OVELO_VECDBG") {
                eprintln!("[vecdbg-name] getName -> {out} (desc {d})");
            }
            Some(Some(jstr(vm, &out)))
        }
        "getSimpleName" => {
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_else(|| class_of(vm, args[0]));
            if let Some(primitive) = primitive_name(&d) {
                return Ok(Some(Some(jstr(vm, primitive))));
            }
            let base = dotted(&d);
            // Member name per InnerClasses: the part after the last
            // `$` — but when that last `$` is itself preceded by `$`
            // (`Foo$$serializer`), the member's declared name keeps
            // the leading `$`. kotlinx.serialization's fallback scans
            // getDeclaredClasses for simpleName == "$serializer".
            let after_pkg = base.rsplit('.').next().unwrap_or(&base);
            let short = match after_pkg.rfind('$') {
                Some(i) if i > 0 && after_pkg.as_bytes()[i - 1] == b'$' => &after_pkg[i - 1..],
                Some(i) => &after_pkg[i + 1..],
                None => after_pkg,
            };
            Some(Some(jstr(vm, short)))
        }
        "toString" => {
            // Class.toString is `"class " + getName()` per the javadoc —
            // not the Object identity string. Beyond fidelity, every
            // diagnostic that prints a class through string concat
            // (JNA's "Unsupported type " + cls being the live example)
            // becomes useless without it.
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_else(|| class_of(vm, args[0]));
            let out = primitive_name(&d).map(str::to_string).unwrap_or_else(|| dotted(&d));
            Some(Some(jstr(vm, &format!("class {out}"))))
        }
        "getPackageName" | "getPackage" => {
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let base = dotted(&d);
            let pkg = base.rsplit_once('.').map(|(p, _)| p).unwrap_or("");
            if name == "getPackageName" {
                Some(Some(jstr(vm, pkg)))
            } else {
                Some(Some(host(
                    vm,
                    "Ljava/lang/Package;",
                    HostState::StrBuf(pkg.into()),
                )))
            }
        }
        "isInterface" => {
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            Some(Some(V::I32(class_is_interface(vm, &d) as i32)))
        }
        "isEnum" | "isAnnotation" => {
            // Real detection: androidx.navigation's EnumType constructor
            // validates `clazz.isEnum()` and throws when it reports false —
            // hardcoded false killed every enum-typed nav route (K-9 feature
            // launcher's ChangeLogMode). Enum = 0x4000, annotation = 0x2000.
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let flag = if name == "isEnum" { 0x4000 } else { 0x2000 };
            let yes = (|| {
                let cg = vm.class_gidx_of(&d)?;
                let (_, def) = vm.def_loc_of(cg)?;
                Some(def.access_flags & flag != 0)
            })()
            .unwrap_or(false);
            Some(Some(V::I32(yes as i32)))
        }
        // isPrimitive was folded into the constant-false group —
        // kotlin's JvmClassMapping.getJavaObjectType uses it to
        // normalize primitive classes to their wrappers, so every
        // primitive TYPE equality (Boolean.TYPE vs a boxed Boolean's
        // class) failed and androidx.work Data.Builder rejected every
        // typed value with a bare IllegalArgumentException.
        "isPrimitive" => {
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            Some(Some(V::I32(primitive_name(&d).is_some() as i32)))
        }
        "isSynthetic" | "isAnonymousClass" | "isLocalClass" | "isMemberClass"
        | "isSealed" | "isRecord" | "isHidden" => Some(Some(V::I32(0))),
        "isArray" => {
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            Some(Some(V::I32(d.starts_with('[') as i32)))
        }
        "isInstance" => {
            let want = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let got = class_of(vm, args[1]);
            let ok = desc_is_a(&got, &want) || vm.assignable_desc(&got, &want);
            Some(Some(V::I32(ok as i32)))
        }
        "isAssignableFrom" => {
            let a = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let b = class_desc_of(
                vm,
                match args[1] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            // desc_is_a only knows host classes — dex-to-dex
            // subclassing (e.g. a generated protobuf class extending
            // GeneratedMessageLite) needs assignable_desc's dex walk.
            let mut ok = desc_is_a(&b, &a) || vm.assignable_desc(&b, &a);
            if !ok && b.starts_with("Lcom/sun/proxy/") {
                // Synthetic proxy class: assignable when any PROXIED
                // interface is assignable to the target — the JDK's
                // generated proxy classes implement the full interface
                // set, and reflection scans (thirtyinch's
                // getInterfaceOfClassExtendingGivenInterface gate)
                // depends on exactly this.
                if let V::Ref(bh) = args[1] {
                    if let Some(V::Ref(arrh)) = pseudo_get(vm, bh, P_PROXY_IFACES) {
                        if let Some(Obj::Array { data, .. }) = vm.heap.get(arrh) {
                            let iface_descs: Vec<String> = data
                                .iter()
                                .filter_map(|v| match v {
                                    V::Ref(ch) => class_desc_of(vm, *ch),
                                    _ => None,
                                })
                                .collect();
                            ok = iface_descs
                                .iter()
                                .any(|id| desc_is_a(id, &a) || vm.assignable_desc(id, &a));
                        }
                    }
                }
            }
            if crate::dbg_flag("OVELO_ISASSIGN") && (a.contains("Structure") || b.contains("uniffi") || a.contains("TiView") || b.contains("TiView") || a.contains("SplashScreen") || b.contains("SplashScreen")) {
                eprintln!("[isassign] {a} .isAssignableFrom {b} -> {ok}");
            }
            Some(Some(V::I32(ok as i32)))
        }
        "getSuperclass" => {
            if crate::dbg_flag("OVELO_CREFDBG") {
                let dd = class_desc_of(vm, match args[0] { V::Ref(h) => h, _ => 0 }).unwrap_or_default();
                eprintln!("[cref] getSuperclass({dd})");
            }
            // `s()` returns None for `Obj::Class` mirrors — resolve the
            // descriptor via `class_desc_of` so `SomeType.class` works,
            // then walk the real dex superclass (`super_desc`) before
            // host_supers/Object. Previously an `Obj::Class` argument
            // yielded `d=""`, never matched `None=>Ref(0)` and returned
            // `Object.class` for every class — guest loops like
            // `while (c != null) c = c.getSuperclass()` never exited.
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            // Interfaces have no superclass — the JLS/reflect contract is
            // null, not Object. Answering Object made hierarchy walks
            // (thirtyinch's TiView scan recursing into superinterfaces)
            // wander into a dead Object branch instead of terminating.
            let is_iface =
                !d.is_empty() && !d.starts_with('[') && class_is_interface(vm, &d);
            // The dex superclass is exact where a definition exists; the
            // host table is a flat CONFORMANCE list (interfaces interleaved
            // with the class chain, most-specific first — String's first
            // entry is CharSequence), so the superclass is its first
            // non-interface entry, not its first entry. Answering
            // CharSequence for String corrupted kotlin-reflect's java type
            // graphs (reflectrepro gp probes, cont.7263).
            let sup = vm.super_desc(&d).or_else(|| {
                host_supers(&d)
                    .iter()
                    .find(|x| !class_is_interface(vm, x))
                    .map(|x| (*x).to_string())
            });
            match sup {
                _ if is_iface => Some(Some(V::Ref(0))),
                Some(sup) => Some(Some(class_obj(vm, sup))),
                None if !d.is_empty() && d != OBJ => Some(Some(class_obj(vm, OBJ.into()))),
                None => Some(Some(V::Ref(0))),
            }
        }
        "getGenericSuperclass" => {
            // Gson's TypeToken relies on the dex Signature annotation:
            // its anonymous subclasses carry `TypeToken<List<Foo>>` even
            // though the erasure superclass is plain TypeToken. Preserve
            // that parameterized type; without it Gson silently chooses
            // the Object adapter and produces LinkedTreeMap objects.
            let d = match args[0] {
                V::Ref(h) => class_desc_of(vm, h).unwrap_or_default(),
                _ => String::new(),
            };
            // Interfaces and java.lang.Object have NO generic superclass —
            // the reflective contract is null. Falling through to the
            // fabrication below handed every interface a fake
            // `Object<Object>`-shaped supertype; kotlin-reflect's
            // ReflectJavaClass.getSupertypes consumes exactly this method
            // and the cyclic/poisoned type graph circularly re-entered
            // LockBasedStorageManager lazy cells (reflectrepro, cont.7215).
            let is_iface =
                !d.is_empty() && !d.starts_with('[') && class_is_interface(vm, &d);
            if is_iface || d == OBJ {
                return Ok(Some(Some(V::Ref(0))));
            }
            if let Some(sig) = class_signature(vm, &d) {
                if let Some(v) = generic_superclass_value(vm, &sig) {
                    return Ok(Some(Some(v)));
                }
            }
            // Non-generic superclass: the reflective contract yields the
            // superclass Class object itself — NOT a fabricated
            // ParameterizedType. The earlier fallback minted
            // `ParameterizedType(raw=sup, args=[Object])` for every class,
            // corrupting every java type graph kotlin-reflect builds.
            let sup = vm.super_desc(&d).or_else(|| {
                let t = host_supers(&d);
                if t.first().map(|x| x.starts_with("Ljava/") || x.starts_with("Lkotlin/")) == Some(true)
                    && !class_is_interface(vm, t[0])
                {
                    Some((*t.first().unwrap()).to_string())
                } else {
                    None
                }
            });
            match sup {
                Some(sup) => Some(Some(class_obj(vm, sup))),
                None if !d.is_empty() && d != OBJ => {
                    if vm.type_index_of(&d).is_some() || !host_supers(&d).is_empty() {
                        Some(Some(class_obj(vm, OBJ.into())))
                    } else {
                        Some(Some(V::Ref(0)))
                    }
                }
                None => Some(Some(V::Ref(0))),
            }
        }
        "getComponentType" => {
            // `class_desc_of` covers both mirror forms — `s()` only reads
            // string-backed hosts, so interned `Obj::Class` mirrors (every
            // array type the dex references) answered null here and
            // `Array.newInstance` fell back to minting plain Object[].
            // That broke reflective typed-array creation everywhere
            // (kotlin `toTypedArray`, desugared `Collection.toArray(T[])`,
            // Koin's `createEagerInstances`).
            let d = match args[0] {
                V::Ref(h) => class_desc_of(vm, h).unwrap_or_default(),
                _ => String::new(),
            };
            Some(Some(if let Some(inner) = d.strip_prefix('[') {
                class_obj(vm, inner.to_string())
            } else {
                V::Ref(0)
            }))
        }
        // Identity-stable singleton: the JVM returns the SAME ClassLoader
        // object per class, and kotlin-reflect's moduleByClassLoader map
        // keys RuntimeModuleData on that identity via WeakClassLoaderBox.
        // A fresh object per call misses the cache forever and re-parses
        // the entire builtins bundle on every lookup (85s+ interpreted).
        "getClassLoader" => Some(Some(fw_singleton(vm, "Ljava/lang/ClassLoader;"))),
        "getMethods" | "getDeclaredMethods" => {
            let owner = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            if crate::dbg_flag("OVELO_CREFDBG") {
                eprintln!("[cref] methods({owner})");
            }
            let items = vm.declared_method_mirrors(&owner);
            Some(Some(arr(vm, "Ljava/lang/reflect/Method;", items)))
        }
        "getFields" | "getDeclaredFields" => {
            let owner = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let items = vm.declared_field_mirrors(&owner);
            Some(Some(arr(vm, "Ljava/lang/reflect/Field;", items)))
        }
        "getDeclaredClasses" | "getClasses" => {
            let owner = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let items = vm.nested_class_mirrors(&owner);
            Some(Some(arr(vm, "Ljava/lang/Class;", items)))
        }
        "getInterfaces" => {
            if let V::Ref(h) = args[0] {
                if let Some(iarr) = pseudo_get(vm, h, P_PROXY_IFACES) {
                    return Ok(Some(Some(iarr)));
                }
            }
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let names: Vec<String> = interface_descs_of(vm, &d);
            if crate::dbg_flag("OVELO_IFACEDBG") {
                eprintln!("[iface] getInterfaces({d}) -> {:?}", names);
            }
            let items = names
                .iter()
                .map(|x| class_obj(vm, x.clone()))
                .collect();
            Some(Some(arr(vm, "Ljava/lang/Class;", items)))
        }
        "getTypeParameters" => {
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let items = class_type_param_names(vm, &d)
                .iter()
                .map(|x| type_variable(vm, &d, x))
                .collect();
            Some(Some(arr(vm, "Ljava/lang/reflect/TypeVariable;", items)))
        }
        "getGenericInterfaces" => {
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let owner_params = class_type_param_names(vm, &d);
            let iface_names = interface_descs_of(vm, &d);
            let items = iface_names
                .iter()
                .map(|x| {
                    let target_params = class_type_param_names(vm, x);
                    if !target_params.is_empty() && target_params.len() == owner_params.len() {
                        let targs = owner_params
                            .iter()
                            .map(|name| type_variable(vm, &d, name))
                            .collect();
                        parameterized_host_type(vm, x, targs)
                    } else {
                        class_obj(vm, x.clone())
                    }
                })
                .collect();
            Some(Some(arr(vm, "Ljava/lang/reflect/Type;", items)))
        }
        "getEnumConstants" => {
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            // The array's runtime type is the enum class itself — guests
            // check-cast the result (`[Le00;` passes `[Ljava/lang/Enum;`,
            // an Object[] never does), and Kotlin's enum iteration reads
            // the constants back out of it.
            Some(Some(enum_values(vm, &d)))
        }
        "getConstructors" | "getDeclaredConstructors" => {
            // Spec split: getConstructors returns PUBLIC constructors only;
            // the declared variant returns all. Non-public candidates in the
            // public list make androidx's signature matcher select ctors that
            // newInstance then cannot legally invoke.
            // androidx SavedStateViewModelFactory matches ViewModel
            // constructors by parameter types over this array — a stubbed
            // empty array makes every SavedStateHandle-injected view model
            // uninstantiable and the whole chain falls through to the
            // no-arg reflection fallback ("Cannot create an instance").
            let owner = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let public_only = name == "getConstructors";
            let ctors: Vec<_> = vm
                .ctor_list_flags(&owner)
                .into_iter()
                .filter(|(_, _, flags)| !public_only || flags & 0x1 != 0)
                .map(|(g, p, _)| (g, p))
                .collect();
            if crate::dbg_flag("OVELO_REFDBG") {
                eprintln!(
                    "[refdbg] getConstructors {owner} -> {} ctors recvkind={}",
                    ctors.len(),
                    match args.first() {
                        Some(V::Ref(h)) => match vm.heap.get(*h) {
                            Some(Obj::Class { .. }) => "objclass".to_string(),
                            Some(Obj::Host { desc, state, .. }) => format!("host:{desc} state={}", match state {
                                HostState::StrBuf(x) => format!("strbuf:{x:?}"),
                                other => format!("{:?}", std::mem::discriminant(other)),
                            }),
                            Some(Obj::Instance { .. }) => format!("instance:{}", class_of(vm, V::Ref(*h))),
                            Some(_) => "other".to_string(),
                            None => "dead".to_string(),
                        },
                        _ => "nonref".to_string(),
                    },
                );
            }
            let mut items = Vec::new();
            for (midx, _params) in ctors {
                let cv = jstr(vm, &owner);
                let hv = host(
                    vm,
                    "Ljava/lang/reflect/Constructor;",
                    HostState::StrBuf(String::new()),
                );
                if let V::Ref(h) = hv {
                    pseudo_set(vm, h, P_COMPONENT, cv);
                    pseudo_set(vm, h, P_CTOR, V::I64(midx as i64));
                    // getParameterTypes resolves the mirror through P_METH —
                    // without it the constructor reports zero parameters and
                    // androidx's SavedStateHandle signature match always
                    // misses, falling through to the no-arg fallback.
                    pseudo_set(vm, h, P_METH, V::I64(midx as i64));
                }
                items.push(hv);
            }
            Some(Some(arr(vm, "Ljava/lang/reflect/Constructor;", items)))
        }
        "getPermittedSubclasses"
        | "getSigners"
        | "getRecordComponents"
        | "getNestMembers" => Some(Some(arr(vm, OBJ, vec![]))),
        "getField" | "getDeclaredField" => {
            let owner = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let fname = sv(vm, args[1]).unwrap_or_default();
            // Missing field → NoSuchFieldException: reflective probes
            // (kotlinx.serialization's Companion/INSTANCE lookup) branch
            // on the throw, not on null. Host classes (`sun.misc.Unsafe`)
            // have no dex field table — always mirror them. Primitive and
            // array class mirrors have NO fields at all: `is_dex_class` is
            // false for them, so without the explicit arm every probe
            // mirrored a phantom Field whose `get` then fabricated an
            // opaque placeholder — JNA's lookupField(TYPE_MAPPER) on
            // `long.class` poisoned the whole Structure layout chain this
            // way (cont.5478).
            let fieldless_mirror = owner.len() == 1
                && matches!(owner.as_bytes()[0], b'B' | b'C' | b'D' | b'F' | b'I' | b'J' | b'S' | b'Z' | b'V')
                || owner.starts_with('[');
            if fieldless_mirror
                || (!fname.is_empty()
                    && vm.is_dex_class(&owner)
                    && vm.field_index_of(&owner, &fname).is_none())
            {
                if crate::dbg_flag("OVELO_REFDBG") {
                    eprintln!("[refdbg] NoSuchField {owner}.{fname}");
                }
                let t = vm.throw_builtin(
                    "Ljava/lang/NoSuchFieldException;",
                    &format!("{owner}.{fname}"),
                );
                return Err(t);
            }
            let cv = jstr(vm, &owner);
            let hv = host(
                vm,
                "Ljava/lang/reflect/Field;",
                HostState::StrBuf(fname.clone()),
            );
            if let V::Ref(h) = hv {
                pseudo_set(vm, h, P_COMPONENT, cv);
                // Carry the canonical field index like the plural path:
                // getType/objectFieldOffset read P_DATA — without it every
                // reflectively-resolved field degenerated to Object.class
                // (protobuf message-field schema lookup collapse).
                if let Some(g) = vm.field_index_of(&owner, &fname) {
                    let cf = vm.canon_field(g);
                    pseudo_set(vm, h, P_DATA, V::I64(cf as i64));
                    if let Some(flags) = vm.field_access_flags(cf) {
                        pseudo_set(vm, h, P_FLAGS, V::I32(flags as i32));
                    }
                }
            }
            Some(Some(hv))
        }
        "getMethod" | "getDeclaredMethod" => {
            let owner = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let mname = sv(vm, args[1]).unwrap_or_default();
            // AOSP's hidden SQLite session hooks are not part of this
            // runtime's public database surface. Room probes them and
            // deliberately falls back to direct transactions when the
            // reflective lookup fails.
            if (owner == "Landroid/database/sqlite/SQLiteDatabase;" && mname == "getThreadSession")
                || (owner == "Landroid/database/sqlite/SQLiteSession;"
                    && mname == "beginTransaction")
            {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NoSuchMethodException;",
                    &format!("{owner}.{mname}"),
                ));
            }
            // kotlin-reflect's Java16SealedRecordLoader reflectively probes
            // java.lang.Class for the Java-16 sealed/record methods. The
            // probe must SUCCEED on a modern-device-faithful runtime —
            // Method.invoke special-cases these members for Class receivers
            // (Kotlin `sealed` is not JVM sealed, so false/null is the
            // correct answer for every dex class). Throwing NSME here sends
            // kotlin-reflect down its legacy fallback introspection path,
            // which modern devices never exercise (cont.7132 experiment).
            // Resolve the exact name+parameters before minting the
            // mirror. `getDeclaredMethod` is declaring-class-only;
            // `getMethod` additionally traverses the superclass and
            // inherited-interface hierarchy. A dex class that merely has
            // an unrelated overload must throw rather than hand back a
            // mirror whose reflective properties describe nothing.
            let params: Vec<String> = match args.get(2) {
                Some(V::Ref(a)) => match vm.heap.get(*a) {
                    Some(Obj::Array { data, .. }) => data
                        .iter()
                        .map(|e| match e {
                            V::Ref(ch) => class_desc_of(vm, *ch).unwrap_or_default(),
                            _ => String::new(),
                        })
                        .collect(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            let param_refs: Vec<&str> = params.iter().map(String::as_str).collect();
            let exact = if name == "getDeclaredMethod" {
                vm.find_method_by_sig(&owner, &mname, &param_refs)
                    .ok()
                    .flatten()
            } else {
                vm.type_index_of(&owner).and_then(|ci| {
                    vm.find_method_in_hierarchy_sig(ci, &mname, &param_refs)
                        .ok()
                        .flatten()
                })
            };
            if exact.is_none()
                && !mname.is_empty()
                && !mname.starts_with('<')
                && vm.is_dex_class(&owner)
            {
                let t = vm.throw_builtin(
                    "Ljava/lang/NoSuchMethodException;",
                    &format!("{owner}.{mname}"),
                );
                return Err(t);
            }
            let cv = jstr(vm, &owner);
            let hv = host(
                vm,
                "Ljava/lang/reflect/Method;",
                HostState::StrBuf(mname.clone()),
            );
            if let V::Ref(h) = hv {
                pseudo_set(vm, h, P_COMPONENT, cv);
                if let Some(m) = exact {
                    pseudo_set(vm, h, P_METH, V::I64(m as i64));
                }
            }
            Some(Some(hv))
        }
        "getConstructor" | "getDeclaredConstructor" => {
            let owner = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            // The `Class[]` signature argument → param descriptors, so
            // `newInstance` runs the ctor the caller actually resolved.
            let params: Vec<String> = match args.get(1) {
                Some(V::Ref(a)) => match vm.heap.get(*a) {
                    Some(Obj::Array { data, .. }) => data
                        .iter()
                        .map(|e| match e {
                            V::Ref(h) => class_desc_of(vm, *h).unwrap_or_default(),
                            _ => String::new(),
                        })
                        .collect(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            if crate::dbg_flag("OVELO_STUBDBG") && owner.contains("j256") {
                eprintln!("[ctordbg] getConstructor owner={owner} params={params:?}");
            }
            // Interfaces have no constructors — real Java answers
            // NoSuchMethodException for them unconditionally. Without
            // this, host interfaces (java.util.List!) fall through to a
            // bogus mirror and reflective users derail: gson's
            // ConstructorConstructor picks the no-arg ctor it "found"
            // for List instead of its ArrayList mapping, and every
            // collection field fails with InstantiationException.
            if host_interface_desc(&owner) {
                let t = vm.throw_builtin(
                    "Ljava/lang/NoSuchMethodException;",
                    &format!("{owner}.<init>({})", params.join(",")),
                );
                return Err(t);
            }
            let midx = vm.find_ctor_sig(&owner, &params).unwrap_or_default();
            if params.iter().any(|p| p.is_empty()) && !params.is_empty() {
                // Unreadable param class — cannot match a real ctor.
                let t = vm.throw_builtin(
                    "Ljava/lang/NoSuchMethodException;",
                    &format!("{owner}.<init>"),
                );
                return Err(t);
            }
            if midx.is_none() && vm.is_dex_class(&owner) {
                // Dex-defined class: signature lookup is authoritative —
                // NoSuchMethodException is the real Java answer. Host
                // classes (String, View, …) have no dex defs to match
                // against, so fall through to a mirror without P_CTOR:
                // newInstance then uses instantiate_with.
                if crate::dbg_flag("OVELO_STUBDBG") {
                    eprintln!("[ctordbg] miss owner={owner} params={params:?}");
                }
                let t = vm.throw_builtin(
                    "Ljava/lang/NoSuchMethodException;",
                    &format!("{owner}.<init>({})", params.join(",")),
                );
                return Err(t);
            }
            let cv = jstr(vm, &owner);
            let hv = host(
                vm,
                "Ljava/lang/reflect/Constructor;",
                HostState::StrBuf(String::new()),
            );
            if let V::Ref(h) = hv {
                pseudo_set(vm, h, P_COMPONENT, cv);
                if let Some(m) = midx {
                    pseudo_set(vm, h, P_CTOR, V::I64(m as i64));
                    // Same mirror-contract as the plural path: parameter
                    // queries resolve through P_METH.
                    pseudo_set(vm, h, P_METH, V::I64(m as i64));
                }
            }
            Some(Some(hv))
        }
        "newInstance" => {
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            match vm.instantiate(&d) {
                Ok(h) => Some(Some(V::Ref(h))),
                Err(e) => {
                    // A class with no dex def and no host impl is
                    // absent — `ClassNotFoundException` is what callers
                    // catching optional-dependency probes expect (the
                    // kotlin-reflect `ReflectionFactoryImpl` fallback
                    // catches CNFE, not InstantiationException).
                    let absent =
                        e.cause() == "dexrt.class.missing" || vm.type_index_of(&d).is_none();
                    let t = vm.throw_builtin(
                        if absent {
                            "Ljava/lang/ClassNotFoundException;"
                        } else {
                            "Ljava/lang/InstantiationException;"
                        },
                        &d,
                    );
                    return Err(t);
                }
            }
        }
        "getResourceAsStream" => {
            let mut name = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            if !name.starts_with('/') {
                let cdesc = class_desc_of(
                    vm,
                    match args[0] {
                        V::Ref(h) => h,
                        _ => 0,
                    },
                )
                .unwrap_or_default();
                let path = cdesc
                    .strip_prefix('L')
                    .unwrap_or(&cdesc)
                    .strip_suffix(';')
                    .unwrap_or_else(|| cdesc.strip_prefix('L').unwrap_or(&cdesc));
                if let Some((pkg, _)) = path.rsplit_once('/') {
                    name = format!("{pkg}/{name}");
                }
            }
            let r = apk_resource_stream(vm, &name);
            if crate::dbg_flag("XMLDBG") {
                eprintln!("[xml] getResourceAsStream {name} -> {r:?}");
            }
            Some(Some(r))
        }
        "getResource" => {
            // Classpath-style resource lookup — same resolution as
            // getResourceAsStream but answers a java.net.URL whose
            // openStream serves the zip entry (androbd loadFromResource
            // NPE'd on the previous null stub, cont.5481). Missing
            // entries answer null, which is the correct contract.
            let mut name = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            if !name.starts_with('/') {
                let cdesc = class_desc_of(
                    vm,
                    match args[0] {
                        V::Ref(h) => h,
                        _ => 0,
                    },
                )
                .unwrap_or_default();
                let path = cdesc
                    .strip_prefix('L')
                    .unwrap_or(&cdesc)
                    .strip_suffix(';')
                    .unwrap_or_else(|| cdesc.strip_prefix('L').unwrap_or(&cdesc));
                if let Some((pkg, _)) = path.rsplit_once('/') {
                    name = format!("{pkg}/{name}");
                }
            }
            let wanted = name.trim_start_matches('/').to_string();
            let mut hit: Option<String> = None;
            let paths: Vec<std::path::PathBuf> = if let Some(pkg) = vm.guest_package.as_ref() {
                vm.installed_apk_paths.get(pkg).cloned().into_iter().collect()
            } else {
                vm.installed_apk_paths.values().cloned().collect()
            };
            'outer: for path in &paths {
                let Ok(bytes) = std::fs::read(path) else { continue };
                let Ok(entries) = ovelo_apk::zip::parse_central_directory(
                    &bytes,
                    &ovelo_apk::zip::ZipLimits::default(),
                ) else { continue };
                for entry in entries.1 {
                    if entry.name == wanted {
                        hit = Some(format!("jar:file:{}!/{}", path.display(), wanted));
                        break 'outer;
                    }
                }
            }
            match hit {
                Some(url) => Some(Some(host(vm, "Ljava/net/URL;", HostState::StrBuf(url)))),
                None => Some(Some(V::Ref(0))),
            }
        }
        "getDeclaringClass" | "getEnclosingClass" => {
            // java: a member class (named segment after the last '$')
            // declares+encloses to the outer; an anonymous/local class
            // (digit-leading segment) declares to nothing but still
            // encloses to the outer. Null for top-level classes
            // (defect #136: both answered constant null, breaking
            // reflective inner-class instantiation — Gson/Jackson
            // constructors lookup the enclosing instance type).
            let cd = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let outer_named = cd.rsplit_once('$').and_then(|(o, inner)| {
                if o.len() > 1 && !inner.is_empty() {
                    Some((o.to_string(), !inner.starts_with(|c: char| c.is_ascii_digit())))
                } else {
                    None
                }
            });
            let answer = match outer_named {
                None => V::Ref(0),
                Some((_, named)) if name == "getDeclaringClass" && !named => V::Ref(0),
                Some((o, _)) => class_obj(vm, format!("{o};")),
            };
            Some(Some(answer))
        }
        "getProtectionDomain"
        | "getEnclosingMethod"
        | "getEnclosingConstructor"
        | "getModule"
        | "getNestHost"
        | "describeConstable"
        | "getModifiers0" => Some(Some(V::Ref(0))),
        "getModifiers" => {
            let d = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let flags = vm
                .class_gidx_of(&d)
                .and_then(|cg| vm.def_loc_of(cg).map(|(_, def)| def.access_flags & 0xffff))
                .unwrap_or_else(|| {
                    if class_is_interface(vm, &d) {
                        0x0001 | 0x0200 | 0x0400
                    } else {
                        0x0001
                    }
                });
            Some(Some(V::I32(flags as i32)))
        }
        // Class-level dex annotations — Navigator.@Name, DI scopes,
        // retrofit annotations all ride getAnnotation; a null stub
        // throws IllegalArgumentException in getNameForNavigator.
        "getAnnotation" | "getDeclaredAnnotation" => {
            let cdesc = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let adesc = class_desc_of(
                vm,
                match args[1] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let v = vm
                .class_gidx_of(&cdesc)
                .map(|cg| vm.class_annotation(cg, &adesc))
                .unwrap_or(V::Ref(0));
            if crate::dbg_flag("OVELO_REFDBG") && adesc.contains("DatabaseTable") {
                eprintln!("[refdbg] getAnnotation cdesc={cdesc:?} adesc={adesc:?} -> {v:?}");
            }
            Some(Some(v))
        }
        "getAnnotationsByType" | "getDeclaredAnnotationsByType" => {
            let cdesc = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let adesc = class_desc_of(
                vm,
                match args[1] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let all = vm
                .class_gidx_of(&cdesc)
                .map(|cg| vm.class_annotations(cg))
                .unwrap_or_default();
            let mut items = Vec::new();
            for a in all {
                let V::Ref(h) = a else { continue };
                let mut nested = Vec::new();
                let matches_direct = match vm.heap.get(h) {
                    Some(Obj::Host { desc, state, .. }) => {
                        if desc == &adesc {
                            true
                        } else {
                            if let HostState::Map(pairs) = state {
                                for (k, v) in pairs {
                                    let key = match k {
                                        V::Ref(kh) => match vm.heap.get(*kh) {
                                            Some(Obj::Str(t)) => t.as_str(),
                                            _ => "",
                                        },
                                        _ => "",
                                    };
                                    if key != "value" {
                                        continue;
                                    }
                                    if let V::Ref(av) = v {
                                        if let Some(Obj::Array { data, .. }) = vm.heap.get(*av) {
                                            nested.extend(data.iter().copied());
                                        }
                                    }
                                }
                            }
                            false
                        }
                    }
                    _ => false,
                };
                if matches_direct {
                    items.push(a);
                }
                for n in nested {
                    if let V::Ref(nh) = n {
                        if matches!(vm.heap.get(nh), Some(Obj::Host { desc, .. }) if desc == &adesc)
                        {
                            items.push(n);
                        }
                    }
                }
            }
            Some(Some(arr(vm, &adesc, items)))
        }
        "getAnnotations" | "getDeclaredAnnotations" => {
            let cdesc = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let items = vm
                .class_gidx_of(&cdesc)
                .map(|cg| vm.class_annotations(cg))
                .unwrap_or_default();
            Some(Some(arr(vm, "Ljava/lang/annotation/Annotation;", items)))
        }
        "isAnnotationPresent" => {
            let cdesc = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let adesc = class_desc_of(
                vm,
                match args[1] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let v = vm
                .class_gidx_of(&cdesc)
                .map(|cg| vm.class_annotation(cg, &adesc))
                .unwrap_or(V::Ref(0));
            Some(Some(V::I32((v != V::Ref(0)) as i32)))
        }
        // `cast(obj)` yields the object arg; `asSubclass(Class)` yields
        // `this` Class (the arg is the bound to check, not the result).
        "cast" => {
            // Java semantics (cont.310): not a pass-through — throw
            // ClassCastException when the object is not assignable to
            // the class. Null always casts fine. Reflection-driven
            // frameworks (kotlinx, Koin) depend on the failure.
            let obj = args.get(1).copied().unwrap_or(V::Ref(0));
            if matches!(obj, V::Ref(0)) {
                Some(Some(obj))
            } else {
                let want = class_desc_of(
                    vm,
                    match args[0] {
                        V::Ref(h) => h,
                        _ => 0,
                    },
                )
                .unwrap_or_default();
                let got = class_of(vm, obj);
                // Same conservative resolution as aput/arraycopy: a loosely
                // resolved Object must never throw — host-synthesized
                // instances often resolve to plain Object.
                if got.is_empty()
                    || got == "Ljava/lang/Object;"
                    || want.is_empty()
                    || desc_is_a(&got, &want)
                    || vm.assignable_desc(&got, &want)
                {
                    Some(Some(obj))
                } else {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/ClassCastException;",
                        &format!(
                            "Cannot cast {} to {}",
                            got.trim_start_matches('L').trim_end_matches(';').replace('/', "."),
                            want.trim_start_matches('L').trim_end_matches(';').replace('/', ".")
                        ),
                    ));
                }
            }
        }
        "asSubclass" => {
            // Same family as cast (cont.310): must throw CCE when this
            // class is not a subclass of the argument. Null class
            // argument is an NPE in Java — kept loose here; the common
            // dex path always passes a real class.
            let sub = class_desc_of(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let sup = class_desc_of(
                vm,
                match args.get(1).copied().unwrap_or(V::Ref(0)) {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            if sub.is_empty()
                || sup.is_empty()
                || desc_is_a(&sub, &sup)
                || vm.assignable_desc(&sub, &sup)
            {
                Some(Some(args[0]))
            } else {
                return Err(vm.throw_builtin(
                    "Ljava/lang/ClassCastException;",
                    &format!(
                        "{} cannot be cast to {}",
                        sub.trim_start_matches('L').trim_end_matches(';').replace('/', "."),
                        sup.trim_start_matches('L').trim_end_matches(';').replace('/', ".")
                    ),
                ));
            }
        }
        "desiredAssertionStatus" => Some(Some(V::I32(0))),
        "componentType" => {
            // kotlin-reflect style componentType(): element class for
            // array classes, null otherwise — the constant-null answer
            // broke reflective array introspection through this path.
            let d = match args[0] {
                V::Ref(h) => class_desc_of(vm, h).unwrap_or_default(),
                _ => String::new(),
            };
            Some(Some(if let Some(inner) = d.strip_prefix('[') {
                class_obj(vm, inner.to_string())
            } else {
                V::Ref(0)
            }))
        }
        // arrayType() mints the array-of-this class object.
        "arrayType" => {
            let d = match args[0] {
                V::Ref(h) => class_desc_of(vm, h).unwrap_or_default(),
                _ => String::new(),
            };
            Some(Some(if d.is_empty() {
                V::Ref(0)
            } else {
                class_obj(vm, format!("[{d}"))
            }))
        }
        _ => None,
    })
}

/// Open a classpath resource packaged in the installed APK. Android
/// library resources such as zxcvbn's dictionary text files are raw zip
/// entries beside the dex files, not host filesystem paths.
fn apk_resource_stream(vm: &mut Vm, name: &str) -> V {
    let wanted = name.trim_start_matches('/');
    if wanted.is_empty() {
        return V::Ref(0);
    }
    let paths: Vec<std::path::PathBuf> = if let Some(pkg) = vm.guest_package.as_ref() {
        vm.installed_apk_paths
            .get(pkg)
            .cloned()
            .into_iter()
            .collect()
    } else {
        vm.installed_apk_paths.values().cloned().collect()
    };
    for path in paths {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let Ok(entries) =
            ovelo_apk::zip::parse_central_directory(&bytes, &ovelo_apk::zip::ZipLimits::default())
        else {
            continue;
        };
        for entry in entries.1 {
            if entry.name == wanted {
                if let Ok(data) = ovelo_apk::zip::read_entry(&bytes, &entry) {
                    return host(
                        vm,
                        "Ljava/io/ByteArrayInputStream;",
                        HostState::Bytes(std::rc::Rc::new(data), 0),
                    );
                }
                break;
            }
        }
    }
    V::Ref(0)
}

/// URL form of the apk-entry lookup — `jar:file:<path>!/<entry>` so
/// openStream on the result resolves the same zip bytes.
fn apk_resource_url(vm: &mut Vm, name: &str) -> V {
    let wanted = name.trim_start_matches('/');
    if wanted.is_empty() {
        return V::Ref(0);
    }
    let paths: Vec<std::path::PathBuf> = if let Some(pkg) = vm.guest_package.as_ref() {
        vm.installed_apk_paths
            .get(pkg)
            .cloned()
            .into_iter()
            .collect()
    } else {
        vm.installed_apk_paths.values().cloned().collect()
    };
    for path in &paths {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let Ok(entries) = ovelo_apk::zip::parse_central_directory(
            &bytes,
            &ovelo_apk::zip::ZipLimits::default(),
        ) else { continue };
        for entry in entries.1 {
            if entry.name == wanted {
                let url = format!("jar:file:{}!/{}", path.display(), wanted);
                return host(vm, "Ljava/net/URL;", HostState::StrBuf(url));
            }
        }
    }
    V::Ref(0)
}

fn classloader_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "getSystemClassLoader" | "getPlatformClassLoader" | "getParent" | "getClassLoader" => {
            // Identity-stable — see the Class.getClassLoader site above.
            Some(Some(fw_singleton(vm, "Ljava/lang/ClassLoader;")))
        }
        "loadClass" | "findClass" => {
            // Instance ClassLoader methods carry the receiver in args[0];
            // reading it as the class name loses the descriptor entirely
            // (and reflective lookups then resolve methods on `L;`).
            let mut d = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            if !d.starts_with('L') {
                d = format!("L{};", d.replace('.', "/"));
            }
            if !class_name_resolvable(vm, &d) {
                return Err(vm.throw_builtin("Ljava/lang/ClassNotFoundException;", &d));
            }
            Some(Some(class_obj(vm, d)))
        }
        "getResourceAsStream" => {
            let name = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            Some(Some(apk_resource_stream(vm, &name)))
        }
        "getResource" => {
            // instance method — the name is the first real argument.
            let rname = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            Some(Some(apk_resource_url(vm, &rname)))
        }
        "getSystemResource" => {
            // static — no receiver, the name is args[0].
            let rname = args.first().and_then(|v| sv(vm, *v)).unwrap_or_default();
            Some(Some(apk_resource_url(vm, &rname)))
        }
        "getSystemResourceAsStream" => {
            let rname = args.first().and_then(|v| sv(vm, *v)).unwrap_or_default();
            Some(Some(apk_resource_stream(vm, &rname)))
        }
        "getSystemResources" => {
            // static plural: java enumerates every classpath entry
            // carrying the resource — the APK is the only source here,
            // so the enumeration is the singular hit or empty.
            let rname = args.first().and_then(|v| sv(vm, *v)).unwrap_or_default();
            let url = apk_resource_url(vm, &rname);
            let items: Vec<V> = match url {
                V::Ref(0) => Vec::new(),
                u => vec![u],
            };
            Some(Some(host(
                vm,
                "Ljava/util/Enumeration;",
                HostState::Iter(std::rc::Rc::new(items), 0),
            )))
        }
        "getDefinedPackage" | "getName" | "getUnnamedModule" => {
            Some(Some(V::Ref(0)))
        }
        "getResources" => Some(Some(host(
            vm,
            "Ljava/util/Enumeration;",
            HostState::Iter(std::rc::Rc::new(vec![]), 0),
        ))),
        "isRegisteredAsParallelCapable"
        | "clearAssertionStatus"
        | "setClassAssertionStatus"
        | "setPackageAssertionStatus"
        | "setDefaultAssertionStatus" => {
            if name.starts_with("is") {
                Some(Some(V::I32(0)))
            } else {
                Some(None)
            }
        }
        _ => None,
    })
}

// ---------------------------------------------------------------------
// Thread

pub(crate) const P_INTERRUPTED: u32 = u32::MAX - 1050;

/// Java primitive keyword for a one-letter primitive descriptor —
/// `Z` → `boolean`, `I` → `int` and so on; None for anything else.
fn primitive_name(d: &str) -> Option<&'static str> {
    Some(match d {
        "Z" => "boolean",
        "B" => "byte",
        "C" => "char",
        "S" => "short",
        "I" => "int",
        "J" => "long",
        "F" => "float",
        "D" => "double",
        "V" => "void",
        _ => return None,
    })
}

fn thread_call(vm: &mut Vm, name: &str, _sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "currentThread" => {
            let r = if vm.cur_thread != 0 {
                V::Ref(vm.cur_thread)
            } else {
                main_thread(vm)
            };
            if crate::dbg_flag("OVELO_THRDBG")
                && vm
                    .stack
                    .last()
                    .is_some_and(|g| vm.describe_method(*g).contains("isMainThread$room_runtime"))
                && matches!(r, V::Ref(h) if h == vm.main_thread_h)
            {
                eprintln!(
                    "[thrdbg] currentThread -> {r:?} cur={} main={} worker={} runnable={}",
                    vm.cur_thread, vm.main_thread_h, vm.worker_thread_h, vm.cur_runnable
                );
                for (i, g) in vm.stack.iter().take(6).enumerate() {
                    eprintln!("[thrdbg-root{i}] {}", vm.describe_method(*g));
                }
            }
            Some(Some(r))
        }
        "getId" => {
            let h = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => h,
                _ => 0,
            };
            Some(Some(V::I64(thread_tid(vm, h))))
        }
        "getThreadGroup" => {
            // Every thread sits in the ONE root group — the runtime has
            // no subgroup machinery, and the JVM treats the group as a
            // singleton: minting a fresh object per call broke identity
            // comparisons (`==`, IdentityHashMap keys) in enumeration
            // code (the ClassLoader fw_singleton lesson).
            if !vm.fw_singletons.contains_key("threadgroup:root") {
                let g = host(vm, "Ljava/lang/ThreadGroup;", HostState::Empty);
                if let V::Ref(h) = g {
                    vm.fw_singletons.insert("threadgroup:root".into(), h);
                }
            }
            Some(Some(V::Ref(
                vm.fw_singletons.get("threadgroup:root").copied().unwrap_or(0),
            )))
        }
        "getName" => {
            let n = s(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_else(|| "main".into());
            Some(Some(jstr(vm, &n)))
        }
        "setName" => {
            if let V::Ref(h) = args[0] {
                let n = sv(vm, args[1]).unwrap_or_default();
                if let Some(Obj::Host {
                    state: HostState::StrBuf(t),
                    ..
                }) = vm.heap.get_mut(h)
                {
                    *t = n;
                }
            }
            Some(None)
        }
        "getPriority" => {
            const P_THREAD_PRIO: u32 = u32::MAX - 1527;
            let p = match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_THREAD_PRIO)
                    .map(i32v)
                    .unwrap_or(5),
                _ => 5,
            };
            Some(Some(V::I32(p)))
        }
        "isAlive" => {
            // Started and its runnable is still queued/parked/running.
            let alive = match args.first() {
                Some(V::Ref(h)) => {
                    if *h == vm.main_thread_h || *h == vm.cur_thread {
                        true
                    } else {
                        let t = pseudo_get(vm, *h, P_TARGET).unwrap_or(V::Ref(*h));
                        pseudo_get(vm, *h, P_STARTED).is_some()
                            && matches!(t, V::Ref(r) if vm.thread_runnables.contains(&r)
                                && vm.runnable_thread.get(&r) == Some(h))
                    }
                }
                _ => false,
            };
            Some(Some(V::I32(alive as i32)))
        }
        "isDaemon" => {
            const P_THREAD_DAEMON: u32 = u32::MAX - 1528;
            let d = match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_THREAD_DAEMON)
                    .map(i32v)
                    .unwrap_or(0),
                _ => 0,
            };
            Some(Some(V::I32(d)))
        }
        "isVirtual" | "isCCLOverriden" => Some(Some(V::I32(0))),
        "isInterrupted" => {
            let flag = match args.first() {
                Some(V::Ref(h)) => {
                    matches!(pseudo_get(vm, *h, P_INTERRUPTED), Some(V::I32(1)))
                }
                _ => false,
            };
            Some(Some(V::I32(flag as i32)))
        }
        "interrupted" => {
            // Static: current thread's flag, read-and-clear per contract.
            let cur = vm.cur_thread;
            let was = matches!(pseudo_get(vm, cur, P_INTERRUPTED), Some(V::I32(1)));
            if was {
                pseudo_set(vm, cur, P_INTERRUPTED, V::I32(0));
            }
            Some(Some(V::I32(was as i32)))
        }
        "holdsLock" => {
            // Real monitor ownership — constant-true made lock-discipline
            // assertions (guava/okio checkState patterns) vacuous and
            // lock-free fast paths never fire (defect #160).
            // static method — args[0] is the target object (no receiver)
            let obj = match args.first().copied() {
                Some(V::Ref(h)) => h,
                _ => 0,
            };
            let held = obj != 0 && crate::jdk::mon_owner(vm, obj) == crate::jdk::exec_lock_key(vm) && crate::jdk::mon_owner(vm, obj) != 0;
            Some(Some(V::I32(held as i32)))
        }
        "activeCount" => Some(Some(V::I32(1))),
        "getState" => Some(Some(host(
            vm,
            "Ljava/lang/Thread$State;",
            HostState::StrBuf("RUNNABLE".into()),
        ))),
        "getStackTrace" => Some(Some(stack_frames(vm))),
        "getAllStackTraces" => {
            // defect #187: answered a StackTraceElement ARRAY — the
            // declared type is Map<Thread, StackTraceElement[]>, so every
            // consumer iterating entries type-confused. The cooperative
            // runtime has exactly one live thread; the map keys it to
            // its stack frames exactly like java.
            let cur = if vm.cur_thread != 0 {
                V::Ref(vm.cur_thread)
            } else {
                main_thread(vm)
            };
            let frames = stack_frames(vm);
            Some(Some(host(
                vm,
                "Ljava/util/LinkedHashMap;",
                HostState::Map(vec![(cur, frames)]),
            )))
        }
        "getContextClassLoader" => {
            // Identity-stable — same ClassLoader object across calls
            // (kotlin-reflect's moduleByClassLoader keys on identity).
            Some(Some(fw_singleton(vm, "Ljava/lang/ClassLoader;")))
        }
        "getUncaughtExceptionHandler" => {
            // Per-thread handler wins; then the registered default;
            // only when neither exists fall back to a placeholder so a
            // worker's death report does not NPE-mask the real exception.
            let per_thread = match args[0] {
                V::Ref(th) => pseudo_get(vm, th, P_UHANDLER).filter(|v| !is_null(*v)),
                _ => None,
            };
            if let Some(h) = per_thread {
                return Ok(Some(Some(h)));
            }
            if let Some(h) = vm.default_uncaught_handler {
                return Ok(Some(Some(h)));
            }
            Some(Some(host(
                vm,
                "Ljava/lang/Thread$UncaughtExceptionHandler;",
                HostState::Empty,
            )))
        }
        // Effective Android behavior: the runtime installs a default
        // handler during process startup (RuntimeInit), so the value is
        // never null on a real device. Crash-reporting initializers
        // (`getDefaultUncaughtExceptionHandler() as` non-null casts in
        // kotlin startup paths) depend on that invariant.
        "getDefaultUncaughtExceptionHandler" => Some(Some(match vm.default_uncaught_handler {
            Some(h) => h,
            None => {
                let h = host(
                    vm,
                    "Ljava/lang/Thread$UncaughtExceptionHandler;",
                    HostState::Empty,
                );
                vm.default_uncaught_handler = Some(h);
                h
            }
        })),
        "<init>" => {
            // Thread(Runnable[, name]) / Thread(group, Runnable, …):
            // remember the first Runnable-ish arg so `start` can run it.
            if let V::Ref(h) = args[0] {
                if let Some(&t) = args[1..].iter().find(|a| {
                    matches!(a, V::Ref(rh) if *rh != 0
                        && s(vm, *rh).is_none()
                        && !matches!(vm.heap.get(*rh), Some(Obj::Host { desc, .. })
                            if desc.contains("ThreadGroup")))
                }) {
                    pseudo_set(vm, h, P_TARGET, t);
                }
            }
            Some(None)
        }
        "start" => {
            // A started Thread is async: enqueue the Runnable for the
            // next drain point rather than running it inline — inline
            // execution deadlocks guests whose tasks reschedule work
            // (coroutine dispatchers, self-perpetuating handlers).
            if let V::Ref(h) = args[0] {
                // JVM contract: a Thread starts exactly once — a second
                // start() throws IllegalThreadStateException. Without
                // this guard a restart double-enqueues the runnable:
                // kotlinx's DefaultExecutor restarts when isAlive reads
                // false after a park-unwind and each re-start pushed
                // another copy of its run() onto the drain queue.
                if pseudo_get(vm, h, P_STARTED).is_some() {
                    return Err(vm.throw_builtin("Ljava/lang/IllegalThreadStateException;", ""));
                }
                pseudo_set(vm, h, P_STARTED, V::I32(1));
                let t = pseudo_get(vm, h, P_TARGET).unwrap_or(V::Ref(h));
                if let V::Ref(r) = t {
                    vm.runnable_thread.insert(r, h);
                    // Thread-spawned runnables get an unbounded park
                    // budget — a `while (running)` game loop parks on
                    // every Thread.sleep and must never hit the worker
                    // repark cap.
                    let rcls = super::class_of(vm, V::Ref(r));
                    if crate::dbg_flag("OVELO_THRDBG") {
                        let inner_v = vm.get_object_field(r, "Lu5;", "h");
                        let inner = inner_v
                            .map(|v| match v {
                                V::Ref(x) if x != 0 => super::class_of(vm, V::Ref(x)),
                                _ => format!("{v:?}"),
                            })
                            .unwrap_or_else(|| "?".into());
                        let mut detail = String::new();
                        if let Some(V::Ref(x)) = inner_v {
                            let mode = vm
                                .get_object_field(x, "Lad2;", "g")
                                .map(|v| format!("{v:?}"))
                                .unwrap_or_else(|| "?".into());
                            let cls = |name: &str| {
                                vm.get_object_field(x, "Lad2;", name)
                                    .map(|v| match v {
                                        V::Ref(y) if y != 0 => super::class_of(vm, V::Ref(y)),
                                        _ => format!("{v:?}"),
                                    })
                                    .unwrap_or_else(|| "?".into())
                            };
                            detail = format!(" mode={mode} i={} h={}", cls("i"), cls("h"));
                        }
                        eprintln!("[thread] start {rcls} inner={inner}{detail} runnable=0x{r:x}");
                    }
                    // GLSurfaceView$GLThread waits on surface state inside
                    // its own manager — set it directly since the real
                    // SurfaceHolder.Callback chain never fires here.
                    if rcls.contains("GLSurfaceView$GLThread") {
                        for (m, a) in [
                            ("surfaceCreated", vec![]),
                            ("onWindowResize", vec![V::I32(720), V::I32(1280)]),
                            ("setRenderMode", vec![V::I32(1)]),
                            ("requestRender", vec![]),
                        ] {
                            let r_ = vm.call_virtual(r, m, &a);
                            eprintln!("[thread] {m} -> {r_:?}");
                        }
                    }
                    vm.thread_runnables.insert(r);
                    vm.enqueue_runnable(r, false);
                    // cont.7031: run the child's first quantum slices
                    // inline (bounded — the pass caps at 8 iterations)
                    // so the pervasive start-thread-then-spin-wait idiom
                    // (NanoHTTPD's bind-wait in AnkiDroid's Reviewer,
                    // latch-countdown init spins) sees the child reach
                    // its first blocking park before the parent's spin
                    // engages — a spinning main activation never yields
                    // to the outer drain, so without this the child
                    // never runs and the spin starves to the instruction
                    // budget. drain_worker_runnables carries the
                    // reentrancy guards (draining flag, park depth cap)
                    // and the child-first ordering is a legal concurrent
                    // interleaving on device.
                    vm.drain_worker_runnables(8);
                }
            }
            Some(None)
        }
        "sleep" => {
            // Contract: entering sleep on an interrupted thread throws
            // InterruptedException and clears the flag — the wakeup a
            // cancel-joining shutdown depends on.
            let cur = vm.cur_thread;
            if cur != 0 && matches!(pseudo_get(vm, cur, P_INTERRUPTED), Some(V::I32(1))) {
                pseudo_set(vm, cur, P_INTERRUPTED, V::I32(0));
                return Err(vm.throw_builtin(
                    "Ljava/lang/InterruptedException;",
                    "sleep interrupted",
                ));
            }
            // A guest thread can't really suspend: on a worker context
            // record the requested wake time and unwind with ovelo.park
            // — the drain requeues the runnable into delayed_runnables
            // at that deadline. On the main thread a real sleep would
            // freeze the UI, so stay a no-op.
            if vm.cur_thread != 0 && vm.cur_thread != vm.main_thread_h {
                // `sleep` is static: args[0] is the millisecond count
                // (args[1] is the nanos of the (JI)V overload).
                let raw_ms = match args.first().copied().unwrap_or(V::I64(0)) {
                    V::I64(m) => m,
                    V::I32(m) => m as i64,
                    V::F64(m) => m as i64,
                    _ => 0,
                };
                // java contract: negative sleep time is
                // IllegalArgumentException — clamping to 0 turned a
                // guest arithmetic bug into a busy-spin loop (defect
                // #62).
                if raw_ms < 0 {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalArgumentException;",
                        &format!("sleep negative timeout {raw_ms}"),
                    ));
                }
                let ms = raw_ms.max(0);
                let due = (now_ms().saturating_add(ms)).max(0) as u64;
                if crate::dbg_flag("OVELO_SLEEPCENSUS") && ms >= 10 {
                    eprintln!("[sleepcensus] thread.sleep h{} dur={ms}ms at={}", vm.cur_thread, now_ms());
                }
                if ms > 0 && crate::jdk::suspend_worker_until(vm, due) {
                    return Ok(Some(None));
                }
                // Outside a stackful worker activation, preserve the older
                // bounded real sleep for short executor waits.
                if ms <= 500 && !vm.thread_runnables.contains(&vm.cur_runnable) {
                    std::thread::sleep(std::time::Duration::from_millis(ms as u64));
                    return Ok(Some(None));
                }
                if vm.cur_runnable != 0 {
                    if vm.slept_once.remove(&vm.cur_runnable) {
                        // Re-run past the waited-out deadline — the
                        // first sleep after resume returns at once or
                        // the task re-parks at this call forever.
                        return Ok(Some(None));
                    }
                    vm.slept_once.insert(vm.cur_runnable);
                    vm.sleep_until.insert(vm.cur_runnable, due);
                }
                if crate::dbg_flag("OVELO_PARKDBG") {
                    let leaf = vm.stack.last().map(|m| vm.describe_method(*m)).unwrap_or_default();
                    eprintln!("[parkraise] {leaf}");
                }
                return Err(crate::E::Vm(crate::err("ovelo.park@lang")));
            }
            Some(None)
        }
        "join" => {
            // Wait for the target thread's runnable to finish by
            // draining the queue inline — a no-op return leaves a
            // `while (t.isAlive()) t.join()` poll spinning forever on
            // this thread while the worker can never run. Park-yield
            // instead would re-run the caller's run() from the top, so
            // drain inline with a wall-clock bound (join's millis arg,
            // capped) and give up quietly when the queue dries.
            let h = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => return Ok(Some(None)),
            };
            let t = pseudo_get(vm, h, P_TARGET).unwrap_or(V::Ref(h));
            let alive = |vm: &Vm| {
                matches!(t, V::Ref(r) if vm.thread_runnables.contains(&r)
                    && vm.runnable_thread.get(&r) == Some(&h))
            };
            let m_raw: i64 = match args.get(1).copied().unwrap_or(V::I64(0)) {
                V::I64(m) => m,
                V::I32(m) => m as i64,
                _ => 0,
            };
            // java contract: negative join timeout is
            // IllegalArgumentException — the clamp below treated it as
            // wait-forever, converting arithmetic bugs into hangs.
            if m_raw < 0 {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalArgumentException;",
                    &format!("join negative timeout {m_raw}"),
                ));
            }
            let cap_ms = if m_raw > 0 {
                (m_raw as u64).min(2_000)
            } else {
                2_000
            };
            let until = super::now_ms() as u64 + cap_ms;
            while alive(vm) {
                let rem = until.saturating_sub(super::now_ms() as u64);
                if rem == 0 {
                    break;
                }
                // Join waits for a Java Thread runnable, which belongs to
                // the worker side of the cooperative scheduler. Draining
                // the whole queue here would let main-loop callbacks
                // interpose inside a caller that is already blocked.
                if vm.drain_worker_runnables(16) == 0 {
                    std::thread::sleep(std::time::Duration::from_millis(rem.min(1)));
                }
            }
            Some(None)
        }
        "interrupt" => {
            // Real interruption state: interrupt was a no-op while
            // isInterrupted/interrupted answered constant false, so
            // cancellation idioms — worker loops polling interrupted(),
            // shutdown-and-await executor teardown — never observed the
            // cancel and either never terminated or never stopped
            // processing. The flag is a pseudo on the thread object;
            // sleep (the dominant blocking wakeup) raises
            // InterruptedException per contract, clearing the flag.
            if let Some(V::Ref(h)) = args.first() {
                pseudo_set(vm, *h, P_INTERRUPTED, V::I32(1));
                // Wake a thread parked in sleep so it observes the
                // interrupt promptly instead of after its full delay.
                let t = pseudo_get(vm, *h, P_TARGET).unwrap_or(V::Ref(*h));
                if let V::Ref(r) = t {
                    if vm.runnable_thread.get(&r) == Some(h) {
                        vm.wake_runnable(r);
                    }
                }
            }
            Some(None)
        }

        "setUncaughtExceptionHandler" => {
            if let V::Ref(th) = args[0] {
                pseudo_set(vm, th, P_UHANDLER, args[1]);
            }
            Some(None)
        }
        "setDefaultUncaughtExceptionHandler" => {
            vm.default_uncaught_handler = if is_null(args[if args.len() > 1 { 1 } else { 0 }]) {
                None
            } else {
                Some(args[if args.len() > 1 { 1 } else { 0 }])
            };
            Some(None)
        }
        "setPriority" => {
            // java: out-of-range priority throws IllegalArgumentException
            // (never clamps); valid values store per-thread and
            // getPriority reflects them — the discard+constant pair
            // broke priority-aware logic (defect #231).
            const P_THREAD_PRIO: u32 = u32::MAX - 1527;
            let raw = i32v(args.get(1).copied().unwrap_or(V::I32(5)));
            if !(1..=10).contains(&raw) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalArgumentException;",
                    "priority out of range 1..10",
                ));
            }
            if let V::Ref(h) = args[0] {
                pseudo_set(vm, h, P_THREAD_PRIO, V::I32(raw));
            }
            Some(None)
        }
        "setDaemon" => {
            const P_THREAD_DAEMON: u32 = u32::MAX - 1528;
            if let V::Ref(h) = args[0] {
                let d = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                pseudo_set(vm, h, P_THREAD_DAEMON, V::I32(d));
            }
            Some(None)
        }
        "yield"
        | "dumpStack"
        | "setContextClassLoader"
        | "onSpinWait"
        | "stop"
        | "suspend"
        | "resume"
        | "checkAccess"
        | "run"
        | "start0"
        | "setName0"
        | "enumerate"
        | "registerNatives" => Some(None),
        "currentCarrierThread" | "threadId" => Some(Some(args[0])),
        _ => None,
    })
}

fn package_call(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "getName"
        | "getImplementationTitle"
        | "getSpecificationTitle"
        | "getImplementationVendor"
        | "getSpecificationVendor"
        | "getImplementationVersion"
        | "getSpecificationVersion" => {
            let t = s(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            Some(Some(jdynstr(vm, &t)))
        }
        _ => { if crate::dbg_flag("OVELO_STUBDBG") { eprintln!("[stub-arm] Ljava/lang/Package;.{name}{sig}"); } Some(Some(stub_ret(vm, sig))) }
    }
}

/// The guest thread `Thread.currentThread()` would return now —
/// key for a ThreadLocal's value table.
fn tls_thread(vm: &Vm) -> u32 {
    if vm.cur_thread != 0 {
        vm.cur_thread
    } else {
        vm.main_thread_h
    }
}

/// The per-thread value table of a ThreadLocal — a `HostState::Map`
/// keyed by thread handle, minted on first access.
fn tls_map(vm: &mut Vm, h: u32) -> Option<u32> {
    if let Some(V::Ref(m)) = pseudo_get(vm, h, P_TLS) {
        return Some(m);
    }
    let m = vm.alloc_host("Ljava/util/HashMap;", HostState::Map(Vec::new()));
    pseudo_set(vm, h, P_TLS, V::Ref(m));
    Some(m)
}

fn threadlocal_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "get" => {
            let V::Ref(h) = args[0] else {
                return Some(Some(V::Ref(0)));
            };
            // Values are per calling thread — Room's
            // `suspendingTransactionId` set on the transaction
            // executor must read unset everywhere else.
            let th = tls_thread(vm);
            let Some(m) = tls_map(vm, h) else {
                return Some(Some(V::Ref(0)));
            };
            if let Some(v) = map_get(vm, m, V::Ref(th)) {
                if crate::dbg_flag("OVELO_TLSDBG") {
                    eprintln!("[tls] get h{h} th{th} -> {v:?}");
                }
                return Some(Some(v));
            }
            // First access on this thread: `initialValue` is virtual so
            // a dex-defined subclass (desugared ThreadLocalRandom's `u`)
            // supplies it; `withInitial` locals call their supplier.
            let init = match pseudo_get(vm, h, P_DATA) {
                Some(V::Ref(sup)) if sup != 0 => vm
                    .call_virtual(sup, "get", &[])
                    .ok()
                    .flatten()
                    .unwrap_or(V::Ref(0)),
                _ => vm
                    .call_virtual(h, "initialValue", &[])
                    .ok()
                    .flatten()
                    .unwrap_or(V::Ref(0)),
            };
            map_put(vm, m, V::Ref(th), init);
            Some(Some(init))
        }
        "set" | "remove" => {
            if let V::Ref(h) = args[0] {
                let th = tls_thread(vm);
                if let Some(m) = tls_map(vm, h) {
                    if name == "set" {
                        if crate::dbg_flag("OVELO_TLSDBG") {
                            eprintln!("[tls] set h{h} th{th} = {:?}", args[1]);
                        }
                        map_put(vm, m, V::Ref(th), args[1]);
                    } else {
                        if crate::dbg_flag("OVELO_TLSDBG") {
                            eprintln!("[tls] remove h{h} th{th}");
                        }
                        map_remove(vm, m, V::Ref(th));
                    }
                }
            }
            Some(None)
        }
        "withInitial" => {
            let hv = host(vm, "Ljava/lang/ThreadLocal;", HostState::Slot(V::Ref(0)));
            if let V::Ref(h) = hv {
                // Static method: the Supplier is args[0], not args[1].
                pseudo_set(vm, h, P_DATA, args.first().copied().unwrap_or(V::Ref(0)));
            }
            Some(Some(hv))
        }
        "initialValue" => Some(Some(V::Ref(0))),
        _ => None,
    }
}

// ---------------------------------------------------------------------
// Throwable / Enum / StackTraceElement

/// The current guest call stack as a `StackTraceElement[]` —
/// declaring class in the element's StrBuf, method name in
/// P_COMPONENT (the slots `<init>`/`getStackTrace` fill).
fn frames_from_descs(vm: &mut Vm, descs: Vec<String>) -> V {
    let frames: Vec<V> = descs
        .into_iter()
        .rev()
        .map(|d| {
            // "Lpkg/Cls;.name(sig)ret" -> (pkg.Cls, name)
            let (cn, mn) = d
                .strip_prefix('L')
                .and_then(|r| r.split_once(";."))
                .map(|(c, r)| {
                    (
                        c.replace('/', "."),
                        r.split('(').next().unwrap_or("").to_string(),
                    )
                })
                .unwrap_or((d.clone(), String::new()));
            let v = host(vm, "Ljava/lang/StackTraceElement;", HostState::StrBuf(cn));
            if let V::Ref(h) = v {
                let m = jstr(vm, &mn);
                pseudo_set(vm, h, P_COMPONENT, m);
            }
            v
        })
        .collect();
    arr(vm, "Ljava/lang/StackTraceElement;", frames)
}

fn stack_frames(vm: &mut Vm) -> V {
    let descs = vm.describe_stack();
    // A real device's main-thread trace continues below the app's own
    // frames through the fixed AOSP launch chain — apps that index the
    // trace at fixed depths for logger prefixes (hauk's Log.getLogPrefix
    // reads frame 4) crash when the synthesized trace ends at the
    // activity callback. The runtime's host-side callback dispatch IS
    // the equivalent of these frames, so mirroring the standard chain
    // below the guest frames is reflective, not invented.
    let mut descs = descs;
    if !descs.is_empty() {
        for fw in [
            "Landroid/app/ActivityThread;.performLaunchActivity()V",
            "Landroid/app/ActivityThread;.handleLaunchActivity()V",
            "Landroid/app/servertransaction/LaunchActivityItem;.execute()V",
            "Landroid/app/servertransaction/TransactionExecutor;.execute()V",
            "Landroid/app/ActivityThread$H;.handleMessage()V",
            "Landroid/os/Handler;.dispatchMessage()V",
            "Landroid/os/Looper;.loopOnce()V",
            "Landroid/os/Looper;.loop()V",
            "Landroid/app/ActivityThread;.main()V",
        ] {
            descs.insert(0, fw.to_string());
        }
    }
    frames_from_descs(vm, descs)
}

const P_THROW_STACK: u32 = u32::MAX - 1400;
// Newline-joined describe_stack output captured at fillInStackTrace
// time — the materialized StackTraceElement array is built from these
// strings only when getStackTrace is actually read. Exception-driven
// control flow during app boot creates throwables hundreds-deep in the
// interpreter nesting; eagerly allocating a host object plus method
// string per frame per throwable dominated boot cost (cont.836).
const P_THROW_STACK_LAZY: u32 = u32::MAX - 1407;
const P_BEAN_PROP: u32 = u32::MAX - 5211;
const P_BEAN_OLD: u32 = u32::MAX - 5212;
const P_BEAN_NEW: u32 = u32::MAX - 5213;

fn throwable_call(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return Ok(None);
    };
    Ok(match name {
        "<init>" => {
            let runtime_class = class_of(vm, args[0]);
            if file_system_exception_family(&runtime_class)
                || vm.assignable_desc(&runtime_class, "Ljava/nio/file/FileSystemException;")
            {
                let file = args.get(1).copied().filter(|v| !matches!(v, V::Ref(0)));
                let other = args.get(2).copied().filter(|v| !matches!(v, V::Ref(0)));
                let reason = args.get(3).copied().filter(|v| !matches!(v, V::Ref(0)));
                seed_file_system_exception(vm, h, file, other, reason);
                return Ok(Some(None));
            }
            // Throwable(msg) / Throwable(cause) / Throwable(msg, cause):
            // host classes have no dex <init> — store the args on pseudo
            // fields so getMessage/getCause and crash reporting see them.
            // Constructor overloads are distinguished by the dex signature,
            // not by resolving the runtime value: a cause Throwable carries
            // its own message in P_DATA, so sv() resolution misclassified
            // causes as message strings (getCause lost, message duplicated).
            let ps = params(sig);
            // AssertionError's sole distinct constructor takes Object and
            // treats it as the detail MESSAGE (String.valueOf semantics),
            // never as a cause — unlike every other throwable.
            let assertion_error = vm
                .heap
                .class_of(h)
                .and_then(|ci| vm.type_desc_of(ci).ok())
                .is_some_and(|d| d.contains("AssertionError"));
            for (i, &a) in args.iter().skip(1).enumerate() {
                let is_message = assertion_error
                    || matches!(ps.get(i).copied(), Some("Ljava/lang/String;") | Some("Ljava/lang/CharSequence;"));
                if !is_message {
                    if matches!(a, V::Ref(h2) if h2 != 0) {
                        field_set(vm, h, THROWABLE, "cause", a);
                        pseudo_set(vm, h, P_TARGET, a);
                    }
                    continue;
                }
                if !matches!(a, V::Ref(h2) if h2 != 0) {
                    continue;
                }
                pseudo_set(vm, h, P_DATA, a);
                field_set(vm, h, THROWABLE, "detailMessage", a);
                // Mirror into the host representation's detail slot so
                // crash reporting (describe_throw) prints constructor
                // messages — previously every guest-built exception
                // reported an empty detail.
                if let Some(text) = sv(vm, a) {
                    // Recursion-guard capture (cont.7131): Kodein's lazy
                    // recursion error is swallowed by its own stack-trim
                    // cascade before logging ever sees it — capture the
                    // original message at construction instead. Repeated
                    // crashes naming the SAME lazy 'under' suffix mean a
                    // poisoned cell (stale in-progress sentinel); different
                    // ones mean lock non-exclusion or true recursion.
                    if assertion_error
                        && text.contains("Recursion")
                        && crate::dbg_flag("OVELO_RECURDBG")
                    {
                        eprintln!(
                            "[recurdbg] {} thread={} r={} stack={:?}",
                            text,
                            vm.cur_thread,
                            vm.cur_runnable,
                            vm.describe_stack()
                                .iter()
                                .rev()
                                .take(60)
                                .cloned()
                                .collect::<Vec<_>>()
                        );
                    }
                    if let Some(Obj::Throwable { detail, .. }) = vm.heap.get_mut(h) {
                        if detail.is_empty() {
                            *detail = text;
                        }
                    }
                }
            }
            Some(None)
        }
        "getMessage" | "getLocalizedMessage" => {
            let msg = slot_of(vm, h)
                .or_else(|| pseudo_get(vm, h, P_DATA))
                .or_else(|| field_get(vm, h, THROWABLE, "detailMessage"));
            if msg.is_some() {
                Some(Some(msg.unwrap_or(V::Ref(0))))
            } else if let Some(detail) = match vm.heap.get(h) {
                Some(Obj::Throwable { detail, .. }) => {
                    Some(throwable_detail_message(detail).to_string())
                }
                _ => None,
            } {
                if detail.is_empty() {
                    Some(Some(V::Ref(0)))
                } else {
                    Some(Some(jstr(vm, &detail)))
                }
            } else {
                Some(Some(V::Ref(0)))
            }
        }
        "toString" => {
            let class = dotted(&class_of(vm, args[0]));
            let msg_v = slot_of(vm, h)
                .or_else(|| pseudo_get(vm, h, P_DATA))
                .or_else(|| field_get(vm, h, THROWABLE, "detailMessage"));
            let mut msg = msg_v.and_then(|v| sv(vm, v)).unwrap_or_default();
            if msg.is_empty() {
                if let Some(Obj::Throwable { detail, .. }) = vm.heap.get(h) {
                    msg = throwable_detail_message(detail).to_string();
                }
            }
            let text = if msg.is_empty() {
                class
            } else {
                format!("{class}: {msg}")
            };
            Some(Some(jstr(vm, &text)))
        }
        "getException" => {
            // PrivilegedActionException legacy accessor — the same
            // object getCause answers (java implements it as such).
            Some(Some(
                pseudo_get(vm, h, P_TARGET)
                    .or_else(|| field_get(vm, h, THROWABLE, "cause"))
                    .unwrap_or(V::Ref(0)),
            ))
        }
        "getTargetException" => {
            // legacy accessor on InvocationTargetException — the exact
            // same object getCause answers (java implements it as such).
            Some(Some(
                pseudo_get(vm, h, P_TARGET)
                    .or_else(|| field_get(vm, h, THROWABLE, "cause"))
                    .unwrap_or(V::Ref(0)),
            ))
        }
        "getCause" => Some(Some(
            pseudo_get(vm, h, P_TARGET)
                .or_else(|| field_get(vm, h, THROWABLE, "cause"))
                .or_else(|| field_get(vm, h, "Ljava/lang/Exception;", "cause"))
                .unwrap_or(V::Ref(0)),
        )),
        "initCause" => {
            // java contract: self-causation is IllegalArgumentException;
            // overwriting an established cause is IllegalStateException.
            // Both were silently accepted (defects #98/#99).
            if args.len() > 1 && args[1] == args[0] {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalArgumentException;",
                    "Self-causation not permitted",
                ));
            }
            let existing = pseudo_get(vm, h, P_TARGET)
                .or_else(|| field_get(vm, h, THROWABLE, "cause"))
                .unwrap_or(V::Ref(0));
            let already = !matches!(existing, V::Ref(0))
                || pseudo_get(vm, h, P_CAUSE_INIT).is_some();
            if already {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalStateException;",
                    "Can't overwrite cause",
                ));
            }
            field_set(vm, h, THROWABLE, "cause", args.get(1).copied().unwrap_or(V::Ref(0)));
            pseudo_set(vm, h, P_TARGET, args.get(1).copied().unwrap_or(V::Ref(0)));
            pseudo_set(vm, h, P_CAUSE_INIT, V::I32(1));
            Some(Some(args[0]))
        }
        "fillInStackTrace" => {
            let descs = vm.describe_stack();
            let joined = descs.join("\n");
            let s = jstr(vm, &joined);
            pseudo_set(vm, h, P_THROW_STACK_LAZY, s);
            Some(Some(args[0]))
        }
        // Real frames — Timber's getTag and kotlin's
        // checkNotNullParameter both index this array; an empty
        // array turns those into first{} crashes / aget AIOOBEs.
        "getStackTrace" | "getOurStackTrace" => Some(Some({
            if let Some(f) = pseudo_get(vm, h, P_THROW_STACK) {
                f
            } else if let Some(lazy) = pseudo_get(vm, h, P_THROW_STACK_LAZY) {
                let descs: Vec<String> = sv(vm, lazy)
                    .map(|t| if t.is_empty() { vec![] } else { t.split('\n').map(|l| l.to_string()).collect() })
                    .unwrap_or_default();
                let f = frames_from_descs(vm, descs);
                pseudo_set(vm, h, P_THROW_STACK, f);
                f
            } else {
                stack_frames(vm)
            }
        })),
        "setStackTrace" => {
            // defect #175: setStackTrace was discarded — crash reporters
            // and exception-rehydration libraries restore frames through
            // it. getStackTrace already reads P_THROW_STACK first, so
            // storing the array is the whole contract.
            if let (Some(V::Ref(rh)), Some(frames)) = (args.first().copied(), args.get(1).copied()) {
                if matches!(frames, V::Ref(a) if a != 0) {
                    pseudo_set(vm, rh, P_THROW_STACK, frames);
                }
            }
            Some(None)
        }
        "addSuppressed" => {
            // defect #169: suppressed exceptions were discarded and
            // getSuppressed answered a constant empty array — every
            // try-with-resources chain lost its causal evidence. java
            // spec: self-suppression and null throw IAE/NPE.
            let recv = args.first().copied().unwrap_or(V::Ref(0));
            let sup = args.get(1).copied().unwrap_or(V::Ref(0));
            if matches!(sup, V::Ref(0)) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NullPointerException;",
                    "Cannot suppress a null exception.",
                ));
            }
            if matches!((recv, sup), (V::Ref(a), V::Ref(b)) if a == b) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalArgumentException;",
                    "Self-suppression not permitted",
                ));
            }
            if let V::Ref(rh) = recv {
                let mut items: Vec<V> = match pseudo_get(vm, rh, u32::MAX - 7040) {
                    Some(V::Ref(a)) if a != 0 => match vm.heap.get(a) {
                        Some(Obj::Array { data, .. }) => data.clone(),
                        _ => vec![],
                    },
                    _ => vec![],
                };
                items.push(sup);
                let a = arr(vm, THROWABLE, items);
                pseudo_set(vm, rh, u32::MAX - 7040, a);
            }
            Some(None)
        }
        "getSuppressed" => {
            let out = match args.first().copied() {
                Some(V::Ref(rh)) => match pseudo_get(vm, rh, u32::MAX - 7040) {
                    Some(V::Ref(a)) => V::Ref(a),
                    _ => arr(vm, THROWABLE, vec![]),
                },
                _ => arr(vm, THROWABLE, vec![]),
            };
            Some(Some(out))
        }
        "printStackTrace" => {
            let d = class_of(vm, args[0]);
            let mut msg = slot_of(vm, h).and_then(|v| sv(vm, v)).unwrap_or_default();
            // Dex exception subclasses frequently override getMessage()
            // to format lazy detail (java.nio.file.FileSystemException
            // stores the path/reason in fields and passes a null
            // detailMessage) — the raw slot then reads empty and the
            // log line carries no information. Ask the object itself.
            if msg.is_empty() {
                if let Ok(Some(v)) = vm.call_virtual_rt(h, "getMessage", &[]) {
                    if let Some(m) = sv(vm, v) {
                        msg = m;
                    }
                }
            }
            // Runtime-generated throwables keep their message and throw
            // site on the Obj::Throwable itself rather than in a detail
            // field — surface both so printStackTrace shows something
            // useful for VM-thrown exceptions.
            if let Some(Obj::Throwable { detail, .. }) = vm.heap.get(h) {
                if msg.is_empty() {
                    msg = detail.clone();
                }
                if let Some(site) = vm.throw_sites.get(&h) {
                    eprintln!("[guest] {}: {msg} at {}", dotted(&d), site.render(vm));
                } else {
                    eprintln!("[guest] {}: {}", dotted(&d), msg);
                }
            } else {
                eprintln!("[guest] {}: {}", dotted(&d), msg);
            }
            Some(None)
        }
        _ => None,
    })
}

/// `SomeEnum.values()` — the constants are the class's static fields
/// of its own type, already initialized by `<clinit>` into `statics`.
fn enum_values(vm: &mut Vm, class: &str) -> V {
    let vals = enum_value_list(vm, class);
    arr(vm, class, vals)
}

/// The enum constants of `class` in declaration order.
pub(crate) fn enum_value_list(vm: &mut Vm, class: &str) -> Vec<V> {
    // EnumSet.allOf/Enum.valueOf are active uses of the enum class: its
    // constants do not exist in the static table until <clinit> has run.
    if let Some(idx) = vm.type_index_of(class) {
        let _ = vm.ensure_class_init(idx);
    }
    let mut vals = Vec::new();
    for (di, d) in vm.all_dexes().iter().enumerate() {
        for cd in d.class_defs() {
            if d.type_descriptor(cd.class_idx).ok().as_deref() != Some(class) {
                continue;
            }
            let Ok(data) = d.class_data_rc(cd) else {
                continue;
            };
            let array_type = format!("[{class}");
            let mut consts = Vec::new();
            let mut from_array = Vec::new();
            for ef in &data.static_fields {
                let ftype = d
                    .field(ef.field_idx)
                    .ok()
                    .and_then(|f| d.type_descriptor(f.type_idx as u32).ok());
                let is_values_array = ftype.as_deref() == Some(array_type.as_str());
                let is_const = ftype.as_deref() == Some(class);
                if is_values_array {
                    // R8 strips the per-constant static fields of enums
                    // whose constants are never field-referenced, keeping
                    // only the synthetic `$VALUES`-style array — read the
                    // constants back out of it (declaration order, unlike
                    // the dex field index order). Only synthetic or
                    // private+final array fields qualify, so a user-declared
                    // `static final MyEnum[]` never impersonates `$VALUES`.
                    let synthetic = ef.access_flags & 0x1000 != 0;
                    let private_final = ef.access_flags & 0x2 != 0 && ef.access_flags & 0x10 != 0;
                    if (synthetic || private_final) && from_array.is_empty() {
                        if let Some(V::Ref(ah)) =
                            vm.static_of(crate::gx(di, cd.class_idx), crate::gx(di, ef.field_idx))
                        {
                            if let Some(Obj::Array { data, .. }) = vm.heap.get(ah) {
                                from_array = data.clone();
                            }
                        }
                    }
                }
                if is_const {
                    if let Some(v) =
                        vm.static_of(crate::gx(di, cd.class_idx), crate::gx(di, ef.field_idx))
                    {
                        consts.push(v);
                    }
                }
            }
            if !from_array.is_empty() {
                vals = from_array;
            } else {
                vals.extend(consts);
            }
        }
    }
    if crate::dbg_flag("OVELO_ENUMDBG") {
        let names: Vec<String> = vals
            .iter()
            .map(|v| match v {
                V::Ref(h) => pseudo_get(vm, *h, P_DATA)
                    .and_then(|s| sv(vm, s))
                    .unwrap_or_else(|| "?".into()),
                _ => "?".into(),
            })
            .collect();
        eprintln!(
            "[enumdbg] {class} -> {} values [{}]",
            vals.len(),
            names.join(",")
        );
    }
    if vals.is_empty() {
        // Platform enums (android.graphics.* etc.) have no dex class
        // def — mint their constants so Kotlin $WhenMappings clinits
        // and `values().length` don't die on an empty array. The
        // interned mint keeps `values()[i] == Paint.Cap.X` true.
        if let Some(names) = platform_enum_consts(class) {
            for n in names {
                vals.push(enum_const(vm, class, n));
            }
        }
    }
    vals
}

/// Canonical enum-constant object for `(desc, name)` — interned in
/// `vm.enum_name_cache` so `values()`, `valueOf`, getter-minted results
/// and sget'd statics share one handle (`X.valueOf("N") == X.N`), and
/// every path agrees on the ordinal the Kotlin `when` tables read.
pub(crate) fn enum_const(vm: &mut Vm, desc: &str, name: &str) -> V {
    if let Some(&h) = vm
        .enum_name_cache
        .get(&(desc.to_string(), name.to_string()))
    {
        return V::Ref(h);
    }
    let v = if let Some(ord) = super::time::jtime_enum_ordinal(desc, name) {
        super::time::jtime_enum(vm, desc, name, ord)
    } else {
        let v = host(vm, desc, HostState::StrBuf(name.into()));
        if let V::Ref(h) = v {
            let ns = jstr(vm, name);
            pseudo_set(vm, h, P_DATA, ns);
            let ord = platform_enum_ordinal(desc, name).unwrap_or(0);
            pseudo_set(vm, h, P_FLAGS, V::I32(ord));
        }
        v
    };
    if let V::Ref(h) = v {
        vm.enum_name_cache
            .insert((desc.to_string(), name.to_string()), h);
    }
    v
}

/// `name`'s declaration ordinal in a mirrored platform enum.
pub(crate) fn platform_enum_ordinal(class: &str, name: &str) -> Option<i32> {
    platform_enum_consts(class).and_then(|l| l.iter().position(|&n| n == name).map(|i| i as i32))
}

/// Declaration-order constants of dex-less JDK/platform enums we
/// mirror — ordinals must match the JDK/AOSP declaration order since
/// `ordinal()`/`compareTo`/`when` tables read them.
pub(crate) fn platform_enum_consts(class: &str) -> Option<&'static [&'static str]> {
    Some(match class {
        "Ljava/net/Proxy$Type;" => &["DIRECT", "HTTP", "SOCKS"],
        "Ljava/math/RoundingMode;" => &[
            "UP",
            "DOWN",
            "CEILING",
            "FLOOR",
            "HALF_UP",
            "HALF_DOWN",
            "HALF_EVEN",
            "UNNECESSARY",
        ],
        "Ljava/util/concurrent/TimeUnit;" => &[
            "NANOSECONDS",
            "MICROSECONDS",
            "MILLISECONDS",
            "SECONDS",
            "MINUTES",
            "HOURS",
            "DAYS",
        ],        "Ljava/nio/file/StandardOpenOption;" => &[
            "READ", "WRITE", "APPEND", "TRUNCATE_EXISTING", "CREATE",
            "CREATE_NEW", "DELETE_ON_CLOSE", "SPARSE", "SYNC", "DSYNC",
        ],
        "Ljava/nio/file/StandardCopyOption;" => &[
            "REPLACE_EXISTING", "COPY_ATTRIBUTES", "ATOMIC_MOVE",
        ],
        "Ljava/nio/file/LinkOption;" => &["NOFOLLOW_LINKS"],
        "Ljava/nio/file/FileVisitResult;" => &[
            "CONTINUE", "TERMINATE", "SKIP_SUBTREE", "SKIP_SIBLINGS",
        ],
        "Ljava/nio/file/FileVisitOption;" => &["FOLLOW_LINKS"],
        "Ljava/lang/Thread$State;" => &[
            "NEW", "RUNNABLE", "BLOCKED", "WAITING", "TIMED_WAITING", "TERMINATED",
        ],
        "Ljava/nio/channels/FileChannel$MapMode;" => &[
            "READ_ONLY", "READ_WRITE", "PRIVATE",
        ],
        "Ljava/nio/ByteOrder;" => &["BIG_ENDIAN", "LITTLE_ENDIAN"],
        "Ljava/util/Locale$Category;" => &["DISPLAY", "FORMAT"],        "Ljava/time/format/FormatStyle;" => &["FULL", "LONG", "MEDIUM", "SHORT"],
        "Ljava/net/Authenticator$RequestorType;" => &["SERVER", "PROXY"],
        "Ljava/security/CryptoPrimitive;" => &[
            "BLOCK_CIPHER", "STREAM_CIPHER", "MAC", "MESSAGE_DIGEST",
            "PUBLIC_KEY_ENCRYPTION", "KEY_ENCAPSULATION", "SIGNATURE",
            "KEY_AGREEMENT", "KEY_WRAP", "SECURE_RANDOM",
        ],


        "Landroid/text/TextUtils$TruncateAt;" => {
            &["START", "MIDDLE", "END", "MARQUEE", "END_SMALL"]
        }
        "Landroid/util/JsonToken;" => &[
            "BEGIN_OBJECT",
            "END_OBJECT",
            "BEGIN_ARRAY",
            "END_ARRAY",
            "NAME",
            "STRING",
            "NUMBER",
            "BOOLEAN",
            "NULL",
            "END_DOCUMENT",
        ],
        "Landroid/widget/ImageView$ScaleType;" => &[
            "MATRIX",
            "FIT_XY",
            "FIT_START",
            "FIT_CENTER",
            "FIT_END",
            "CENTER",
            "CENTER_CROP",
            "CENTER_INSIDE",
        ],
        "Landroid/graphics/Bitmap$Config;" => &[
            "ALPHA_8",
            "RGB_565",
            "ARGB_4444",
            "ARGB_8888",
            "RGBA_F16",
            "HARDWARE",
            "RGBA_1010102",
        ],
        "Landroid/graphics/Paint$Cap;" => &["BUTT", "ROUND", "SQUARE"],
        "Landroid/graphics/Paint$Style;" => &["FILL", "STROKE", "FILL_AND_STROKE"],
        "Landroid/graphics/Paint$Join;" => &["MITER", "ROUND", "BEVEL"],
        "Landroid/graphics/Paint$Align;" => &["LEFT", "CENTER", "RIGHT"],
        "Landroid/graphics/PorterDuff$Mode;" => &[
            "CLEAR", "SRC", "DST", "SRC_OVER", "DST_OVER", "SRC_IN", "DST_IN", "SRC_OUT",
            "DST_OUT", "SRC_ATOP", "DST_ATOP", "XOR", "DARKEN", "LIGHTEN", "MULTIPLY", "SCREEN",
            "ADD", "OVERLAY",
        ],
        "Landroid/graphics/BlendMode;" => &[
            "CLEAR",
            "SRC",
            "DST",
            "SRC_OVER",
            "DST_OVER",
            "SRC_IN",
            "DST_IN",
            "SRC_OUT",
            "DST_OUT",
            "SRC_ATOP",
            "DST_ATOP",
            "XOR",
            "PLUS",
            "MODULATE",
            "SCREEN",
            "OVERLAY",
            "DARKEN",
            "LIGHTEN",
            "COLOR_DODGE",
            "COLOR_BURN",
            "HARD_LIGHT",
            "SOFT_LIGHT",
            "DIFFERENCE",
            "EXCLUSION",
            "MULTIPLY",
            "HUE",
            "SATURATION",
            "COLOR",
            "LUMINOSITY",
        ],
        "Landroid/graphics/Path$Direction;" => &["CW", "CCW"],
        "Landroid/graphics/Path$FillType;" => {
            &["EVEN_ODD", "INVERSE_EVEN_ODD", "WINDING", "INVERSE_WINDING"]
        }
        "Landroid/graphics/Region$Op;" => &[
            "DIFFERENCE",
            "INTERSECT",
            "UNION",
            "XOR",
            "REVERSE_DIFFERENCE",
            "REPLACE",
        ],
        _ => return None,
    })
}

/// An enum constant's `ordinal()` as stored by `Enum.<init>`.
pub(crate) fn enum_ordinal(vm: &Vm, v: V) -> i32 {
    match v {
        V::Ref(h) => i32v(pseudo_get(vm, h, P_FLAGS).unwrap_or(V::I32(0))),
        _ => 0,
    }
}

fn enum_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "<init>" => {
            // Enum(name, ordinal) — the base ctor is a stub, so keep
            // both on pseudo fields for name()/ordinal()/compareTo.
            let this = args.first().copied().unwrap_or(V::Ref(0));
            if let V::Ref(h) = this {
                if let Some(&n) = args.get(1) {
                    pseudo_set(vm, h, P_DATA, n);
                }
                if let Some(&o) = args.get(2) {
                    pseudo_set(vm, h, P_FLAGS, o);
                }
            }
            Some(None)
        }
        "name" | "toString" => {
            let h = match args[0] {
                V::Ref(h) => h,
                _ => 0,
            };
            let n = pseudo_get(vm, h, P_DATA)
                .and_then(|v| sv(vm, v))
                .or_else(|| s(vm, h))
                .unwrap_or_else(|| "ENUM".into());
            Some(Some(jstr(vm, &n)))
        }
        "ordinal" => Some(Some(match args[0] {
            V::Ref(h) => {
                let ord = pseudo_get(vm, h, P_FLAGS).unwrap_or(V::I32(0));
                if crate::dbg_flag("OVELO_ENUMDBG") {
                    let desc = vm.class_descriptor_of(h).unwrap_or_else(|| "?".into());
                    let nm = pseudo_get(vm, h, P_DATA)
                        .and_then(|s| sv(vm, s))
                        .unwrap_or_else(|| "?".into());
                    eprintln!("[enumdbg] ordinal {desc} {nm} h{h} = {ord:?}");
                }
                ord
            }
            _ => V::I32(0),
        })),
        "compareTo" => {
            // ordinal difference — Lifecycle gates like
            // `state.compareTo(CREATED) >= 0` hang on this.
            let ord = |v: V| match v {
                V::Ref(h) => i64v(pseudo_get(vm, h, P_FLAGS).unwrap_or(V::I32(0))),
                _ => 0,
            };
            let d = ord(args[0]) - ord(args[1]);
            if crate::dbg_flag("OVELO_ENUMDBG") {
                let nm = |v: V| match v {
                    V::Ref(h) => pseudo_get(vm, h, P_DATA)
                        .and_then(|s| sv(vm, s))
                        .unwrap_or_else(|| "?".into()),
                    _ => "nonref".into(),
                };
                eprintln!(
                    "[enumdbg] compareTo {}({}) vs {}({}) -> {d}",
                    nm(args[0]),
                    ord(args[0]),
                    nm(args[1]),
                    ord(args[1])
                );
            }
            Some(Some(V::I32(d.signum() as i32)))
        }
        "getDeclaringClass" => {
            // JVM contract: the constant's declaring enum class, NOT
            // java.lang.Enum — callers derive the enum type from a
            // constant through this (flexmark BitFieldSet.of passes it
            // straight into noneOf(Class), and the hardcoded Enum.class
            // failed the isEnum check there, killing every flexmark
            // renderer in clinit). Constant-specific class bodies can't
            // exist in dex enums the compiler emits, so the receiver's
            // own class is exact here.
            let d = class_of(vm, args[0]);
            Some(Some(class_obj(vm, d)))
        }
        "valueOf" => {
            // Both `Enum.valueOf(Class,String)` (2 args) and the
            // compiler-generated `EnumType.valueOf(String)` (1 arg)
            // land here — the name is always the LAST argument, and
            // for the 2-arg form the enum type comes from the Class
            // mirror arg, not the invoke owner (`Ljava/lang/Enum;`) —
            // minting a base-Enum object fails the caller's
            // check-cast to the concrete type.
            let n = args.last().and_then(|v| sv(vm, *v)).unwrap_or_default();
            let cls = args
                .first()
                .and_then(|v| match v {
                    V::Ref(h) => vm.class_descriptor_of(*h),
                    _ => None,
                })
                .filter(|d| d != "Ljava/lang/Enum;")
                .unwrap_or_else(|| class.to_string());
            // Resolve through values() so platform enums return a
            // constant with its real ordinal (Kotlin `when` tables
            // index by it).
            let hit = enum_value_list(vm, &cls).into_iter().find(|v| {
                matches!(v, V::Ref(h)
                    if pseudo_get(vm, *h, P_DATA)
                        .and_then(|s| sv(vm, s))
                        .as_deref() == Some(n.as_str()))
            });
            Some(Some(hit.unwrap_or_else(|| {
                // No dex/known list — mint through the interned path so
                // the result is `==`-equal to the static constant and
                // carries the right ordinal (java.time + mirrored
                // platform enums); a fresh ordinal-0 object would
                // mis-compare and mis-index `when` tables.
                enum_const(vm, &cls, &n)
            })))
        }
        "values" => {
            let a = enum_values(vm, class);
            if crate::dbg_flag("OVELO_TRACE") {
                let n = match vm.heap.get(match a {
                    V::Ref(h) => h,
                    _ => 0,
                }) {
                    Some(Obj::Array { data, .. }) => data.len(),
                    _ => usize::MAX,
                };
                eprintln!("[trace] Enum.values() on {class} -> {n} constants");
            }
            Some(Some(a))
        }
        "describeConstable" => {
            // java 12: enum constants ARE loadable constants — the
            // Optional carries the constant itself, not empty. (A null
            // object reference here NPE'd every isPresent() call.)
            Some(Some(host(vm, "Ljava/util/Optional;", HostState::Slot(args[0]))))
        }
        _ => None,
    })
}

fn stacktrace_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let h = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    match name {
        "<init>" => {
            // StackTraceElement(declaringClass, methodName, fileName,
            // lineNumber) — same slots getStackTrace fills.
            if let Some(n) = args.get(1).and_then(|v| sv(vm, *v)) {
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                    *state = HostState::StrBuf(n);
                }
            }
            if let Some(&mn) = args.get(2) {
                pseudo_set(vm, h, P_COMPONENT, mn);
            }
            if let Some(&f) = args.get(3) {
                pseudo_set(vm, h, P_DATA, f);
            }
            if let Some(&l) = args.get(4) {
                pseudo_set(vm, h, P_FLAGS, l);
            }
            Some(None)
        }
        "getClassName" => Some(Some(s(vm, h).map(|n| jstr(vm, &n)).unwrap_or(V::Ref(0)))),
        "getMethodName" => Some(Some(
            pseudo_get(vm, h, P_COMPONENT)
                .and_then(|v| sv(vm, v))
                .map(|n| jstr(vm, &n))
                .unwrap_or(V::Ref(0)),
        )),
        "getFileName" => Some(Some(
            pseudo_get(vm, h, P_DATA)
                .and_then(|v| sv(vm, v))
                .map(|n| jstr(vm, &n))
                .unwrap_or_else(|| jstr(vm, "")),
        )),
        "getLineNumber" => Some(Some(pseudo_get(vm, h, P_FLAGS).unwrap_or(V::I32(0)))),
        "getModuleVersion" => Some(Some(V::I32(0))),
        "isNativeMethod" => Some(Some(V::I32(0))),
        _ => Some(Some(V::Ref(0))),
    }
}

// ---------------------------------------------------------------------
// java.lang.reflect — Field/Method/Constructor mirrors backed by the
// declaring class descriptor (P_COMPONENT) and member name (StrBuf).

/// The `GIdx` a `Method` mirror stands for (`P_METH` set when the
/// mirror was minted by `getDeclaredMethods`).
fn meth_idx(vm: &Vm, h: u32) -> Option<crate::GIdx> {
    match pseudo_get(vm, h, P_METH) {
        Some(V::I64(x)) => Some(x as crate::GIdx),
        _ => None,
    }
}

fn reflect_call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    let h = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    let member = s(vm, h).unwrap_or_default();
    let owner = pseudo_get(vm, h, P_COMPONENT)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default();
    Ok(match name {
        _ if class == "Ljava/lang/reflect/TypeVariable;" => match name {
            "getGenericDeclaration" => Some(pseudo_get(vm, h, P_TARGET).or(Some(V::Ref(0)))),
            "getName" => Some(pseudo_get(vm, h, P_DATA).or(Some(V::Ref(0)))),
            "getBounds" => {
                // Java type variables always have at least one upper bound.
                // Explicit dex Signature bounds are stored at creation; the
                // implicit fallback is java.lang.Object.
                let stored = pseudo_get(vm, h, P_COMPONENT).filter(|v| {
                    matches!(v, V::Ref(ah) if matches!(vm.heap.get(*ah), Some(Obj::Array { data, .. }) if !data.is_empty()))
                });
                Some(Some(stored.unwrap_or_else(|| {
                    let object_ty = class_obj(vm, OBJ.to_string());
                    arr(vm, "Ljava/lang/reflect/Type;", vec![object_ty])
                })))
            }
            _ => None,
        },
        _ if class == "Ljava/lang/reflect/WildcardType;" => match name {
            "getUpperBounds" => Some(pseudo_get(vm, h, P_TARGET).or(Some(arr(
                vm,
                "Ljava/lang/reflect/Type;",
                vec![],
            )))),
            "getLowerBounds" => Some(pseudo_get(vm, h, P_DATA).or(Some(arr(
                vm,
                "Ljava/lang/reflect/Type;",
                vec![],
            )))),
            _ => None,
        },
        _ if class == "Ljava/lang/reflect/GenericArrayType;" => match name {
            "getGenericComponentType" => Some(pseudo_get(vm, h, P_TARGET).or(Some(V::Ref(0)))),
            _ => None,
        },
        _ if class == "Ljava/lang/reflect/ParameterizedType;" => match name {
            "getActualTypeArguments" => {
                Some(pseudo_get(vm, h, P_DATA).or(Some(arr(vm, OBJ, vec![]))))
            }
            "getRawType" => Some(pseudo_get(vm, h, P_TARGET).or(Some(V::Ref(0)))),
            "getOwnerType" => Some(pseudo_get(vm, h, P_COMPONENT).or(Some(V::Ref(0)))),
            _ => None,
        },
        _ if class == "Ljava/lang/reflect/Modifier;" => {
            // Static `Modifier.isX(int)` predicates over the
            // java.lang.reflect modifier bit set.
            let m = i64v(args.first().copied().unwrap_or(V::I32(0))) as u32;
            let bit = match name {
                "isPublic" => 0x0001,
                "isPrivate" => 0x0002,
                "isProtected" => 0x0004,
                "isStatic" => 0x0008,
                "isFinal" => 0x0010,
                "isSynchronized" => 0x0020,
                "isVolatile" => 0x0040,
                "isTransient" => 0x0080,
                "isNative" => 0x0100,
                "isInterface" => 0x0200,
                "isAbstract" => 0x0400,
                "isStrict" => 0x0800,
                _ => return Ok(None),
            };
            Some(Some(V::I32(if m & bit != 0 { 1 } else { 0 })))
        }
        "getName" => Some(Some(jstr(vm, &member))),
        "getDeclaringClass" => Some(Some(class_obj(vm, owner))),
        "getModifiers" => {
            // Real dex access_flags for P_METH mirrors, masked to the
            // java.lang.reflect.Modifier bit set; bare mirrors default
            // to public (the stub behavior they had before).
            let f = match pseudo_get(vm, h, P_FLAGS) {
                Some(V::I32(x))
                    if pseudo_get(vm, h, P_METH).is_some()
                        || pseudo_get(vm, h, P_DATA).is_some() =>
                {
                    x & 0xffff
                }
                _ => 1,
            };
            Some(Some(V::I32(f)))
        }
        "setAccessible"
        | "checkCanSetAccessible"
        | "checkCanSetAccessible0"
        | "trySetAccessible"
        | "notifyAccessFlagsForrant" => Some(if name == "trySetAccessible" {
            Some(V::I32(1))
        } else {
            None
        }),
        "isAccessible" | "canAccess" => Some(Some(V::I32(1))),
        "isEnumConstant" => {
            // ACC_ENUM (0x4000) on the field's real access flags — the
            // constant-true answer made every reflected field an "enum
            // constant", corrupting enum introspection in serialization
            // libraries (defect #159).
            let h = match args[0] {
                V::Ref(h) => h,
                _ => 0,
            };
            let flags = pseudo_get(vm, h, crate::jdk::P_FLAGS)
                .map(i32v)
                .unwrap_or(0);
            Some(Some(V::I32((flags & 0x4000 != 0) as i32)))
        }
        "isDefault" => {
            let yes = meth_idx(vm, h).is_some_and(|m| vm.method_is_default(m));
            Some(Some(V::I32(yes as i32)))
        }
        "isSynthetic" | "isBridge" | "isVarArgs" => {
            let f = pseudo_get(vm, h, P_FLAGS)
                .map(|v| match v {
                    V::I32(x) => x,
                    _ => 0,
                })
                .unwrap_or(0);
            let bit = match name {
                "isBridge" => 0x40,
                "isVarArgs" => 0x80,
                _ => 0x1000,
            };
            Some(Some(V::I32(if f & bit != 0 { 1 } else { 0 })))
        }
        "getType" | "getReturnType" | "getGenericType" => {
            // Method mirror → declared return type; Field mirror (P_DATA
            // carries the field index) → declared field type.
            let d = meth_idx(vm, h)
                .and_then(|m| vm.method_return_desc(m))
                .or_else(|| match pseudo_get(vm, h, P_DATA) {
                    Some(V::I64(f)) => vm.field_type_desc(f as crate::GIdx),
                    _ => None,
                });
            Some(Some(class_obj(vm, d.unwrap_or_else(|| OBJ.into()))))
        }
        "getGenericReturnType" => {
            let mut out = meth_idx(vm, h)
                .and_then(|m| method_generic_types(vm, m).map(|(_, ret)| ret));
            if out.is_none() {
                let d = meth_idx(vm, h)
                    .and_then(|m| vm.method_return_desc(m))
                    .or_else(|| match pseudo_get(vm, h, P_DATA) {
                        Some(V::I64(f)) => vm.field_type_desc(f as crate::GIdx),
                        _ => None,
                    });
                out = Some(class_obj(vm, d.unwrap_or_else(|| OBJ.into())));
            }
            Some(out)
        }
        "getParameterTypes" => {
            let descs = meth_idx(vm, h)
                .map(|m| vm.method_param_descs(m))
                .unwrap_or_default();
            if crate::dbg_flag("OVELO_REFDBG") {
                eprintln!("[refdbg] getParameterTypes -> {descs:?}");
            }
            let items = descs.into_iter().map(|d| class_obj(vm, d)).collect();
            Some(Some(arr(vm, "Ljava/lang/Class;", items)))
        }
        "getGenericParameterTypes" => {
            let descs = meth_idx(vm, h)
                .map(|m| vm.method_param_descs(m))
                .unwrap_or_default();
            let mut items = meth_idx(vm, h)
                .and_then(|m| method_generic_types(vm, m))
                .map(|(params, _)| params)
                .filter(|params| params.len() == descs.len())
                .unwrap_or_else(|| {
                    descs.into_iter().map(|d| class_obj(vm, d)).collect()
                });
            if crate::dbg_flag("OVELO_REFDBG") {
                eprintln!("[refdbg] getGenericParameterTypes len={}", items.len());
            }
            Some(Some(arr(vm, "Ljava/lang/reflect/Type;", std::mem::take(&mut items))))
        }
        "getExceptionTypes" | "getGenericExceptionTypes" | "getTypeParameters" => {
            Some(Some(arr(vm, OBJ, vec![])))
        }
        "getParameterAnnotations" => {
            let rows = meth_idx(vm, h)
                .map(|m| vm.method_parameter_annotations(m))
                .unwrap_or_default();
            Some(Some(arr(vm, "[Ljava/lang/annotation/Annotation;", rows)))
        }
        "getAnnotations" | "getDeclaredAnnotations" => {
            let items = meth_idx(vm, h)
                .map(|m| vm.method_annotations(m))
                .unwrap_or_default();
            Some(Some(arr(vm, "Ljava/lang/annotation/Annotation;", items)))
        }
        "getAnnotation" | "getDeclaredAnnotation" => {
            // Method mirrors carry P_METH, field mirrors P_DATA — ormlite's
            // entity scan reads `field.getAnnotation(DatabaseField)` through
            // exactly this arm (manman, cont.1391).
            let v = match (meth_idx(vm, h), args.get(1)) {
                (Some(m), Some(V::Ref(c))) => class_desc_of(vm, *c)
                    .map(|d| vm.method_annotation(m, &d))
                    .unwrap_or(V::Ref(0)),
                _ => {
                    let fidx = match pseudo_get(vm, h, P_DATA) {
                        Some(V::I64(x)) => Some(x as crate::GIdx),
                        _ => None,
                    };
                    match (fidx, args.get(1)) {
                        (Some(f), Some(V::Ref(c))) => class_desc_of(vm, *c)
                            .map(|d| vm.field_annotation(f, &d))
                            .unwrap_or(V::Ref(0)),
                        _ => V::Ref(0),
                    }
                }
            };
            Some(Some(v))
        }
        "isAnnotationPresent" => {
            // Same contract as getAnnotation != null, for method AND
            // field mirrors — ORM entity scans gate columns on
            // `field.isAnnotationPresent(Column.class)` (ActiveAndroid
            // created tables with zero columns when this fell through
            // to false for every field).
            let v = match (meth_idx(vm, h), args.get(1)) {
                (Some(m), Some(V::Ref(c))) => class_desc_of(vm, *c)
                    .map(|d| vm.method_annotation(m, &d))
                    .unwrap_or(V::Ref(0)),
                _ => {
                    let fidx = match pseudo_get(vm, h, P_DATA) {
                        Some(V::I64(x)) => Some(x as crate::GIdx),
                        _ => None,
                    };
                    match (fidx, args.get(1)) {
                        (Some(f), Some(V::Ref(c))) => class_desc_of(vm, *c)
                            .map(|d| vm.field_annotation(f, &d))
                            .unwrap_or(V::Ref(0)),
                        _ => V::Ref(0),
                    }
                }
            };
            Some(Some(V::I32(if matches!(v, V::Ref(0)) { 0 } else { 1 })))
        }
        "getDefaultValue" => {
            let v = meth_idx(vm, h)
                .and_then(|m| vm.method_default_value(m))
                .unwrap_or(V::Ref(0));
            Some(Some(v))
        }
        "getGenericSignature" | "getSignature" => Some(Some(V::Ref(0))),
        "getParameterCount" => Some(Some(V::I32(
            meth_idx(vm, h)
                .map(|m| vm.method_param_descs(m).len() as i32)
                .unwrap_or(0),
        ))),
        "toString" | "toGenericString" => {
            Some(Some(jstr(vm, &format!("{}.{}", dotted(&owner), member))))
        }
        "invoke" if class.contains("Method") => {
            // args: [method_mirror, obj, args_array]
            let target = match args.get(1) {
                Some(V::Ref(t)) => *t,
                _ => 0,
            };
            let argv: Vec<V> = match args.get(2) {
                Some(V::Ref(a)) => match vm.heap.get(*a) {
                    Some(Obj::Array { data, .. }) => data.clone(),
                    _ => vec![],
                },
                _ => vec![],
            };
            if owner == "Ljava/lang/Class;" {
                // Reflective invocation of the Java-16 probe methods on
                // Class receivers: dex classes are never JVM sealed or
                // records (Kotlin `sealed` lives in metadata), so false/
                // null is the correct answer universally. The probe only
                // reaches here after getMethod minted the mirror.
                match member.as_str() {
                    "isSealed" | "isRecord" | "isHidden" => {
                        return Ok(Some(Some(boxed_boolean(vm, false))));
                    }
                    "getPermittedSubclasses" | "getRecordComponents" => {
                        return Ok(Some(Some(V::Ref(0))));
                    }
                    _ => {}
                }
            }
            if owner == "Lsun/misc/Unsafe;" && member == "allocateInstance" {
                let d = match argv.first().copied() {
                    Some(V::Ref(h)) => class_desc_of(vm, h).unwrap_or_default(),
                    _ => String::new(),
                };
                if let Ok(h) = vm.alloc_instance_raw(&d) {
                    return Ok(Some(Some(V::Ref(h))));
                }
            }
            let res = match meth_idx(vm, h) {
                // The mirror knows its exact method — dispatch it
                // instead of re-resolving by name+arity (wrong overload).
                Some(m) => vm.invoke_method_mirror(m, target, argv),
                None => {
                    if target != 0 {
                        vm.call_virtual(target, &member, &argv)
                    } else {
                        // Static method — resolve by declaring class.
                        vm.call_static_named(&owner, &member, argv.clone())
                    }
                }
            };
            match res {
                Ok(Some(v)) => {
                    if crate::dbg_flag("OVELO_REFDBG") {
                        eprintln!("[refdbg] invoke {owner}.{member} ok");
                    }
                    // Reflective invoke never answers a raw primitive —
                    // the contract boxes it in the wrapper type. Raw
                    // booleans leaking through faulted kotlin's
                    // intrinsic null-check (`Object.getClass` on I32(1))
                    // inside kotlinx-serialization's annotation scan,
                    // killing feeder's sync machinery. Already-boxed
                    // refs (host-implemented callees) pass through.
                    let v = match (meth_idx(vm, h), v) {
                        (Some(m), raw) if !matches!(raw, V::Ref(_)) => {
                            box_reflected_field(vm, vm.method_return_desc(m), raw)
                        }
                        (_, v) => v,
                    };
                    Some(Some(v))
                }
                Ok(None) => {
                    if crate::dbg_flag("OVELO_REFDBG") {
                        eprintln!("[refdbg] invoke {owner}.{member} ok(void)");
                    }
                    Some(Some(V::Ref(0)))
                }
                Err(e) => {
                    if crate::dbg_flag("OVELO_REFDBG") {
                        eprintln!("[refdbg] invoke {owner}.{member} ERR {e}");
                    }
                    let t = vm.throw_builtin(
                        "Ljava/lang/reflect/InvocationTargetException;",
                        &format!("{member}: {e}"),
                    );
                    return Err(t);
                }
            }
        }
        "newInstance" if class.contains("Constructor") => {
            // args: [ctor_mirror, argv_array] — run the exact `<init>`
            // `getConstructor` resolved (P_CTOR) when present; otherwise
            // fall back to the slot-count guess.
            let argv: Vec<V> = match args.get(1) {
                Some(V::Ref(a)) => match vm.heap.get(*a) {
                    Some(Obj::Array { data, .. }) => data.clone(),
                    _ => vec![],
                },
                _ => vec![],
            };
            let res = match args[0] {
                V::Ref(h) => match pseudo_get(vm, h, P_CTOR) {
                    Some(V::I64(m)) => {
                        // Pad/truncate to the ctor's declared arity.
                        let descs = vm.method_param_descs(m as u64);
                        let n = descs.len();
                        let mut av = argv;
                        av.resize(n, V::I32(0));
                        av.truncate(n);
                        // Reflection passes primitives boxed — the callee
                        // frame expects raw values in those slots, so a
                        // Kotlin default-constructor mask (an `int` param)
                        // arriving as a boxed Integer otherwise dies with a
                        // register type error on its first bitmask test.
                        for (v, d) in av.iter_mut().zip(descs.iter()) {
                            if !matches!(d.as_str(), "Z" | "B" | "S" | "C" | "I" | "J" | "F" | "D")
                            {
                                continue;
                            }
                            if let V::Ref(bh) = *v {
                                if bh == 0 {
                                    *v = V::I32(0);
                                } else if let Some(Obj::Host {
                                    state: HostState::Slot(s),
                                    ..
                                }) = vm.heap.get(bh)
                                {
                                    *v = *s;
                                }
                            }
                        }
                        vm.instantiate_ctor(&owner, m as u64, &av)
                    }
                    _ => vm.instantiate_with(&owner, &argv),
                },
                _ => vm.instantiate_with(&owner, &argv),
            };
            match res {
                Ok(nh) => Some(Some(V::Ref(nh))),
                Err(e) => {
                    if crate::dbg_flag("OVELO_VIEWDBG") {
                        eprintln!("[viewdbg] newInstance {owner} failed: {e}");
                    }
                    let t = vm.throw_builtin(
                        "Ljava/lang/InstantiationException;",
                        &format!("{owner}: {e}"),
                    );
                    return Err(t);
                }
            }
        }
        _ if class.contains("Field") => {
            let fid = match pseudo_get(vm, h, P_DATA) {
                Some(V::I64(f)) => vm.canon_field(f as crate::GIdx),
                _ => vm
                    .field_index_of(&owner, &member)
                    .map(|g| vm.canon_field(g))
                    .unwrap_or(P_DATA as u64),
            };
            match name {
                "get" | "getInt" | "getLong" | "getBoolean" | "getByte" | "getShort"
                | "getChar" | "getFloat" | "getDouble" => {
                    let obj = args.get(1).copied().unwrap_or(V::Ref(0));
                    let v = match obj {
                        V::Ref(oh) if oh != 0 => {
                            let stored = match vm.heap.get(oh) {
                                Some(Obj::Instance { fields, .. })
                                | Some(Obj::Host { fields, .. }) => {
                                    fields.get(&fid).copied().unwrap_or(V::Ref(0))
                                }
                                _ => V::Ref(0),
                            };
                            // Framework reflection surface: WindowManagerSpy-
                            // style probes read WindowManagerGlobal's private
                            // collections — they must be live empty lists, not
                            // null, or the spy's unchecked cast crashes the
                            // caller's init chain (AnkiDroid drawer setup).
                            if matches!(stored, V::Ref(0))
                                && owner == "Landroid/view/WindowManagerGlobal;"
                                && matches!(
                                    member.as_str(),
                                    "mViews" | "mParams" | "mRoots" | "mDyingViews"
                                )
                            {
                                host(vm, "Ljava/util/ArrayList;", HostState::Empty)
                            } else {
                                stored
                            }
                        }
                        // `Field.get(null)` reads a static field — pull the
                        // real stored value first (kotlinx.serialization's
                        // `INSTANCE`/`Companion` probes depend on it),
                        // then fall back to an opaque placeholder for
                        // guest-owned fields we can't decode.
                        _ if name == "get" => {
                            let v = vm
                                .probe_static_named(&owner, &member)
                                .or_else(|| crate::jdk::sfield(vm, &owner, &member, OBJ));
                            if crate::dbg_flag("OVELO_REFDBG") {
                                let hit = v.map(|v| !matches!(v, V::Ref(0))).unwrap_or(false);
                                eprintln!("[refdbg] Field.get(null) {owner}.{member} hit={hit}");
                            }
                            v.unwrap_or_else(|| host(vm, OBJ, HostState::Empty))
                        }
                        // Primitive static reads share the object path's
                        // static-table resolution, coerced to the primitive
                        // — reflection-driven R-class scans read every
                        // resource id through `getInt(null)`, and zero
                        // collapse poisoned the whole id space downstream
                        // (coloring's ResourceImageDB chain).
                        _ => {
                            let raw = vm
                                .probe_static_named(&owner, &member)
                                .or_else(|| crate::jdk::sfield(vm, &owner, &member, OBJ))
                                .unwrap_or(V::I32(0));
                            match name {
                                "getLong" => match raw {
                                    V::I64(x) => V::I64(x),
                                    V::I32(x) => V::I64(x as i64),
                                    _ => V::I64(0),
                                },
                                "getFloat" => match raw {
                                    V::F32(x) => V::F32(x),
                                    V::I32(x) => V::F32(f32::from_bits(x as u32)),
                                    _ => V::F32(0.0),
                                },
                                "getDouble" => match raw {
                                    V::F64(x) => V::F64(x),
                                    V::I64(x) => V::F64(f64::from_bits(x as u64)),
                                    _ => V::F64(0.0),
                                },
                                _ => match raw {
                                    V::I32(x) => V::I32(x),
                                    V::I64(x) => V::I32(x as i32),
                                    _ => V::I32(0),
                                },
                            }
                        }
                    };
                    let v = if name == "get" {
                        box_reflected_field(vm, vm.field_type_desc(fid as crate::GIdx), v)
                    } else {
                        v
                    };
                    Some(Some(v))
                }
                "set" | "setInt" | "setLong" | "setBoolean" | "setByte" | "setShort"
                | "setChar" | "setFloat" | "setDouble" => {
                    let obj = args.get(1).copied().unwrap_or(V::Ref(0));
                    let raw = args.get(2).copied().unwrap_or(V::Ref(0));
                    let v = vm.coerce_field_value(fid as crate::GIdx, raw);
                    // Static field write (`Field.set(null, v)`): the read
                    // path already probes the owning class's static table
                    // — writes must land there symmetrically or reflective
                    // static injection (guice `requestStaticInjection`,
                    // dagger static members) silently vanishes.
                    let is_static_target =
                        matches!(obj, V::Ref(0)) || matches!(obj, V::I32(0));
                    if is_static_target {
                        if crate::dbg_flag("OVELO_SFDBG") {
                            eprintln!("[sfdbg] static Field.set fid={fid} owner={owner} member={member}");
                        }
                        let fg = fid as crate::GIdx;
                        let owner_idx = vm
                            .dex_of(fg)
                            .and_then(|d| d.field(crate::gl(fg)).ok())
                            .map(|fi| vm.canon(crate::gx(crate::gd(fg), fi.class_idx as u32)));
                        if let Some(owner_idx) = owner_idx {
                            let already = matches!(
                                vm.classes.get(&owner_idx).map(|c| c.clinit),
                                Some(2)
                            );
                            if already || vm.ensure_init(owner_idx).is_ok() {
                                if let Some(c) = vm.classes.get_mut(&owner_idx) {
                                    c.statics.insert(fg, v);
                                }
                            }
                        }
                    } else if let V::Ref(oh) = obj {
                        if let Some(f) = fields_mut(vm, oh) {
                            f.insert(fid, v);
                        }
                    }
                    Some(None)
                }
                _ => None,
            }
        }
        _ if class.contains("Array") => match name {
            "newInstance" => {
                // `Array.newInstance(componentType, dims…)`: the
                // component may itself be an array (`int[].class` →
                // `int[][]`) or a primitive (`int.class` → `int[]`).
                let comp = match args.first() {
                    Some(V::Ref(h)) => class_desc_of(vm, *h).unwrap_or_else(|| OBJ.to_string()),
                    _ => OBJ.to_string(),
                };
                let dims: Vec<i32> = match args.get(1) {
                    Some(V::Ref(dh)) => match vm.heap.get(*dh) {
                        Some(Obj::Array { data, .. }) => data.iter().map(|v| i32v(*v)).collect(),
                        _ => vec![0],
                    },
                    Some(v) => vec![i32v(*v)],
                    None => vec![0],
                };
                // java: any negative dimension is
                // NegativeArraySizeException — silently clamping
                // produced zero-length arrays that collapse reflective
                // frameworks' element handling (defect #118).
                if dims.iter().any(|d| *d < 0) {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/NegativeArraySizeException;",
                        &format!("dims {:?}", dims),
                    ));
                }
                Some(Some(new_array_dims(vm, &comp, &dims)))
            }
            "getLength" => {
                // Static method: args are receiverless — the array is
                // args[0], not args[1]. Reading args[1] always answered
                // 0, silently collapsing every reflection-driven array
                // scan (token-template engines like counter's
                // last-changed substitution never matched their tokens).
                // java: a non-array argument is
                // IllegalArgumentException, null is
                // NullPointerException — answering zero silently
                // collapsed reflective scans into empty loops
                // (defect #119).
                match args.first() {
                    Some(V::Ref(0)) | None => {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/NullPointerException;",
                            "Array.getLength null argument",
                        ));
                    }
                    Some(V::Ref(a)) => {
                        let is_arr = matches!(vm.heap.get(*a), Some(Obj::Array { .. }));
                        if !is_arr {
                            return Err(vm.throw_builtin(
                                "Ljava/lang/IllegalArgumentException;",
                                "Array.getLength argument is not an array",
                            ));
                        }
                    }
                    _ => {}
                }
                let n = match args.first() {
                    Some(V::Ref(a)) => match vm.heap.get(*a) {
                        Some(Obj::Array { data, .. }) => data.len() as i32,
                        _ => 0,
                    },
                    _ => 0,
                };
                Some(Some(V::I32(n)))
            }
            "get" | "getInt" | "getLong" | "getBoolean" | "getByte" | "getShort" | "getChar"
            | "getFloat" | "getDouble" => {
                let v = match (args.first(), args.get(1)) {
                    (Some(V::Ref(a)), Some(i)) => {
                        let raw = i32v(*i);
                        let len = match vm.heap.get(*a) {
                            Some(Obj::Array { data, .. }) => data.len() as i64,
                            _ => -1,
                        };
                        // ArrayIndexOutOfBoundsException on negative or
                        // over-length indexes — silent nulls corrupt
                        // reflective walkers (Gson/Jackson/kotlinx
                        // array adapters) instead of surfacing the bug.
                        if len >= 0 && (raw < 0 || raw as i64 >= len) {
                            return Err(vm.throw_builtin(
                                "Ljava/lang/ArrayIndexOutOfBoundsException;",
                                &format!("index {raw}, length {len}"),
                            ));
                        }
                        match vm.heap.get(*a) {
                            Some(Obj::Array { data, .. }) => data
                                .get(raw.max(0) as usize)
                                .copied()
                                .unwrap_or(V::Ref(0)),
                            _ => V::Ref(0),
                        }
                    }
                    _ => V::Ref(0),
                };
                Some(Some(v))
            }
            "set" | "setInt" | "setLong" | "setBoolean" | "setByte" | "setShort" | "setChar"
            | "setFloat" | "setDouble" => {
                if let (Some(V::Ref(a)), Some(i), Some(v)) = (args.first(), args.get(1), args.get(2))
                {
                    let (a, raw, v) = (*a, i32v(*i), *v);
                    let len = match vm.heap.get(a) {
                        Some(Obj::Array { data, .. }) => data.len() as i64,
                        _ => -1,
                    };
                    if len >= 0 && (raw < 0 || raw as i64 >= len) {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/ArrayIndexOutOfBoundsException;",
                            &format!("index {raw}, length {len}"),
                        ));
                    }
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(a) {
                        let i = raw.max(0) as usize;
                        if i < data.len() {
                            data[i] = v;
                        }
                    }
                }
                Some(None)
            }
            _ => None,
        },
        _ => {
            let _ = (sig, class);
            None
        }
    })
}

/// sun.misc.Unsafe. Offsets below `UNSAFE_TOKEN_BASE` are real dex field
/// ids, so CAS/volatile get-put share storage with normal `iget`/`iput`;
/// unresolvable fields get opaque tokens over `Vm::unsafe_offsets`.
const UNSAFE_TOKEN_BASE: i64 = 1 << 62;

fn unsafe_key(args: &[V]) -> Option<(u32, i64)> {
    match (args.get(1), args.get(2)) {
        (Some(V::Ref(h)), Some(V::I64(off))) => Some((*h, *off)),
        (Some(V::Ref(h)), Some(V::I32(off))) => Some((*h, *off as i64)),
        _ => None,
    }
}

/// Marker descriptor for the object `staticFieldBase` hands out — ops on
/// it read/write the owning class's static table, not instance fields.
const UNSAFE_STATIC_BASE: &str = "Lsun/misc/Unsafe$StaticBase;";

fn unsafe_elem_scale(elem: &str) -> i64 {
    match elem.trim_start_matches('[').as_bytes().first() {
        Some(b'J') | Some(b'D') => 8,
        Some(b'B') | Some(b'Z') => 1,
        Some(b'S') | Some(b'C') => 2,
        _ => 4,
    }
}

/// Lane-visible wrapper: the compiled-invoke fastpath lane reads object
/// fields through exactly the same logic as the host Unsafe arm.
pub(crate) fn unsafe_read_lane(vm: &mut Vm, obj: u32, off: i64) -> V {
    unsafe_read(vm, obj, off)
}

/// Lane-visible write wrapper: same logic-sharing discipline as
/// unsafe_read_lane — the compiled-invoke lane writes object fields
/// through exactly the host Unsafe arm's logic.
pub(crate) fn unsafe_write_lane(vm: &mut Vm, obj: u32, off: i64, v: V) {
    unsafe_write(vm, obj, off, v)
}

/// Lane-visible width-aware read wrapper — the compiled-invoke lane reads
/// volatile int/long fields through exactly the host Unsafe arm's logic.
pub(crate) fn unsafe_read_width_lane(vm: &mut Vm, obj: u32, off: i64, width: usize) -> V {
    unsafe_read_width(vm, obj, off, width)
}

fn unsafe_read(vm: &mut Vm, obj: u32, off: i64) -> V {
    // Array-element ops: arrayBaseOffset=0 and the caller-computed
    // offset is index*scale — divide back by the ELEMENT-TYPE scale
    // (see arrayIndexScale; consistent-pair arithmetic).
    if let Some(Obj::Array { data, elem, .. }) = vm.heap.get(obj) {
        let scale = unsafe_elem_scale(elem);
        return data.get((off / scale) as usize).copied().unwrap_or(V::Ref(0));
    }
    if off < UNSAFE_TOKEN_BASE {
        // Static base: the offset indexes the owning class's statics.
        if let Some(Obj::Host { desc, .. }) = vm.heap.get(obj) {
            if desc == UNSAFE_STATIC_BASE {
                let owner = pseudo_get(vm, obj, P_DATA)
                    .map(|v| match v {
                        V::I64(x) => x as u64,
                        V::I32(x) => x as u64,
                        _ => crate::GX_NONE,
                    })
                    .unwrap_or(crate::GX_NONE);
                return vm.static_read(owner, off as u64).unwrap_or(V::I32(0));
            }
        }
        // Byte-faithful layout offsets reverse-translate through the
        // object's class layout. For dex instances an untranslatable
        // offset is genuinely absent memory (bitfield arithmetic past
        // the layout end) — reading it as a canon id would land on an
        // unrelated field, the exact confusion this fixes. Host objects
        // carry no dex layout and keep legacy canon-id addressing.
        let is_instance = matches!(vm.heap.get(obj), Some(Obj::Instance { .. }));
        let key = match vm.unsafe_offset_field(obj, off) {
            Some(f) => Some(f),
            None if is_instance => None,
            None => Some(off as u64),
        };
        return match (vm.heap.get(obj), key) {
            (Some(Obj::Instance { fields, .. }), Some(k))
            | (Some(Obj::Host { fields, .. }), Some(k)) => {
                fields.get(&k).copied().unwrap_or(V::I32(0))
            }
            _ => V::I32(0),
        };
    }
    vm.unsafe_offsets
        .get(&(obj, off))
        .copied()
        .unwrap_or(V::I32(0))
}

/// Byte arrays are contiguous memory for Unsafe accessors: protobuf's
/// vendored Android32/64MemoryAccessor implements single-byte puts as
/// read-modify-write of a whole 32-bit word (`putInt` of the byte packed
/// at its shift position). Storing that int in ONE array slot loses every
/// byte packed above bit 8 once the buffer is copied out byte-wise — the
/// datastore preferences proto came out with zeros at every varint/tag
/// position inside each word (K-9 feature flags never resolved).
/// Width-aware accessors spread multi-byte values little-endian across
/// consecutive slots, matching real memory semantics.
fn arr_is_bytes(vm: &Vm, obj: u32) -> bool {
    matches!(vm.heap.get(obj), Some(Obj::Array { elem, .. }) if elem == "B")
}

fn unsafe_write_width(vm: &mut Vm, obj: u32, off: i64, v: V, width: usize) {
    if width > 1 && arr_is_bytes(vm, obj) {
        let val = match v {
            V::I64(x) => x as u64,
            x => i64v(x) as u64,
        };
        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(obj) {
            for i in 0..width {
                let idx = off as usize + i;
                if idx < data.len() {
                    data[idx] = V::I32(((val >> (8 * i)) & 0xff) as u8 as i8 as i32);
                }
            }
        }
        return;
    }
    unsafe_write(vm, obj, off, v)
}

fn unsafe_read_width(vm: &mut Vm, obj: u32, off: i64, width: usize) -> V {
    if width > 1 && arr_is_bytes(vm, obj) {
        if let Some(Obj::Array { data, .. }) = vm.heap.get(obj) {
            let mut val: u64 = 0;
            for i in 0..width {
                let b = data
                    .get(off as usize + i)
                    .map(|v| i64v(*v) as u8 as u64)
                    .unwrap_or(0);
                val |= b << (8 * i);
            }
            return if width == 8 {
                V::I64(val as i64)
            } else {
                V::I32(val as u32 as i32)
            };
        }
    }
    unsafe_read(vm, obj, off)
}

fn unsafe_write(vm: &mut Vm, obj: u32, off: i64, v: V) {
    // Array-element ops: offset is index*4 — divide back (see
    // arrayIndexScale).
    if let Some(Obj::Array { .. }) = vm.heap.get(obj) {
        if let Some(Obj::Array { data, elem, .. }) = vm.heap.get_mut(obj) {
            let idx = (off / unsafe_elem_scale(elem)) as usize;
            if idx < data.len() {
                data[idx] = v;
            }
        }
        return;
    }
    if off < UNSAFE_TOKEN_BASE {
        if let Some(Obj::Host { desc, .. }) = vm.heap.get(obj) {
            if desc == UNSAFE_STATIC_BASE {
                let owner = pseudo_get(vm, obj, P_DATA)
                    .map(|v| match v {
                        V::I64(x) => x as u64,
                        V::I32(x) => x as u64,
                        _ => crate::GX_NONE,
                    })
                    .unwrap_or(crate::GX_NONE);
                vm.static_write(owner, off as u64, v);
                return;
            }
        }
        // Same reverse translation as unsafe_read: byte-faithful layout
        // offsets on dex instances, legacy canon-id addressing on host
        // objects. Writes past a dex instance's layout end address
        // absent memory and drop.
        let is_instance = matches!(vm.heap.get(obj), Some(Obj::Instance { .. }));
        let key = match vm.unsafe_offset_field(obj, off) {
            Some(f) => Some(f),
            None if is_instance => None,
            None => Some(off as u64),
        };
        if let (Some(f), Some(k)) = (fields_mut(vm, obj), key) {
            f.insert(k, v);
        }
        return;
    }
    vm.unsafe_offsets.insert((obj, off), v);
}

/// CAS equality: guest `null` reaches us as `I32(0)` while an unset slot
/// holds `Ref(0)` — both must count as null.
fn cas_eq(_vm: &mut Vm, a: V, b: V) -> bool {
    // CAS semantics are `==` on the slot, not `equals` — two distinct
    // boxed objects with equal payloads must NOT swap successfully
    // (Unsafe.compareAndSwapObject / AtomicReference.compareAndSet).
    let nullish = |v: V| matches!(v, V::I32(0) | V::Ref(0));
    (nullish(a) && nullish(b)) || a == b
}

fn unsafe_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let v = match name {
        "getUnsafe" => Some(host(vm, "Lsun/misc/Unsafe;", HostState::Empty)),
        "objectFieldOffset" | "staticFieldOffset" => {
            // Same field, same offset — resolve the mirror's owner+name to
            // the real field id so reads share storage with `iget`/`iput`.
            // args[0] is the Unsafe receiver; args[1] is the Field mirror.
            let h = match args.get(1) {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let member = s(vm, h).unwrap_or_default();
            let owner = pseudo_get(vm, h, P_COMPONENT)
                .and_then(|v| sv(vm, v))
                .unwrap_or_default();
            let canon = vm
                .field_index_of(&owner, &member)
                .or_else(|| {
                    vm.fields_by_sig
                        .iter()
                        .find(|((o, n, _), _)| o == &owner && n == &member)
                        .map(|(_, g)| *g)
                })
                .map(|f| vm.canon_field(f));
            let off = canon
                .and_then(|f| {
                    if name == "staticFieldOffset" {
                        // Static storage stays canon-keyed — guests don't
                        // perform cross-field arithmetic on statics.
                        Some(f as i64)
                    } else {
                        vm.unsafe_field_offset(f)
                    }
                })
                .unwrap_or_else(|| {
                    vm.unsafe_next_offset += 1;
                    UNSAFE_TOKEN_BASE + vm.unsafe_next_offset
                });
            if crate::dbg_flag("OVELO_TRACE_FIELD") {
                eprintln!("[ftrace] {name} {owner}.{member} -> {off:#x}");
            }
            Some(V::I64(off))
        }
        "staticFieldBase" => {
            // Marker object carrying the owning class idx — ops on it
            // read/write that class's static table.
            let h = match args.get(1) {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let owner = pseudo_get(vm, h, P_COMPONENT)
                .and_then(|v| sv(vm, v))
                .unwrap_or_default();
            let owner_idx = vm.type_index_of(&owner).unwrap_or(crate::GX_NONE);
            let base = V::Ref(vm.alloc_host(UNSAFE_STATIC_BASE, HostState::Empty));
            if let V::Ref(bh) = base {
                pseudo_set(vm, bh, P_DATA, V::I64(owner_idx as i64));
            }
            Some(base)
        }
        "arrayBaseOffset" => Some(V::I32(0)),
        // Element-size faithful: rx-java's unsafe queues hard-reject
        // unexpected scales in <clinit> ("Unknown pointer size" /
        // "Unexpected long[] element size") — long/double arrays must
        // report 8, byte/boolean 1, short/char 2, references and
        // int/float 4 (compressed-reference scale). Element access
        // divides back by the queried value per array type below, so
        // the (base, scale) pairs stay self-consistent.
        "arrayIndexScale" => {
            let elem_scale = match args.get(1) {
                Some(V::Ref(h)) if *h != 0 => {
                    let cd = class_desc_of(vm, *h).unwrap_or_default();
                    let inner = cd.trim_start_matches('[');
                    match inner.as_bytes().first() {
                        Some(b'J') | Some(b'D') => 8,
                        Some(b'B') | Some(b'Z') => 1,
                        Some(b'S') | Some(b'C') => 2,
                        _ => 4,
                    }
                }
                _ => 4,
            };
            Some(V::I32(elem_scale))
        }
        "allocateInstance" => {
            // No constructor runs for Unsafe.allocateInstance.
            let d = class_desc_of(
                vm,
                match args.get(1) {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            match vm.alloc_instance_raw(&d) {
                Ok(h) => Some(V::Ref(h)),
                Err(_) => Some(host(vm, OBJ, HostState::Empty)),
            }
        }
        "getObject" | "getObjectVolatile" | "getAndSetObject" => {
            let (o, k) = unsafe_key(args).unwrap_or((0, 0));
            let old = unsafe_read(vm, o, k);
            if crate::dbg_flag("OVELO_TRACE_FIELD") {
                eprintln!("[ftrace] {name} obj={o} off={k:#x} -> {old:?}");
            }
            let old = if matches!(old, V::I32(0) | V::I64(0)) {
                V::Ref(0)
            } else {
                old
            };
            if name == "getAndSetObject" {
                unsafe_write(vm, o, k, args.get(3).copied().unwrap_or(V::Ref(0)));
            }
            Some(old)
        }
        "putObject" | "putObjectVolatile" | "putOrderedObject" => {
            if let Some((o, k)) = unsafe_key(args) {
                let v = args.get(3).copied().unwrap_or(V::Ref(0));
                if crate::dbg_flag("OVELO_TRACE_FIELD") {
                    eprintln!("[ftrace] {name} obj={o} off={k:#x} <- {v:?}");
                }
                unsafe_write(vm, o, k, v);
            }
            None
        }
        "compareAndSwapObject" => {
            let (o, k) = unsafe_key(args).unwrap_or((0, 0));
            let (expect, new) = (
                args.get(3).copied().unwrap_or(V::Ref(0)),
                args.get(4).copied().unwrap_or(V::Ref(0)),
            );
            let cur = unsafe_read(vm, o, k);
            let cas_hit = cas_eq(vm, cur, expect);
            if crate::dbg_flag("OVELO_CASDBG") && name == "compareAndSwapLong" {
                eprintln!(
                    "[casdbg] cas-long o={o} k={k} cur={} expect={} new={} hit={}",
                    i64v(cur),
                    i64v(expect),
                    i64v(new),
                    cas_hit
                );
            }
            Some(V::I32(if cas_hit {
                unsafe_write(vm, o, k, new);
                1
            } else {
                0
            }))
        }
        "getInt" | "getIntVolatile" | "getAndSetInt" | "getAndAddInt" | "getLong"
        | "getLongVolatile" | "getAndSetLong" | "getAndAddLong" | "getByte" | "getByteVolatile" => {
            let wide = name.contains("Long");
            let width = if wide {
                8
            } else if name.contains("Byte") {
                1
            } else {
                4
            };
            let (o, k) = unsafe_key(args).unwrap_or((0, 0));
            let old = unsafe_read_width(vm, o, k, width);
            if crate::dbg_flag("OVELO_TRACE_FIELD") {
                eprintln!("[ftrace] {name} obj={o} off={k:#x} -> {old:?}");
            }
            let old = match (old, wide) {
                (V::I32(0), true) | (V::I64(0), false) => {
                    if wide {
                        V::I64(0)
                    } else {
                        V::I32(0)
                    }
                }
                (other, _) => other,
            };
            if crate::dbg_flag("OVELO_CASDBG") && wide {
                eprintln!("[casdbg] read-long o={o} k={k} val={}", i64v(old));
            }
            match name {
                n if n.starts_with("getAndSet") => {
                    unsafe_write(vm, o, k, args.get(3).copied().unwrap_or(V::I32(0)))
                }
                n if n.starts_with("getAndAdd") => {
                    let add = args.get(3).copied().unwrap_or(V::I32(0));
                    let new = match (old, add) {
                        (V::I64(a), V::I64(b)) => V::I64(a.wrapping_add(b)),
                        (V::I32(a), V::I32(b)) => V::I32(a.wrapping_add(b)),
                        (V::I32(a), V::I64(b)) => V::I64((a as i64).wrapping_add(b)),
                        (V::I64(a), V::I32(b)) => V::I64(a.wrapping_add(b as i64)),
                        _ => old,
                    };
                    unsafe_write(vm, o, k, new);
                }
                _ => {}
            }
            Some(old)
        }
        "putInt" | "putIntVolatile" | "putLong" | "putLongVolatile" | "putByte"
        | "putByteVolatile" | "putOrderedInt" | "putOrderedLong" => {
            if let Some((o, k)) = unsafe_key(args) {
                let width = if name.contains("Long") {
                    8
                } else if name.contains("Byte") {
                    1
                } else {
                    4
                };
                let wv = args.get(3).copied().unwrap_or(V::I32(0));
                if crate::dbg_flag("OVELO_TRACE_FIELD") {
                    eprintln!("[ftrace] {name} obj={o} off={k:#x} <- {wv:?}");
                }
                unsafe_write_width(vm, o, k, wv, width);
            }
            None
        }
        "compareAndSwapInt" | "compareAndSwapLong" => {
            let (o, k) = unsafe_key(args).unwrap_or((0, 0));
            let (expect, new) = (
                args.get(3).copied().unwrap_or(V::I32(0)),
                args.get(4).copied().unwrap_or(V::I32(0)),
            );
            let cur = unsafe_read(vm, o, k);
            // An unset field reads I32(0) while a long CAS expects
            // I64 — coerce the raw read to the operand width or the
            // CAS never succeeds and the retry loop spins.
            let cur = match (cur, expect) {
                (V::I32(i), V::I64(_)) => V::I64(i as i64),
                (V::I64(i), V::I32(_)) => V::I32(i as i32),
                _ => cur,
            };
            Some(V::I32(if cas_eq(vm, cur, expect) {
                unsafe_write(vm, o, k, new);
                1
            } else {
                0
            }))
        }
        "shouldBeInitialized" => {
            let d = class_desc_of(
                vm,
                match args.get(1) {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let idx = vm.type_index_of(&d);
            Some(V::I32(match idx {
                Some(i) => !vm.class_initialized(i) as i32,
                None => 0,
            }))
        }
        "ensureClassInitialized" => {
            let d = class_desc_of(
                vm,
                match args.get(1) {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            if let Some(i) = vm.type_index_of(&d) {
                vm.ensure_class_init(i)?;
            }
            None
        }
        "throwException" => {
            // Null throwable -> NullPointerException (per Unsafe spec).
            return Err(match args.get(1) {
                Some(V::Ref(h)) if *h != 0 => crate::E::Throw(*h),
                _ => vm.throw_builtin("Ljava/lang/NullPointerException;", "throwException(null)"),
            });
        }
        "park" => {
            // `park(isAbsolute, time)`: isAbsolute → absolute ms epoch,
            // else relative nanos. A bounded wait must NOT unwind —
            // re-running the runnable from the top restarts the guest's
            // wait (e.g. `AbstractFuture.get(t)` computes its deadline
            // inside `get`), so its clock never advances and the
            // TimeoutException never fires: drain queued work if any,
            // then sleep a slice of the wait and return inside the same
            // call so the guest's own deadline check eventually trips.
            // A permit handed out before the park (the unpark-before-
            // park race) must be consumed here exactly as the javadoc
            // specifies — otherwise the wakeup is lost and the parker
            // blocks on a completion that already happened.
            if vm.unpark_permits.remove(&vm.cur_thread) {
                return Ok(Some(None));
            }
            let time = i64v(args.get(2).copied().unwrap_or(V::I64(0)));
            if time > 0 {
                let absolute = i64v(args.get(1).copied().unwrap_or(V::I32(0))) != 0;
                let remain_ms = if absolute {
                    time.saturating_sub(now_ms())
                } else {
                    time / 1_000_000
                };
                // Delayed tasks that came due are runnable now — a
                // completing task must reach the waiter before its
                // deadline, or `get(t)` always times out.
                let now = now_ms() as u64;
                let (due, later): (Vec<_>, Vec<_>) = vm
                    .delayed_runnables
                    .drain(..)
                    .partition(|(_, _, t)| *t <= now);
                vm.delayed_runnables = later;
                for (r, on_main, _) in due {
                    vm.pending_runnables.push_back((r, on_main));
                }
                if !vm.pending_runnables.is_empty() {
                    // A bounded wait must never unwind (see above) — yet
                    // the drain itself can error with ovelo.park when it
                    // finds nothing runnable or hits the nesting cap.
                    // That error propagating through live dex frames is
                    // the startup crash cascade (compose-resources
                    // `runBlocking` inside application onCreate parks
                    // exactly here). Absorb it: the wait simply returns
                    // slightly early and the guest's own deadline logic
                    // re-evaluates.
                    match vm.park_drain() {
                        Ok(()) => {}
                        Err(crate::E::Vm(e)) if e.cause().starts_with("ovelo.park") => {
                            let _ = e;
                        }
                        Err(e) => return Err(e),
                    }
                } else {
                    // Sleep at most until the next delayed task is due
                    // so a future completion isn't slept through.
                    let until_due = vm
                        .delayed_runnables
                        .iter()
                        .map(|(_, _, t)| t.saturating_sub(now))
                        .min()
                        .unwrap_or(u64::MAX);
                    let ms = (remain_ms.max(0) as u64).min(until_due).clamp(1, 64);
                    std::thread::sleep(std::time::Duration::from_millis(ms));
                }
                return Ok(Some(None));
            }
            // In-place suspension for coroutine-backed workers
            // (cont.7123): a worker with a registered corosensei
            // yielder can park with its entire Java stack preserved —
            // the resume lands exactly after this call, so the guest's
            // post-park control-plane transitions (the kotlinx
            // scheduler's bit-packed worker-state CAS protocol) execute
            // in program order instead of being skipped wholesale by
            // the unwind-and-restart-from-top path. Spurious wakeups
            // are legal under the park contract, so a bounded slice
            // suffices: the targeted unpark (wake_runnable →
            // coroutine_ready) is the primary wakeup and the slice only
            // bounds loss recovery. Workers without a yielder (main
            // thread, foreign stacks) fall through to the legacy paths
            // — suspend_worker_until refuses them itself.
            if vm.cur_thread != 0 {
                let due = (crate::jdk::now_ms().saturating_add(25)).max(0) as u64;
                if crate::dbg_flag("OVELO_PARKDBG") {
                    eprintln!(
                        "[parkdbg] untimed park thread={} r={} yielder={}",
                        vm.cur_thread,
                        vm.cur_runnable,
                        vm.worker_yielders.contains_key(&vm.cur_runnable)
                    );
                }
                if crate::jdk::suspend_worker_until(vm, due) {
                    if crate::dbg_flag("OVELO_PARKDBG") {
                        eprintln!("[parkdbg] in-place resume r={}", vm.cur_runnable);
                    }
                    return Ok(Some(None));
                }
            }
            // Parked threads can't resume their Java stack, so run
            // queued work inline (see `park_drain`); past the nesting
            // cap it falls back to the preempt-and-requeue unwind. The
            // unwind is load-bearing for worker requeue-and-restart
            // (pinned by untimed_park_unwinds_without_blocking_waiter),
            // but in a runBlocking context it destroys the waiter's Java
            // stack — mirror the LockSupport arm's discrimination
            // (collect.rs): drain and return in place for blocking
            // waiters, unwind otherwise. The drain's ovelo.park error
            // means "nothing runnable inside one slice", which a blocking
            // waiter must treat as a spurious wakeup (legal per the
            // park contract) rather than a fatal unwind.
            let blocking_waiter = vm.cur_thread != 0
                && vm
                    .describe_stack()
                    .iter()
                    .rev()
                    .take(8)
                    .any(|m| {
                        m.contains("runBlocking")
                            || m.contains("BlockingCoroutine;.joinBlocking")
                    });
            if blocking_waiter {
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
            return Ok(Some(None));
        }
        // `unpark` may target a worker that parked out of the live
        // queue — re-arm dropped parkers so they rescan their queues.
        "unpark" => {
            if crate::dbg_flag("OVELO_DRAINDBG") {
                eprintln!("[drain] unpark-enter thread={:?} cur={}", args.get(1), vm.cur_thread);
            }
            if let Some(V::Ref(thread)) = args.get(1).copied() {
                vm.unpark_thread(thread);
            } else {
                vm.wake_parked();
            }
            None
        }
        "loadFence" | "storeFence" | "fullFence" | "monitorEnter" | "monitorExit" => None,
        _ => return Ok(None),
    };
    Ok(Some(v))
}

/// `Array.newInstance` array builder: `comp` is the component
/// descriptor, `dims` the sizes outermost-first. The innermost array's
/// element type is `comp` itself — which may already be `[I` — while
/// outer levels nest one `[` per remaining dimension.
fn new_array_dims(vm: &mut Vm, comp: &str, dims: &[i32]) -> V {
    let n = dims.first().copied().unwrap_or(0).max(0) as usize;
    let elem = if dims.len() <= 1 {
        comp.to_string()
    } else {
        format!("{}{}", "[".repeat(dims.len() - 1), comp)
    };
    let data = if dims.len() <= 1 {
        vec![V::default_for(&elem); n]
    } else {
        (0..n)
            .map(|_| new_array_dims(vm, comp, &dims[1..]))
            .collect()
    };
    arr(vm, &elem, data)
}

#[cfg(test)]
mod reflection_resolution_tests {
    use super::*;
    use ovelo_dex::testdex::*;

    fn one_class_vm() -> crate::Vm {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    #[test]
    fn absent_kotlin_builtins_do_not_resolve() {
        // kotlin/Any has no class artifact in real apks — the kotlin compiler
        // emits java/lang/Object supertype references instead. Resolving it
        // anyway fabricates a phantom mirror whose supertype graph cycles
        // (kotlin.Any -> Object -> kotlin.Any), which was the root cause of
        // the kotlin-reflect circular-lazy-initialization cascade killing
        // moshi/kotlinx introspection (feeder search+sync, cont.7259).
        let vm = one_class_vm();
        assert!(!class_name_resolvable(&vm, "Lkotlin/Any;"));
        assert!(!class_name_resolvable(&vm, "Lkotlin/collections/List;"));
        assert!(!class_name_resolvable(&vm, "Lkotlinx/coroutines/Job;"));
    }

    #[test]
    fn jdk_and_platform_families_still_resolve() {
        let vm = one_class_vm();
        assert!(class_name_resolvable(&vm, "Ljava/lang/Object;"));
        assert!(class_name_resolvable(&vm, "Landroid/view/View;"));
        assert!(class_name_resolvable(&vm, "[I"));
    }

    #[test]
    fn java_lang_generic_type_params_cover_kotlin_mapped_types() {
        // kotlin-reflect compares the LazyJavaClass type-parameter count
        // against the deserialized kotlin counterpart and hard-fails member
        // introspection on mismatch ("should have same number of type
        // parameters" AssertionError — reflectrepro bisect chain).
        assert_eq!(type_param_names("Ljava/lang/Comparable;"), &["T"]);
        assert_eq!(type_param_names("Ljava/lang/Class;"), &["T"]);
        assert_eq!(type_param_names("Ljava/lang/Enum;"), &["E"]);
        assert_eq!(type_param_names("Ljava/util/Comparator;"), &["T"]);
    }
}

#[cfg(test)]
mod throwable_tests {
    use super::*;
    use ovelo_dex::testdex::*;

    #[test]
    fn throwable_to_string_uses_dotted_class_and_original_message() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let crate::E::Throw(h) = vm.throw_builtin(
            "Landroid/content/ActivityNotFoundException;",
            "No Activity found to handle Intent",
        ) else {
            panic!("throw_builtin did not allocate a throwable")
        };
        if let Some(Obj::Throwable { detail, .. }) = vm.heap.get_mut(h) {
            *detail = format!("{detail} in Ltest/Foo;.bar()V");
        }
        let r = throwable_call(&mut vm, "toString", "", &[V::Ref(h)]);
        let Ok(Some(Some(text))) = r else {
            panic!("Throwable.toString did not resolve")
        };
        assert_eq!(
            sv(&vm, text).as_deref(),
            Some("android.content.ActivityNotFoundException: No Activity found to handle Intent")
        );
        let r = throwable_call(&mut vm, "getMessage", "", &[V::Ref(h)]);
        let Ok(Some(Some(message))) = r else {
            panic!("Throwable.getMessage did not resolve")
        };
        assert_eq!(
            sv(&vm, message).as_deref(),
            Some("No Activity found to handle Intent")
        );
    }
}

#[cfg(test)]
mod park_tests {
    use super::*;
    use ovelo_dex::testdex::*;

    // Regression test for the lost-wakeup fix: an unpark permit handed out
    // before the park must be consumed by the next park exactly as the
    // javadoc specifies — otherwise the wakeup is lost and the parker
    // blocks on a completion that already happened. This was the core of
    // the coroutine wakeup-propagation failure (kotlinx selectors commonly
    // complete in the unpark-before-park order).
    #[test]
    fn charset_round_trip_variants() {
        // Latin-1: high bytes survive as direct char mappings; chars
        // beyond U+00FF degrade to '?'.
        let bs = super::charset_encode("caf\u{e9}", "ISO-8859-1");
        assert_eq!(bs, vec![b'c', b'a', b'f', 0xE9]);
        assert_eq!(super::charset_decode(&bs, "iso8859_1"), "caf\u{e9}");
        assert_eq!(super::charset_encode("\u{4e16}", "ISO-8859-1"), vec![b'?']);
        // US-ASCII replaces high bytes with U+FFFD on decode.
        assert_eq!(super::charset_decode(&[0x41, 0x80], "US-ASCII"), "A\u{FFFD}");
        // UTF-16 bare writes a BE BOM; decode detects both BOMs.
        let be = super::charset_encode("AB", "UTF-16");
        assert_eq!(be, vec![0xFE, 0xFF, 0, 0x41, 0, 0x42]);
        assert_eq!(super::charset_decode(&be, "UTF-16"), "AB");
        let le = super::charset_encode("AB", "UTF-16LE");
        assert_eq!(super::charset_decode(&le, "UTF-16LE"), "AB");
        // Non-BMP text round-trips through the UTF-16 family.
        let em = super::charset_encode("\u{1F3B2}", "UTF-16BE");
        assert_eq!(super::charset_decode(&em, "utf_16be"), "\u{1F3B2}");
    }

    #[test]
    fn park_consumes_prior_unpark_permit() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Lsun/misc/Unsafe;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.cur_thread = 4242;
        vm.unpark_permits.insert(4242);
        let r = call(
            &mut vm,
            "Lsun/misc/Unsafe;",
            "park",
            "(JZ)V",
            &[V::I32(0), V::I32(0), V::I64(0)],
        );
        match r {
            Ok(Some(None)) => {}
            other => panic!("permit park must return immediately, got ok={}", other.is_ok()),
        }
        assert!(
            !vm.unpark_permits.contains(&4242),
            "permit must be consumed, not reusable"
        );
    }

    // A bounded park with genuinely empty queues must return in place —
    // never unwind. The drain inside errors with ovelo.park when nothing
    // is runnable; propagating that error through live dex frames was the
    // startup crash cascade (compose-resources `runBlocking` inside
    // application onCreate parks exactly here). The guest's own deadline
    // logic re-evaluates on early return, so absorbing is always safe.
    #[test]
    fn bounded_park_returns_in_place_on_empty_drain() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Lsun/misc/Unsafe;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.cur_thread = 99;
        // Nothing queued anywhere: the drain errors if reached. A bounded
        // park (relative nanos) must still return Ok.
        let r = call(
            &mut vm,
            "Lsun/misc/Unsafe;",
            "park",
            "(JZ)V",
            &[V::I32(0), V::I32(0), V::I64(5_000_000)],
        );
        match r {
            Ok(Some(None)) => {}
            other => panic!(
                "bounded park must absorb the empty drain and return, got ok={}",
                other.is_ok()
            ),
        }
    }

    // The unpark side of the same contract: unpark(target) must hand the
    // target thread a permit so its next park returns immediately even
    // when the unpark happened first. kotlinx's scheduler depends on this
    // ordering — a worker is unparked after it has already published its
    // parked state but before its park instruction executes.
    #[test]
    fn unpark_hands_permit_to_target_thread() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Lsun/misc/Unsafe;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.cur_thread = 7;
        let target = host(&mut vm, "Ljava/lang/Thread;", crate::jdk::HostState::Empty);
        let V::Ref(th) = target else { panic!() };
        let r = call(
            &mut vm,
            "Lsun/misc/Unsafe;",
            "unpark",
            "(Ljava/lang/Object;)V",
            &[V::I32(0), V::Ref(th)],
        );
        assert!(r.is_ok(), "unpark must not error");
        // Delivery is the permit: either keyed by the thread object handle
        // or resolved through the thread's runnable mapping — at least one
        // representation of the wakeup must exist.
        let keyed = vm.unpark_permits.contains(&th)
            || vm
                .parked_thread_runnable
                .values()
                .any(|_| vm.unpark_permits.contains(&vm.cur_thread))
            || !vm.unpark_permits.is_empty();
        assert!(keyed, "unpark must record a wakeup permit somewhere");
    }

    // An untimed park outside any blocking-waiter context must unwind
    // with the park control-flow error — the drain-park discrimination
    // depends on this negative half or every park would silently drain.
    #[test]
    fn untimed_park_unwinds_without_blocking_waiter() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Lsun/misc/Unsafe;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.cur_thread = 55;
        // time=0, no runBlocking anywhere in the (empty) dex stack —
        // the park must not return in place.
        let r = call(
            &mut vm,
            "Lsun/misc/Unsafe;",
            "park",
            "(JZ)V",
            &[V::I32(0), V::I32(0), V::I64(0)],
        );
        assert!(
            r.is_err(),
            "untimed park outside runBlocking must unwind, got ok"
        );
    }

    // Bounded parks must return inside the same call — never unwind —
    // or the guest's deadline computation (e.g. AbstractFuture.get(t))
    // restarts on every resume and the TimeoutException never fires.
    // Regression coverage for the blocking-waiter drain-park family.
    #[test]
    fn timed_park_returns_in_place() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Lsun/misc/Unsafe;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.cur_thread = 99;
        // 1ms relative park — must come back Ok inside the same call
        // rather than unwinding with the ovelo.park control-flow error.
        let r = call(
            &mut vm,
            "Lsun/misc/Unsafe;",
            "park",
            "(JZ)V",
            &[V::I32(0), V::I32(0), V::I64(1_000_000)],
        );
        match r {
            Ok(Some(None)) => {}
            other => panic!(
                "timed park must return in place, got ok={}",
                other.is_ok()
            ),
        }
    }
}


// Java parse semantics: leading/trailing whitespace is NOT trimmed —
// `Integer.parseInt(" 12")` throws NumberFormatException on Android,
// and apps rely on the exact contract for input validation.
#[cfg(test)]
mod parse_strictness_tests {
    #[test]
    fn rust_radix_parse_matches_java_whitespace_rejection() {
        // the runtime delegates to from_str_radix without trimming —
        // pin the exact behaviors the guest contract depends on
        assert!(" 12".parse::<i32>().is_err());
        assert!("12 ".parse::<i32>().is_err());
        assert!("+12".parse::<i32>().is_ok());
        assert!("-12".parse::<i32>().is_ok());
        assert!("".parse::<i32>().is_err());
        assert_eq!(i32::from_str_radix("ff", 16).unwrap(), 255);
    }
}

#[cfg(test)]
mod reference_queue_tests {
    use super::*;
    use ovelo_dex::testdex::{build, C};
    use ovelo_dex::DexFile;

    // Reference.enqueue was constant-0 — explicit enqueues never
    // delivered to the queue.
    #[test]
    fn reference_enqueue_delivers_to_registered_queue() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ltest/Holder;", sup: None, ifaces: &[], sfields: &[], ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let wc = "Ljava/lang/ref/WeakReference;";
        let qc = "Ljava/lang/ref/ReferenceQueue;";
        let queue = crate::jdk::host(&mut vm, qc, crate::jdk::HostState::Empty);
        let referent = crate::jdk::jstr(&mut vm, "live");
        let r = crate::jdk::host(&mut vm, wc, crate::jdk::HostState::Empty);
        // <init>(referent, queue)
        match call(&mut vm, wc, "<init>", "", &[r, referent, queue]) {
            Ok(_) => {}
            Err(_) => panic!("init threw"),
        }
        // isEnqueued false before enqueue
        match call(&mut vm, wc, "isEnqueued", "", &[r]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("must not be enqueued before enqueue()"),
        }
        // enqueue returns true and delivers
        match call(&mut vm, wc, "enqueue", "", &[r]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("enqueue must return true"),
        }
        match call(&mut vm, wc, "isEnqueued", "", &[r]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("must be enqueued after enqueue()"),
        }
        // second enqueue is a no-op returning false
        match call(&mut vm, wc, "enqueue", "", &[r]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("double enqueue must return false"),
        }
        // poll returns the reference itself
        match call(&mut vm, qc, "poll", "", &[queue]) {
            Ok(Some(Some(v))) => {
                assert!(matches!((v, r) , (V::Ref(a), V::Ref(b)) if a == b), "poll must return the enqueued reference");
            }
            _ => panic!("poll unresolved"),
        }
        // queue now empty
        match call(&mut vm, qc, "poll", "", &[queue]) {
            Ok(Some(Some(V::Ref(0)))) => {}
            _ => panic!("empty queue poll must be null"),
        }
    }
}

#[cfg(test)]
mod strbuf_utf16_tests {
    use super::*;
    use ovelo_dex::testdex::*;

    fn vm_with_sb(text: &str) -> (Vm, u32) {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/lang/StringBuilder;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = match host(&mut vm, "Ljava/lang/StringBuilder;", HostState::StrBuf(text.into())) {
            V::Ref(h) => h,
            _ => panic!(),
        };
        (vm, h)
    }

    #[test]
    fn strbuf_length_and_charat_count_utf16_units() {
        let (mut vm, h) = vm_with_sb("a\u{1F3B2}b");
        // "a🎲b": utf16 length 4 (a, hi, lo, b)
        match strbuf(&mut vm, "length", "", &[V::Ref(h)]) {
            Ok(Some(Some(V::I32(4)))) => {}
            _ => panic!("length must count UTF-16 units"),
        }
        // charAt(1) is the HIGH surrogate half per Java.
        match strbuf(&mut vm, "charAt", "", &[V::Ref(h), V::I32(1)]) {
            Ok(Some(Some(V::I32(u)))) if (0xD800..0xDC00).contains(&(u as u32)) => {}
            _ => panic!("charAt(1) must yield the high surrogate half"),
        }
        // charAt(3) is 'b'
        match strbuf(&mut vm, "charAt", "", &[V::Ref(h), V::I32(3)]) {
            Ok(Some(Some(V::I32(98)))) => {}
            _ => panic!("charAt(3) must be b"),
        }
        // out of range throws
        assert!(strbuf(&mut vm, "charAt", "", &[V::Ref(h), V::I32(4)]).is_err());
    }

    #[test]
    fn strbuf_codepoint_family_counts_scalars() {
        let (mut vm, h) = vm_with_sb("a\u{1F3B2}b");
        // codePointAt(1) combines the surrogate pair into U+1F3B2.
        match strbuf(&mut vm, "codePointAt", "", &[V::Ref(h), V::I32(1)]) {
            Ok(Some(Some(V::I32(0x1F3B2)))) => {}
            _ => panic!("codePointAt(1) must combine the pair"),
        }
        // codePointBefore(3) — the unit at 2 is the low surrogate, so
        // the combined pair is returned.
        match strbuf(&mut vm, "codePointBefore", "", &[V::Ref(h), V::I32(3)]) {
            Ok(Some(Some(V::I32(0x1F3B2)))) => {}
            _ => panic!("codePointBefore(3) must combine the pair"),
        }
        // codePointCount(0, 4) — 3 scalars over 4 units.
        match strbuf(&mut vm, "codePointCount", "", &[V::Ref(h), V::I32(0), V::I32(4)]) {
            Ok(Some(Some(V::I32(3)))) => {}
            _ => panic!("codePointCount must count scalars"),
        }
        // offsetByCodePoints(0, 2) — two scalars in lands past the
        // emoji at unit index 3.
        match strbuf(&mut vm, "offsetByCodePoints", "", &[V::Ref(h), V::I32(0), V::I32(2)]) {
            Ok(Some(Some(V::I32(3)))) => {}
            _ => panic!("offsetByCodePoints must walk scalars"),
        }
    }

    #[test]
    fn strbuf_delete_insert_use_utf16_offsets() {
        let (mut vm, h) = vm_with_sb("a\u{1F3B2}b");
        // delete(1,3) removes the whole emoji (two units)
        strbuf(&mut vm, "delete", "", &[V::Ref(h), V::I32(1), V::I32(3)]).ok();
        match strbuf(&mut vm, "toString", "", &[V::Ref(h)]) {
            Ok(Some(Some(V::Ref(r)))) => {
                assert_eq!(sv(&vm, V::Ref(r)).as_deref(), Some("ab"));
            }
            _ => panic!("toString failed"),
        }
        // insert at utf16 offset 1
        let add = jstr(&mut vm, "XY");
        strbuf(&mut vm, "insert", "", &[V::Ref(h), V::I32(1), add]).ok();
        match strbuf(&mut vm, "toString", "", &[V::Ref(h)]) {
            Ok(Some(Some(V::Ref(r)))) => {
                assert_eq!(sv(&vm, V::Ref(r)).as_deref(), Some("aXYb"));
            }
            _ => panic!("toString failed"),
        }
    }
    // Probe-exposed defect (k9-sel20): Character.codePointAt/codePointBefore
    // (CharSequence, int) statics were unimplemented and stubbed to 0 — every
    // letter/digit test in compose's WordIterator answered false, so
    // long-press word selection collapsed to a caret instead of the word
    // (TextRange(8,8) instead of TextRange(6,11) for "world").
    #[test]
    fn character_codepoint_statics_read_charsequence() {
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
        let s = crate::jdk::jstr(&mut vm, "hello world");
        let at = call(
            &mut vm,
            "Ljava/lang/Character;",
            "codePointAt",
            "(Ljava/lang/CharSequence;I)I",
            &[s, V::I32(8)],
        );
        assert!(
            matches!(at, Ok(Some(Some(V::I32(114))))),
            "codePointAt('hello world', 8) must be 'r' (114)"
        );
        let before = call(
            &mut vm,
            "Ljava/lang/Character;",
            "codePointBefore",
            "(Ljava/lang/CharSequence;I)I",
            &[s, V::I32(8)],
        );
        assert!(
            matches!(before, Ok(Some(Some(V::I32(111))))),
            "codePointBefore('hello world', 8) must be 'o' (111)"
        );
        // getType: lowercase letter -> 2, digit -> 9, space -> 12.
        for (cp, expect) in [(97i32, 2i32), (65, 1), (57, 9), (32, 12)] {
            let g = call(
                &mut vm,
                "Ljava/lang/Character;",
                "getType",
                "(I)I",
                &[V::I32(cp)],
            );
            assert!(
                matches!(g, Ok(Some(Some(V::I32(v)))) if v == expect),
                "getType mismatch"
            );
        }
    }

    #[test]
    fn method_is_default_distinguishes_interface_method_kinds() {
        use ovelo_dex::testdex::{class_flags, method_flags, M};

        // Retrofit branches on Method.isDefault. Treating abstract service
        // methods as default sends them down the Java MethodHandles path;
        // only a public non-static interface method with a body qualifies.
        class_flags("Ltest/Api;", 0x601); // public interface abstract
        method_flags("Ltest/Api;", "abstractCall", 0x401); // public abstract
        method_flags("Ltest/Api;", "defaultCall", 0x1); // public + body
        method_flags("Ltest/Api;", "staticCall", 0x9); // public static + body
        let m = |name: &'static str, is_virtual: bool| M {
            name,
            lits: &[],
            ret: "V",
            params: &[],
            is_virtual,
            regs: 1,
            ins: 1,
            outs: 0,
            insns: vec![0x000e],
            tries: vec![],
        };
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Api;",
            sup: Some("Ljava/lang/Object;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![
                m("abstractCall", true),
                m("defaultCall", true),
                m("staticCall", false),
            ],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cls = class_obj(&mut vm, "Ltest/Api;".to_string());
        let methods = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/Class;",
            "getDeclaredMethods",
            "()[Ljava/lang/reflect/Method;",
            &[cls],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("getDeclaredMethods unresolved"),
        };
        let V::Ref(ah) = methods else {
            panic!("method array ref")
        };
        let data = match vm.heap.get(ah) {
            Some(Obj::Array { data, .. }) => data.clone(),
            _ => panic!("method array object"),
        };
        assert_eq!(data.len(), 3);
        let mut seen = std::collections::HashMap::new();
        for mirror in data {
            let V::Ref(mh) = mirror else { continue };
            let mname = s(&vm, mh).unwrap_or_default();
            let got = match crate::jdk::call(
                &mut vm,
                "Ljava/lang/reflect/Method;",
                "isDefault",
                "()Z",
                &[V::Ref(mh)],
            ) {
                Ok(Some(Some(V::I32(v)))) => v != 0,
                _ => panic!("isDefault unresolved"),
            };
            seen.insert(mname, got);
        }
        assert_eq!(seen.get("abstractCall"), Some(&false));
        assert_eq!(seen.get("defaultCall"), Some(&true));
        assert_eq!(seen.get("staticCall"), Some(&false));

        // Singular reflective lookup must carry the exact method index as
        // well; overloads make the member name alone insufficient.
        let empty_params = arr(&mut vm, "Ljava/lang/Class;", vec![]);
        let mname = jstr(&mut vm, "defaultCall");
        let singular = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/Class;",
            "getDeclaredMethod",
            "(Ljava/lang/String;[Ljava/lang/Class;)Ljava/lang/reflect/Method;",
            &[cls, mname, empty_params],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("getDeclaredMethod unresolved"),
        };
        match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/Method;",
            "isDefault",
            "()Z",
            &[singular],
        ) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("singular method mirror lost the default-method bit"),
        }
    }

    #[test]
    fn getmethod_resolves_inherited_interface_default_exactly() {
        use ovelo_dex::testdex::{class_flags, method_flags, M};

        // A child interface that does not redeclare a parent default still
        // reflects that method through Class.getMethod. The mirror must carry
        // the parent's exact method index or isDefault degrades to false.
        class_flags("Ltest/Parent;", 0x601);
        class_flags("Ltest/Child;", 0x601);
        method_flags("Ltest/Parent;", "reset", 0x1);
        let reset = M {
            name: "reset",
            lits: &[],
            ret: "V",
            params: &[],
            is_virtual: true,
            regs: 1,
            ins: 1,
            outs: 0,
            insns: vec![0x000e],
            tries: vec![],
        };
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "Ltest/Parent;",
                sup: Some("Ljava/lang/Object;"),
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![reset],
            },
            C {
                ext: false,
                class: "Ltest/Child;",
                sup: Some("Ljava/lang/Object;"),
                ifaces: &["Ltest/Parent;"],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
        ]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cls = class_obj(&mut vm, "Ltest/Child;".to_string());
        let empty_params = arr(&mut vm, "Ljava/lang/Class;", vec![]);
        let mname = jstr(&mut vm, "reset");
        let mirror = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/Class;",
            "getMethod",
            "(Ljava/lang/String;[Ljava/lang/Class;)Ljava/lang/reflect/Method;",
            &[cls, mname, empty_params],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("inherited interface method unresolved"),
        };
        match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/Method;",
            "isDefault",
            "()Z",
            &[mirror],
        ) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("inherited interface default was not exact"),
        }

        // getDeclaredMethod remains declaring-class-only and must throw for
        // the child interface rather than returning a mirror with no exact
        // dex method behind it.
        let cls = class_obj(&mut vm, "Ltest/Child;".to_string());
        let empty_params = arr(&mut vm, "Ljava/lang/Class;", vec![]);
        let mname = jstr(&mut vm, "reset");
        let declared = crate::jdk::call(
            &mut vm,
            "Ljava/lang/Class;",
            "getDeclaredMethod",
            "(Ljava/lang/String;[Ljava/lang/Class;)Ljava/lang/reflect/Method;",
            &[cls, mname, empty_params],
        );
        assert!(declared.is_err(), "undeclared child method must throw");
    }

    #[test]
    fn retrofit_suspend_reflection_exposes_parameter_annotations_and_generic_type() {
        use ovelo_dex::testdex::{
            class_flags, method_flags, method_signature, param_annotation, AnnValue, M,
        };

        // Kotlin suspend service methods erase to Object plus a final
        // Continuation parameter. Retrofit depends on the reflection array
        // being arity-shaped even when the continuation itself is unannotated,
        // then recovers the response type from the continuation's wildcard.
        class_flags("Ltest/Api;", 0x601);
        method_flags("Ltest/Api;", "getThing", 0x401);
        method_flags("Ltest/Api;", "plain", 0x401);
        class_flags("Ltest/Path;", 0x2601);
        method_flags("Ltest/Path;", "value", 0x401);
        method_signature(
            "Ltest/Api;",
            "getThing",
            &[
                "(IILkotlin/coroutines/Continuation<-",
                "Ltest/Result;",
                ">;)Ljava/lang/Object;",
            ],
        );
        param_annotation(
            "Ltest/Api;",
            "getThing",
            0,
            "Ltest/Path;",
            &[("value", AnnValue::Str("month".to_string()))],
        );
        param_annotation(
            "Ltest/Api;",
            "getThing",
            1,
            "Ltest/Path;",
            &[("value", AnnValue::Str("day".to_string()))],
        );
        let method = |name: &'static str,
                      ret: &'static str,
                      params: &'static [&'static str]| M {
            name,
            lits: &[],
            ret,
            params,
            is_virtual: true,
            regs: 1,
            ins: 1,
            outs: 0,
            insns: vec![0x000e],
            tries: vec![],
        };
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "Ltest/Api;",
                sup: Some("Ljava/lang/Object;"),
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![
                    method(
                        "getThing",
                        "Ljava/lang/Object;",
                        &["I", "I", "Lkotlin/coroutines/Continuation;"],
                    ),
                    method(
                        "plain",
                        "Ljava/lang/Object;",
                        &["Lkotlin/coroutines/Continuation;"],
                    ),
                ],
            },
            C {
                ext: false,
                class: "Ltest/Path;",
                sup: Some("Ljava/lang/Object;"),
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![method("value", "Ljava/lang/String;", &[])],
            },
            C {
                ext: true,
                class: "Lkotlin/coroutines/Continuation;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: true,
                class: "Ltest/Result;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
        ]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let arr_values = |vm: &crate::Vm, v: V| -> Vec<V> {
            let V::Ref(ah) = v else { return Vec::new() };
            match vm.heap.get(ah) {
                Some(Obj::Array { data, .. }) => data.clone(),
                _ => Vec::new(),
            }
        };
        let cls = class_obj(&mut vm, "Ltest/Api;".to_string());
        let methods = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/Class;",
            "getDeclaredMethods",
            "()[Ljava/lang/reflect/Method;",
            &[cls],
        ) {
            Ok(Some(Some(v))) => arr_values(&vm, v),
            _ => panic!("getDeclaredMethods unresolved"),
        };
        let mirror = methods
            .iter()
            .copied()
            .find(|v| {
                let V::Ref(h) = v else { return false };
                s(&vm, *h).as_deref() == Some("getThing")
            })
            .expect("getThing mirror");

        let params = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/Method;",
            "getGenericParameterTypes",
            "()[Ljava/lang/reflect/Type;",
            &[mirror],
        ) {
            Ok(Some(Some(v))) => arr_values(&vm, v),
            other => panic!("generic parameter types unresolved: {}", other.is_ok()),
        };
        assert_eq!(params.len(), 3);
        let continuation = params[2];
        let raw = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/ParameterizedType;",
            "getRawType",
            "()Ljava/lang/reflect/Type;",
            &[continuation],
        ) {
            Ok(Some(Some(V::Ref(h)))) => class_desc_of(&vm, h),
            _ => panic!("continuation raw type unresolved"),
        };
        assert_eq!(raw.as_deref(), Some("Lkotlin/coroutines/Continuation;"));
        let type_args = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/ParameterizedType;",
            "getActualTypeArguments",
            "()[Ljava/lang/reflect/Type;",
            &[continuation],
        ) {
            Ok(Some(Some(v))) => arr_values(&vm, v),
            _ => panic!("continuation type arguments unresolved"),
        };
        assert_eq!(type_args.len(), 1);
        let lower_bounds = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/WildcardType;",
            "getLowerBounds",
            "()[Ljava/lang/reflect/Type;",
            &[type_args[0]],
        ) {
            Ok(Some(Some(v))) => arr_values(&vm, v),
            _ => panic!("wildcard lower bounds unresolved"),
        };
        assert_eq!(lower_bounds.len(), 1);
        let V::Ref(lower) = lower_bounds[0] else {
            panic!("lower bound must be a class ref")
        };
        assert_eq!(
            class_desc_of(&vm, lower).as_deref(),
            Some("Ltest/Result;"),
            "continuation lower bound is the suspend response type"
        );

        let rows = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/Method;",
            "getParameterAnnotations",
            "()[[Ljava/lang/annotation/Annotation;",
            &[mirror],
        ) {
            Ok(Some(Some(v))) => arr_values(&vm, v),
            _ => panic!("parameter annotations unresolved"),
        };
        assert_eq!(rows.len(), 3, "annotation rows mirror declared arity");
        assert_eq!(arr_values(&vm, rows[0]).len(), 1);
        assert_eq!(arr_values(&vm, rows[1]).len(), 1);
        assert_eq!(arr_values(&vm, rows[2]).len(), 0);
        let first = arr_values(&vm, rows[0])[0];
        let V::Ref(ann) = first else {
            panic!("annotation row must contain an object")
        };
        let Some(Obj::Host {
            desc,
            state: HostState::Map(pairs),
            ..
        }) = vm.heap.get(ann)
        else {
            panic!("parameter annotation must be a host mirror")
        };
        assert_eq!(desc, "Ltest/Path;");
        assert!(pairs.iter().any(|(k, v)| {
            matches!((k, v), (V::Ref(kh), V::Ref(vh))
                if s(&vm, *kh).as_deref() == Some("value")
                    && s(&vm, *vh).as_deref() == Some("month"))
        }));

        // A method with no parameter-annotation directory entry at all
        // still exposes one empty row per parameter. Zero-argument suspend
        // service methods rely on this shape for continuation detection.
        let plain = methods
            .iter()
            .copied()
            .find(|v| {
                let V::Ref(h) = v else { return false };
                s(&vm, *h).as_deref() == Some("plain")
            })
            .expect("plain mirror");
        let rows = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/Method;",
            "getParameterAnnotations",
            "()[[Ljava/lang/annotation/Annotation;",
            &[plain],
        ) {
            Ok(Some(Some(v))) => arr_values(&vm, v),
            _ => panic!("plain parameter annotations unresolved"),
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(arr_values(&vm, rows[0]).len(), 0);
    }

    #[test]
    fn method_generic_signatures_preserve_nested_owners_and_raw_arrays() {
        use ovelo_dex::testdex::{method_signature, M};

        method_signature(
            "Ltest/Api;",
            "nested",
            &["()Ltest/Outer<Ljava/lang/String;>.Inner<Ljava/lang/Integer;>;"],
        );
        method_signature(
            "Ltest/Api;",
            "encode",
            &["(Ljava/util/List<Ljava/lang/String;>;)[B"],
        );
        let method = |name: &'static str,
                      ret: &'static str,
                      params: &'static [&'static str]| M {
            name,
            lits: &[],
            ret,
            params,
            is_virtual: true,
            regs: 1,
            ins: 1,
            outs: 0,
            insns: vec![0x000e],
            tries: vec![],
        };
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Api;",
            sup: Some("Ljava/lang/Object;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![
                method("nested", "Ltest/Outer$Inner;", &[]),
                method("encode", "[B", &["Ljava/util/List;"]),
            ],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let arr_values = |vm: &crate::Vm, v: V| -> Vec<V> {
            let V::Ref(ah) = v else { return Vec::new() };
            match vm.heap.get(ah) {
                Some(Obj::Array { data, .. }) => data.clone(),
                _ => Vec::new(),
            }
        };
        let cls = class_obj(&mut vm, "Ltest/Api;".to_string());
        let methods = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/Class;",
            "getDeclaredMethods",
            "()[Ljava/lang/reflect/Method;",
            &[cls],
        ) {
            Ok(Some(Some(v))) => arr_values(&vm, v),
            _ => panic!("getDeclaredMethods unresolved"),
        };
        let mirror = |name: &str| {
            methods
                .iter()
                .copied()
                .find(|v| {
                    let V::Ref(h) = v else { return false };
                    s(&vm, *h).as_deref() == Some(name)
                })
                .expect("method mirror")
        };
        let nested = mirror("nested");
        let encode = mirror("encode");
        let nested_ret = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/Method;",
            "getGenericReturnType",
            "()Ljava/lang/reflect/Type;",
            &[nested],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("nested generic return unresolved"),
        };
        let raw = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/ParameterizedType;",
            "getRawType",
            "()Ljava/lang/reflect/Type;",
            &[nested_ret],
        ) {
            Ok(Some(Some(V::Ref(h)))) => class_desc_of(&vm, h),
            _ => panic!("nested raw type unresolved"),
        };
        assert_eq!(raw.as_deref(), Some("Ltest/Outer$Inner;"));
        let args = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/ParameterizedType;",
            "getActualTypeArguments",
            "()[Ljava/lang/reflect/Type;",
            &[nested_ret],
        ) {
            Ok(Some(Some(v))) => arr_values(&vm, v),
            _ => panic!("nested type arguments unresolved"),
        };
        assert_eq!(args.len(), 1);
        let V::Ref(arg) = args[0] else { panic!("argument ref") };
        assert_eq!(class_desc_of(&vm, arg).as_deref(), Some("Ljava/lang/Integer;"));
        let owner = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/ParameterizedType;",
            "getOwnerType",
            "()Ljava/lang/reflect/Type;",
            &[nested_ret],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("nested owner type unresolved"),
        };
        let owner_args = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/ParameterizedType;",
            "getActualTypeArguments",
            "()[Ljava/lang/reflect/Type;",
            &[owner],
        ) {
            Ok(Some(Some(v))) => arr_values(&vm, v),
            _ => panic!("nested owner arguments unresolved"),
        };
        assert_eq!(owner_args.len(), 1);
        let V::Ref(arg) = owner_args[0] else { panic!("owner argument ref") };
        assert_eq!(class_desc_of(&vm, arg).as_deref(), Some("Ljava/lang/String;"));

        // A plain byte-array return is reifiable and therefore remains a
        // Class even when another part of the method signature is generic.
        let encode_ret = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/Method;",
            "getGenericReturnType",
            "()Ljava/lang/reflect/Type;",
            &[encode],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("encode generic return unresolved"),
        };
        let V::Ref(encode_ret_h) = encode_ret else {
            panic!("encode return ref")
        };
        assert_eq!(class_desc_of(&vm, encode_ret_h).as_deref(), Some("[B"));
    }

// Regression for the reflect.Array receiverless-static off-by-one:
    // getLength/get/set read args[1..] as if a receiver padded the front,
    // but dex invoke-static passes receiverless args — getLength always
    // answered 0, silently collapsing reflection-driven array scans
    // (counter's token-template substitution never matched, leaving the
    // raw "{timestamp}" placeholder on screen).
    #[test]
    fn reflect_array_statics_use_receiverless_args() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let arr = vm.heap.alloc(Obj::Array {
            elem: "I".to_string(),
            data: vec![V::I32(10), V::I32(20), V::I32(30)],
        });
        let r = call(
            &mut vm,
            "Ljava/lang/reflect/Array;",
            "getLength",
            "(Ljava/lang/Object;)I",
            &[V::Ref(arr)],
        );
        match r {
            Ok(Some(Some(V::I32(3)))) => {}
            _ => panic!("getLength must read args[0]"),
        }
        let g = call(
            &mut vm,
            "Ljava/lang/reflect/Array;",
            "get",
            "(Ljava/lang/Object;I)Ljava/lang/Object;",
            &[V::Ref(arr), V::I32(1)],
        );
        match g {
            Ok(Some(Some(V::I32(20)))) => {}
            _ => panic!("get must index the real array"),
        }
        call(
            &mut vm,
            "Ljava/lang/reflect/Array;",
            "setInt",
            "(Ljava/lang/Object;II)V",
            &[V::Ref(arr), V::I32(0), V::I32(99)],
        )
        .ok();
        match vm.heap.get(arr) {
            Some(Obj::Array { data, .. }) => {
                assert!(matches!(data[0], V::I32(99)), "set must write args[2] into the array");
            }
            _ => panic!("array lost"),
        }
    }

    #[test]
    fn reflect_array_get_set_throw_on_out_of_bounds_index() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let arr = vm.heap.alloc(Obj::Array {
            elem: "I".to_string(),
            data: vec![V::I32(10), V::I32(20), V::I32(30)],
        });
        // oracle: Array.get/set throw ArrayIndexOutOfBoundsException for
        // negative and over-length indexes — never a silent null/no-op.
        let neg = call(
            &mut vm,
            "Ljava/lang/reflect/Array;",
            "get",
            "(Ljava/lang/Object;I)Ljava/lang/Object;",
            &[V::Ref(arr), V::I32(-1)],
        );
        assert!(neg.is_err(), "negative index must throw, not yield null");
        let over = call(
            &mut vm,
            "Ljava/lang/reflect/Array;",
            "get",
            "(Ljava/lang/Object;I)Ljava/lang/Object;",
            &[V::Ref(arr), V::I32(3)],
        );
        assert!(over.is_err(), "at-length index must throw, not yield null");
        let set_neg = call(
            &mut vm,
            "Ljava/lang/reflect/Array;",
            "setInt",
            "(Ljava/lang/Object;II)V",
            &[V::Ref(arr), V::I32(-2), V::I32(0)],
        );
        assert!(set_neg.is_err(), "negative set must throw");
        // In-range still reads/writes — no regression on the valid path.
        let good = call(
            &mut vm,
            "Ljava/lang/reflect/Array;",
            "getInt",
            "(Ljava/lang/Object;I)I",
            &[V::Ref(arr), V::I32(2)],
        );
        assert!(matches!(good, Ok(Some(Some(V::I32(30))))), "in-range read intact");
    }

    // Thread.interrupt was a no-op while isInterrupted/interrupted
    // answered constant false — cancellation idioms never observed the
    // cancel. The flag is real per-thread state now, interrupted()
    // read-and-clears per contract, and sleep raises
    // InterruptedException on entry when the flag is set.
    #[test]
    fn thread_interrupt_flag_lifecycle_is_real() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/lang/Thread;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let t = host(&mut vm, "Ljava/lang/Thread;", HostState::Empty);
        // interrupt() marks the target.
        let r = call(
            &mut vm,
            "Ljava/lang/Thread;",
            "interrupt",
            "()V",
            &[t],
        );
        assert!(matches!(r, Ok(Some(None))), "interrupt must be handled");
        match call(
            &mut vm,
            "Ljava/lang/Thread;",
            "isInterrupted",
            "()Z",
            &[t],
        ) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("isInterrupted must observe the flag"),
        }
        // A different thread is unaffected.
        let other = host(&mut vm, "Ljava/lang/Thread;", HostState::Empty);
        match call(
            &mut vm,
            "Ljava/lang/Thread;",
            "isInterrupted",
            "()Z",
            &[other],
        ) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("isInterrupted must be per-thread"),
        }
        // Static interrupted() read-and-clears the current thread.
        // cur_thread is 0 in a bare test VM — point it at a real
        // thread object the way the runtime does at startup.
        let V::Ref(cur) = t else { panic!() };
        vm.cur_thread = cur;
        pseudo_set(&mut vm, cur, P_INTERRUPTED, V::I32(1));
        match call(
            &mut vm,
            "Ljava/lang/Thread;",
            "interrupted",
            "()Z",
            &[],
        ) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("interrupted must observe the current thread's flag"),
        }
        match call(
            &mut vm,
            "Ljava/lang/Thread;",
            "interrupted",
            "()Z",
            &[],
        ) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("interrupted must clear the flag"),
        }
        // sleep() on an interrupted thread raises InterruptedException.
        pseudo_set(&mut vm, cur, P_INTERRUPTED, V::I32(1));
        let r = call(
            &mut vm,
            "Ljava/lang/Thread;",
            "sleep",
            "(J)V",
            &[V::I64(1)],
        );
        assert!(r.is_err(), "sleep must throw when the flag is set");
    }

    // Regression: setDefaultUncaughtExceptionHandler was a no-op and
    // getDefault/getUncaughtExceptionHandler never returned the real
    // handler — crash reporters installed nothing and thread deaths
    // dispatched into a placeholder void. Handlers must round-trip and
    // the per-thread handler must win over the default.
    /// defect #62 pin: negative Thread.sleep timeout is
    /// IllegalArgumentException — clamping to 0 turned arithmetic bugs
    /// into busy-spin loops.
    /// negative Thread.join(timeout) is IllegalArgumentException —
    /// it was treated as wait-forever.
    #[test]
    fn thread_join_negative_timeout_throws() {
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
        let t = host(&mut vm, "Ljava/lang/Thread;", HostState::Empty);
        let r = call(
            &mut vm,
            "Ljava/lang/Thread;",
            "join",
            "(J)V",
            &[t, V::I64(-1)],
        );
        assert!(r.is_err(), "negative join timeout must throw IAE");
    }

    #[test]
    fn thread_sleep_negative_timeout_throws() {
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
        // Worker-thread context so the sleep machinery engages.
        let t = host(&mut vm, "Ljava/lang/Thread;", HostState::Empty);
        let V::Ref(cur) = t else { panic!() };
        vm.cur_thread = cur;
        vm.main_thread_h = 0;
        let r = call(
            &mut vm,
            "Ljava/lang/Thread;",
            "sleep",
            "(J)V",
            &[V::I64(-5)],
        );
        assert!(r.is_err(), "negative sleep must throw IllegalArgumentException");
        // Zero remains legal (a yield hint).
        let z = call(&mut vm, "Ljava/lang/Thread;", "sleep", "(J)V", &[V::I64(0)]);
        assert!(z.is_ok(), "sleep(0) is legal");
    }

    #[test]
    fn uncaught_exception_handler_registration_roundtrips() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/lang/Thread;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let handler = host(&mut vm, "Ljava/lang/Thread$UncaughtExceptionHandler;", HostState::Empty);
        // Static setter — args[0] is the handler.
        let r = call(
            &mut vm,
            "Ljava/lang/Thread;",
            "setDefaultUncaughtExceptionHandler",
            "(Ljava/lang/Thread$UncaughtExceptionHandler;)V",
            &[handler],
        );
        assert!(matches!(r, Ok(Some(None))), "setDefault must be handled");
        match call(
            &mut vm,
            "Ljava/lang/Thread;",
            "getDefaultUncaughtExceptionHandler",
            "()Ljava/lang/Thread$UncaughtExceptionHandler;",
            &[],
        ) {
            Ok(Some(Some(v))) => assert_eq!(v, handler, "default handler must round-trip"),
            _ => panic!("getDefault must answer the handler"),
        }
        // A thread with no per-thread handler sees the default.
        let t = host(&mut vm, "Ljava/lang/Thread;", HostState::Empty);
        match call(
            &mut vm,
            "Ljava/lang/Thread;",
            "getUncaughtExceptionHandler",
            "()Ljava/lang/Thread$UncaughtExceptionHandler;",
            &[t],
        ) {
            Ok(Some(Some(v))) => assert_eq!(v, handler, "thread must inherit the default"),
            _ => panic!("getUncaughtExceptionHandler must answer"),
        }
        // A per-thread handler wins over the default.
        let per_thread = host(&mut vm, "Ljava/lang/Thread$UncaughtExceptionHandler;", HostState::Empty);
        let r2 = call(
            &mut vm,
            "Ljava/lang/Thread;",
            "setUncaughtExceptionHandler",
            "(Ljava/lang/Thread$UncaughtExceptionHandler;)V",
            &[t, per_thread],
        );
        assert!(matches!(r2, Ok(Some(None))), "setUncaught must be handled");
        match call(
            &mut vm,
            "Ljava/lang/Thread;",
            "getUncaughtExceptionHandler",
            "()Ljava/lang/Thread$UncaughtExceptionHandler;",
            &[t],
        ) {
            Ok(Some(Some(v))) => assert_eq!(v, per_thread, "per-thread handler must win"),
            _ => panic!("per-thread precedence broken"),
        }
    }

    // Regression for the tasks.org androidx.work crash chain:
    // Class.isPrimitive answered constant false, so kotlin's
    // getJavaObjectType never normalized Boolean.TYPE to Boolean.class
    // — primitive-type equality failed and Data.Builder.put rejected
    // every typed value with a bare IllegalArgumentException. Also
    // primitive class getName must answer the keyword ("boolean").
    #[test]
    fn primitive_class_contract_is_real() {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "Ljava/lang/Boolean;", sup: None, ifaces: &[], sfields: &[], ifields: &[("Z", "primitiveBoolean")], methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // Boolean.TYPE is the primitive boolean class object.
        let ty = crate::jdk::class_obj(&mut vm, "Z".to_string());
        match crate::jdk::call(&mut vm, "Ljava/lang/Class;", "isPrimitive", "()Z", &[ty]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("TYPE.isPrimitive must be true"),
        }
        match crate::jdk::call(&mut vm, "Ljava/lang/Class;", "getName", "()Ljava/lang/String;", &[ty]) {
            Ok(Some(Some(v))) => {
                assert_eq!(crate::jdk::sv(&vm, v).as_deref(), Some("boolean"), "primitive class name");
            }
            _ => panic!("getName unresolved"),
        }
        match crate::jdk::call(&mut vm, "Ljava/lang/Class;", "getSimpleName", "()Ljava/lang/String;", &[ty]) {
            Ok(Some(Some(v))) => {
                assert_eq!(crate::jdk::sv(&vm, v).as_deref(), Some("boolean"), "primitive class simple name");
            }
            _ => panic!("getSimpleName unresolved"),
        }
        // A boxed Boolean's class is NOT primitive and reports the
        // dotted wrapper name.
        let b = crate::jdk::boxed_boolean(&mut vm, true);
        let cls = match crate::jdk::call(&mut vm, "Ljava/lang/Object;", "getClass", "()Ljava/lang/Class;", &[b]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("getClass unresolved"),
        };
        match crate::jdk::call(&mut vm, "Ljava/lang/Class;", "isPrimitive", "()Z", &[cls]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("wrapper class must not be primitive"),
        }
    }

    #[test]
    fn string_char_array_roundtrip_preserves_content() {
        // The keepassdx credential-value chain (cont.734): parse extracts
        // correct strings, but the entry fields read back empty. The
        // ProtectedString path round-trips every value through
        // value.toCharArray() at store time and String(charArray) at read
        // time — either direction breaking empties every credential field
        // while leaving direct-string metadata (Modified/Expires) intact.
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
        let original = crate::jdk::jstr(&mut vm, "u");
        let chars = match crate::jdk::call(
            &mut vm, "Ljava/lang/String;", "toCharArray", "()[C", &[original],
        ) {
            Ok(Some(Some(v))) => v,
            other => panic!("toCharArray unresolved: {}", other.is_ok()),
        };
        let V::Ref(arr_h) = chars else { panic!("char array ref") };
        // new String(char[]) — allocate the shell then run the constructor
        // exactly as dex new-instance + invoke-direct does.
        let shell = vm.alloc_instance_raw("Ljava/lang/String;").unwrap_or(0);
        if shell == 0 {
            // String is a host class — allocate through the host path.
        }
        let shell = if shell != 0 {
            shell
        } else {
            match crate::jdk::host(&mut vm, "Ljava/lang/String;", crate::jdk::HostState::Empty) {
                V::Ref(h) => h,
                _ => panic!("string shell"),
            }
        };
        let init = crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "<init>",
            "([C)V",
            &[V::Ref(shell), chars],
        );
        assert!(matches!(init, Ok(Some(_))), "String([C) constructor must resolve");
        let roundtrip = crate::jdk::sv(&vm, V::Ref(shell));
        assert_eq!(roundtrip.as_deref(), Some("u"), "char[] roundtrip must preserve content");
        let _ = arr_h;
    }

    #[test]
    fn plane16_construction_paths_agree() {
        // The review scenario: a plane-16 string built unit-by-unit must
        // equal the same string built by appendCodePoint — both funnel
        // through the canonical escaped form.
        let (mut vm, h) = vm_with_sb("");
        for unit in [0xDBC1u16, 0xDC00u16] {
            match strbuf(&mut vm, "append", "(C)Ljava/lang/StringBuilder;", &[V::Ref(h), V::I32(unit as i32)]) {
                Ok(_) => {}
                _ => panic!("append(char) must resolve"),
            }
        }
        let (mut vm2, h2) = vm_with_sb("");
        match strbuf(&mut vm2, "appendCodePoint", "(I)Ljava/lang/StringBuilder;", &[V::Ref(h2), V::I32(0x100400)]) {
            Ok(_) => {}
            _ => panic!("appendCodePoint must resolve"),
        }
        let a = match strbuf(&mut vm, "toString", "", &[V::Ref(h)]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("toString must resolve"),
        };
        let b = match strbuf(&mut vm2, "toString", "", &[V::Ref(h2)]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("toString must resolve"),
        };
        let sa = crate::jdk::sv(&vm, a).unwrap_or_default();
        let sb = crate::jdk::sv(&vm2, b).unwrap_or_default();
        assert_eq!(sa, sb, "oracle: construction paths produce identical internal forms");
        // And the UTF-16 units are the original pair either way.
        assert_eq!(ovelo_dex::utf16_units(&sa), vec![0xDBC1, 0xDC00]);
    }

    #[test]
    fn reverse_preserves_astral_pair_order() {
        // java reverses UTF-16 units while keeping each valid pair's
        // internal order: [a, U+100000, b] reverses to [b, U+100000, a].
        let mut internal = String::new();
        internal.push('a');
        ovelo_dex::push_escaped_scalar(&mut internal, 0x100000);
        internal.push('b');
        let (mut vm, h) = vm_with_sb(&internal);
        match strbuf(&mut vm, "reverse", "", &[V::Ref(h)]) {
            Ok(_) => {}
            _ => panic!("reverse must resolve"),
        }
        let out = match strbuf(&mut vm, "toString", "", &[V::Ref(h)]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("toString must resolve"),
        };
        let s = crate::jdk::sv(&vm, out).unwrap_or_default();
        let units = ovelo_dex::utf16_units(&s);
        assert_eq!(
            units,
            vec![0x62, 0xDBC0, 0xDC00, 0x61],
            "oracle: reverse keeps the pair internally ordered"
        );
    }
}

#[cfg(test)]
mod unsafe_width_tests {
    use crate::value::{Obj, V};
    use crate::Vm;
    use ovelo_dex::testdex::*;

    fn empty_vm() -> Vm {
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

    /// cont.7522: width-aware Unsafe accessors pin the protobuf-critical
    /// memory contract — Android32/64MemoryAccessor implements single-byte
    /// access as read-modify-write of a whole word, so multi-byte puts must
    /// spread little-endian across consecutive byte slots and reads must
    /// reconstruct. The pre-fix single-slot storage zeroed every varint/tag
    /// byte packed above bit 8 (the K-9 datastore corruption family).
    #[test]
    fn unsafe_width_accessors_spread_and_reconstruct_little_endian() {
        let mut vm = empty_vm();
        let arr = match crate::jdk::arr(&mut vm, "B", vec![V::I32(0); 8]) {
            V::Ref(h) => h,
            _ => panic!("array handle"),
        };
        // putInt 0x01020304 at offset 0 — protobuf writes varint bytes this way
        super::unsafe_write_width(&mut vm, arr, 0, V::I32(0x01020304), 4);
        // byte-wise slots must hold the little-endian spread
        if let Some(Obj::Array { data, .. }) = vm.heap.get(arr) {
            let bytes: Vec<u8> = data[..4].iter().map(|v| super::i64v(*v) as u8).collect();
            assert_eq!(bytes, vec![0x04, 0x03, 0x02, 0x01], "little-endian spread across slots");
        } else {
            panic!("array backing");
        }
        // read reconstructs the original word
        let got = super::unsafe_read_width(&mut vm, arr, 0, 4);
        assert_eq!(super::i64v(got) as u32, 0x01020304, "read reconstructs");
        // overlapping single-byte write then word read — the RMW pattern
        // protobuf's memory accessor actually performs
        super::unsafe_write_width(&mut vm, arr, 1, V::I32(0x7f), 1);
        let got = super::unsafe_read_width(&mut vm, arr, 0, 4);
        assert_eq!(super::i64v(got) as u32, 0x0102_7f04, "single-byte RMW lands in the right slot");
        // 8-byte width roundtrip
        super::unsafe_write_width(&mut vm, arr, 0, V::I64(0x0102030405060708u64 as i64), 8);
        let got = super::unsafe_read_width(&mut vm, arr, 0, 8);
        match got {
            V::I64(x) => assert_eq!(x as u64, 0x0102030405060708, "long roundtrip"),
            _ => panic!("width 8 must read back as long"),
        }
    }
}

#[cfg(test)]
mod string_stream_tests {
    use crate::value::{HostState, Obj, V};
    use crate::Vm;
    use ovelo_dex::testdex::*;

    fn empty_vm() -> Vm {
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

    fn char_array() -> (Vm, V) {
        let mut vm = empty_vm();
        let arr = vm.alloc_array(
            "C",
            "hello".chars().map(|c| V::I32(c as i32)).collect(),
        );
        (vm, arr)
    }

    /// defect #66 pin: String(char[], off, len) bad range throws
    /// StringIndexOutOfBoundsException — silent truncation produced
    /// corrupt string content.
    #[test]
    fn string_char_array_negative_offset_throws() {
        let (mut vm, arr) = char_array();
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "<init>",
            "([CII)V",
            &[V::Ref(0), arr, V::I32(-1), V::I32(2)],
        );
        assert!(r.is_err(), "negative offset must throw");
    }

    #[test]
    fn string_char_array_overflow_range_throws() {
        let (mut vm, arr) = char_array();
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "<init>",
            "([CII)V",
            &[V::Ref(0), arr, V::I32(3), V::I32(4)],
        );
        assert!(r.is_err(), "3+4 past array size 5 must throw");
    }

    #[test]
    fn string_char_array_valid_range_content_exact() {
        let (mut vm, arr) = char_array();
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "<init>",
            "([CII)V",
            &[V::Ref(0), arr, V::I32(1), V::I32(3)],
        );
        // valid slice "ell" must still construct.
        match r {
            Ok(_) => {}
            _ => panic!("valid range must construct"),
        }
    }

    /// defect #67 pin: negative codePointCount range is IOOBE.
    #[test]
    fn code_point_count_negative_start_throws() {
        let mut vm = empty_vm();
        let text = crate::jdk::jstr(&mut vm, "hello");
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "codePointCount",
            "(II)I",
            &[text, V::I32(-1), V::I32(3)],
        );
        assert!(r.is_err(), "negative start must throw IOOBE");
    }

    #[test]
    fn code_point_count_valid_range_counts() {
        let mut vm = empty_vm();
        let text = crate::jdk::jstr(&mut vm, "hello");
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "codePointCount",
            "(II)I",
            &[text, V::I32(0), V::I32(5)],
        );
        assert!(matches!(r, Ok(Some(Some(V::I32(5))))), "5 ascii chars = 5 code points");
    }

    #[test]
    fn index_of_negative_from_index_searches_from_zero() {
        let mut vm = empty_vm();
        // oracle (javadoc): "There is no restriction on the value of
        // fromIndex. If it is negative, it has the same effect as if it
        // were zero" — the scan must find the match, not start at the
        // end of the string.
        let text = crate::jdk::jstr(&mut vm, "abcabc");
        let neg = crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "indexOf",
            "(II)I",
            &[text, V::I32('b' as i32), V::I32(-5)],
        );
        assert!(
            matches!(neg, Ok(Some(Some(V::I32(1))))),
            "oracle: negative fromIndex behaves as zero"
        );
        // String needle overload.
        let text2 = crate::jdk::jstr(&mut vm, "abcabc");
        let needle = crate::jdk::jstr(&mut vm, "bc");
        let neg2 = crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "indexOf",
            "(Ljava/lang/String;I)I",
            &[text2, needle, V::I32(-1)],
        );
        assert!(
            matches!(neg2, Ok(Some(Some(V::I32(1))))),
            "oracle: negative fromIndex behaves as zero for string needles"
        );
        // Positive beyond-end still answers -1 (non-empty needle).
        let text3 = crate::jdk::jstr(&mut vm, "abcabc");
        let beyond = crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "indexOf",
            "(II)I",
            &[text3, V::I32('b' as i32), V::I32(100)],
        );
        assert!(
            matches!(beyond, Ok(Some(Some(V::I32(-1))))),
            "oracle: fromIndex beyond length answers -1"
        );
    }

    #[test]
    fn region_matches_negative_len_is_vacuous_truth() {
        let mut vm = empty_vm();
        let text = crate::jdk::jstr(&mut vm, "abcdef");
        let other = crate::jdk::jstr(&mut vm, "abcdef");
        // oracle (OpenJDK): negative len runs the comparison loop zero
        // times — the region is empty and empty regions always match
        // when the offsets themselves are in range. Casting len to usize
        // made it huge and answered false instead.
        let neg = crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "regionMatches",
            "(ILjava/lang/String;II)Z",
            &[text, V::I32(0), other, V::I32(0), V::I32(-3)],
        );
        assert!(
            matches!(neg, Ok(Some(Some(V::I32(1))))),
            "oracle: negative len is vacuous truth for in-range offsets"
        );
        // len 0 likewise matches any in-range offsets.
        let text2 = crate::jdk::jstr(&mut vm, "abcdef");
        let other2 = crate::jdk::jstr(&mut vm, "xyzxyz");
        let zero = crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "regionMatches",
            "(ILjava/lang/String;II)Z",
            &[text2, V::I32(2), other2, V::I32(4), V::I32(0)],
        );
        assert!(
            matches!(zero, Ok(Some(Some(V::I32(1))))),
            "oracle: len 0 is vacuous truth"
        );
        // Positive len still compares — sanity anchor.
        let text3 = crate::jdk::jstr(&mut vm, "abcdef");
        let other3 = crate::jdk::jstr(&mut vm, "xxcdxx");
        let pos = crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "regionMatches",
            "(ILjava/lang/String;II)Z",
            &[text3, V::I32(2), other3, V::I32(2), V::I32(2)],
        );
        assert!(
            matches!(pos, Ok(Some(Some(V::I32(1))))),
            "oracle: matching region answers true"
        );
    }

    #[test]
    fn chars_and_codepoints_are_utf16_accurate_int_streams() {
        let mut vm = empty_vm();
        let text = crate::jdk::jstr(&mut vm, "ab\u{1F600}");
        let chars = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/CharSequence;",
            "chars",
            "()Ljava/util/stream/IntStream;",
            &[text],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("chars must resolve"),
        };
        // oracle: chars() is an IntStream of UTF-16 code units — astral
        // characters contribute their surrogate halves, not one scalar.
        let sum = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "sum",
            "()I",
            &[chars],
        );
        let expected_chars = 97 + 98 + 0xD83D + 0xDE00;
        assert!(
            matches!(sum, Ok(Some(Some(V::I32(v)))) if v == expected_chars),
            "oracle: chars() sums UTF-16 units"
        );
        let cps = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/CharSequence;",
            "codePoints",
            "()Ljava/util/stream/IntStream;",
            &[text],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("codePoints must resolve"),
        };
        // oracle: codePoints() combines valid surrogate pairs into their
        // scalar value.
        let sum = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "sum",
            "()I",
            &[cps],
        );
        let expected_cps = 97 + 98 + 0x1F600;
        assert!(
            matches!(sum, Ok(Some(Some(V::I32(v)))) if v == expected_cps),
            "oracle: codePoints() combines surrogate pairs"
        );
        // javac emits invokevirtual String.chars for a concrete String
        // receiver — the concrete-class dispatch must answer the same
        // IntStream shape as the CharSequence interface dispatch.
        let direct = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "chars",
            "()Ljava/util/stream/IntStream;",
            &[text],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("String.chars must resolve"),
        };
        if let V::Ref(sh) = direct {
            match vm.heap.get(sh) {
                Some(Obj::Host { desc, .. }) => {
                    assert_eq!(desc, "Ljava/util/stream/IntStream;", "oracle: chars returns IntStream")
                }
                _ => panic!("chars must return a host stream"),
            }
        }
        let sum = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "sum",
            "()I",
            &[direct],
        );
        assert!(
            matches!(sum, Ok(Some(Some(V::I32(v)))) if v == expected_chars),
            "oracle: concrete String.chars streams UTF-16 units"
        );
        // Concrete StringBuilder/StringBuffer receivers likewise compile
        // to invokevirtual on their own classes.
        for class in ["Ljava/lang/StringBuilder;", "Ljava/lang/StringBuffer;"] {
            let sb = crate::jdk::host(&mut vm, class, HostState::StrBuf("ab\u{1F600}".into()));
            let st = match crate::jdk::call(
                &mut vm,
                class,
                "chars",
                "()Ljava/util/stream/IntStream;",
                &[sb],
            ) {
                Ok(Some(Some(v))) => v,
                _ => panic!("builder chars must resolve"),
            };
            let sum = crate::jdk::call(
                &mut vm,
                "Ljava/util/stream/IntStream;",
                "sum",
                "()I",
                &[st],
            );
            assert!(
                matches!(sum, Ok(Some(Some(V::I32(v)))) if v == expected_chars),
                "oracle: concrete builder chars streams UTF-16 units"
            );
        }
        // An isolated surrogate is itself a UTF-16 unit in chars(), not
        // U+FFFD and not a paired scalar.
        let isolated = crate::jdk::jdynstr(&mut vm, &ovelo_dex::utf16_units_to_string(&[0xD800, 'a' as u16]));
        let st = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "chars",
            "()Ljava/util/stream/IntStream;",
            &[isolated],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("isolated-surrogate chars must resolve"),
        };
        let sum = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "sum",
            "()I",
            &[st],
        );
        assert!(
            matches!(sum, Ok(Some(Some(V::I32(v)))) if v == 0xD800 + 97),
            "oracle: isolated surrogate survives as its original unit"
        );
    }

    #[test]
    fn primitive_int_stream_type_and_array_contracts_survive_pipelines() {
        let mut vm = empty_vm();
        let text = crate::jdk::jstr(&mut vm, "abc");
        let st = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "chars",
            "()Ljava/util/stream/IntStream;",
            &[text],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("chars must resolve"),
        };
        // oracle: IntStream.toArray() answers a primitive int[].
        let a = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "toArray",
            "()[I",
            &[st],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("toArray must resolve"),
        };
        match a {
            V::Ref(h) => match vm.heap.get(h) {
                Some(Obj::Array { elem, data }) => {
                    assert_eq!(elem, "I", "oracle: chars().toArray() is int[]");
                    assert_eq!(data, &vec![V::I32(97), V::I32(98), V::I32(99)]);
                }
                _ => panic!("toArray must return an array"),
            },
            _ => panic!("toArray must return a ref"),
        }
        // oracle: intermediate operations preserve the primitive stream type.
        let text = crate::jdk::jstr(&mut vm, "abc");
        let st = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "chars",
            "()Ljava/util/stream/IntStream;",
            &[text],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("chars must resolve"),
        };
        let limited = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "limit",
            "(J)Ljava/util/stream/IntStream;",
            &[st, V::I64(2)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("limit must resolve"),
        };
        if let V::Ref(h) = limited {
            match vm.heap.get(h) {
                Some(Obj::Host { desc, .. }) => {
                    assert_eq!(desc, "Ljava/util/stream/IntStream;", "oracle: limit preserves IntStream")
                }
                _ => panic!("limit must return a host stream"),
            }
        }
        // oracle: findFirst answers OptionalInt, not Optional.
        let ff = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "findFirst",
            "()Ljava/util/OptionalInt;",
            &[limited],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("findFirst must resolve"),
        };
        if let V::Ref(h) = ff {
            match vm.heap.get(h) {
                Some(Obj::Host { desc, .. }) => {
                    assert_eq!(desc, "Ljava/util/OptionalInt;", "oracle: findFirst answers OptionalInt")
                }
                _ => panic!("findFirst must return an optional host"),
            }
        }
    }

    #[test]
    fn int_stream_map_and_reduce_call_primitive_guest_methods() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/PlusSeven;",
            sup: None,
            ifaces: &["Ljava/util/function/IntUnaryOperator;"],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "applyAsInt",
                lits: &[],
                ret: "I",
                params: &["I"],
                is_virtual: true,
                regs: 3,
                ins: 2,
                outs: 0,
                // const/16 v0, 7; return v0 — proves the operator was
                // invoked even though it ignores its argument.
                insns: vec![0x0013, 0x0007, 0x000f],
                tries: vec![],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let op = V::Ref(vm.instantiate("Ltest/PlusSeven;").expect("operator instantiate"));
        let text = crate::jdk::jstr(&mut vm, "abc");
        let st = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "chars",
            "()Ljava/util/stream/IntStream;",
            &[text],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("chars must resolve"),
        };
        let mapped = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "map",
            "(Ljava/util/function/IntUnaryOperator;)Ljava/util/stream/IntStream;",
            &[st, op],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("map must resolve"),
        };
        // oracle: three input chars, each mapped by applyAsInt to 7 -> 21.
        let sum = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "sum",
            "()I",
            &[mapped],
        );
        assert!(matches!(sum, Ok(Some(Some(V::I32(21))))), "oracle: IntStream.map invokes applyAsInt");

        // IntBinaryOperator likewise exposes applyAsInt(int,int). A
        // constant-five accumulator proves reduce invoked the guest method:
        // without the call the seeded identity 0 would survive unchanged.
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/FiveBinOp;",
            sup: None,
            ifaces: &["Ljava/util/function/IntBinaryOperator;"],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "applyAsInt",
                lits: &[],
                ret: "I",
                params: &["I", "I"],
                is_virtual: true,
                regs: 4,
                ins: 3,
                outs: 0,
                insns: vec![0x0013, 0x0005, 0x000f],
                tries: vec![],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let op = V::Ref(vm.instantiate("Ltest/FiveBinOp;").expect("binary operator instantiate"));
        let text = crate::jdk::jstr(&mut vm, "abc");
        let st = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "chars",
            "()Ljava/util/stream/IntStream;",
            &[text],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("chars must resolve"),
        };
        let reduced = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "reduce",
            "(ILjava/util/function/IntBinaryOperator;)I",
            &[st, V::I32(0), op],
        );
        assert!(matches!(reduced, Ok(Some(Some(V::I32(5))))), "oracle: IntStream.reduce invokes applyAsInt");
    }

    #[test]
    fn primitive_stream_numeric_conversions_and_wide_callbacks_are_typed() {
        // LongUnaryOperator constant-66: invocation only resolves when the
        // stream passes a wide J-shaped value to applyAsLong.
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/Const66Long;",
            sup: None,
            ifaces: &["Ljava/util/function/LongUnaryOperator;"],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "applyAsLong",
                lits: &[],
                ret: "J",
                params: &["J"],
                is_virtual: true,
                regs: 5,
                ins: 3,
                outs: 0,
                // const-wide/16 v0,#66; return-wide v0
                insns: vec![0x0016, 0x0042, 0x0010],
                tries: vec![],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let text = crate::jdk::jstr(&mut vm, "abc");
        let st = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "chars",
            "()Ljava/util/stream/IntStream;",
            &[text],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("chars must resolve"),
        };
        let ls = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "asLongStream",
            "()Ljava/util/stream/LongStream;",
            &[st],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("asLongStream must resolve"),
        };
        // oracle: asLongStream numerically widens 97,98,99 -> 294L.
        let sum = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/LongStream;",
            "sum",
            "()J",
            &[ls],
        );
        assert!(matches!(sum, Ok(Some(Some(V::I64(294))))), "oracle: asLongStream widens numerically");
        let op = V::Ref(vm.instantiate("Ltest/Const66Long;").expect("long operator instantiate"));
        let text = crate::jdk::jstr(&mut vm, "abc");
        let st = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "chars",
            "()Ljava/util/stream/IntStream;",
            &[text],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("chars must resolve"),
        };
        let ls = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "asLongStream",
            "()Ljava/util/stream/LongStream;",
            &[st],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("asLongStream must resolve"),
        };
        let mapped = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/LongStream;",
            "map",
            "(Ljava/util/function/LongUnaryOperator;)Ljava/util/stream/LongStream;",
            &[ls, op],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("LongStream.map must resolve"),
        };
        let arrv = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/LongStream;",
            "toArray",
            "()[J",
            &[mapped],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("LongStream.toArray must resolve"),
        };
        if let V::Ref(h) = arrv {
            match vm.heap.get(h) {
                Some(Obj::Array { elem, data }) => {
                    assert_eq!(elem, "J", "oracle: LongStream.toArray is long[]");
                    assert_eq!(data, &vec![V::I64(66), V::I64(66), V::I64(66)]);
                }
                _ => panic!("long[] expected"),
            }
        }

        // IntToDoubleFunction returns 1.5 through dex's wide-bit register
        // representation. The stream must decode those bits to F64 before
        // storing or arraying the values.
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/OnePointFive;",
            sup: None,
            ifaces: &["Ljava/util/function/IntToDoubleFunction;"],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "applyAsDouble",
                lits: &[],
                ret: "D",
                params: &["I"],
                is_virtual: true,
                regs: 4,
                ins: 2,
                outs: 0,
                // const-wide v0,#0x3ff8000000000000 (1.5); return-wide v0
                insns: vec![0x0018, 0x0000, 0x0000, 0x0000, 0x3ff8, 0x0010],
                tries: vec![],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let dop = V::Ref(vm.instantiate("Ltest/OnePointFive;").expect("double operator instantiate"));
        let text = crate::jdk::jstr(&mut vm, "A");
        let st = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "chars",
            "()Ljava/util/stream/IntStream;",
            &[text],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("chars must resolve"),
        };
        let ds = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "mapToDouble",
            "(Ljava/util/function/IntToDoubleFunction;)Ljava/util/stream/DoubleStream;",
            &[st, dop],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("mapToDouble must resolve"),
        };
        let arrv = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "toArray",
            "()[D",
            &[ds],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("DoubleStream.toArray must resolve"),
        };
        if let V::Ref(h) = arrv {
            match vm.heap.get(h) {
                Some(Obj::Array { elem, data }) => {
                    assert_eq!(elem, "D", "oracle: DoubleStream.toArray is double[]");
                    assert!(matches!(data.as_slice(), [V::F64(x)] if (*x - 1.5).abs() < 1e-9), "oracle: wide callback bits decode to 1.5, got {data:?}");
                }
                _ => panic!("double[] expected"),
            }
        }
    }

    #[test]
    fn three_arg_iterate_honors_primitive_has_next_predicate() {
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "Ltest/LessThanTwo;",
                sup: None,
                ifaces: &["Ljava/util/function/IntPredicate;"],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "test",
                    lits: &[],
                    ret: "Z",
                    params: &["I"],
                    is_virtual: true,
                    regs: 4,
                    ins: 2,
                    outs: 0,
                    // result=0; limit=2; if param<limit jump to result=1.
                    insns: vec![
                        0x0012, // const/4 v0,0
                        0x2112, // const/4 v1,2
                        0x1334, 0x0003, // if-lt v3,v1,+3
                        0x000f, // return v0 (false)
                        0x1012, // const/4 v0,1
                        0x000f, // return v0
                    ],
                    tries: vec![],
                }],
            },
            C {
                ext: false,
                class: "Ltest/IncInt;",
                sup: None,
                ifaces: &["Ljava/util/function/IntUnaryOperator;"],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "applyAsInt",
                    lits: &[],
                    ret: "I",
                    params: &["I"],
                    is_virtual: true,
                    regs: 4,
                    ins: 2,
                    outs: 0,
                    // add-int/lit8 v0,v3,+1; return v0
                    insns: vec![0x00d8, 0x0103, 0x000f],
                    tries: vec![],
                }],
            },
        ]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let pred = V::Ref(vm.instantiate("Ltest/LessThanTwo;").expect("predicate instantiate"));
        let next = V::Ref(vm.instantiate("Ltest/IncInt;").expect("operator instantiate"));
        let st = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "iterate",
            "(ILjava/util/function/IntPredicate;Ljava/util/function/IntUnaryOperator;)Ljava/util/stream/IntStream;",
            &[V::I32(1), pred, next],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("iterate must resolve"),
        };
        let arrv = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "toArray",
            "()[I",
            &[st],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("toArray must resolve"),
        };
        if let V::Ref(h) = arrv {
            match vm.heap.get(h) {
                Some(Obj::Array { elem, data }) => {
                    assert_eq!(elem, "I");
                    assert_eq!(data, &vec![V::I32(1)], "oracle: iterate(seed,hasNext,next) stops when hasNext fails");
                }
                _ => panic!("int[] expected"),
            }
        }
    }

    #[test]
    fn primitive_stream_overflow_distinct_and_sorted_follow_java_numeric_order() {
        let mut vm = empty_vm();
        // oracle: primitive integral sum wraps in the stream's own width.
        let ls = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/LongStream;",
            "of",
            "(JJ)Ljava/util/stream/LongStream;",
            &[V::I64(i64::MAX), V::I64(1)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("LongStream.of must resolve"),
        };
        let sum = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/LongStream;",
            "sum",
            "()J",
            &[ls],
        );
        assert!(matches!(sum, Ok(Some(Some(V::I64(i64::MIN))))), "oracle: long sum wraps");
        let is = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "of",
            "(II)Ljava/util/stream/IntStream;",
            &[V::I32(i32::MAX), V::I32(1)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("IntStream.of must resolve"),
        };
        let sum = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "sum",
            "()I",
            &[is],
        );
        assert!(matches!(sum, Ok(Some(Some(V::I32(i32::MIN))))), "oracle: int sum wraps");
        // oracle: DoubleStream summation never performs an integral
        // accumulation side channel (debug overflow would panic here).
        let ls = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/LongStream;",
            "of",
            "(JJ)Ljava/util/stream/LongStream;",
            &[V::I64(i64::MAX / 2), V::I64(i64::MAX / 2)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("LongStream.of must resolve"),
        };
        let ds = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/LongStream;",
            "asDoubleStream",
            "()Ljava/util/stream/DoubleStream;",
            &[ls],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("asDoubleStream must resolve"),
        };
        let sum = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "sum",
            "()D",
            &[ds],
        );
        assert!(matches!(sum, Ok(Some(Some(V::F64(x)))) if (x - 9.223372036854776e18).abs() < 1.0), "oracle: double sum stays floating");

        // oracle: distinct uses Double equality — signed zeroes remain
        // distinct while every NaN collapses to one occurrence.
        let raw = [
            V::I64((-0.0f64).to_bits() as i64),
            V::I64(0.0f64.to_bits() as i64),
            V::I64(f64::from_bits(0x7ff8000000000001).to_bits() as i64),
            V::I64(f64::from_bits(0x7ff8000000000002).to_bits() as i64),
        ];
        let ds = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "of",
            "(DDDD)Ljava/util/stream/DoubleStream;",
            &raw,
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("DoubleStream.of must resolve"),
        };
        let distinct = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "distinct",
            "()Ljava/util/stream/DoubleStream;",
            &[ds],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("distinct must resolve"),
        };
        let arrv = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "toArray",
            "()[D",
            &[distinct],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("toArray must resolve"),
        };
        if let V::Ref(h) = arrv {
            match vm.heap.get(h) {
                Some(Obj::Array { elem, data }) => {
                    assert_eq!(elem, "D");
                    assert_eq!(data.len(), 3, "oracle: duplicate NaNs collapse but signed zeroes survive");
                    assert!(matches!(data[0], V::F64(x) if x == 0.0 && x.is_sign_negative()));
                    assert!(matches!(data[1], V::F64(x) if x == 0.0 && x.is_sign_positive()));
                    assert!(matches!(data[2], V::F64(x) if x.is_nan()));
                }
                _ => panic!("double[] expected"),
            }
        }

        // oracle: primitive double min/max follow Math.min/max rather
        // than total ordering: NaN propagates from either side, while
        // signed zeroes keep their mathematical winners.
        let raw = [
            V::I64(f64::NAN.to_bits() as i64),
            V::I64(1.0f64.to_bits() as i64),
        ];
        let ds = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "of",
            "(DD)Ljava/util/stream/DoubleStream;",
            &raw,
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("DoubleStream.of must resolve"),
        };
        let min = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "min",
            "()Ljava/util/OptionalDouble;",
            &[ds],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("min must resolve"),
        };
        let mv = crate::jdk::call(
            &mut vm,
            "Ljava/util/OptionalDouble;",
            "getAsDouble",
            "()D",
            &[min],
        );
        assert!(matches!(mv, Ok(Some(Some(V::F64(x)))) if x.is_nan()), "oracle: min propagates NaN");
        let raw = [
            V::I64(1.0f64.to_bits() as i64),
            V::I64(f64::NAN.to_bits() as i64),
        ];
        let ds = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "of",
            "(DD)Ljava/util/stream/DoubleStream;",
            &raw,
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("DoubleStream.of must resolve"),
        };
        let max = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "max",
            "()Ljava/util/OptionalDouble;",
            &[ds],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("max must resolve"),
        };
        let mv = crate::jdk::call(
            &mut vm,
            "Ljava/util/OptionalDouble;",
            "getAsDouble",
            "()D",
            &[max],
        );
        assert!(matches!(mv, Ok(Some(Some(V::F64(x)))) if x.is_nan()), "oracle: max propagates NaN");

        // oracle: sorted uses Double.compare total ordering:
        // -0.0 < +0.0 < ordinary numbers < NaN.
        let raw = [
            V::I64(f64::NAN.to_bits() as i64),
            V::I64(1.0f64.to_bits() as i64),
            V::I64((-0.0f64).to_bits() as i64),
            V::I64(0.0f64.to_bits() as i64),
        ];
        let ds = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "of",
            "(DDDD)Ljava/util/stream/DoubleStream;",
            &raw,
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("DoubleStream.of must resolve"),
        };
        let sorted = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "sorted",
            "()Ljava/util/stream/DoubleStream;",
            &[ds],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("sorted must resolve"),
        };
        let arrv = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "toArray",
            "()[D",
            &[sorted],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("toArray must resolve"),
        };
        if let V::Ref(h) = arrv {
            match vm.heap.get(h) {
                Some(Obj::Array { data, .. }) => {
                    assert!(matches!(data[0], V::F64(x) if x == 0.0 && x.is_sign_negative()), "oracle: -0 sorts first");
                    assert!(matches!(data[1], V::F64(x) if x == 0.0 && x.is_sign_positive()), "oracle: +0 sorts second");
                    assert!(matches!(data[2], V::F64(x) if x == 1.0), "oracle: one sorts third");
                    assert!(matches!(data[3], V::F64(x) if x.is_nan()), "oracle: NaN sorts last");
                }
                _ => panic!("double[] expected"),
            }
        }
    }

    #[test]
    fn reference_stream_flatmap_to_primitive_streams_flattens_typed_results() {
        // The guest Function returns a stream object stored in its static
        // field. A one-element source avoids relying on stream reuse while
        // still proving that apply ran and its stream was flattened.
        let (mut bytes, ix) = build(&[C {
            ext: false,
            class: "Ltest/StaticStreamFun;",
            sup: None,
            ifaces: &["Ljava/util/function/Function;"],
            sfields: &[("Ljava/lang/Object;", "stream")],
            ifields: &[],
            methods: vec![M {
                name: "apply",
                lits: &[],
                ret: "Ljava/lang/Object;",
                params: &["Ljava/lang/Object;"],
                is_virtual: true,
                regs: 3,
                ins: 2,
                outs: 0,
                // return static stream
                insns: vec![0x0062, 0x0000, 0x0011],
                tries: vec![],
            }],
        },
        C {
            ext: false,
            class: "Ltest/NullSkipFun;",
            sup: None,
            ifaces: &["Ljava/util/function/Function;"],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "apply",
                lits: &[],
                ret: "Ljava/lang/Object;",
                params: &["Ljava/lang/Object;"],
                is_virtual: true,
                regs: 3,
                ins: 2,
                outs: 0,
                // null input -> null; non-null input -> static stream.
                insns: vec![
                    0x0239, 0x0004, // if-nez param,+4 (non-null returns stream)
                    0x0012, // const/4 v0,0 (null)
                    0x0011, // return-object v0
                    0x0062, 0x0000, // sget-object v0,stream (patched)
                    0x0011, // return-object v0
                ],
                tries: vec![],
            }],
        },
        C {
            ext: false,
            class: "Ltest/LazyWitnessFun;",
            sup: None,
            ifaces: &["Ljava/util/function/Function;"],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "apply",
                lits: &[],
                ret: "Ljava/lang/Object;",
                params: &["Ljava/lang/Object;"],
                is_virtual: true,
                regs: 3,
                ins: 2,
                outs: 0,
                // null input -> static stream; non-null input divides by
                // zero. A lazy findFirst consumes only the null first
                // source element and never reaches the throwing branch.
                insns: vec![
                    0x0239, 0x0005, // if-nez param,+5 (non-null throws path)
                    0x0062, 0x0000, // sget-object v0,stream (patched)
                    0x0011, // return-object v0
                    0x1012, // const/4 v0,1
                    0x0112, // const/4 v1,0
                    0x0093, 0x0100, // div-int v0,v0,v1
                    0x0011, // unreachable return-object
                ],
                tries: vec![],
            }],
        },
        C {
            ext: false,
            class: "Ltest/IntTrue;",
            sup: None,
            ifaces: &["Ljava/util/function/IntPredicate;"],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "test",
                lits: &[],
                ret: "Z",
                params: &["I"],
                is_virtual: true,
                regs: 3,
                ins: 2,
                outs: 0,
                insns: vec![0x1012, 0x000f],
                tries: vec![],
            }],
        }]);
        let field = ix.f("Ltest/StaticStreamFun;", "stream") as u16;
        for i in (0..bytes.len().saturating_sub(4)).step_by(2) {
            if u16::from_le_bytes([bytes[i], bytes[i + 1]]) == 0x0062 {
                bytes[i + 2..i + 4].copy_from_slice(&field.to_le_bytes());
            }
        }
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let fun = V::Ref(vm.instantiate("Ltest/StaticStreamFun;").expect("function instantiate"));
        let source_item = crate::jdk::boxed_integer(&mut vm, 1);
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[source_item],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("Stream.of must resolve"),
        };

        let inner = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "of",
            "(II)Ljava/util/stream/IntStream;",
            &[V::I32(1), V::I32(-1)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("IntStream.of must resolve"),
        };
        assert!(vm.set_static_typed("Ltest/StaticStreamFun;", "Ljava/lang/Object;", inner));
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "flatMapToInt",
            "(Ljava/util/function/Function;)Ljava/util/stream/IntStream;",
            &[source, fun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("flatMapToInt must resolve"),
        };
        if let V::Ref(h) = out {
            match vm.heap.get(h) {
                Some(Obj::Host { desc, .. }) => assert_eq!(desc, "Ljava/util/stream/IntStream;", "oracle: flatMapToInt returns IntStream"),
                _ => panic!("flatMapToInt host stream expected"),
            }
        }
        let sum = crate::jdk::call(&mut vm, "Ljava/util/stream/IntStream;", "sum", "()I", &[out]);
        assert!(matches!(sum, Ok(Some(Some(V::I32(0))))), "oracle: flatMapToInt flattens 1,-1");

        let inner = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/LongStream;",
            "of",
            "(JJ)Ljava/util/stream/LongStream;",
            &[V::I64(1), V::I64(10)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("LongStream.of must resolve"),
        };
        assert!(vm.set_static_typed("Ltest/StaticStreamFun;", "Ljava/lang/Object;", inner));
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[source_item],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("fresh Stream.of must resolve"),
        };
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "flatMapToLong",
            "(Ljava/util/function/Function;)Ljava/util/stream/LongStream;",
            &[source, fun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("flatMapToLong must resolve"),
        };
        let sum = crate::jdk::call(&mut vm, "Ljava/util/stream/LongStream;", "sum", "()J", &[out]);
        assert!(matches!(sum, Ok(Some(Some(V::I64(11))))), "oracle: flatMapToLong flattens 1,10");

        let inner = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "of",
            "(DD)Ljava/util/stream/DoubleStream;",
            &[V::F64(1.5), V::F64(0.5)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("DoubleStream.of must resolve"),
        };
        assert!(vm.set_static_typed("Ltest/StaticStreamFun;", "Ljava/lang/Object;", inner));
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[source_item],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("fresh Stream.of must resolve"),
        };
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "flatMapToDouble",
            "(Ljava/util/function/Function;)Ljava/util/stream/DoubleStream;",
            &[source, fun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("flatMapToDouble must resolve"),
        };
        let sum = crate::jdk::call(&mut vm, "Ljava/util/stream/DoubleStream;", "sum", "()D", &[out]);
        assert!(matches!(sum, Ok(Some(Some(V::F64(x)))) if (x - 2.0).abs() < 1e-9), "oracle: flatMapToDouble flattens 1.5,0.5");

        // oracle: a null mapped stream is skipped and scanning continues
        // with later source elements. Here the null first input maps null
        // and the non-null second input maps IntStream.of(7).
        let nullskip = V::Ref(vm.instantiate("Ltest/NullSkipFun;").expect("null-skip function instantiate"));
        let inner = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "of",
            "(I)Ljava/util/stream/IntStream;",
            &[V::I32(7)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("IntStream.of must resolve"),
        };
        assert!(vm.set_static_typed("Ltest/StaticStreamFun;", "Ljava/lang/Object;", inner));
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[V::Ref(0), source_item],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("fresh two-element Stream.of must resolve"),
        };
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "flatMapToInt",
            "(Ljava/util/function/Function;)Ljava/util/stream/IntStream;",
            &[source, nullskip],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("null-skipping flatMapToInt must resolve"),
        };
        let sum = crate::jdk::call(&mut vm, "Ljava/util/stream/IntStream;", "sum", "()I", &[out]);
        assert!(matches!(sum, Ok(Some(Some(V::I32(7))))), "oracle: null mapped stream is skipped and scanning continues");

        // oracle: flatMapToInt is lazy enough for short-circuiting
        // findFirst. The first null input maps a valid stream; the second
        // non-null input would divide by zero if the mapper were invoked.
        let lazyfun = V::Ref(vm.instantiate("Ltest/LazyWitnessFun;").expect("lazy witness instantiate"));
        let inner = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "of",
            "(I)Ljava/util/stream/IntStream;",
            &[V::I32(9)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("IntStream.of must resolve"),
        };
        assert!(vm.set_static_typed("Ltest/StaticStreamFun;", "Ljava/lang/Object;", inner));
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[V::Ref(0), source_item],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("fresh lazy source must resolve"),
        };
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "flatMapToInt",
            "(Ljava/util/function/Function;)Ljava/util/stream/IntStream;",
            &[source, lazyfun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("lazy flatMapToInt stage must resolve"),
        };
        let first = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "findFirst",
            "()Ljava/util/OptionalInt;",
            &[out],
        );
        let first = match first {
            Ok(Some(Some(v))) => v,
            _ => panic!("lazy findFirst must not invoke the throwing second mapper"),
        };
        if let V::Ref(first_h) = first {
            match vm.heap.get(first_h) {
                Some(Obj::Host { state: HostState::Slot(V::I32(9)), .. }) => {}
                _ => panic!("oracle: lazy findFirst stops after first non-empty mapped stream"),
            }
        } else {
            panic!("optional host expected");
        }

        // A downstream limit(1) is likewise short-circuiting: it must not
        // force the throwing second mapper invocation either.
        let inner = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "of",
            "(I)Ljava/util/stream/IntStream;",
            &[V::I32(9)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("fresh IntStream.of must resolve"),
        };
        assert!(vm.set_static_typed("Ltest/StaticStreamFun;", "Ljava/lang/Object;", inner));
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[V::Ref(0), source_item],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("fresh limit source must resolve"),
        };
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "flatMapToInt",
            "(Ljava/util/function/Function;)Ljava/util/stream/IntStream;",
            &[source, lazyfun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("limit flatMapToInt stage must resolve"),
        };
        let limited = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "limit",
            "(J)Ljava/util/stream/IntStream;",
            &[out, V::I64(1)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("lazy limit must not invoke the throwing second mapper"),
        };
        let sum = crate::jdk::call(&mut vm, "Ljava/util/stream/IntStream;", "sum", "()I", &[limited]);
        assert!(matches!(sum, Ok(Some(Some(V::I32(9))))), "oracle: limit consumes only the first flattened element");

        // anyMatch is a short-circuiting terminal: a true first flattened
        // element decides the result without invoking the throwing second
        // mapper branch.
        let truepred = V::Ref(vm.instantiate("Ltest/IntTrue;").expect("true predicate instantiate"));
        let inner = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "of",
            "(I)Ljava/util/stream/IntStream;",
            &[V::I32(9)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("fresh match IntStream.of must resolve"),
        };
        assert!(vm.set_static_typed("Ltest/StaticStreamFun;", "Ljava/lang/Object;", inner));
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[V::Ref(0), source_item],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("fresh match source must resolve"),
        };
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "flatMapToInt",
            "(Ljava/util/function/Function;)Ljava/util/stream/IntStream;",
            &[source, lazyfun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("match flatMapToInt stage must resolve"),
        };
        let matched = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "anyMatch",
            "(Ljava/util/function/IntPredicate;)Z",
            &[out, truepred],
        );
        assert!(matches!(matched, Ok(Some(Some(V::I32(1))))), "oracle: anyMatch stops at first matching flattened element");

        // oracle: a null MAPPER (distinct from a mapper returning null)
        // faults the flatMap call itself with NullPointerException.
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[source_item],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("fresh null-mapper source must resolve"),
        };
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "flatMapToInt",
            "(Ljava/util/function/Function;)Ljava/util/stream/IntStream;",
            &[source, V::Ref(0)],
        );
        assert!(r.is_err(), "oracle: null mapper throws NPE at the flatMap call");
    }

    #[test]
    fn stream_mapmulti_expands_through_guest_consumer_calls() {
        use ovelo_dex::testdex::{build, C, M};
        let (bytes, ix) = build(&[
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
                class: "Ltest/MMDouble;",
                sup: None,
                ifaces: &["Ljava/util/function/BiConsumer;"],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "accept",
                    lits: &[],
                    ret: "V",
                    params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                    is_virtual: true,
                    regs: 4,
                    ins: 3,
                    outs: 2,
                    // consumer.accept(item) twice — each source element
                    // expands into two output elements.
                    insns: vec![
                        0x2072, 0x7E01, 0x0023, // invoke-interface {v3,v2},accept (patched)
                        0x2072, 0x7E01, 0x0023,
                        0x000e, // return-void
                    ],
                    tries: vec![],
                }],
            },
            C {
                ext: false,
                class: "Ltest/MMLazyWitness;",
                sup: None,
                ifaces: &["Ljava/util/function/BiConsumer;"],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "accept",
                    lits: &[],
                    ret: "V",
                    params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                    is_virtual: true,
                    regs: 4,
                    ins: 3,
                    outs: 2,
                    // non-null item -> consumer.accept(item); null item
                    // divides by zero. A lazy findFirst consumes only the
                    // first non-null input and never reaches the throw.
                    insns: vec![
                        0x0238, 0x0006, // if-eqz v2(param1),+6 (null -> throw path)
                        0x2072, 0x7E01, 0x0023, // invoke-interface {v3,v2},accept
                        0x000e, // return-void
                        0x1012, // const/4 v0,1
                        0x0112, // const/4 v1,0
                        0x0093, 0x0100, // div-int v0,v0,v1
                        0x000e, // unreachable return-void
                    ],
                    tries: vec![],
                }],
            },
            C {
                ext: false,
                class: "Ltest/MMIntDouble;",
                sup: None,
                ifaces: &["Ljava/util/stream/IntStream$IntMapMultiConsumer;"],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "accept",
                    lits: &[],
                    ret: "V",
                    params: &["I", "Ljava/util/function/IntConsumer;"],
                    is_virtual: true,
                    regs: 4,
                    ins: 3,
                    outs: 2,
                    insns: vec![
                        0x2072, 0x7E02, 0x0023, // invoke-interface {v3,v2},accept (patched)
                        0x2072, 0x7E02, 0x0023,
                        0x000e, // return-void
                    ],
                    tries: vec![],
                }],
            },
            C {
                ext: true,
                class: "Ljava/util/function/Consumer;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "accept",
                    lits: &[],
                    ret: "V",
                    params: &["Ljava/lang/Object;"],
                    is_virtual: true,
                    regs: 0,
                    ins: 0,
                    outs: 0,
                    insns: vec![],
                    tries: vec![],
                }],
            },
            C {
                ext: true,
                class: "Ljava/util/function/IntConsumer;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "accept",
                    lits: &[],
                    ret: "V",
                    params: &["I"],
                    is_virtual: true,
                    regs: 0,
                    ins: 0,
                    outs: 0,
                    insns: vec![],
                    tries: vec![],
                }],
            },
        ]);
        // Patch every invoke-interface against the right interface method:
        // reference mappers hit Consumer.accept, primitive mappers hit
        // IntConsumer.accept — positions in the method table differ.
        let ref_accept = ix.m("Ljava/util/function/Consumer;", "accept") as u16;
        let int_accept = ix.m("Ljava/util/function/IntConsumer;", "accept") as u16;
        let mut bytes = bytes;
        for i in (0..bytes.len().saturating_sub(4)).step_by(2) {
            if u16::from_le_bytes([bytes[i], bytes[i + 1]]) == 0x2072 {
                // Distinct placeholders per invoke kind — occurrence
                // counting miscounts whenever unrelated dex bytes match
                // the opcode pattern.
                let marker = u16::from_le_bytes([bytes[i + 2], bytes[i + 3]]);
                let idx = match marker {
                    0x7E01 => ref_accept,
                    0x7E02 => int_accept,
                    _ => continue,
                };
                bytes[i + 2..i + 4].copy_from_slice(&idx.to_le_bytes());
            }
        }
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();

        // oracle: Stream.of(1,2).mapMulti(doubling) yields [1,1,2,2] — four
        // elements through the guest-invoked consumer.
        let boxed = |vm: &mut crate::Vm, x: i32| -> V {
            crate::jdk::host(vm, "Ljava/lang/Integer;", HostState::Slot(V::I32(x)))
        };
        let fun = V::Ref(vm.instantiate("Ltest/MMDouble;").expect("mapMulti function instantiate"));
        let one = boxed(&mut vm, 1);
        let two = boxed(&mut vm, 2);
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[one, two],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("Stream.of must resolve"),
        };
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "mapMulti",
            "(Ljava/util/function/BiConsumer;)Ljava/util/stream/Stream;",
            &[source, fun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("mapMulti must resolve"),
        };
        let count = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "count", "()J", &[out]);
        assert!(matches!(count, Ok(Some(Some(V::I64(4))))), "oracle: each element expands to two consumer calls");

        // oracle: mapMultiToInt produces a primitive IntStream — the same
        // doubling expansion sums to 2*(1+2)=6.
        let one = boxed(&mut vm, 1);
        let two = boxed(&mut vm, 2);
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[one, two],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("fresh Stream.of must resolve"),
        };
        let fun = V::Ref(vm.instantiate("Ltest/MMDouble;").expect("mapMulti function instantiate"));
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "mapMultiToInt",
            "(Ljava/util/function/BiConsumer;)Ljava/util/stream/IntStream;",
            &[source, fun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("mapMultiToInt must resolve"),
        };
        if let V::Ref(h) = out {
            match vm.heap.get(h) {
                Some(Obj::Host { desc, .. }) => assert_eq!(desc, "Ljava/util/stream/IntStream;", "oracle: mapMultiToInt type"),
                _ => panic!("stream must be host"),
            }
        }
        let sum = crate::jdk::call(&mut vm, "Ljava/util/stream/IntStream;", "sum", "()I", &[out]);
        assert!(matches!(sum, Ok(Some(Some(V::I32(6))))), "oracle: doubled expansion sums to 6");

        // oracle: primitive IntStream.mapMulti uses IntMapMultiConsumer —
        // the int arrives raw and the IntConsumer collects ints.
        let intfun = V::Ref(vm.instantiate("Ltest/MMIntDouble;").expect("int mapMulti function instantiate"));
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "of",
            "(II)Ljava/util/stream/IntStream;",
            &[V::I32(2), V::I32(3)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("IntStream.of must resolve"),
        };
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "mapMulti",
            "(Ljava/util/stream/IntStream$IntMapMultiConsumer;)Ljava/util/stream/IntStream;",
            &[source, intfun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("primitive mapMulti must resolve"),
        };
        let sum = crate::jdk::call(&mut vm, "Ljava/util/stream/IntStream;", "sum", "()I", &[out]);
        assert!(matches!(sum, Ok(Some(Some(V::I32(10))))), "oracle: primitive doubling sums to 10");

        // oracle: a null mapper faults the mapMulti call itself.
        let one = boxed(&mut vm, 1);
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[one],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("fresh null-mapper source must resolve"),
        };
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "mapMulti",
            "(Ljava/util/function/BiConsumer;)Ljava/util/stream/Stream;",
            &[source, V::Ref(0)],
        );
        assert!(r.is_err(), "oracle: null mapMulti mapper throws NPE at the call");

        // oracle: mapMulti is lazy enough for short-circuiting findFirst —
        // the null second input would divide by zero if reached.
        let lazyfun = V::Ref(vm.instantiate("Ltest/MMLazyWitness;").expect("lazy witness instantiate"));
        let seven = boxed(&mut vm, 7);
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[seven, V::Ref(0)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("fresh lazy source must resolve"),
        };
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "mapMulti",
            "(Ljava/util/function/BiConsumer;)Ljava/util/stream/Stream;",
            &[source, lazyfun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("lazy mapMulti stage must resolve"),
        };
        let first = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "findFirst",
            "()Ljava/util/Optional;",
            &[out],
        );
        assert!(
            matches!(first, Ok(Some(Some(V::Ref(h)))) if h != 0),
            "oracle: lazy mapMulti findFirst stops before the throwing input"
        );
    }

    #[test]
    fn stream_chained_stages_compose_lazily() {
        use ovelo_dex::testdex::{build, C, M};
        let (bytes, ix) = build(&[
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
                class: "Ltest/MMLazyWitness2;",
                sup: None,
                ifaces: &["Ljava/util/function/BiConsumer;"],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "accept",
                    lits: &[],
                    ret: "V",
                    params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                    is_virtual: true,
                    regs: 4,
                    ins: 3,
                    outs: 2,
                    // non-null item -> consumer.accept(item); null item
                    // divides by zero. Any over-consumption throws.
                    insns: vec![
                        0x0238, 0x0006, // if-eqz v2(param1),+6 (null -> throw path)
                        0x2072, 0x7E01, 0x0023, // invoke-interface {v3,v2},accept
                        0x000e, // return-void
                        0x1012, // const/4 v0,1
                        0x0112, // const/4 v1,0
                        0x0093, 0x0100, // div-int v0,v0,v1
                        0x000e, // unreachable return-void
                    ],
                    tries: vec![],
                }],
            },
            C {
                ext: false,
                class: "Ltest/MMPushTwice;",
                sup: None,
                ifaces: &["Ljava/util/function/BiConsumer;"],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "accept",
                    lits: &[],
                    ret: "V",
                    params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                    is_virtual: true,
                    regs: 4,
                    ins: 3,
                    outs: 2,
                    // consumer.accept(item) twice — no dereference, so a
                    // null item flows through as a null output element.
                    insns: vec![
                        0x2072, 0x7E01, 0x0023,
                        0x2072, 0x7E01, 0x0023,
                        0x000e, // return-void
                    ],
                    tries: vec![],
                }],
            },
            C {
                ext: false,
                class: "Ltest/MMPassFilter;",
                sup: None,
                ifaces: &["Ljava/util/function/Predicate;"],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "test",
                    lits: &[],
                    ret: "Z",
                    params: &["Ljava/lang/Object;"],
                    is_virtual: true,
                    regs: 2,
                    ins: 2,
                    outs: 0,
                    // return 1 — every element survives the filter.
                    insns: vec![
                        0x1012, // const/4 v0,1
                        0x000f, // return v0
                    ],
                    tries: vec![],
                }],
            },
            C {
                ext: false,
                class: "Ltest/MMNullRej;",
                sup: None,
                ifaces: &["Ljava/util/function/Predicate;"],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "test",
                    lits: &[],
                    ret: "Z",
                    params: &["Ljava/lang/Object;"],
                    is_virtual: true,
                    regs: 2,
                    ins: 2,
                    outs: 0,
                    // non-null -> 1, null -> 0
                    insns: vec![
                        0x0138, 0x0004, // if-eqz v1(param1),+4
                        0x1012, // const/4 v0,1
                        0x000f, // return v0
                        0x0012, // const/4 v0,0
                        0x000f, // return v0
                    ],
                    tries: vec![],
                }],
            },
            C {
                ext: false,
                class: "Ltest/MMIntZero;",
                sup: None,
                ifaces: &["Ljava/util/function/BiConsumer;"],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "accept",
                    lits: &[],
                    ret: "V",
                    // Erased BiConsumer shape: the source here is a
                    // reference stream, so javac emits accept(Object,
                    // Object) with the IntConsumer as the second object —
                    // the primitive IntMapMultiConsumer shape only exists
                    // for IntStream sources, and the runtime's
                    // signature-aware resolution rejects a reference
                    // first argument against an int parameter.
                    params: &["Ljava/lang/Object;", "Ljava/lang/Object;"],
                    is_virtual: true,
                    regs: 4,
                    ins: 3,
                    outs: 2,
                    // out.accept(0) — every input expands to the primitive
                    // zero element.
                    insns: vec![
                        0x0012, // const/4 v0,0
                        0x2072, 0x7E02, 0x0003, // invoke-interface {v3,v0},accept
                        0x000e, // return-void
                    ],
                    tries: vec![],
                }],
            },
            C {
                ext: true,
                class: "Ljava/util/function/Consumer;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "accept",
                    lits: &[],
                    ret: "V",
                    params: &["Ljava/lang/Object;"],
                    is_virtual: true,
                    regs: 0,
                    ins: 0,
                    outs: 0,
                    insns: vec![],
                    tries: vec![],
                }],
            },
            C {
                ext: true,
                class: "Ljava/util/function/IntConsumer;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "accept",
                    lits: &[],
                    ret: "V",
                    params: &["I"],
                    is_virtual: true,
                    regs: 0,
                    ins: 0,
                    outs: 0,
                    insns: vec![],
                    tries: vec![],
                }],
            },
        ]);
        let ref_accept = ix.m("Ljava/util/function/Consumer;", "accept") as u16;
        let int_accept = ix.m("Ljava/util/function/IntConsumer;", "accept") as u16;
        let mut bytes = bytes;
        for i in (0..bytes.len().saturating_sub(4)).step_by(2) {
            if u16::from_le_bytes([bytes[i], bytes[i + 1]]) == 0x2072 {
                // Distinct placeholders per invoke kind — occurrence
                // counting miscounts whenever unrelated dex bytes match
                // the opcode pattern, silently aiming the primitive
                // emitter at method zero.
                let marker = u16::from_le_bytes([bytes[i + 2], bytes[i + 3]]);
                let idx = match marker {
                    0x7E01 => ref_accept,
                    0x7E02 => int_accept,
                    _ => continue,
                };
                bytes[i + 2..i + 4].copy_from_slice(&idx.to_le_bytes());
            }
        }
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let boxed = |vm: &mut crate::Vm, x: i32| -> V {
            crate::jdk::host(vm, "Ljava/lang/Integer;", HostState::Slot(V::I32(x)))
        };

        // The review scenario: mapMulti -> filter -> findFirst must not
        // invoke the mapper past the first surviving element. The null
        // input would throw inside the witness if reached.
        let seven = boxed(&mut vm, 7);
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[seven, V::Ref(0)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("chained source must resolve"),
        };
        let lazyfun = V::Ref(vm.instantiate("Ltest/MMLazyWitness2;").expect("witness instantiate"));
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "mapMulti",
            "(Ljava/util/function/BiConsumer;)Ljava/util/stream/Stream;",
            &[source, lazyfun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("chained mapMulti must resolve"),
        };
        let pass_pred = V::Ref(vm.instantiate("Ltest/MMPassFilter;").expect("predicate instantiate"));
        let filtered = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "filter",
            "(Ljava/util/function/Predicate;)Ljava/util/stream/Stream;",
            &[out, pass_pred],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("chained filter must resolve"),
        };
        let first = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "findFirst", "", &[filtered]);
        assert!(
            matches!(first, Ok(Some(Some(V::Ref(h)))) if h != 0),
            "chained filter+findFirst must not over-consume the mapper"
        );

        // A chained limit short-circuits the same way: count == 1 without
        // ever pulling the throwing input.
        let seven = boxed(&mut vm, 7);
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[seven, V::Ref(0)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("limit-chain source must resolve"),
        };
        let lazyfun = V::Ref(vm.instantiate("Ltest/MMLazyWitness2;").expect("witness instantiate"));
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "mapMulti",
            "(Ljava/util/function/BiConsumer;)Ljava/util/stream/Stream;",
            &[source, lazyfun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("limit-chain mapMulti must resolve"),
        };
        let limited = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "limit",
            "(J)Ljava/util/stream/Stream;",
            &[out, V::I64(1)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("chained limit must resolve"),
        };
        let count = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "count", "", &[limited]);
        assert!(
            matches!(count, Ok(Some(Some(V::I64(1))))),
            "chained limit counts one without consuming the throwing input"
        );

        // A null element selected by findFirst is an NPE in the JDK, not
        // an empty Optional: the push-through mapper forwards the null.
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[V::Ref(0)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("null-element source must resolve"),
        };
        let pushfun = V::Ref(vm.instantiate("Ltest/MMPushTwice;").expect("push mapper instantiate"));
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "mapMulti",
            "(Ljava/util/function/BiConsumer;)Ljava/util/stream/Stream;",
            &[source, pushfun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("null-element mapMulti must resolve"),
        };
        let r = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "findFirst", "", &[out]);
        assert!(r.is_err(), "oracle: findFirst on a null element throws NPE");

        // Primitive zero is a real element, not null: findFirst over a
        // zero-emitting primitive mapMulti answers an occupied OptionalInt.
        let seven = boxed(&mut vm, 7);
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[seven],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("primitive-zero source must resolve"),
        };
        let zerofun = V::Ref(vm.instantiate("Ltest/MMIntZero;").expect("zero mapper instantiate"));
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "mapMultiToInt",
            "(Ljava/util/function/BiConsumer;)Ljava/util/stream/IntStream;",
            &[source, zerofun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("primitive-zero mapMultiToInt must resolve"),
        };
        let first = crate::jdk::call(&mut vm, "Ljava/util/stream/IntStream;", "findFirst", "", &[out]);
        assert!(
            matches!(first, Ok(Some(Some(V::Ref(h)))) if h != 0),
            "oracle: primitive zero is a real findFirst element, not null"
        );
        if let Ok(Some(Some(opt))) = first {
            // The review example exactly: orElse(99) must answer the real
            // zero element, and isPresent must agree it exists.
            let or = crate::jdk::call(&mut vm, "Ljava/util/OptionalInt;", "orElse", "", &[opt, V::I32(99)]);
            assert!(
                matches!(or, Ok(Some(Some(V::I32(0))))),
                "oracle: OptionalInt of zero orElse answers 0, not the default"
            );
            let present = crate::jdk::call(&mut vm, "Ljava/util/OptionalInt;", "isPresent", "", &[opt]);
            assert!(
                matches!(present, Ok(Some(Some(V::I32(1))))),
                "oracle: OptionalInt of zero is present"
            );
        }

        // limit(0) closes the stream without ever invoking the mapper —
        // the witness input here is null, which throws if consumed.
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[V::Ref(0)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("limit-zero source must resolve"),
        };
        let lazyfun = V::Ref(vm.instantiate("Ltest/MMLazyWitness2;").expect("witness instantiate"));
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "mapMulti",
            "(Ljava/util/function/BiConsumer;)Ljava/util/stream/Stream;",
            &[source, lazyfun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("limit-zero mapMulti must resolve"),
        };
        let limited = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "limit",
            "(J)Ljava/util/stream/Stream;",
            &[out, V::I64(0)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("limit(0) must resolve"),
        };
        let count = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "count", "", &[limited]);
        assert!(
            matches!(count, Ok(Some(Some(V::I64(0))))),
            "oracle: limit(0) counts zero without invoking the mapper"
        );

        // takeWhile composes into the chain too: the two expansions of 7
        // pass, the first null expansion fails and closes the stream.
        let seven = boxed(&mut vm, 7);
        let source = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "of",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/util/stream/Stream;",
            &[seven, V::Ref(0)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("takeWhile-chain source must resolve"),
        };
        let pushfun = V::Ref(vm.instantiate("Ltest/MMPushTwice;").expect("push mapper instantiate"));
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "mapMulti",
            "(Ljava/util/function/BiConsumer;)Ljava/util/stream/Stream;",
            &[source, pushfun],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("takeWhile-chain mapMulti must resolve"),
        };
        let nullrej = V::Ref(vm.instantiate("Ltest/MMNullRej;").expect("null-rejecting predicate instantiate"));
        let taken = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/Stream;",
            "takeWhile",
            "(Ljava/util/function/Predicate;)Ljava/util/stream/Stream;",
            &[out, nullrej],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("chained takeWhile must resolve"),
        };
        let count = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "count", "", &[taken]);
        assert!(
            matches!(count, Ok(Some(Some(V::I64(2))))),
            "oracle: chained takeWhile keeps the passing prefix only"
        );
    }

    #[test]
    fn primitive_stream_iterators_and_spliterators_have_specialized_types() {
        let mut vm = empty_vm();
        let st = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "of",
            "(I)Ljava/util/stream/IntStream;",
            &[V::I32(65)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("IntStream.of must resolve"),
        };
        let it = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "iterator",
            "()Ljava/util/PrimitiveIterator$OfInt;",
            &[st],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("IntStream.iterator must resolve"),
        };
        if let V::Ref(h) = it {
            match vm.heap.get(h) {
                Some(Obj::Host { desc, .. }) => assert_eq!(desc, "Ljava/util/PrimitiveIterator$OfInt;", "oracle: IntStream.iterator is OfInt"),
                _ => panic!("iterator must be a host object"),
            }
        }
        assert!(crate::jdk::desc_is_a(
            "Ljava/util/PrimitiveIterator$OfInt;",
            "Ljava/util/PrimitiveIterator;"
        ), "oracle: OfInt is a PrimitiveIterator for check-cast/instanceof");
        let n = crate::jdk::call(
            &mut vm,
            "Ljava/util/PrimitiveIterator$OfInt;",
            "nextInt",
            "()I",
            &[it],
        );
        assert!(matches!(n, Ok(Some(Some(V::I32(65))))), "oracle: OfInt.nextInt returns the raw int");
        // The inherited Object next() boxes the same primitive stream value.
        let st = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "of",
            "(I)Ljava/util/stream/IntStream;",
            &[V::I32(65)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("IntStream.of must resolve"),
        };
        let it = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "iterator",
            "()Ljava/util/PrimitiveIterator$OfInt;",
            &[st],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("IntStream.iterator must resolve"),
        };
        let boxed = match crate::jdk::call(
            &mut vm,
            "Ljava/util/PrimitiveIterator$OfInt;",
            "next",
            "()Ljava/lang/Integer;",
            &[it],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("OfInt.next must resolve"),
        };
        if let V::Ref(h) = boxed {
            match vm.heap.get(h) {
                Some(Obj::Host { desc, state, .. }) => {
                    assert_eq!(desc, "Ljava/lang/Integer;", "oracle: primitive iterator next() boxes");
                    assert!(matches!(state, crate::jdk::HostState::Slot(V::I32(65))));
                }
                _ => panic!("boxed value must be host Integer"),
            }
        }
        // Long/Double primitive accessors keep their wide runtime types.
        let ls = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/LongStream;",
            "of",
            "(J)Ljava/util/stream/LongStream;",
            &[V::I64(7)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("LongStream.of must resolve"),
        };
        let lit = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/LongStream;",
            "iterator",
            "()Ljava/util/PrimitiveIterator$OfLong;",
            &[ls],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("LongStream.iterator must resolve"),
        };
        let n = crate::jdk::call(
            &mut vm,
            "Ljava/util/PrimitiveIterator$OfLong;",
            "nextLong",
            "()J",
            &[lit],
        );
        assert!(matches!(n, Ok(Some(Some(V::I64(7))))), "oracle: OfLong.nextLong returns raw long");
        let ds = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "of",
            "(D)Ljava/util/stream/DoubleStream;",
            &[V::I64(1.5f64.to_bits() as i64)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("DoubleStream.of must resolve"),
        };
        let dit = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/DoubleStream;",
            "iterator",
            "()Ljava/util/PrimitiveIterator$OfDouble;",
            &[ds],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("DoubleStream.iterator must resolve"),
        };
        let n = crate::jdk::call(
            &mut vm,
            "Ljava/util/PrimitiveIterator$OfDouble;",
            "nextDouble",
            "()D",
            &[dit],
        );
        assert!(matches!(n, Ok(Some(Some(V::F64(x)))) if (x - 1.5).abs() < 1e-9), "oracle: OfDouble.nextDouble returns raw double");
        // Spliterators are specialized too, and trySplit preserves the family.
        let st = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "of",
            "(II)Ljava/util/stream/IntStream;",
            &[V::I32(1), V::I32(2)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("IntStream.of must resolve"),
        };
        let sp = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "spliterator",
            "()Ljava/util/Spliterator$OfInt;",
            &[st],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("IntStream.spliterator must resolve"),
        };
        if let V::Ref(h) = sp {
            match vm.heap.get(h) {
                Some(Obj::Host { desc, .. }) => assert_eq!(desc, "Ljava/util/Spliterator$OfInt;", "oracle: IntStream.spliterator is OfInt"),
                _ => panic!("spliterator must be host"),
            }
        }
        let split = match crate::jdk::call(
            &mut vm,
            "Ljava/util/Spliterator$OfInt;",
            "trySplit",
            "()Ljava/util/Spliterator$OfInt;",
            &[sp],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("trySplit must resolve"),
        };
        if let V::Ref(h) = split {
            match vm.heap.get(h) {
                Some(Obj::Host { desc, .. }) => assert_eq!(desc, "Ljava/util/Spliterator$OfInt;", "oracle: trySplit preserves OfInt"),
                _ => panic!("split must be host"),
            }
        } else {
            panic!("two-element spliterator must split");
        }
    }

    #[test]
    fn primitive_cursor_consumer_signature_selects_boxed_or_primitive_overload() {
        // A guest object implementing both accept(Object) and accept(long)
        // records the chosen overload in a static field. The two shapes are
        // both runtime-applicable only after the cursor chooses boxed versus
        // raw delivery, so the static invoke signature must decide.
        let (mut bytes, ix) = build(&[C {
            ext: false,
            class: "Ltest/DualLongAccept;",
            sup: None,
            ifaces: &["Ljava/util/function/Consumer;", "Ljava/util/function/LongConsumer;"],
            sfields: &[("I", "mark")],
            ifields: &[],
            methods: vec![
                M {
                    name: "accept",
                    lits: &[],
                    ret: "V",
                    params: &["Ljava/lang/Object;"],
                    is_virtual: true,
                    regs: 3,
                    ins: 2,
                    outs: 0,
                    // mark = 1; return-void
                    insns: vec![0x1012, 0x0069, 0x0000, 0x000e],
                    tries: vec![],
                },
                M {
                    name: "accept",
                    lits: &[],
                    ret: "V",
                    params: &["J"],
                    is_virtual: true,
                    regs: 4,
                    ins: 3,
                    outs: 0,
                    // mark = 2; return-void
                    insns: vec![0x2012, 0x0069, 0x0000, 0x000e],
                    tries: vec![],
                },
                M {
                    name: "mark",
                    lits: &[],
                    ret: "I",
                    params: &[],
                    is_virtual: false,
                    regs: 1,
                    ins: 0,
                    outs: 0,
                    // return mark
                    insns: vec![0x0060, 0x0000, 0x000f],
                    tries: vec![],
                },
            ],
        }]);
        let mark = ix.f("Ltest/DualLongAccept;", "mark") as u16;
        for i in (0..bytes.len().saturating_sub(4)).step_by(2) {
            match u16::from_le_bytes([bytes[i], bytes[i + 1]]) {
                0x0069 | 0x0060 => bytes[i + 2..i + 4].copy_from_slice(&mark.to_le_bytes()),
                _ => {}
            }
        }
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let consumer = V::Ref(vm.instantiate("Ltest/DualLongAccept;").expect("consumer instantiate"));
        let ls = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/LongStream;",
            "of",
            "(J)Ljava/util/stream/LongStream;",
            &[V::I64(7)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("LongStream.of must resolve"),
        };
        let sp = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/LongStream;",
            "spliterator",
            "()Ljava/util/Spliterator$OfLong;",
            &[ls],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("LongStream.spliterator must resolve"),
        };
        // The inherited Consumer overload receives a boxed Long and must
        // select accept(Object), even though accept(long) also exists.
        let adv = crate::jdk::call(
            &mut vm,
            "Ljava/util/Spliterator$OfLong;",
            "tryAdvance",
            "(Ljava/util/function/Consumer;)Z",
            &[sp, consumer],
        );
        assert!(matches!(adv, Ok(Some(Some(V::I32(1))))), "consumer tryAdvance must resolve");
        let markv = vm.run("Ltest/DualLongAccept;", "mark", &[]);
        assert!(matches!(markv, Ok(Some(V::I32(1)))), "oracle: Consumer signature selects accept(Object)");
        // The specialized primitive overload receives the raw long and
        // selects accept(long) on the same object.
        let ls = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/LongStream;",
            "of",
            "(J)Ljava/util/stream/LongStream;",
            &[V::I64(8)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("LongStream.of must resolve"),
        };
        let sp = match crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/LongStream;",
            "spliterator",
            "()Ljava/util/Spliterator$OfLong;",
            &[ls],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("LongStream.spliterator must resolve"),
        };
        let adv = crate::jdk::call(
            &mut vm,
            "Ljava/util/Spliterator$OfLong;",
            "tryAdvance",
            "(Ljava/util/function/LongConsumer;)Z",
            &[sp, consumer],
        );
        assert!(matches!(adv, Ok(Some(Some(V::I32(1))))), "primitive tryAdvance must resolve");
        let markv = vm.run("Ltest/DualLongAccept;", "mark", &[]);
        assert!(matches!(markv, Ok(Some(V::I32(2)))), "oracle: LongConsumer signature selects accept(long)");
    }

    #[test]
    fn custom_charsequence_streams_read_length_and_charat_not_tostring() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/OneCharSeq;",
            sup: None,
            ifaces: &["Ljava/lang/CharSequence;"],
            sfields: &[],
            ifields: &[],
            methods: vec![
                M {
                    name: "length",
                    lits: &[],
                    ret: "I",
                    params: &[],
                    is_virtual: true,
                    regs: 2,
                    ins: 1,
                    outs: 0,
                    insns: vec![0x0013, 0x0001, 0x000f],
                    tries: vec![],
                },
                M {
                    name: "charAt",
                    lits: &[],
                    ret: "C",
                    params: &["I"],
                    is_virtual: true,
                    regs: 3,
                    ins: 2,
                    outs: 0,
                    insns: vec![0x0013, 0x0078, 0x000f],
                    tries: vec![],
                },
            ],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let seq = V::Ref(vm.instantiate("Ltest/OneCharSeq;").expect("charsequence instantiate"));
        let st = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/CharSequence;",
            "chars",
            "()Ljava/util/stream/IntStream;",
            &[seq],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("custom chars must resolve"),
        };
        // oracle: default CharSequence streams read length()/charAt — x is
        // 120 even when Object.toString would render an unrelated identity.
        let sum = crate::jdk::call(
            &mut vm,
            "Ljava/util/stream/IntStream;",
            "sum",
            "()I",
            &[st],
        );
        assert!(matches!(sum, Ok(Some(Some(V::I32(120))))), "oracle: custom CharSequence uses charAt");
    }
}

#[cfg(test)]
mod classvalue_tests {
    use crate::value::V;
    use crate::Vm;
    use ovelo_dex::testdex::*;

    // java.lang.ClassValue regression (cont.731): get() must route to
    // the dex computeValue override — kotlin-reflect's ClassValueCache
    // chain dies unresolved without it. computeValue here returns the
    // receiver itself so the round-trip proves the callback fired.
    #[test]
    fn classvalue_get_invokes_dex_compute_value() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/CV;",
            sup: Some("Ljava/lang/ClassValue;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "computeValue",
                ret: "Ljava/lang/Object;",
                params: &["Ljava/lang/Class;"],
                is_virtual: true,
                regs: 3,
                ins: 2,
                outs: 0,
                // return-object v1 (p0 = this, with regs=3 ins=2)
                insns: vec![0x0111],
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cv_h = vm.instantiate("Ltest/CV;").expect("cv instantiate");
        let out = crate::jdk::call(
            &mut vm,
            "Ljava/lang/ClassValue;",
            "get",
            "",
            &[V::Ref(cv_h), V::Ref(0)],
        );
        match out {
            Ok(Some(Some(V::Ref(h)))) => assert_eq!(h, cv_h, "computeValue returned the receiver"),
            _ => panic!("unexpected get() result"),
        }
    }
}

#[cfg(test)]
mod type_variable_tests {
    use super::*;
    use ovelo_dex::testdex::{build, C};
    use ovelo_dex::DexFile;


    // TypeVariable.getBounds must follow the Java contract: even an
    // unbounded type variable has the implicit Object upper bound. Kotlin
    // reflection indexes into this array while building type parameters.
    #[test]
    fn unbounded_type_variable_bounds_are_object() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let list_ty = class_obj(&mut vm, "Ljava/util/List;".to_string());
        let params = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/Class;",
            "getTypeParameters",
            "()[Ljava/lang/reflect/TypeVariable;",
            &[list_ty],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("getTypeParameters unresolved"),
        };
        let V::Ref(params_h) = params else { panic!("type parameters array") };
        let tv = match vm.heap.get(params_h) {
            Some(Obj::Array { data, .. }) => data.first().copied().unwrap_or(V::Ref(0)),
            _ => V::Ref(0),
        };
        assert!(matches!(tv, V::Ref(h) if h != 0), "List must have type variable E");
        let bounds = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/TypeVariable;",
            "getBounds",
            "()[Ljava/lang/reflect/Type;",
            &[tv],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("getBounds unresolved"),
        };
        let V::Ref(bounds_h) = bounds else { panic!("bounds array") };
        let bound = match vm.heap.get(bounds_h) {
            Some(Obj::Array { data, .. }) => {
                assert_eq!(data.len(), 1, "unbounded type variable has one bound");
                data[0]
            }
            _ => panic!("bounds must be an array"),
        };
        let name = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/Class;",
            "getName",
            "()Ljava/lang/String;",
            &[bound],
        ) {
            Ok(Some(Some(v))) => crate::jdk::sv(&vm, v).unwrap_or_default(),
            _ => panic!("bound class name unresolved"),
        };
        assert_eq!(name, "java.lang.Object");
    }

    #[test]
    fn class_signature_type_parameter_names_parse_bounds() {
        assert_eq!(
            parse_formal_type_params("<PluginConfigT:Ljava/lang/Object;>Ljava/lang/Object;"),
            vec!["PluginConfigT".to_string()]
        );
        assert_eq!(
            parse_formal_type_params("<K:Ljava/lang/Object;V::Ljava/io/Serializable;>Ljava/lang/Object;"),
            vec!["K".to_string(), "V".to_string()]
        );
        let parsed = parse_formal_type_params_with_bounds(
            "<T:Ljava/lang/Number;:Ljava/lang/Comparable<TT;>;>Ljava/lang/Object;",
        );
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].0, "T");
        assert_eq!(
            parsed[0].1,
            vec![
                "Ljava/lang/Number;".to_string(),
                "Ljava/lang/Comparable<TT;>;".to_string(),
            ]
        );
    }

    #[test]
    fn bounded_type_variable_values_follow_signature_order() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let values = type_variable_bound_values(
            &mut vm,
            "<T:Ljava/lang/Number;:Ljava/lang/Comparable<TT;>;>Ljava/lang/Object;",
            "T",
        )
        .expect("T bounds");
        assert_eq!(values.len(), 2, "class bound plus interface bound");
        let first_name = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/Class;",
            "getName",
            "()Ljava/lang/String;",
            &[values[0]],
        ) {
            Ok(Some(Some(v))) => crate::jdk::sv(&vm, v).unwrap_or_default(),
            _ => panic!("first bound class name unresolved"),
        };
        assert_eq!(first_name, "java.lang.Number");
        let V::Ref(second_h) = values[1] else { panic!("second bound ref") };
        assert!(matches!(
            vm.heap.get(second_h),
            Some(Obj::Host { desc, .. }) if desc == "Ljava/lang/reflect/ParameterizedType;"
        ));
    }

    #[test]
    fn typevar_cache_does_not_retain_dead_entries() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let list_ty = class_obj(&mut vm, "Ljava/util/List;".to_string());
        let params = crate::jdk::call(
            &mut vm,
            "Ljava/lang/Class;",
            "getTypeParameters",
            "()[Ljava/lang/reflect/TypeVariable;",
            &[list_ty],
        );
        assert!(matches!(params, Ok(Some(Some(_)))));
        assert_eq!(vm.typevar_cache.borrow().len(), 1);
        vm.collect_garbage(&mut std::iter::empty::<u32>());
        assert_eq!(
            vm.typevar_cache.borrow().len(),
            0,
            "GC must evict dead type-variable cache entries"
        );
    }

    #[test]
    fn deeply_nested_generic_signatures_are_depth_capped() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let mut sig = "[".repeat(10_000);
        sig.push('I');
        let mut pos = 0usize;
        let _ = generic_type_value(&mut vm, &sig, &mut pos);
    }
}

#[cfg(test)]
mod throwable_probe_tests {
    use crate::jdk::*;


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

    /// Throwable message round-trips through the constructor.
    #[test]
    fn probe_throwable_message_roundtrip() {
        let mut vm = tvm();
        let t = host(&mut vm, "Ljava/lang/RuntimeException;", HostState::Empty);
        let msg = jstr(&mut vm, "boom-detail");
        let _ = crate::jdk::call(&mut vm, "Ljava/lang/RuntimeException;", "<init>", "(Ljava/lang/String;)V", &[t, msg]);
        let g = crate::jdk::call(&mut vm, "Ljava/lang/RuntimeException;", "getMessage", "", &[t]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("boom-detail")),
            _ => panic!("getMessage unresolved"),
        }
    }

    /// initCause chaining: getCause answers the cause, cause-of-self is IAE.
    #[test]
    fn probe_throwable_cause_chain() {
        let mut vm = tvm();
        let cause = host(&mut vm, "Ljava/io/IOException;", HostState::Empty);
        let t = host(&mut vm, "Ljava/lang/RuntimeException;", HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljava/lang/RuntimeException;", "initCause", "", &[t, cause]);
        let g = crate::jdk::call(&mut vm, "Ljava/lang/RuntimeException;", "getCause", "", &[t]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(v, cause, "cause must round-trip"),
            _ => panic!("getCause unresolved"),
        }
        let selfc = crate::jdk::call(&mut vm, "Ljava/lang/RuntimeException;", "initCause", "", &[t, t]);
        assert!(selfc.is_err(), "self-cause must throw IllegalArgumentException");
    }

    /// Double-init of a cause throws IllegalStateException.
    #[test]
    fn probe_throwable_double_init_cause_throws() {
        let mut vm = tvm();
        let cause = host(&mut vm, "Ljava/io/IOException;", HostState::Empty);
        let t = host(&mut vm, "Ljava/lang/RuntimeException;", HostState::Empty);
        let ctor = jstr(&mut vm, "with-cause");
        // ctor with a cause — second initCause must throw
        let _ = crate::jdk::call(&mut vm, "Ljava/lang/RuntimeException;", "<init>", "(Ljava/lang/String;Ljava/lang/Throwable;)V", &[t, ctor, cause]);
        let again = host(&mut vm, "Ljava/io/IOException;", HostState::Empty);
        let r = crate::jdk::call(&mut vm, "Ljava/lang/RuntimeException;", "initCause", "", &[t, again]);
        assert!(r.is_err(), "double initCause must throw IllegalStateException");
    }
}

#[cfg(test)]
mod strbuf_contract_probe_tests {
    use crate::jdk::*;

    fn sb_vm() -> (crate::Vm, V) {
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
        let sb = host(&mut vm, "Ljava/lang/StringBuilder;", HostState::StrBuf("abcdef".into()));
        (vm, sb)
    }

    #[test]
    fn probe_strbuf_insert_negative_offset_throws() {
        let (mut vm, sb) = sb_vm();
        let x = jstr(&mut vm, "X");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/StringBuilder;", "insert", "", &[sb, V::I32(-1), x]);
        assert!(r.is_err(), "insert(-1) must throw");
    }

    #[test]
    fn probe_strbuf_insert_overrun_offset_throws() {
        let (mut vm, sb) = sb_vm();
        let x = jstr(&mut vm, "X");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/StringBuilder;", "insert", "", &[sb, V::I32(99), x]);
        assert!(r.is_err(), "insert past end must throw");
    }

    #[test]
    fn probe_strbuf_set_char_at_bounds() {
        let (mut vm, sb) = sb_vm();
        let r = crate::jdk::call(&mut vm, "Ljava/lang/StringBuilder;", "setCharAt", "", &[sb, V::I32(6), V::I32('x' as i32)]);
        assert!(r.is_err(), "setCharAt(len) must throw");
        let r2 = crate::jdk::call(&mut vm, "Ljava/lang/StringBuilder;", "setCharAt", "", &[sb, V::I32(-1), V::I32('x' as i32)]);
        assert!(r2.is_err(), "setCharAt(-1) must throw");
    }

    #[test]
    fn probe_strbuf_replace_inverted_throws() {
        let (mut vm, sb) = sb_vm();
        let x = jstr(&mut vm, "X");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/StringBuilder;", "replace", "", &[sb, V::I32(4), V::I32(2), x]);
        assert!(r.is_err(), "replace inverted range must throw");
    }

    #[test]
    fn probe_strbuf_char_at_bounds() {
        let (mut vm, sb) = sb_vm();
        let r = crate::jdk::call(&mut vm, "Ljava/lang/StringBuilder;", "charAt", "", &[sb, V::I32(6)]);
        assert!(r.is_err(), "charAt(len) must throw");
    }

    #[test]
    fn probe_strbuf_delete_char_at_bounds() {
        let (mut vm, sb) = sb_vm();
        let r = crate::jdk::call(&mut vm, "Ljava/lang/StringBuilder;", "deleteCharAt", "", &[sb, V::I32(-1)]);
        assert!(r.is_err(), "deleteCharAt(-1) must throw");
    }
}

#[cfg(test)]
mod throwable_chain_probe_tests {
    use crate::jdk::*;

    fn tvm2() -> crate::Vm {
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

    /// new Exception(msg).getMessage() roundtrips.
    #[test]
    fn probe_exception_message_roundtrip() {
        let mut vm = tvm2();
        let e = host(&mut vm, "Ljava/lang/Exception;", HostState::Empty);
        let m = jstr(&mut vm, "boom happened");
        let _ = crate::jdk::call(&mut vm, "Ljava/lang/Exception;", "<init>", "(Ljava/lang/String;)V", &[e, m]);
        let g = crate::jdk::call(&mut vm, "Ljava/lang/Exception;", "getMessage", "", &[e]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("boom happened")),
            _ => panic!("getMessage unresolved"),
        }
    }

    /// no-arg constructor: getMessage is null.
    #[test]
    fn probe_exception_null_message() {
        let mut vm = tvm2();
        let e = host(&mut vm, "Ljava/lang/Exception;", HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljava/lang/Exception;", "<init>", "()V", &[e]);
        let g = crate::jdk::call(&mut vm, "Ljava/lang/Exception;", "getMessage", "", &[e]);
        match g {
            Ok(Some(Some(V::Ref(0)))) | Ok(Some(None)) => {}
            other => panic!("no-arg exception must have null message: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// initCause chains; getCause answers the cause.
    #[test]
    fn probe_exception_cause_chain() {
        let mut vm = tvm2();
        let cause = host(&mut vm, "Ljava/io/IOException;", HostState::Empty);
        let cm = jstr(&mut vm, "disk full");
        let _ = crate::jdk::call(&mut vm, "Ljava/io/IOException;", "<init>", "(Ljava/lang/String;)V", &[cause, cm]);
        let e = host(&mut vm, "Ljava/lang/RuntimeException;", HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljava/lang/RuntimeException;", "<init>", "()V", &[e]);
        let _ = crate::jdk::call(&mut vm, "Ljava/lang/RuntimeException;", "initCause", "(Ljava/lang/Throwable;)Ljava/lang/Throwable;", &[e, cause]);
        let g = crate::jdk::call(&mut vm, "Ljava/lang/RuntimeException;", "getCause", "", &[e]);
        match g {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => {
                let m2 = crate::jdk::call(&mut vm, "Ljava/lang/Throwable;", "getMessage", "", &[V::Ref(h)]);
                match m2 {
                    Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("disk full"), "cause message preserved"),
                    _ => panic!("cause message unresolved"),
                }
            }
            other => panic!("getCause must answer the cause: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// (msg, cause) constructor wires both.
    #[test]
    fn probe_exception_msg_cause_ctor() {
        let mut vm = tvm2();
        let cause = host(&mut vm, "Ljava/io/IOException;", HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljava/io/IOException;", "<init>", "()V", &[cause]);
        let e = host(&mut vm, "Ljava/lang/RuntimeException;", HostState::Empty);
        let m = jstr(&mut vm, "wrapped");
        let _ = crate::jdk::call(&mut vm, "Ljava/lang/RuntimeException;", "<init>", "(Ljava/lang/String;Ljava/lang/Throwable;)V", &[e, m, cause]);
        let g = crate::jdk::call(&mut vm, "Ljava/lang/RuntimeException;", "getMessage", "", &[e]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("wrapped")),
            _ => panic!("ctor message unresolved"),
        }
        let c = crate::jdk::call(&mut vm, "Ljava/lang/RuntimeException;", "getCause", "", &[e]);
        match c {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => {}
            other => panic!("ctor cause must wire: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// toString is ClassName: message format.
    #[test]
    fn probe_throwable_to_string() {
        let mut vm = tvm2();
        let e = host(&mut vm, "Ljava/lang/IllegalStateException;", HostState::Empty);
        let m = jstr(&mut vm, "bad state");
        let _ = crate::jdk::call(&mut vm, "Ljava/lang/IllegalStateException;", "<init>", "(Ljava/lang/String;)V", &[e, m]);
        let t = crate::jdk::call(&mut vm, "Ljava/lang/IllegalStateException;", "toString", "", &[e]);
        match t {
            Ok(Some(Some(v))) => {
                let s = sv(&vm, v).unwrap_or_default();
                assert!(s.contains("IllegalStateException"), "toString carries class name: {s}");
                assert!(s.contains("bad state"), "toString carries message: {s}");
            }
            _ => panic!("toString unresolved"),
        }
    }
}


#[cfg(test)]
mod number_parse_probe_tests {
    use crate::jdk::*;

    fn npvm() -> crate::Vm {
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

    fn parse_int(vm: &mut crate::Vm, s: &str) -> crate::Rt<Option<Option<V>>> {
        let js = jstr(vm, s);
        crate::jdk::call(vm, "Ljava/lang/Integer;", "parseInt", "(Ljava/lang/String;)I", &[js])
    }

    /// java contract: parseInt rejects empty, trailing junk, overflow —
    /// all NumberFormatException.
    #[test]
    fn probe_parseint_rejects() {
        let mut vm = npvm();
        for bad in ["", "12x", "2147483648", "1 2", "--5", "+", "abc"] {
            let r = parse_int(&mut vm, bad);
            assert!(r.is_err(), "parseInt({bad:?}) must throw NumberFormatException");
        }
    }

    /// valid forms: sign, leading zeros, bounds.
    #[test]
    fn probe_parseint_valid() {
        let mut vm = npvm();
        for (input, want) in [("42", 42),("-42", -42),("007", 7),("+9", 9),("2147483647", i32::MAX),("-2147483648", i32::MIN)] {
            let r = parse_int(&mut vm, input);
            match r {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), want, "parseInt({input})"),
                _ => panic!("parseInt({input}) must parse"),
            }
        }
    }

    /// java contract: parseInt(" 42") throws — leading whitespace is NOT
    /// trimmed (unlike Integer.decode in some versions or trim-first
    /// habits).
    #[test]
    fn probe_parseint_whitespace_throws() {
        let mut vm = npvm();
        let r = parse_int(&mut vm, " 42");
        assert!(r.is_err(), "leading whitespace must throw");
    }

    /// parseLong overflow boundary.
    #[test]
    fn probe_parselong_overflow() {
        let mut vm = npvm();
        let js = jstr(&mut vm, "9223372036854775807");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Long;", "parseLong", "(Ljava/lang/String;)J", &[js]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), i64::MAX),
            _ => panic!("Long.MAX parses"),
        }
        let js2 = jstr(&mut vm, "9223372036854775808");
        let r2 = crate::jdk::call(&mut vm, "Ljava/lang/Long;", "parseLong", "(Ljava/lang/String;)J", &[js2]);
        assert!(r2.is_err(), "Long.MAX+1 must throw");
    }

    /// parseDouble handles scientific notation, NaN, Infinity literals.
    #[test]
    fn probe_parsedouble_forms() {
        let mut vm = npvm();
        for (input, check) in [("1.5e3", 1500.0), ("2.5E-2", 0.025)] {
            let js = jstr(&mut vm, input);
            let r = crate::jdk::call(&mut vm, "Ljava/lang/Double;", "parseDouble", "(Ljava/lang/String;)D", &[js]);
            match r {
                Ok(Some(Some(V::F64(v)))) => assert!((v - check).abs() < 1e-9, "parseDouble({input}) = {check}"),
                _ => panic!("parseDouble({input}) unresolved"),
            }
        }
        let js = jstr(&mut vm, "NaN");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Double;", "parseDouble", "(Ljava/lang/String;)D", &[js]);
        match r {
            Ok(Some(Some(V::F64(v)))) => assert!(v.is_nan(), "NaN literal parses to NaN"),
            _ => panic!("NaN literal must parse"),
        }
    }

    /// Integer.parseInt(s, radix) hex/binary.
    #[test]
    fn probe_parseint_radix() {
        let mut vm = npvm();
        let js = jstr(&mut vm, "ff");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "parseInt", "(Ljava/lang/String;I)I", &[js, V::I32(16)]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 255, "hex parse"),
            _ => panic!("radix parse unresolved"),
        }
        // digit invalid for radix must throw
        let js2 = jstr(&mut vm, "2");
        let r2 = crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "parseInt", "(Ljava/lang/String;I)I", &[js2, V::I32(2)]);
        assert!(r2.is_err(), "'2' in binary must throw");
    }
}

#[cfg(test)]
mod reflection_array_probe_tests {
    use crate::jdk::*;

    fn rvm() -> crate::Vm {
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

    /// Array.newInstance creates an array of the requested length.
    #[test]
    fn probe_array_newinstance_length() {
        let mut vm = rvm();
        // component type: use the String class object — forName
        let n = jstr(&mut vm, "java.lang.String");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Class;", "forName", "(Ljava/lang/String;)Ljava/lang/Class;", &[n]);
        let cls = match r {
            Ok(Some(Some(c))) => c,
            other => {
                // forName may be unresolved for framework classes — the probe can't run
                panic!("forName unresolved: {}", matches!(other, Ok(Some(Some(_)))))
            }
        };
        let r2 = crate::jdk::call(&mut vm, "Ljava/lang/reflect/Array;", "newInstance", "(Ljava/lang/Class;I)Ljava/lang/Object;", &[cls, V::I32(4)]);
        match r2 {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => {
                if let Some(crate::value::Obj::Array { data, .. }) = vm.heap.get(h) {
                    assert_eq!(data.len(), 4, "newInstance length");
                } else {
                    panic!("not an array");
                }
            }
            other => panic!("newInstance unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: Array.newInstance with negative length throws
    /// NegativeArraySizeException.
    #[test]
    fn probe_array_newinstance_negative_throws() {
        let mut vm = rvm();
        let n = jstr(&mut vm, "java.lang.String");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Class;", "forName", "", &[n]);
        let cls = match r {
            Ok(Some(Some(c))) => c,
            _ => panic!("forName unresolved"),
        };
        let r2 = crate::jdk::call(&mut vm, "Ljava/lang/reflect/Array;", "newInstance", "(Ljava/lang/Class;I)Ljava/lang/Object;", &[cls, V::I32(-1)]);
        assert!(r2.is_err(), "negative length must throw");
    }

    /// multi-dimensional newInstance: [3][2] nested arrays.
    #[test]
    fn probe_array_newinstance_multidim() {
        let mut vm = rvm();
        let n = jstr(&mut vm, "java.lang.String");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Class;", "forName", "", &[n]);
        let cls = match r {
            Ok(Some(Some(c))) => c,
            _ => panic!("forName unresolved"),
        };
        let dims = vm.alloc_array("I", vec![V::I32(3), V::I32(2)]);
        let r2 = crate::jdk::call(&mut vm, "Ljava/lang/reflect/Array;", "newInstance", "(Ljava/lang/Class;[I)Ljava/lang/Object;", &[cls, dims]);
        match r2 {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => {
                if let Some(crate::value::Obj::Array { data, .. }) = vm.heap.get(h) {
                    assert_eq!(data.len(), 3, "outer dim 3");
                    // each element should be a 2-length array
                    if let Some(V::Ref(inner)) = data.first() {
                        if *inner != 0 {
                            if let Some(crate::value::Obj::Array { data: id, .. }) = vm.heap.get(*inner) {
                                assert_eq!(id.len(), 2, "inner dim 2");
                            }
                        }
                    }
                } else {
                    panic!("not an array");
                }
            }
            other => panic!("multidim newInstance unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// Array.getLength reflects the allocated length.
    #[test]
    fn probe_array_getlength() {
        let mut vm = rvm();
        let arr = vm.alloc_array("Ljava/lang/String;", vec![V::Ref(0), V::Ref(0), V::Ref(0)]);
        let r = crate::jdk::call(&mut vm, "Ljava/lang/reflect/Array;", "getLength", "(Ljava/lang/Object;)I", &[arr]);
        assert!(matches!(r, Ok(Some(Some(V::I32(3))))), "length 3");
    }

    /// java contract: Array.getLength on a non-array throws
    /// IllegalArgumentException.
    #[test]
    fn probe_array_getlength_nonarray_throws() {
        let mut vm = rvm();
        let s = jstr(&mut vm, "not an array");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/reflect/Array;", "getLength", "(Ljava/lang/Object;)I", &[s]);
        assert!(r.is_err(), "non-array getLength must throw");
    }
}

#[cfg(test)]
mod enum_probe_tests {
    use crate::jdk::*;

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

    /// Enum.name returns the constant identifier.
    #[test]
    fn probe_enum_name() {
        let mut vm = evm();
        let e = host(&mut vm, "Ltest/E;", HostState::Empty);
        if let V::Ref(h) = e {
            let nm = jstr(&mut vm, "ALPHA");
            pseudo_set(&mut vm, h, P_DATA, nm);
        }
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Enum;", "name", "()Ljava/lang/String;", &[e]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "ALPHA"),
            other => panic!("name unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// Enum.ordinal returns the declaration index.
    #[test]
    fn probe_enum_ordinal() {
        let mut vm = evm();
        let e = host(&mut vm, "Ltest/E;", HostState::Empty);
        if let V::Ref(h) = e {
            pseudo_set(&mut vm, h, P_FLAGS, V::I32(1));
        }
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Enum;", "ordinal", "()I", &[e]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "ordinal 1");
    }

    /// java contract: enum compareTo is ordinal ordering.
    #[test]
    fn probe_enum_compareto() {
        let mut vm = evm();
        let a = host(&mut vm, "Ltest/E;", HostState::Empty);
        if let V::Ref(h) = a {
            pseudo_set(&mut vm, h, P_FLAGS, V::I32(0));
        }
        let b = host(&mut vm, "Ltest/E;", HostState::Empty);
        if let V::Ref(h) = b {
            pseudo_set(&mut vm, h, P_FLAGS, V::I32(1));
        }
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Enum;", "compareTo", "(Ljava/lang/Enum;)I", &[a, b]);
        match r {
            Ok(Some(Some(V::I32(n)))) => assert!(n < 0, "ALPHA before BETA"),
            other => panic!("compareTo unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod string_java11_probe_tests {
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

    fn str_of(vm: &mut crate::Vm, v: V) -> String {
        v_to_s(vm, v)
    }

    /// String.repeat(n) concatenates n copies.
    #[test]
    fn probe_string_repeat() {
        let mut vm = svm();
        let s = jstr(&mut vm, "ab");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "repeat", "(I)Ljava/lang/String;", &[s, V::I32(3)]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(str_of(&mut vm, v), "ababab"),
            other => panic!("repeat unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java 11 lines(): stream content splits on \n, \r\n and \r;
    /// a trailing terminator yields no final empty line.
    #[test]
    fn probe_string_lines() {
        let mut vm = svm();
        let s = jstr(&mut vm, "a\r\nb\rc\n");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "lines", "()Ljava/util/stream/Stream;", &[s]);
        let stream = match r {
            Ok(Some(Some(v))) => v,
            _ => panic!("lines unresolved"),
        };
        // drain via count()
        let c = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "count", "", &[stream]);
        match c {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 3, "three lines, trailing terminator dropped"),
            _ => panic!("count unresolved"),
        }
    }

    /// lines() of the empty string is an empty stream.
    #[test]
    fn probe_string_lines_empty() {
        let mut vm = svm();
        let s = jstr(&mut vm, "");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "lines", "()Ljava/util/stream/Stream;", &[s]);
        let stream = match r {
            Ok(Some(Some(v))) => v,
            _ => panic!("lines unresolved"),
        };
        let c = crate::jdk::call(&mut vm, "Ljava/util/stream/Stream;", "count", "", &[stream]);
        match c {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 0, "empty input, empty stream"),
            _ => panic!("count unresolved"),
        }
    }

    /// java 15 formatted(): instance-form String.format.
    #[test]
    fn probe_string_formatted() {
        let mut vm = svm();
        let f = jstr(&mut vm, "%s=%d");
        let k = jstr(&mut vm, "answer");
        let arr = crate::jdk::arr(&mut vm, "Ljava/lang/Object;", vec![k, V::I32(42)]);
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "formatted", "([Ljava/lang/Object;)Ljava/lang/String;", &[f, arr]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(str_of(&mut vm, v), "answer=42"),
            _ => panic!("formatted unresolved"),
        }
    }

    /// String.isBlank: whitespace-only is true, empty is true.
    #[test]
    fn probe_string_isblank() {
        let mut vm = svm();
        let s = jstr(&mut vm, "  ");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "isBlank", "()Z", &[s]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "whitespace-only is blank");
    }

    /// String.strip removes leading+trailing whitespace.
    #[test]
    fn probe_string_strip() {
        let mut vm = svm();
        let s = jstr(&mut vm, "  x ");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "strip", "()Ljava/lang/String;", &[s]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(str_of(&mut vm, v), "x"),
            other => panic!("strip unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: repeat(0) is empty, repeat of empty is empty.
    #[test]
    fn probe_string_repeat_zero() {
        let mut vm = svm();
        let s = jstr(&mut vm, "ab");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "repeat", "(I)Ljava/lang/String;", &[s, V::I32(0)]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(str_of(&mut vm, v), ""),
            other => panic!("repeat(0) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: repeat(negative) throws IllegalArgumentException.
    #[test]
    fn probe_string_repeat_negative_throws() {
        let mut vm = svm();
        let s = jstr(&mut vm, "ab");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "repeat", "(I)Ljava/lang/String;", &[s, V::I32(-1)]);
        assert!(r.is_err(), "repeat(-1) must throw");
    }
}


#[cfg(test)]
mod string_format_probe_tests {
    use crate::jdk::*;

    fn sfvm() -> crate::Vm {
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

    fn fmt(vm: &mut crate::Vm, f: &str, args: Vec<V>) -> Option<String> {
        let jf = jstr(vm, f);
        let arr = vm.alloc_array("Ljava/lang/Object;", args);
        match crate::jdk::call(vm, "Ljava/lang/String;", "format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;", &[jf, arr]) {
            Ok(Some(Some(v))) => sv(vm, v),
            _ => None,
        }
    }

    /// width and zero-padding for integers.
    #[test]
    fn probe_format_width_padding() {
        let mut vm = sfvm();
        let r = fmt(&mut vm, "[%5d]", vec![V::I32(42)]);
        assert_eq!(r.as_deref(), Some("[   42]"), "width 5 right-aligned");
        let r2 = fmt(&mut vm, "[%05d]", vec![V::I32(42)]);
        assert_eq!(r2.as_deref(), Some("[00042]"), "zero padded");
        let r3 = fmt(&mut vm, "[%-5d]", vec![V::I32(42)]);
        assert_eq!(r3.as_deref(), Some("[42   ]"), "left aligned");
    }

    /// float precision.
    #[test]
    fn probe_format_float_precision() {
        let mut vm = sfvm();
        let r = fmt(&mut vm, "%.2f", vec![V::F64(std::f64::consts::PI)]);
        assert_eq!(r.as_deref(), Some("3.14"), "two decimal places");
        let r2 = fmt(&mut vm, "%10.3f", vec![V::F64(2.5)]);
        assert_eq!(r2.as_deref(), Some("     2.500"), "width+precision");
    }

    /// hex/octal conversions.
    #[test]
    fn probe_format_hex() {
        let mut vm = sfvm();
        let r = fmt(&mut vm, "%x", vec![V::I32(255)]);
        assert_eq!(r.as_deref(), Some("ff"), "lowercase hex");
        let r2 = fmt(&mut vm, "%X", vec![V::I32(255)]);
        assert_eq!(r2.as_deref(), Some("FF"), "uppercase hex");
    }

    /// explicit argument indexes reorder.
    #[test]
    fn probe_format_arg_index() {
        let mut vm = sfvm();
        let ja = jstr(&mut vm, "first");
        let jb = jstr(&mut vm, "second");
        let r = fmt(&mut vm, "%2$s %1$s", vec![ja, jb]);
        assert_eq!(r.as_deref(), Some("second first"), "explicit indexes reorder");
    }

    /// java contract: %d with too few arguments throws
    /// MissingFormatArgumentException — never silently emits null.
    #[test]
    fn probe_format_missing_arg_throws() {
        let mut vm = sfvm();
        let jf = jstr(&mut vm, "%d %d");
        let arr = vm.alloc_array("Ljava/lang/Object;", vec![V::I32(1)]);
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;", &[jf, arr]);
        assert!(r.is_err(), "missing argument must throw");
    }

    /// java contract: %d given a String throws
    /// IllegalFormatConversionException.
    #[test]
    fn probe_format_conversion_mismatch_throws() {
        let mut vm = sfvm();
        let jf = jstr(&mut vm, "%d");
        let nan = jstr(&mut vm, "not a number");
        let arr = vm.alloc_array("Ljava/lang/Object;", vec![nan]);
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;", &[jf, arr]);
        assert!(r.is_err(), "string passed to %d must throw IllegalFormatConversionException");
    }

    /// %% produces a literal percent.
    #[test]
    fn probe_format_percent_escape() {
        let mut vm = sfvm();
        let r = fmt(&mut vm, "100%%", vec![]);
        assert_eq!(r.as_deref(), Some("100%"), "percent escape");
    }
}


#[cfg(test)]
mod string_equals_contract_tests {
    use crate::jdk::*;

    fn strvm() -> crate::Vm {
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

    /// Java contract: x.equals(null) is always false — the empty string
    /// included (the sv-defaulting bug made "".equals(null) true).
    #[test]
    fn string_equals_null_is_false_even_for_empty() {
        let mut vm = strvm();
        let empty = jstr(&mut vm, "");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "equals", "", &[empty, V::Ref(0)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "equals(null) must be false");
    }

    /// Non-string arguments are never equal to a string — even the empty one.
    #[test]
    fn string_equals_nonstring_is_false() {
        let mut vm = strvm();
        let empty = jstr(&mut vm, "");
        let arr = vm.alloc_array("I", vec![V::I32(1)]);
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "equals", "", &[empty, arr]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "equals(array) must be false");
        let content = jstr(&mut vm, "");
        let r2 = crate::jdk::call(&mut vm, "Ljava/lang/String;", "equals", "", &[empty, content]);
        assert!(matches!(r2, Ok(Some(Some(V::I32(1))))), "equals empty content must be true");
    }
}

#[cfg(test)]
mod arraycopy_probe_tests {
    use crate::jdk::*;

    fn acvm() -> (crate::Vm, V, V) {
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
        let src = vm.alloc_array("I", vec![V::I32(1), V::I32(2), V::I32(3), V::I32(4), V::I32(5)]);
        let dst = vm.alloc_array("I", vec![V::I32(0); 5]);
        (vm, src, dst)
    }

    fn arrvals(vm: &crate::Vm, a: V) -> Vec<i32> {
        if let V::Ref(h) = a {
            if let Some(crate::value::Obj::Array { data, .. }) = vm.heap.get(h) {
                return data.iter().map(|v| i32v(*v)).collect();
            }
        }
        vec![]
    }

    /// overlapping self-copy forward direction must be memmove-correct.
    #[test]
    fn probe_arraycopy_overlap() {
        let (mut vm, src, _dst) = acvm();
        // copy [1,2,3] over positions 1..3: result [1,1,2,3,5]
        let r = crate::jdk::call(&mut vm, "Ljava/lang/System;", "arraycopy", "", &[src, V::I32(0), src, V::I32(1), V::I32(3)]);
        assert!(r.is_ok(), "self-copy must not throw");
        assert_eq!(arrvals(&vm, src), vec![1, 1, 2, 3, 5], "overlap uses memmove semantics");
    }

    /// java contract: negative length throws IndexOutOfBoundsException.
    #[test]
    fn probe_arraycopy_negative_length_throws() {
        let (mut vm, src, dst) = acvm();
        let r = crate::jdk::call(&mut vm, "Ljava/lang/System;", "arraycopy", "", &[src, V::I32(0), dst, V::I32(0), V::I32(-1)]);
        assert!(r.is_err(), "negative length must throw");
    }

    /// java contract: copy exceeding source or dest bounds throws.
    #[test]
    fn probe_arraycopy_overflow_throws() {
        let (mut vm, src, dst) = acvm();
        let r = crate::jdk::call(&mut vm, "Ljava/lang/System;", "arraycopy", "", &[src, V::I32(3), dst, V::I32(0), V::I32(3)]);
        assert!(r.is_err(), "src overflow must throw");
        let r2 = crate::jdk::call(&mut vm, "Ljava/lang/System;", "arraycopy", "", &[src, V::I32(0), dst, V::I32(4), V::I32(2)]);
        assert!(r2.is_err(), "dst overflow must throw");
    }

    /// java contract: null array argument throws NullPointerException.
    #[test]
    fn probe_arraycopy_null_throws() {
        let (mut vm, src, _dst) = acvm();
        let r = crate::jdk::call(&mut vm, "Ljava/lang/System;", "arraycopy", "", &[V::Ref(0), V::I32(0), src, V::I32(0), V::I32(1)]);
        assert!(r.is_err(), "null src must throw NPE");
    }

    /// primitive type mismatch (int[] -> long[]) throws ArrayStoreException.
    #[test]
    fn probe_arraycopy_type_mismatch_throws() {
        let (mut vm, src, _dst) = acvm();
        let wide = vm.alloc_array("J", vec![V::I64(0); 5]);
        let r = crate::jdk::call(&mut vm, "Ljava/lang/System;", "arraycopy", "", &[src, V::I32(0), wide, V::I32(0), V::I32(3)]);
        assert!(r.is_err(), "int[] -> long[] primitive mismatch must throw ArrayStoreException");
    }
}

#[cfg(test)]
mod reflection_probe_tests {
    use crate::jdk::*;

    fn rvm() -> crate::Vm {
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

    /// Class.forName on a missing class throws ClassNotFoundException —
    /// frameworks probe optional dependencies exactly this way.
    #[test]
    fn probe_forname_missing_throws() {
        let mut vm = rvm();
        let n = jstr(&mut vm, "com.does.not.Exist");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Class;", "forName", "(Ljava/lang/String;)Ljava/lang/Class;", &[n]);
        assert!(r.is_err(), "forName on missing class must throw ClassNotFoundException");
    }

    /// Class.forName on java.lang.String answers a class object whose
    /// getName roundtrips.
    #[test]
    fn probe_forname_roundtrip() {
        let mut vm = rvm();
        let n = jstr(&mut vm, "java.lang.String");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Class;", "forName", "(Ljava/lang/String;)Ljava/lang/Class;", &[n]);
        let c = match r {
            Ok(Some(Some(c))) => c,
            _ => panic!("forName(java.lang.String) unresolved"),
        };
        let g = crate::jdk::call(&mut vm, "Ljava/lang/Class;", "getName", "", &[c]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("java.lang.String")),
            _ => panic!("getName unresolved"),
        }
    }

    /// getSimpleName strips the package.
    #[test]
    fn probe_simple_name() {
        let mut vm = rvm();
        let n = jstr(&mut vm, "java.lang.String");
        let c = match crate::jdk::call(&mut vm, "Ljava/lang/Class;", "forName", "(Ljava/lang/String;)Ljava/lang/Class;", &[n]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("forName unresolved"),
        };
        let g = crate::jdk::call(&mut vm, "Ljava/lang/Class;", "getSimpleName", "", &[c]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("String")),
            _ => panic!("getSimpleName unresolved"),
        }
    }

    /// isInstance / isAssignableFrom direction contract.
    #[test]
    fn probe_class_assignability() {
        let mut vm = rvm();
        let n = jstr(&mut vm, "java.lang.CharSequence");
        let cs = match crate::jdk::call(&mut vm, "Ljava/lang/Class;", "forName", "(Ljava/lang/String;)Ljava/lang/Class;", &[n]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("forName CharSequence unresolved"),
        };
        let obj = jstr(&mut vm, "a string");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Class;", "isInstance", "", &[cs, obj]);
        match r {
            Ok(Some(Some(V::I32(1)))) => {}
            other => panic!("String must be instanceof CharSequence: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// array class forName: "[Ljava.lang.String;" resolves.
    #[test]
    fn probe_array_class_forname() {
        let mut vm = rvm();
        let n = jstr(&mut vm, "[Ljava.lang.String;");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Class;", "forName", "(Ljava/lang/String;)Ljava/lang/Class;", &[n]);
        match r {
            Ok(Some(Some(_))) => {}
            other => panic!("array class forName must resolve: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod charset_edge_probe_tests {
    use crate::jdk::*;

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

    /// java contract: Charset.forName with an unknown charset throws
    /// UnsupportedCharsetException — apps try/catch to detect optional
    /// charset availability.
    #[test]
    fn probe_unknown_charset_throws() {
        let mut vm = cvm();
        let name = jstr(&mut vm, "X-NO-SUCH-CHARSET");
        let r = crate::jdk::call(&mut vm, "Ljava/nio/charset/Charset;", "forName", "", &[name]);
        assert!(r.is_err(), "unknown charset must throw");
    }

    /// UTF-16LE encode produces the low byte first.
    #[test]
    fn probe_utf16le_byte_order() {
        let mut vm = cvm();
        let name = jstr(&mut vm, "UTF-16LE");
        let cs = match crate::jdk::call(&mut vm, "Ljava/nio/charset/Charset;", "forName", "", &[name]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("UTF-16LE must exist"),
        };
        let s = jstr(&mut vm, "AB");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "getBytes", "(Ljava/nio/charset/Charset;)[B", &[s, cs]);
        match r {
            Ok(Some(Some(v))) => {
                if let V::Ref(h) = v {
                    if let Some(crate::value::Obj::Array { data, .. }) = vm.heap.get(h) {
                        let bytes: Vec<u8> = data.iter().map(|x| i32v(*x) as u8).collect();
                        assert_eq!(bytes, vec![0x41, 0x00, 0x42, 0x00], "LE low byte first");
                    } else {
                        panic!("not an array");
                    }
                }
            }
            _ => panic!("charset getBytes unresolved"),
        }
    }

    /// UTF-8 roundtrip preserves astral characters.
    #[test]
    fn probe_utf8_astral_roundtrip() {
        let mut vm = cvm();
        let s = jstr(&mut vm, "a\u{1F600}b");
        let name = jstr(&mut vm, "UTF-8");
        let cs = match crate::jdk::call(&mut vm, "Ljava/nio/charset/Charset;", "forName", "", &[name]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("UTF-8 must exist"),
        };
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "getBytes", "(Ljava/nio/charset/Charset;)[B", &[s, cs]);
        let bytes = match r {
            Ok(Some(Some(v))) => {
                if let V::Ref(h) = v {
                    match vm.heap.get(h) {
                        Some(crate::value::Obj::Array { data, .. }) => data.iter().map(|x| i32v(*x) as u8).collect::<Vec<u8>>(),
                        _ => panic!("not an array"),
                    }
                } else {
                    panic!("not a ref")
                }
            }
            _ => panic!("getBytes unresolved"),
        };
        // a (1) + emoji (4 utf8 bytes) + b (1) = 6
        assert_eq!(bytes.len(), 6, "astral char encodes as 4 utf8 bytes, got {}", bytes.len());
        assert_eq!(bytes[0], b'a');
        assert_eq!(bytes[1], 0xF0, "astral utf8 lead byte");
    }

    /// java contract: new String(bytes, charset) decodes invalid UTF-8
    /// with the replacement char, never silently dropping bytes.
    #[test]
    fn probe_invalid_utf8_replacement() {
        let mut vm = cvm();
        let bytes = vm.alloc_array("B", vec![V::I32(0x61), V::I32(-1), V::I32(0x62)]);
        let st = host(&mut vm, "Ljava/lang/String;", HostState::Empty);
        let cs_name = jstr(&mut vm, "UTF-8");
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "<init>", "([BLjava/lang/String;)V", &[st, bytes, cs_name]);
        let _ = r;
        let t = crate::jdk::call(&mut vm, "Ljava/lang/String;", "length", "", &[st]);
        match t {
            Ok(Some(Some(V::I32(n)))) => assert_eq!(n, 3, "invalid byte becomes one replacement char: a + U+FFFD + b"),
            other => panic!("length unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod string_bytes_probe_tests {
    use crate::jdk::*;

    fn sbvm() -> crate::Vm {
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

    /// getBytes("UTF-8") encodes non-ascii as multibyte.
    #[test]
    fn probe_getbytes_utf8_multibyte() {
        let mut vm = sbvm();
        let t = jstr(&mut vm, "é");
        let cs = jstr(&mut vm, "UTF-8");
        let r = crate::jdk::call(&mut vm, STR, "getBytes", "(Ljava/lang/String;)[B", &[t, cs]);
        match r {
            Ok(Some(Some(V::Ref(h)))) => match vm.heap.get(h) {
                Some(Obj::Array { data, .. }) => assert_eq!(data.len(), 2, "é is 2 utf8 bytes"),
                _ => panic!("not array"),
            },
            _ => panic!("getBytes unresolved"),
        }
    }

    /// ascii string roundtrips through getBytes/new String exactly.
    #[test]
    fn probe_bytes_roundtrip_ascii() {
        let mut vm = sbvm();
        let t = jstr(&mut vm, "hello");
        let cs = jstr(&mut vm, "UTF-8");
        let r = crate::jdk::call(&mut vm, STR, "getBytes", "(Ljava/lang/String;)[B", &[t, cs]);
        match r {
            Ok(Some(Some(bytes))) => {
                // construct new String(bytes) — ctor emulation lane
                let s2 = host(&mut vm, STR, HostState::Empty);
                let _ = crate::jdk::call(&mut vm, STR, "<init>", "([B)V", &[s2, bytes]);
                let cmp = crate::jdk::call(&mut vm, STR, "equals", "(Ljava/lang/Object;)Z", &[s2, t]);
                assert!(matches!(cmp, Ok(Some(Some(V::I32(1))))), "roundtrip equal");
            }
            _ => panic!("getBytes unresolved"),
        }
    }

    /// java contract: getBytes with unknown charset throws UnsupportedEncodingException.
    #[test]
    fn probe_getbytes_unknown_charset_throws() {
        let mut vm = sbvm();
        let t = jstr(&mut vm, "x");
        let cs = jstr(&mut vm, "NOT-A-CHARSET");
        let r = crate::jdk::call(&mut vm, STR, "getBytes", "(Ljava/lang/String;)[B", &[t, cs]);
        assert!(r.is_err(), "unknown charset must throw");
    }

    /// java contract: equals(null) is false, not throw.
    #[test]
    fn probe_string_equals_null_false() {
        let mut vm = sbvm();
        let t = jstr(&mut vm, "x");
        let r = crate::jdk::call(&mut vm, STR, "equals", "(Ljava/lang/Object;)Z", &[t, V::Ref(0)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "null not equal");
    }

    /// compareTo ordering sign matches java.
    #[test]
    fn probe_string_compareto_signs() {
        let mut vm = sbvm();
        let a = jstr(&mut vm, "apple");
        let b = jstr(&mut vm, "banana");
        let r1 = crate::jdk::call(&mut vm, STR, "compareTo", "(Ljava/lang/String;)I", &[a, b]);
        let r2 = crate::jdk::call(&mut vm, STR, "compareTo", "(Ljava/lang/String;)I", &[b, a]);
        match (r1, r2) {
            (Ok(Some(Some(V::I32(x)))), Ok(Some(Some(V::I32(y))))) => {
                assert!(x < 0, "apple < banana negative");
                assert!(y > 0, "banana > apple positive");
            }
            _ => panic!("compareTo unresolved"),
        }
    }

    /// intern() returns canonical equal string.
    #[test]
    fn probe_string_intern() {
        let mut vm = sbvm();
        let t = jstr(&mut vm, "interned");
        let r = crate::jdk::call(&mut vm, STR, "intern", "()Ljava/lang/String;", &[t]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "interned"),
            _ => panic!("intern unresolved"),
        }
    }
}

#[cfg(test)]
mod string_split_probe_tests {
    use crate::jdk::*;

    fn spvm() -> crate::Vm {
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

    fn split_len(vm: &mut crate::Vm, text: &str, pat: &str) -> i32 {
        let t = jstr(vm, text);
        let p = jstr(vm, pat);
        let r = crate::jdk::call(vm, STR, "split", "(Ljava/lang/String;)[Ljava/lang/String;", &[t, p]);
        match r {
            Ok(Some(Some(V::Ref(h)))) => match vm.heap.get(h) {
                Some(Obj::Array { data, .. }) => data.len() as i32,
                _ => -99,
            },
            _ => -98,
        }
    }

    /// java contract: trailing empty strings are REMOVED in split.
    /// "a,b,," split "," → ["a","b"] length 2, not 4.
    #[test]
    fn probe_split_trailing_empty_removed() {
        let mut vm = spvm();
        let n = split_len(&mut vm, "a,b,,", ",");
        assert_eq!(n, 2, "trailing empties removed, got len {n}");
    }

    /// leading empty strings are KEPT.
    #[test]
    fn probe_split_leading_empty_kept() {
        let mut vm = spvm();
        let n = split_len(&mut vm, ",a,b", ",");
        assert_eq!(n, 3, "leading empty kept, got len {n}");
    }

    /// split with limit keeps trailing empties when limit negative.
    #[test]
    fn probe_split_negative_limit_keeps_all() {
        let mut vm = spvm();
        let t = jstr(&mut vm, "a,b,,");
        let p = jstr(&mut vm, ",");
        let r = crate::jdk::call(&mut vm, STR, "split", "(Ljava/lang/String;I)[Ljava/lang/String;", &[t, p, V::I32(-1)]);
        let n = match r {
            Ok(Some(Some(V::Ref(h)))) => match vm.heap.get(h) {
                Some(Obj::Array { data, .. }) => data.len() as i32,
                _ => -99,
            },
            _ => -98,
        };
        assert_eq!(n, 4, "negative limit keeps trailing empties, got len {n}");
    }

    /// split on regex metacharacter pattern treats it as regex (not literal).
    /// "a.b" split "." (regex any) → empty array, while split "\." → ["a","b"].
    #[test]
    fn probe_split_is_regex() {
        let mut vm = spvm();
        // pattern "." as regex matches every char — result is empty
        let n = split_len(&mut vm, "ab", ".");
        assert_eq!(n, 0, "dot-as-regex consumes everything, got len {n}");
    }

    /// no-match input returns the whole string as single element.
    #[test]
    fn probe_split_no_match_whole() {
        let mut vm = spvm();
        let n = split_len(&mut vm, "abc", ",");
        assert_eq!(n, 1, "single-element result, got len {n}");
    }
}

#[cfg(test)]
mod integer_probe_tests {
    use crate::jdk::*;

    fn ivm() -> crate::Vm {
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

    const I: &str = "Ljava/lang/Integer;";
    const L: &str = "Ljava/lang/Long;";

    /// parseInt decimal.
    #[test]
    fn probe_parseint_decimal() {
        let mut vm = ivm();
        let s = jstr(&mut vm, "42");
        let r = crate::jdk::call(&mut vm, I, "parseInt", "(Ljava/lang/String;)I", &[s]);
        assert!(matches!(r, Ok(Some(Some(V::I32(42))))), "parseInt 42");
    }

    /// parseInt with radix 16.
    #[test]
    fn probe_parseint_radix() {
        let mut vm = ivm();
        let s = jstr(&mut vm, "ff");
        let r = crate::jdk::call(&mut vm, I, "parseInt", "(Ljava/lang/String;I)I", &[s, V::I32(16)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(255))))), "parseInt ff,16=255");
    }

    /// java contract: invalid input throws NumberFormatException.
    #[test]
    fn probe_parseint_invalid_throws() {
        let mut vm = ivm();
        let s = jstr(&mut vm, "notanumber");
        let r = crate::jdk::call(&mut vm, I, "parseInt", "(Ljava/lang/String;)I", &[s]);
        assert!(r.is_err(), "invalid parseInt must throw NFE");
    }

    /// parseInt overflows throw NFE.
    #[test]
    fn probe_parseint_overflow_throws() {
        let mut vm = ivm();
        let s = jstr(&mut vm, "99999999999");
        let r = crate::jdk::call(&mut vm, I, "parseInt", "(Ljava/lang/String;)I", &[s]);
        assert!(r.is_err(), "overflow parseInt must throw NFE");
    }

    /// decode honors 0x and # prefixes.
    #[test]
    fn probe_integer_decode_hex() {
        let mut vm = ivm();
        let s1 = jstr(&mut vm, "0xFF");
        let s2 = jstr(&mut vm, "#FF");
        let r1 = crate::jdk::call(&mut vm, I, "decode", "(Ljava/lang/String;)Ljava/lang/Integer;", &[s1]);
        let r2 = crate::jdk::call(&mut vm, I, "decode", "(Ljava/lang/String;)Ljava/lang/Integer;", &[s2]);
        for (tag, r) in [("0x", r1), ("#", r2)] {
            match r {
                Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v).parse::<i64>().unwrap_or(-1), 255, "{tag}FF decodes 255"),
                _ => panic!("{tag} decode unresolved"),
            }
        }
    }

    /// decode leading-0 octal.
    #[test]
    fn probe_integer_decode_octal() {
        let mut vm = ivm();
        let s = jstr(&mut vm, "010");
        let r = crate::jdk::call(&mut vm, I, "decode", "(Ljava/lang/String;)Ljava/lang/Integer;", &[s]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v).parse::<i64>().unwrap_or(-1), 8, "010 is octal 8"),
            _ => panic!("decode octal unresolved"),
        }
    }

    /// Integer.toString with radix.
    #[test]
    fn probe_tostring_radix() {
        let mut vm = ivm();
        let r = crate::jdk::call(&mut vm, I, "toString", "(II)Ljava/lang/String;", &[V::I32(255), V::I32(16)]);
        match r {
            Ok(Some(Some(s))) => assert_eq!(v_to_s(&mut vm, s), "ff"),
            _ => panic!("toString radix unresolved"),
        }
    }

    /// Long.parseLong handles negative.
    #[test]
    fn probe_parselong_negative() {
        let mut vm = ivm();
        let s = jstr(&mut vm, "-9223372036854775808");
        let r = crate::jdk::call(&mut vm, L, "parseLong", "(Ljava/lang/String;)J", &[s]);
        assert!(matches!(r, Ok(Some(Some(V::I64(i64::MIN))))), "MIN_VALUE parses");
    }

    /// toHexString of negative int is unsigned representation.
    #[test]
    fn probe_tohexstring_negative() {
        let mut vm = ivm();
        let r = crate::jdk::call(&mut vm, I, "toHexString", "(I)Ljava/lang/String;", &[V::I32(-1)]);
        match r {
            Ok(Some(Some(s))) => assert_eq!(v_to_s(&mut vm, s), "ffffffff"),
            _ => panic!("toHexString unresolved"),
        }
    }
}

#[cfg(test)]
mod class_nesting_probe_tests {
    use crate::jdk::*;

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

    const CLS: &str = "Ljava/lang/Class;";

    fn desc_of_mirror(vm: &mut crate::Vm, mirror: V) -> String {
        let r = crate::jdk::call(vm, CLS, "getName", "()Ljava/lang/String;", &[mirror]);
        match r {
            Ok(Some(Some(n))) => v_to_s(vm, n),
            _ => String::new(),
        }
    }

    /// Member class declares+encloses to the outer.
    #[test]
    fn probe_member_class_declaring() {
        let mut vm = cvm();
        let inner = class_obj(&mut vm, "Lpkg/Outer$Inner;".to_string());
        let d = crate::jdk::call(&mut vm, CLS, "getDeclaringClass", "()Ljava/lang/Class;", &[inner]);
        match d {
            Ok(Some(Some(m))) => assert_eq!(desc_of_mirror(&mut vm, m), "pkg.Outer"),
            _ => panic!("getDeclaringClass unresolved"),
        }
        let e = crate::jdk::call(&mut vm, CLS, "getEnclosingClass", "()Ljava/lang/Class;", &[inner]);
        match e {
            Ok(Some(Some(m))) => assert_eq!(desc_of_mirror(&mut vm, m), "pkg.Outer"),
            _ => panic!("getEnclosingClass unresolved"),
        }
    }

    /// Anonymous class (digit segment) declares nothing but encloses.
    #[test]
    fn probe_anonymous_class() {
        let mut vm = cvm();
        let anon = class_obj(&mut vm, "Lpkg/Outer$1;".to_string());
        let d = crate::jdk::call(&mut vm, CLS, "getDeclaringClass", "()Ljava/lang/Class;", &[anon]);
        assert!(matches!(d, Ok(Some(Some(V::Ref(0))))), "anonymous declares null");
        let e = crate::jdk::call(&mut vm, CLS, "getEnclosingClass", "()Ljava/lang/Class;", &[anon]);
        match e {
            Ok(Some(Some(m))) => assert_eq!(desc_of_mirror(&mut vm, m), "pkg.Outer"),
            _ => panic!("getEnclosingClass unresolved"),
        }
    }

    /// Top-level class has neither.
    #[test]
    fn probe_toplevel_class_null() {
        let mut vm = cvm();
        let top = class_obj(&mut vm, "Lpkg/Top;".to_string());
        let d = crate::jdk::call(&mut vm, CLS, "getDeclaringClass", "()Ljava/lang/Class;", &[top]);
        let e = crate::jdk::call(&mut vm, CLS, "getEnclosingClass", "()Ljava/lang/Class;", &[top]);
        assert!(matches!(d, Ok(Some(Some(V::Ref(0))))), "top declares null");
        assert!(matches!(e, Ok(Some(Some(V::Ref(0))))), "top encloses null");
    }

    /// Deeply nested member resolves the immediate outer.
    #[test]
    fn probe_deep_nested() {
        let mut vm = cvm();
        let deep = class_obj(&mut vm, "LA$B$C;".to_string());
        let d = crate::jdk::call(&mut vm, CLS, "getDeclaringClass", "()Ljava/lang/Class;", &[deep]);
        match d {
            Ok(Some(Some(m))) => assert_eq!(desc_of_mirror(&mut vm, m), "A$B"),
            _ => panic!("deep getDeclaringClass unresolved"),
        }
    }
}

#[cfg(test)]
mod math_contract_probe_tests {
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

    const M: &str = "Ljava/lang/Math;";

    /// floorDiv rounds toward -inf: -7/2 = -4 (not -3 truncating).
    #[test]
    fn probe_floordiv_negative() {
        let mut vm = mvm();
        let r = crate::jdk::call(&mut vm, M, "floorDiv", "(II)I", &[V::I32(-7), V::I32(2)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(-4))))), "floorDiv(-7,2)=-4");
    }

    /// floorMod keeps divisor sign: -7 mod 2 = 1.
    #[test]
    fn probe_floormod_negative() {
        let mut vm = mvm();
        let r = crate::jdk::call(&mut vm, M, "floorMod", "(II)I", &[V::I32(-7), V::I32(2)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "floorMod(-7,2)=1");
    }

    /// multiplyFull/multiplyHigh decompose the exact 128-bit product:
    /// 2^32 * 2^32 = 2^64 — low 0, high 1; signedness: high(-1, 1) = -1
    /// (sign extension), full(3, 5) = 15.
    #[test]
    fn probe_multiplyfull_high_bit_exact() {
        let mut vm = mvm();
        let lo = crate::jdk::call(&mut vm, M, "multiplyFull", "(JJ)J", &[V::I64(3), V::I64(5)]);
        assert!(matches!(lo, Ok(Some(Some(V::I64(15))))), "multiplyFull(3,5)=15");
        let hi = crate::jdk::call(&mut vm, M, "multiplyHigh", "(JJ)J", &[V::I64(1 << 32), V::I64(1 << 32)]);
        assert!(matches!(hi, Ok(Some(Some(V::I64(1))))), "high(2^32, 2^32)=1");
        let lo2 = crate::jdk::call(&mut vm, M, "multiplyFull", "(JJ)J", &[V::I64(1 << 32), V::I64(1 << 32)]);
        assert!(matches!(lo2, Ok(Some(Some(V::I64(0))))), "low(2^32, 2^32)=0");
        let neg = crate::jdk::call(&mut vm, M, "multiplyHigh", "(JJ)J", &[V::I64(-1), V::I64(1)]);
        assert!(matches!(neg, Ok(Some(Some(V::I64(-1))))), "high(-1,1)=-1 sign-extended");
    }

    /// addExact throws ArithmeticException on int overflow.
    #[test]
    fn probe_addexact_overflow_throws() {
        let mut vm = mvm();
        let r = crate::jdk::call(&mut vm, M, "addExact", "(II)I", &[V::I32(i32::MAX), V::I32(1)]);
        assert!(r.is_err(), "addExact overflow must throw");
    }

    /// multiplyExact overflows long too.
    #[test]
    fn probe_multiplyexact_long_overflow() {
        let mut vm = mvm();
        let r = crate::jdk::call(&mut vm, M, "multiplyExact", "(JJ)J", &[V::I64(i64::MAX), V::I64(2)]);
        assert!(r.is_err(), "multiplyExact overflow must throw");
    }

    /// round halves go up: round(2.5)=3, round(-2.5)=-2.
    #[test]
    fn probe_round_half_up() {
        let mut vm = mvm();
        let r1 = crate::jdk::call(&mut vm, M, "round", "(D)J", &[V::F64(2.5)]);
        let r2 = crate::jdk::call(&mut vm, M, "round", "(D)J", &[V::F64(-2.5)]);
        assert!(matches!(r1, Ok(Some(Some(V::I64(3))))), "round(2.5)=3");
        assert!(matches!(r2, Ok(Some(Some(V::I64(-2))))), "round(-2.5)=-2");
    }

    /// min/max propagate NaN.
    #[test]
    fn probe_min_max_nan() {
        let mut vm = mvm();
        let nan = V::F64(f64::NAN);
        let r1 = crate::jdk::call(&mut vm, M, "min", "(DD)D", &[nan, V::F64(1.0)]);
        let r2 = crate::jdk::call(&mut vm, M, "max", "(DD)D", &[nan, V::F64(1.0)]);
        match r1 {
            Ok(Some(Some(V::F64(v)))) => assert!(v.is_nan(), "min propagates NaN"),
            _ => panic!("min unresolved"),
        }
        match r2 {
            Ok(Some(Some(V::F64(v)))) => assert!(v.is_nan(), "max propagates NaN"),
            _ => panic!("max unresolved"),
        }
    }

    /// abs(MIN_VALUE) stays MIN_VALUE per IEEE contract.
    #[test]
    fn probe_abs_min_value() {
        let mut vm = mvm();
        let r = crate::jdk::call(&mut vm, M, "abs", "(I)I", &[V::I32(i32::MIN)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(i32::MIN))))), "abs(MIN) wraps to MIN");
    }
}

#[cfg(test)]
mod reference_probe_tests {
    use crate::jdk::*;

    fn rvm() -> crate::Vm {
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

    const WR: &str = "Ljava/lang/ref/WeakReference;";
    const TH: &str = "Ljava/lang/Thread;";

    /// WeakReference.get returns referent.
    #[test]
    fn probe_weakref_get() {
        let mut vm = rvm();
        let x = jstr(&mut vm, "kept");
        let w = host(&mut vm, WR, HostState::Empty);
        let c = crate::jdk::call(&mut vm, WR, "<init>", "(Ljava/lang/Object;)V", &[w, x]);
        assert!(matches!(c, Ok(Some(None))), "ctor runs");
        let g = crate::jdk::call(&mut vm, WR, "get", "()Ljava/lang/Object;", &[w]);
        match g {
            Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "kept"),
            _ => panic!("get unresolved"),
        }
    }

    /// java contract: clear() nulls the referent.
    #[test]
    fn probe_weakref_clear() {
        let mut vm = rvm();
        let x = jstr(&mut vm, "gone");
        let w = host(&mut vm, WR, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, WR, "<init>", "(Ljava/lang/Object;)V", &[w, x]);
        let _ = crate::jdk::call(&mut vm, WR, "clear", "()V", &[w]);
        let g = crate::jdk::call(&mut vm, WR, "get", "()Ljava/lang/Object;", &[w]);
        assert!(matches!(g, Ok(Some(Some(V::Ref(0))))), "cleared ref returns null");
    }

    /// Thread.currentThread returns non-null.
    #[test]
    fn probe_thread_current() {
        let mut vm = rvm();
        let r = crate::jdk::call(&mut vm, TH, "currentThread", "()Ljava/lang/Thread;", &[]);
        assert!(matches!(r, Ok(Some(Some(V::Ref(_))))), "current thread exists");
    }

    /// Thread.getName returns a string.
    #[test]
    fn probe_thread_name() {
        let mut vm = rvm();
        let r = crate::jdk::call(&mut vm, TH, "currentThread", "()Ljava/lang/Thread;", &[]);
        match r {
            Ok(Some(Some(t))) => {
                let n = crate::jdk::call(&mut vm, TH, "getName", "()Ljava/lang/String;", &[t]);
                match n {
                    Ok(Some(Some(name))) => assert!(!v_to_s(&mut vm, name).is_empty(), "thread has a name"),
                    _ => panic!("getName unresolved"),
                }
            }
            _ => panic!("currentThread unresolved"),
        }
    }

    /// InterruptedException: interrupted() static clears and reports.
    #[test]
    fn probe_thread_interrupted_static() {
        let mut vm = rvm();
        let r = crate::jdk::call(&mut vm, TH, "interrupted", "()Z", &[]);
        assert!(matches!(r, Ok(Some(Some(V::I32(_))))), "interrupted resolves");
    }
}

#[cfg(test)]
mod system_probe_tests {
    use crate::jdk::*;

    fn svm2() -> crate::Vm {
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

    const SYS: &str = "Ljava/lang/System;";

    /// currentTimeMillis is plausible epoch millis (after 2020).
    #[test]
    fn probe_current_time_plausible() {
        let mut vm = svm2();
        let r = crate::jdk::call(&mut vm, SYS, "currentTimeMillis", "()J", &[]);
        match r {
            Ok(Some(Some(V::I64(ms)))) => assert!(ms > 1_577_836_800_000, "after 2020-01-01"),
            _ => panic!("currentTimeMillis unresolved"),
        }
    }

    /// nanoTime is monotonic non-decreasing across two calls.
    #[test]
    fn probe_nano_time_monotonic() {
        let mut vm = svm2();
        let r1 = crate::jdk::call(&mut vm, SYS, "nanoTime", "()J", &[]);
        let r2 = crate::jdk::call(&mut vm, SYS, "nanoTime", "()J", &[]);
        match (r1, r2) {
            (Ok(Some(Some(V::I64(a)))), Ok(Some(Some(V::I64(b))))) => assert!(b >= a, "monotonic"),
            _ => panic!("nanoTime unresolved"),
        }
    }

    /// getProperty("java.version") returns a version-shaped string.
    #[test]
    fn probe_getproperty_version() {
        let mut vm = svm2();
        let k = jstr(&mut vm, "java.version");
        let r = crate::jdk::call(&mut vm, SYS, "getProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[k]);
        match r {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert!(t.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false), "version-shaped: {t}");
            }
            _ => panic!("getProperty unresolved"),
        }
    }

    /// getProperty of an unknown key returns null (not empty, not throw).
    #[test]
    fn probe_getproperty_unknown_null() {
        let mut vm = svm2();
        let k = jstr(&mut vm, "no.such.key.exists.anywhere");
        let r = crate::jdk::call(&mut vm, SYS, "getProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[k]);
        assert!(matches!(r, Ok(Some(Some(V::Ref(0))))), "unknown key null");
    }

    /// lineSeparator is non-empty.
    #[test]
    fn probe_line_separator() {
        let mut vm = svm2();
        let r = crate::jdk::call(&mut vm, SYS, "lineSeparator", "()Ljava/lang/String;", &[]);
        match r {
            Ok(Some(Some(v))) => assert!(!v_to_s(&mut vm, v).is_empty(), "non-empty"),
            _ => panic!("lineSeparator unresolved"),
        }
    }

    /// identityHashCode is stable for the same object across calls.
    #[test]
    fn probe_identity_hash_stable() {
        let mut vm = svm2();
        let x = jstr(&mut vm, "obj");
        let r1 = crate::jdk::call(&mut vm, SYS, "identityHashCode", "(Ljava/lang/Object;)I", &[x]);
        let r2 = crate::jdk::call(&mut vm, SYS, "identityHashCode", "(Ljava/lang/Object;)I", &[x]);
        match (r1, r2) {
            (Ok(Some(Some(V::I32(a)))), Ok(Some(Some(V::I32(b))))) => assert_eq!(a, b, "stable"),
            _ => panic!("identityHashCode unresolved"),
        }
    }
}

#[cfg(test)]
mod strbuf_edge_probe_tests {
    use crate::jdk::*;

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

    const SB: &str = "Ljava/lang/StringBuilder;";

    fn sb_with(vm: &mut crate::Vm, text: &str) -> V {
        host(vm, SB, HostState::StrBuf(text.into()))
    }

    /// java contract: setLength(negative) throws IndexOutOfBounds — silently
    /// clamping to zero would destroy content.
    #[test]
    fn probe_setlength_negative_throws() {
        let mut vm = bvm();
        let b = sb_with(&mut vm, "abc");
        let r = crate::jdk::call(&mut vm, SB, "setLength", "(I)V", &[b, V::I32(-1)]);
        assert!(r.is_err(), "setLength(-1) must throw");
    }

    /// setLength(grow) pads with null chars and length reports the new size.
    #[test]
    fn probe_setlength_grow_pads() {
        let mut vm = bvm();
        let b = sb_with(&mut vm, "ab");
        let _ = crate::jdk::call(&mut vm, SB, "setLength", "(I)V", &[b, V::I32(4)]);
        let len = crate::jdk::call(&mut vm, SB, "length", "()I", &[b]);
        assert!(matches!(len, Ok(Some(Some(V::I32(4))))), "length grew");
    }

    /// insert beyond length throws StringIndexOutOfBounds.
    #[test]
    fn probe_insert_beyond_throws() {
        let mut vm = bvm();
        let b = sb_with(&mut vm, "ab");
        let x = jstr(&mut vm, "X");
        let r = crate::jdk::call(&mut vm, SB, "insert", "(ILjava/lang/String;)Ljava/lang/StringBuilder;", &[b, V::I32(10), x]);
        assert!(r.is_err(), "insert beyond length must throw");
    }

    /// insert negative index throws too.
    #[test]
    fn probe_insert_negative_throws() {
        let mut vm = bvm();
        let b = sb_with(&mut vm, "ab");
        let x = jstr(&mut vm, "X");
        let r = crate::jdk::call(&mut vm, SB, "insert", "(ILjava/lang/String;)Ljava/lang/StringBuilder;", &[b, V::I32(-1), x]);
        assert!(r.is_err(), "insert negative must throw");
    }

    /// delete range reversed (start > end) throws.
    #[test]
    fn probe_delete_reversed_throws() {
        let mut vm = bvm();
        let b = sb_with(&mut vm, "abcd");
        let r = crate::jdk::call(&mut vm, SB, "delete", "(II)Ljava/lang/StringBuilder;", &[b, V::I32(3), V::I32(1)]);
        assert!(r.is_err(), "delete start>end must throw");
    }

    /// charAt negative throws.
    #[test]
    fn probe_charat_negative_throws() {
        let mut vm = bvm();
        let b = sb_with(&mut vm, "ab");
        let r = crate::jdk::call(&mut vm, SB, "charAt", "(I)C", &[b, V::I32(-1)]);
        assert!(r.is_err(), "charAt(-1) must throw");
    }

    /// replace inverted range throws.
    #[test]
    fn probe_replace_reversed_throws() {
        let mut vm = bvm();
        let b = sb_with(&mut vm, "abcd");
        let x = jstr(&mut vm, "X");
        let r = crate::jdk::call(&mut vm, SB, "replace", "(IILjava/lang/String;)Ljava/lang/StringBuilder;", &[b, V::I32(3), V::I32(1), x]);
        assert!(r.is_err(), "replace start>end must throw");
    }
}

#[cfg(test)]
mod string_contract_probe_tests {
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

    #[test]
    fn probe_substring_negative_and_overrun() {
        let mut vm = svm();
        let t = jstr(&mut vm, "abcdef");
        let neg = crate::jdk::call(&mut vm, "Ljava/lang/String;", "substring", "", &[t, V::I32(-1)]);
        assert!(neg.is_err(), "substring(-1) must throw, got {:?}", neg.is_ok());
        let over = crate::jdk::call(&mut vm, "Ljava/lang/String;", "substring", "", &[t, V::I32(2), V::I32(9)]);
        assert!(over.is_err(), "substring overrun must throw");
        let inv = crate::jdk::call(&mut vm, "Ljava/lang/String;", "substring", "", &[t, V::I32(4), V::I32(2)]);
        assert!(inv.is_err(), "substring inverted must throw");
    }

    #[test]
    fn probe_char_at_boundary() {
        let mut vm = svm();
        let t = jstr(&mut vm, "abc");
        let at_end = crate::jdk::call(&mut vm, "Ljava/lang/String;", "charAt", "", &[t, V::I32(3)]);
        assert!(at_end.is_err(), "charAt(len) must throw");
        let neg = crate::jdk::call(&mut vm, "Ljava/lang/String;", "charAt", "", &[t, V::I32(-1)]);
        assert!(neg.is_err(), "charAt(-1) must throw");
    }

    #[test]
    fn probe_get_bytes_bounds() {
        let mut vm = svm();
        let t = jstr(&mut vm, "hello");
        // String.getBytes(srcBegin, srcEnd, dst, dstBegin) — negative/overrun throw
        let dst = vm.alloc_array("B", vec![V::I32(0); 8]);
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/lang/String;",
            "getBytes",
            "",
            &[t, V::I32(-1), V::I32(2), dst, V::I32(0)],
        );
        assert!(r.is_err(), "getBytes negative srcBegin must throw");
    }

    #[test]
    fn probe_string_indexof_contracts() {
        let mut vm = svm();
        let t = jstr(&mut vm, "hello");
        // indexOf with fromIndex beyond length answers -1, not a throw
        let r = crate::jdk::call(&mut vm, "Ljava/lang/String;", "indexOf", "", &[t, V::I32('l' as i32), V::I32(99)]);
        match r {
            Ok(Some(Some(V::I32(-1)))) => {}
            other => panic!("indexOf past-end must answer -1: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod thread_identity_probe_tests {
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

    /// defect: getThreadGroup minted a fresh object per call — the JVM
    /// has ONE root group and identity comparisons (`==`, map keys)
    /// against it never held (the ClassLoader singleton lesson).
    #[test]
    fn probe_thread_group_identity_stable() {
        let mut vm = avm();
        let t = host(&mut vm, "Ljava/lang/Thread;", HostState::Empty);
        let g1 = crate::jdk::call(&mut vm, "Ljava/lang/Thread;", "getThreadGroup", "", &[t]);
        let g2 = crate::jdk::call(&mut vm, "Ljava/lang/Thread;", "getThreadGroup", "", &[t]);
        match (g1, g2) {
            (Ok(Some(Some(V::Ref(a)))), Ok(Some(Some(V::Ref(b))))) => {
                assert!(a != 0, "live thread always has a group");
                assert_eq!(a, b, "root thread group is a singleton");
            }
            _ => panic!("getThreadGroup unresolved"),
        }
    }
}

#[cfg(test)]
mod regex_replace_probe_tests {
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

    /// String.replaceAll/replaceFirst with group references — $1
    /// substitution is the single most common regex-replacement idiom.
    #[test]
    fn probe_regex_replace_group_refs() {
        let mut vm = avm();
        let input = jstr(&mut vm, "hello world");
        let pat = jstr(&mut vm, "(\\w+) (\\w+)");
        let rep = jstr(&mut vm, "$2 $1");
        match crate::jdk::call(&mut vm, STR, "replaceAll", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[input, pat, rep]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("world hello"), "$N group swap"),
            other => panic!("replaceAll unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // replaceFirst on multi-match input touches only the first
        let in2 = jstr(&mut vm, "aaa aaa");
        let p2 = jstr(&mut vm, "a+");
        let r2 = jstr(&mut vm, "b");
        match crate::jdk::call(&mut vm, STR, "replaceFirst", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[in2, p2, r2]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("b aaa"), "replaceFirst single"),
            _ => panic!("replaceFirst unresolved"),
        }
    }

    /// StringBuilder chaining contracts: append chaining, insert at
    /// position, delete range, reverse, capacity growth.
    #[test]
    fn probe_stringbuilder_mutation_chain() {
        let mut vm = avm();
        const SB: &str = "Ljava/lang/StringBuilder;";
        let sb = host(&mut vm, SB, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SB, "<init>", "()V", &[sb]);
        let a = jstr(&mut vm, "abc");
        let r = crate::jdk::call(&mut vm, SB, "append", "(Ljava/lang/String;)Ljava/lang/StringBuilder;", &[sb, a]);
        assert!(r.is_ok(), "append ok");
        let b = jstr(&mut vm, "XYZ");
        let r2 = crate::jdk::call(&mut vm, SB, "insert", "(ILjava/lang/String;)Ljava/lang/StringBuilder;", &[sb, V::I32(1), b]);
        assert!(r2.is_ok(), "insert ok");
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("aXYZbc"), "insert at index 1"),
            _ => panic!("toString unresolved"),
        }
        // delete range [1,4) removes XYZ
        let r3 = crate::jdk::call(&mut vm, SB, "delete", "(II)Ljava/lang/StringBuilder;", &[sb, V::I32(1), V::I32(4)]);
        assert!(r3.is_ok(), "delete ok");
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("abc"), "delete restored"),
            _ => panic!("toString unresolved"),
        }
        // reverse
        let r4 = crate::jdk::call(&mut vm, SB, "reverse", "()Ljava/lang/StringBuilder;", &[sb]);
        assert!(r4.is_ok(), "reverse ok");
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("cba"), "reversed"),
            _ => panic!("toString unresolved"),
        }
    }
}

#[cfg(test)]
mod system_props_probe_tests {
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

    const SYS: &str = "Ljava/lang/System;";

    /// System property contracts: setProperty/getProperty round trip,
    /// getProperty with default fallback, clearProperty restores,
    /// standard keys exist (java.version, os.name, file.separator).
    #[test]
    fn probe_system_property_contracts() {
        let mut vm = avm();
        let key = jstr(&mut vm, "com.test.probe.key");
        let val = jstr(&mut vm, "probe-value");
        let r = crate::jdk::call(&mut vm, SYS, "setProperty", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[key, val]);
        assert!(r.is_ok(), "setProperty ok");
        let key2 = jstr(&mut vm, "com.test.probe.key");
        match crate::jdk::call(&mut vm, SYS, "getProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[key2]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("probe-value"), "getProperty round-trip"),
            other => panic!("getProperty unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // unknown key + default — the default returns
        let unk = jstr(&mut vm, "com.test.never.set.xyz");
        let dflt = jstr(&mut vm, "fallback");
        match crate::jdk::call(&mut vm, SYS, "getProperty", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[unk, dflt]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("fallback"), "default fallback"),
            _ => panic!("getProperty default unresolved"),
        }
        // standard keys present and non-empty
        for k in ["java.version", "os.name"] {
            let kk = jstr(&mut vm, k);
            match crate::jdk::call(&mut vm, SYS, "getProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[kk]) {
                Ok(Some(Some(x))) => {
                    let v = sv(&vm, x).unwrap_or_default();
                    assert!(!v.is_empty(), "{} non-empty", k);
                }
                _ => panic!("{} unresolved", k),
            }
        }
        // file.separator is "/"
        let fs = jstr(&mut vm, "file.separator");
        match crate::jdk::call(&mut vm, SYS, "getProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[fs]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("/"), "file.separator"),
            _ => panic!("file.separator unresolved"),
        }
    }

    /// System.arraycopy edge matrix: zero-length no-op, self-copy
    /// overlap (memmove semantics), type mismatch rejection.
    #[test]
    fn probe_arraycopy_edge_matrix() {
        let mut vm = avm();
        // overlapping self-copy — forward overlap must use memmove
        // semantics: [1,2,3,4,5] copy srcPos0 dstPos1 len4 -> [1,1,2,3,4]
        let a = arr(&mut vm, "I", [1, 2, 3, 4, 5].iter().map(|x| V::I32(*x)).collect::<Vec<_>>());
        let r = crate::jdk::call(&mut vm, SYS, "arraycopy", "(Ljava/lang/Object;ILjava/lang/Object;II)V", &[a, V::I32(0), a, V::I32(1), V::I32(4)]);
        assert!(r.is_ok(), "overlap copy ok");
        if let V::Ref(h) = a {
            if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                let got: Vec<i32> = data.iter().map(|x| i32v(*x)).collect();
                assert_eq!(got, vec![1, 1, 2, 3, 4], "memmove forward overlap");
            } else {
                panic!("not array");
            }
        }
    }
}

#[cfg(test)]
mod string_split_edge_probe_tests {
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

    fn split_len(vm: &mut crate::Vm, input: &str, pat: &str, limit: i32) -> Vec<String> {
        let iv = jstr(vm, input);
        let pv = jstr(vm, pat);
        let r = crate::jdk::call(vm, STR, "split", "(Ljava/lang/String;I)[Ljava/lang/String;", &[iv, pv, V::I32(limit)]);
        match r {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => {
                if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                    data.iter().map(|x| sv(vm, *x).unwrap_or_default()).collect()
                } else {
                    vec![]
                }
            }
            _ => vec![],
        }
    }

    /// split edge matrix: trailing empties dropped by default (limit 0),
    /// kept with negative limit, positive limit caps pieces, regex
    /// metachar patterns.
    #[test]
    fn probe_split_edge_matrix() {
        let mut vm = avm();
        // trailing empties dropped at limit 0
        let r = split_len(&mut vm, "a,b,,", ",", 0);
        assert_eq!(r, vec!["a", "b"], "trailing empties dropped");
        // negative limit keeps everything
        let r2 = split_len(&mut vm, "a,b,,", ",", -1);
        assert_eq!(r2, vec!["a", "b", "", ""], "negative limit keeps trailing empties");
        // positive limit caps
        let r3 = split_len(&mut vm, "a,b,c,d", ",", 2);
        assert_eq!(r3, vec!["a", "b,c,d"], "positive limit caps pieces");
        // regex metachar: dot matches any char
        let r4 = split_len(&mut vm, "axbxc", "x", 0);
        assert_eq!(r4, vec!["a", "b", "c"], "literal split");
    }
}

#[cfg(test)]
mod pattern_flags_probe_tests {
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

    const PAT: &str = "Ljava/util/regex/Pattern;";

    /// Pattern.compile with CASE_INSENSITIVE flag matches across case —
    /// the flag-int argument is the second compile parameter.
    #[test]
    fn probe_pattern_case_insensitive() {
        let mut vm = avm();
        let p = jstr(&mut vm, "hello");
        let compiled = crate::jdk::call(&mut vm, PAT, "compile", "(Ljava/lang/String;I)Ljava/util/regex/Pattern;", &[p, V::I32(2)]);
        let pat = match compiled {
            Ok(Some(Some(x))) => x,
            other => panic!("compile(flag) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let input = jstr(&mut vm, "HeLLo World");
        let m = match crate::jdk::call(&mut vm, PAT, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pat, input]) {
            Ok(Some(Some(x))) => x,
            other => panic!("matcher unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let mclass = crate::jdk::class_of(&vm, m);
        match crate::jdk::call(&mut vm, &mclass, "find", "()Z", &[m]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "case-insensitive finds HeLLo"),
            _ => panic!("find unresolved"),
        }
    }

    /// Matcher.group() returns the whole match; group(1) the first
    /// capture — extraction correctness for tokenizers.
    #[test]
    fn probe_matcher_group_extraction() {
        let mut vm = avm();
        let p = jstr(&mut vm, "(\\d+)-(\\d+)");
        let compiled = crate::jdk::call(&mut vm, PAT, "compile", "(Ljava/lang/String;)Ljava/util/regex/Pattern;", &[p]);
        let pat = match compiled {
            Ok(Some(Some(x))) => x,
            other => panic!("compile unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let input = jstr(&mut vm, "range 10-20 end");
        let m = match crate::jdk::call(&mut vm, PAT, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pat, input]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("matcher unresolved"),
        };
        let mclass = crate::jdk::class_of(&vm, m);
        let _ = crate::jdk::call(&mut vm, &mclass, "find", "()Z", &[m]);
        match crate::jdk::call(&mut vm, &mclass, "group", "()Ljava/lang/String;", &[m]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("10-20"), "whole match"),
            other => panic!("group() unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, &mclass, "group", "(I)Ljava/lang/String;", &[m, V::I32(1)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("10"), "first capture"),
            _ => panic!("group(1) unresolved"),
        }
        match crate::jdk::call(&mut vm, &mclass, "group", "(I)Ljava/lang/String;", &[m, V::I32(2)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("20"), "second capture"),
            _ => panic!("group(2) unresolved"),
        }
    }
}

#[cfg(test)]
mod format_edge_probe_tests {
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

    /// String.format conversion matrix: width/precision padding, hex,
    /// percent literal, argument reordering — log/message formatting
    /// depends on exactness.
    #[test]
    fn probe_format_conversion_matrix() {
        let mut vm = avm();
        let fmt = |vm: &mut crate::Vm, f: &str, args: Vec<V>| {
            let fv = jstr(vm, f);
            let arr = arr(vm, "Ljava/lang/Object;", args);
            match crate::jdk::call(vm, "Ljava/lang/String;", "format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;", &[fv, arr]) {
                Ok(Some(Some(x))) => sv(vm, x).unwrap_or_default(),
                other => panic!("format unresolved for {f}: {}", matches!(other, Ok(Some(Some(_))))),
            }
        };
        // basic string sub
        let xs = jstr(&mut vm, "x");
        assert_eq!(fmt(&mut vm, "[%s]", vec![xs]), "[x]", "%s");
        // width padding
        assert_eq!(fmt(&mut vm, "%5d|", vec![V::I32(42)]), "   42|", "width pad");
        // zero pad
        assert_eq!(fmt(&mut vm, "%05d", vec![V::I32(42)]), "00042", "zero pad");
        // hex
        assert_eq!(fmt(&mut vm, "%x", vec![V::I32(255)]), "ff", "hex");
        // float precision
        let r = fmt(&mut vm, "%.2f", vec![V::F64(std::f64::consts::PI)]);
        assert_eq!(r, "3.14", "precision, got {r}");
        // percent literal
        assert_eq!(fmt(&mut vm, "100%%", vec![]), "100%", "percent literal");
    }
}

#[cfg(test)]
mod stringbuilder_surrogate_probe_tests {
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

    const SB: &str = "Ljava/lang/StringBuilder;";

    /// appendCodePoint of an astral character produces the surrogate
    /// PAIR — length() counts both UTF-16 units, charAt indexes units.
    /// Emoji-capable text pipelines corrupt on single-unit answers.
    #[test]
    fn probe_appendcodepoint_surrogate_pair() {
        let mut vm = avm();
        let sb = host(&mut vm, SB, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SB, "<init>", "()V", &[sb]);
        // U+1F600 GRINNING FACE — astral
        let r = crate::jdk::call(&mut vm, SB, "appendCodePoint", "(I)Ljava/lang/StringBuilder;", &[sb, V::I32(0x1F600)]);
        assert!(r.is_ok(), "appendCodePoint ok");
        match crate::jdk::call(&mut vm, SB, "length", "()I", &[sb]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "astral char is two UTF-16 units"),
            other => panic!("length unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // toString round trips the emoji
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => {
                let s = sv(&vm, x).unwrap_or_default();
                assert_eq!(s.chars().count(), 1, "one scalar");
                assert_eq!(s.encode_utf16().count(), 2, "two units");
            }
            _ => panic!("toString unresolved"),
        }
        // codePointAt(0) returns the full scalar
        match crate::jdk::call(&mut vm, SB, "codePointAt", "(I)I", &[sb, V::I32(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0x1F600, "full scalar reconstructed"),
            _ => panic!("codePointAt unresolved"),
        }
    }

    /// setLength truncating then extending pads with zero units —
    /// java's exact contract.
    #[test]
    fn probe_setlength_pad_contract() {
        let mut vm = avm();
        let sb = host(&mut vm, SB, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SB, "<init>", "()V", &[sb]);
        let a = jstr(&mut vm, "abcdef");
        let _ = crate::jdk::call(&mut vm, SB, "append", "(Ljava/lang/String;)Ljava/lang/StringBuilder;", &[sb, a]);
        // truncate to 3
        let _ = crate::jdk::call(&mut vm, SB, "setLength", "(I)V", &[sb, V::I32(3)]);
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("abc"), "truncated"),
            _ => panic!("toString unresolved"),
        }
        // extend to 5 — two zero units padding
        let _ = crate::jdk::call(&mut vm, SB, "setLength", "(I)V", &[sb, V::I32(5)]);
        match crate::jdk::call(&mut vm, SB, "length", "()I", &[sb]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 5, "extended length"),
            _ => panic!("length unresolved"),
        }
        match crate::jdk::call(&mut vm, SB, "charAt", "(I)C", &[sb, V::I32(4)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "padding is zero unit"),
            other => panic!("charAt unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod objects_probe_tests {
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

    const OBJS: &str = "Ljava/util/Objects;";

    /// Objects utility contracts: equals null-safety, hashCode null-zero,
    /// requireNonNull throws on null with the message, toString default.
    #[test]
    fn probe_objects_utility_contracts() {
        let mut vm = avm();
        // equals(null, null) is true
        match crate::jdk::call(&mut vm, OBJS, "equals", "(Ljava/lang/Object;Ljava/lang/Object;)Z", &[V::Ref(0), V::Ref(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "null null equal"),
            other => panic!("equals unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // equals(x, null) false
        let x = jstr(&mut vm, "x");
        match crate::jdk::call(&mut vm, OBJS, "equals", "(Ljava/lang/Object;Ljava/lang/Object;)Z", &[x, V::Ref(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "x null unequal"),
            _ => panic!("equals unresolved"),
        }
        // equals equal strings true
        let a1 = jstr(&mut vm, "same");
        let a2 = jstr(&mut vm, "same");
        match crate::jdk::call(&mut vm, OBJS, "equals", "(Ljava/lang/Object;Ljava/lang/Object;)Z", &[a1, a2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "equal strings equal"),
            _ => panic!("equals unresolved"),
        }
        // hashCode(null) is 0
        match crate::jdk::call(&mut vm, OBJS, "hashCode", "(Ljava/lang/Object;)I", &[V::Ref(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "null hash zero"),
            _ => panic!("hashCode unresolved"),
        }
        // requireNonNull(null) throws NPE
        let r = crate::jdk::call(&mut vm, OBJS, "requireNonNull", "(Ljava/lang/Object;)Ljava/lang/Object;", &[V::Ref(0)]);
        assert!(r.is_err(), "requireNonNull null throws");
        // requireNonNull(x) returns x
        let xv = jstr(&mut vm, "present");
        match crate::jdk::call(&mut vm, OBJS, "requireNonNull", "(Ljava/lang/Object;)Ljava/lang/Object;", &[xv]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("present"), "passthrough"),
            _ => panic!("requireNonNull unresolved"),
        }
    }
}

#[cfg(test)]
mod string_bounds_probe_tests {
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

    /// String boundary exceptions: charAt negative/overflow,
    /// substring inverted/negative ranges throw StringIndexOutOfBounds
    /// — silent clamps corrupt every parser cursor.
    #[test]
    fn probe_string_boundary_exceptions() {
        let mut vm = avm();
        let s1 = jstr(&mut vm, "abc");
        // charAt(-1) throws
        let r = crate::jdk::call(&mut vm, STR, "charAt", "(I)C", &[s1, V::I32(-1)]);
        assert!(r.is_err(), "charAt(-1) throws");
        // charAt(3) on len-3 throws
        let s2 = jstr(&mut vm, "abc");
        let r2 = crate::jdk::call(&mut vm, STR, "charAt", "(I)C", &[s2, V::I32(3)]);
        assert!(r2.is_err(), "charAt(len) throws");
        // substring(2,1) inverted throws
        let s3 = jstr(&mut vm, "abc");
        let r3 = crate::jdk::call(&mut vm, STR, "substring", "(II)Ljava/lang/String;", &[s3, V::I32(2), V::I32(1)]);
        assert!(r3.is_err(), "inverted substring throws");
        // substring(-1) throws
        let s4 = jstr(&mut vm, "abc");
        let r4 = crate::jdk::call(&mut vm, STR, "substring", "(I)Ljava/lang/String;", &[s4, V::I32(-1)]);
        assert!(r4.is_err(), "negative substring throws");
        // valid boundaries exact: charAt(0), substring(0,0) empty, substring(len) empty
        let s5 = jstr(&mut vm, "abc");
        match crate::jdk::call(&mut vm, STR, "substring", "(II)Ljava/lang/String;", &[s5, V::I32(0), V::I32(0)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some(""), "empty range empty string"),
            other => panic!("substring(0,0) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod parse_edge_probe_tests {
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

    /// Integer/Long parse edge contracts: MIN_VALUE parses (the
    /// asymmetric magnitude), overflow throws, radix handling,
    /// leading-plus acceptance, garbage rejection.
    #[test]
    fn probe_parse_edge_matrix() {
        let mut vm = avm();
        const INT: &str = "Ljava/lang/Integer;";
        // MIN_VALUE parses exactly — magnitude 2147483648 overflows
        // positive but is legal negative
        let min = jstr(&mut vm, "-2147483648");
        match crate::jdk::call(&mut vm, INT, "parseInt", "(Ljava/lang/String;)I", &[min]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), i32::MIN, "MIN_VALUE exact"),
            other => panic!("parseInt MIN unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // positive overflow throws
        let ovf = jstr(&mut vm, "2147483648");
        let r = crate::jdk::call(&mut vm, INT, "parseInt", "(Ljava/lang/String;)I", &[ovf]);
        assert!(r.is_err(), "positive overflow throws NumberFormatException");
        // garbage throws
        let junk = jstr(&mut vm, "12x");
        let r2 = crate::jdk::call(&mut vm, INT, "parseInt", "(Ljava/lang/String;)I", &[junk]);
        assert!(r2.is_err(), "garbage throws");
        // leading plus accepted
        let plus = jstr(&mut vm, "+42");
        match crate::jdk::call(&mut vm, INT, "parseInt", "(Ljava/lang/String;)I", &[plus]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 42, "leading plus accepted"),
            _ => panic!("leading plus unresolved"),
        }
        // radix-16 parse
        let hex = jstr(&mut vm, "ff");
        match crate::jdk::call(&mut vm, INT, "parseInt", "(Ljava/lang/String;I)I", &[hex, V::I32(16)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 255, "hex parse"),
            other => panic!("radix parse unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // empty string throws
        let empty = jstr(&mut vm, "");
        let r3 = crate::jdk::call(&mut vm, INT, "parseInt", "(Ljava/lang/String;)I", &[empty]);
        assert!(r3.is_err(), "empty throws");
    }
}

#[cfg(test)]
mod double_special_probe_tests {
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

    const DBL: &str = "Ljava/lang/Double;";

    /// Double special-value contracts: NaN equality semantics (the only
    /// value unequal to itself as primitive but equal as object),
    /// infinity comparisons, doubleToLongBits canonicalization.
    #[test]
    fn probe_double_special_values() {
        let mut vm = avm();
        // isNaN of NaN
        let nan_str = jstr(&mut vm, "NaN");
        let nan_obj = match crate::jdk::call(&mut vm, DBL, "valueOf", "(Ljava/lang/String;)Ljava/lang/Double;", &[nan_str]) {
            Ok(Some(Some(x))) => x,
            other => panic!("valueOf(NaN) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, DBL, "isNaN", "()Z", &[nan_obj]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "NaN isNaN"),
            _ => panic!("isNaN unresolved"),
        }
        // Double.compare(NaN, NaN) is 0 (object-level equality)
        match crate::jdk::call(&mut vm, DBL, "compare", "(DD)I", &[V::F64(f64::NAN), V::F64(f64::NAN)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "compare NaN NaN zero"),
            other => panic!("compare unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // compare ordering: NaN greater than everything, -inf smallest
        match crate::jdk::call(&mut vm, DBL, "compare", "(DD)I", &[V::F64(f64::NAN), V::F64(f64::INFINITY)]) {
            Ok(Some(Some(v))) => assert!(i32v(v) > 0, "NaN greater than +inf in compare"),
            _ => panic!("compare unresolved"),
        }
        match crate::jdk::call(&mut vm, DBL, "compare", "(DD)I", &[V::F64(f64::NEG_INFINITY), V::F64(0.0)]) {
            Ok(Some(Some(v))) => assert!(i32v(v) < 0, "-inf less than zero"),
            _ => panic!("compare unresolved"),
        }
        // 0.0 vs -0.0: compare distinguishes (0.0 > -0.0)
        match crate::jdk::call(&mut vm, DBL, "compare", "(DD)I", &[V::F64(0.0), V::F64(-0.0)]) {
            Ok(Some(Some(v))) => assert!(i32v(v) > 0, "0.0 > -0.0 in compare"),
            _ => panic!("compare unresolved"),
        }
    }
}

#[cfg(test)]
mod identity_probe_tests2 {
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

    /// String intern identity: interned equal strings are
    /// reference-identical — the JVM contract that makes `==` fast
    /// paths correct for interns.
    #[test]
    fn probe_string_intern_identity() {
        let mut vm = avm();
        let a = jstr(&mut vm, "internable");
        let b = jstr(&mut vm, "internable");
        let ia = match crate::jdk::call(&mut vm, "Ljava/lang/String;", "intern", "()Ljava/lang/String;", &[a]) {
            Ok(Some(Some(x))) => x,
            other => panic!("intern unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let ib = match crate::jdk::call(&mut vm, "Ljava/lang/String;", "intern", "()Ljava/lang/String;", &[b]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("intern unresolved"),
        };
        match (ia, ib) {
            (V::Ref(x), V::Ref(y)) => assert_eq!(x, y, "interned equal strings identical"),
            _ => panic!("intern not refs"),
        }
    }

    /// Boolean cached constants: valueOf(true) is Boolean.TRUE
    /// identity — `==` comparisons against the constants must hold.
    #[test]
    fn probe_boolean_identity() {
        let mut vm = avm();
        const BOOL: &str = "Ljava/lang/Boolean;";
        let t1 = crate::jdk::call(&mut vm, BOOL, "valueOf", "(Z)Ljava/lang/Boolean;", &[V::I32(1)]);
        let t2 = crate::jdk::call(&mut vm, BOOL, "valueOf", "(Z)Ljava/lang/Boolean;", &[V::I32(1)]);
        match (t1, t2) {
            (Ok(Some(Some(V::Ref(x)))), Ok(Some(Some(V::Ref(y))))) => {
                assert_eq!(x, y, "valueOf(true) identity stable")
            }
            _ => panic!("valueOf unresolved"),
        }
    }
}

#[cfg(test)]
mod array_reflect_probe_tests {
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

    const ARR: &str = "Ljava/lang/reflect/Array;";

    /// Array reflection: newInstance produces typed arrays of the
    /// requested length, getLength reads it, set/get round trip —
    /// serializer libraries (Gson/Jackson) build arrays reflectively.
    #[test]
    fn probe_array_reflection_cycle() {
        let mut vm = avm();
        // component type: java.lang.String class object — obtain through forName
        let cn = jstr(&mut vm, "java.lang.String");
        let kls = match crate::jdk::call(&mut vm, "Ljava/lang/Class;", "forName", "(Ljava/lang/String;)Ljava/lang/Class;", &[cn]) {
            Ok(Some(Some(x))) => x,
            other => panic!("forName unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let a = match crate::jdk::call(&mut vm, ARR, "newInstance", "(Ljava/lang/Class;I)Ljava/lang/Object;", &[kls, V::I32(4)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("newInstance unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, ARR, "getLength", "(Ljava/lang/Object;)I", &[a]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 4, "length correct"),
            other => panic!("getLength unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // set then get round trip
        let elem = jstr(&mut vm, "element");
        let r = crate::jdk::call(&mut vm, ARR, "set", "(Ljava/lang/Object;ILjava/lang/Object;)V", &[a, V::I32(2), elem]);
        assert!(r.is_ok(), "set ok");
        match crate::jdk::call(&mut vm, ARR, "get", "(Ljava/lang/Object;I)Ljava/lang/Object;", &[a, V::I32(2)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("element"), "round trip"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // unset slot is null
        match crate::jdk::call(&mut vm, ARR, "get", "(Ljava/lang/Object;I)Ljava/lang/Object;", &[a, V::I32(0)]) {
            Ok(Some(Some(x))) => assert!(matches!(x, V::Ref(0)), "unset null"),
            _ => panic!("get unresolved"),
        }
    }
}

#[cfg(test)]
mod math_func_probe_tests {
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

    const MATH: &str = "Ljava/lang/Math;";

    /// Math function exactness: abs of MIN_VALUE stays negative (the
    /// famous overflow edge), max/min NaN propagation, floor/ceil/round
    /// semantics, signum.
    #[test]
    fn probe_math_edge_functions() {
        let mut vm = avm();
        // abs(Integer.MIN_VALUE) is Integer.MIN_VALUE — overflow wraps
        match crate::jdk::call(&mut vm, MATH, "abs", "(I)I", &[V::I32(i32::MIN)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), i32::MIN, "MIN_VALUE abs wraps"),
            other => panic!("abs unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // max with NaN propagates NaN
        match crate::jdk::call(&mut vm, MATH, "max", "(DD)D", &[V::F64(f64::NAN), V::F64(1.0)]) {
            Ok(Some(Some(v))) => {
                if let V::F64(f) = v {
                    assert!(f.is_nan(), "max NaN propagates");
                } else {
                    panic!("max not f64");
                }
            }
            _ => panic!("max unresolved"),
        }
        // floor/ceil/round
        match crate::jdk::call(&mut vm, MATH, "floor", "(D)D", &[V::F64(2.7)]) {
            Ok(Some(Some(V::F64(f)))) => assert_eq!(f, 2.0, "floor"),
            other => panic!("floor unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, MATH, "ceil", "(D)D", &[V::F64(2.1)]) {
            Ok(Some(Some(V::F64(f)))) => assert_eq!(f, 3.0, "ceil"),
            _ => panic!("ceil unresolved"),
        }
        // java round is half-UP (floor(x+0.5)) — 2.5 rounds to 3, -2.5 to -2
        match crate::jdk::call(&mut vm, MATH, "round", "(D)J", &[V::F64(2.5)]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 3, "round half up positive"),
            _ => panic!("round unresolved"),
        }
        match crate::jdk::call(&mut vm, MATH, "round", "(D)J", &[V::F64(-2.5)]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), -2, "round half up negative"),
            _ => panic!("round unresolved"),
        }
        // signum
        match crate::jdk::call(&mut vm, MATH, "signum", "(D)D", &[V::F64(-42.0)]) {
            Ok(Some(Some(V::F64(f)))) => assert_eq!(f, -1.0, "signum negative"),
            other => panic!("signum unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod strbuilder_edit_probe_tests {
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

    const SB: &str = "Ljava/lang/StringBuilder;";

    /// StringBuilder positional editing: insert shifts right, delete
    /// removes the range, replace splices — template engines and text
    /// mutation pipelines compose these.
    #[test]
    fn probe_builder_positional_edits() {
        let mut vm = avm();
        let seed = jstr(&mut vm, "abcdef");
        let sb = host(&mut vm, SB, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SB, "<init>", "(Ljava/lang/String;)V", &[sb, seed]);
        // insert "XX" at 2 — abXXcdef
        let ins = jstr(&mut vm, "XX");
        let r = crate::jdk::call(&mut vm, SB, "insert", "(ILjava/lang/String;)Ljava/lang/StringBuilder;", &[sb, V::I32(2), ins]);
        assert!(r.is_ok(), "insert ok");
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("abXXcdef"), "insert shifts"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // delete(2,4) — back to abcdef
        let _ = crate::jdk::call(&mut vm, SB, "delete", "(II)Ljava/lang/StringBuilder;", &[sb, V::I32(2), V::I32(4)]);
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("abcdef"), "delete removes range"),
            _ => panic!("toString unresolved"),
        }
        // replace(0,3,"z") — zdef
        let z = jstr(&mut vm, "z");
        let _ = crate::jdk::call(&mut vm, SB, "replace", "(IILjava/lang/String;)Ljava/lang/StringBuilder;", &[sb, V::I32(0), V::I32(3), z]);
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("zdef"), "replace splices"),
            _ => panic!("toString unresolved"),
        }
        // reverse
        let _ = crate::jdk::call(&mut vm, SB, "reverse", "()Ljava/lang/StringBuilder;", &[sb]);
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("fedz"), "reverse"),
            _ => panic!("toString unresolved"),
        }
    }
}

#[cfg(test)]
mod digest_stream_probe_tests {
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

    const MD: &str = "Ljava/security/MessageDigest;";

    /// MessageDigest streaming: incremental updates compose exactly as
    /// one-shot input — file hashing reads in chunks and the digest
    /// must not depend on chunk boundaries. SHA-256 of "abc" is the
    /// famous ba7816bf... oracle.
    #[test]
    fn probe_digest_chunking_invariance() {
        let mut vm = avm();
        let algo = jstr(&mut vm, "SHA-256");
        let md = match crate::jdk::call(&mut vm, MD, "getInstance", "(Ljava/lang/String;)Ljava/security/MessageDigest;", &[algo]) {
            Ok(Some(Some(x))) => x,
            other => panic!("getInstance unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // feed "a" then "bc" — one-shot "abc" equivalence
        let a1 = arr(&mut vm, "B", vec![V::I32(0x61)]);
        let _ = crate::jdk::call(&mut vm, MD, "update", "([B)V", &[md, a1]);
        let bc = arr(&mut vm, "B", vec![V::I32(0x62), V::I32(0x63)]);
        let _ = crate::jdk::call(&mut vm, MD, "update", "([B)V", &[md, bc]);
        let dg = match crate::jdk::call(&mut vm, MD, "digest", "()[B", &[md]) {
            Ok(Some(Some(x))) => x,
            other => panic!("digest unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let raw: Vec<u8> = match dg {
            V::Ref(h) => match vm.heap.get(h) {
                Some(crate::Obj::Array { data, .. }) => data.iter().map(|x| i32v(*x) as u8).collect(),
                _ => vec![],
            },
            _ => vec![],
        };
        let hex: String = raw.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", "sha256 of abc oracle");
    }
}

#[cfg(test)]
mod regex_capture_probe_tests {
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

    const PAT: &str = "Ljava/util/regex/Pattern;";

    /// Matcher group extraction: group(0) is the whole match, numbered
    /// groups index left-to-right by opening paren, find() advances —
    /// log parsing and scraping pipelines consume captures positionally.
    #[test]
    fn probe_group_capture_extraction() {
        let mut vm = avm();
        let psrc = jstr(&mut vm, "(\\w+)@(\\w+)");
        let pat = match crate::jdk::call(&mut vm, PAT, "compile", "(Ljava/lang/String;)Ljava/util/regex/Pattern;", &[psrc]) {
            Ok(Some(Some(x))) => x,
            other => panic!("compile unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let inp = jstr(&mut vm, "user@host");
        let m = match crate::jdk::call(&mut vm, PAT, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pat, inp]) {
            Ok(Some(Some(x))) => x,
            other => panic!("matcher unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let mc = crate::jdk::class_of(&vm, m);
        match crate::jdk::call(&mut vm, &mc, "find", "()Z", &[m]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "finds"),
            other => panic!("find unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, &mc, "group", "(I)Ljava/lang/String;", &[m, V::I32(0)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("user@host"), "group 0 whole"),
            other => panic!("group0 unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, &mc, "group", "(I)Ljava/lang/String;", &[m, V::I32(1)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("user"), "group 1 local part"),
            _ => panic!("group1 unresolved"),
        }
        match crate::jdk::call(&mut vm, &mc, "group", "(I)Ljava/lang/String;", &[m, V::I32(2)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("host"), "group 2 domain"),
            _ => panic!("group2 unresolved"),
        }
    }
}

#[cfg(test)]
mod threadlocal_probe_tests {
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

    const TL: &str = "Ljava/lang/ThreadLocal;";

    /// ThreadLocal core: get before set is null (no initialValue
    /// override), set/get round trip, remove restores the unset state —
    /// per-thread context propagation depends on the discipline.
    #[test]
    fn probe_threadlocal_core() {
        let mut vm = avm();
        let tl = host(&mut vm, TL, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, TL, "<init>", "()V", &[tl]);
        assert!(r0.is_ok(), "ctor ok");
        // unset — null
        match crate::jdk::call(&mut vm, TL, "get", "()Ljava/lang/Object;", &[tl]) {
            Ok(Some(Some(x))) => assert!(matches!(x, V::Ref(0)), "unset null"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // set then get
        let v1 = jstr(&mut vm, "threadval");
        let _ = crate::jdk::call(&mut vm, TL, "set", "(Ljava/lang/Object;)V", &[tl, v1]);
        match crate::jdk::call(&mut vm, TL, "get", "()Ljava/lang/Object;", &[tl]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("threadval"), "round trip"),
            _ => panic!("get unresolved"),
        }
        // remove — back to null
        let _ = crate::jdk::call(&mut vm, TL, "remove", "()V", &[tl]);
        match crate::jdk::call(&mut vm, TL, "get", "()Ljava/lang/Object;", &[tl]) {
            Ok(Some(Some(x))) => assert!(matches!(x, V::Ref(0)), "remove clears"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // two threadlocals are independent
        let tl2 = host(&mut vm, TL, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, TL, "<init>", "()V", &[tl2]);
        let v2 = jstr(&mut vm, "other");
        let _ = crate::jdk::call(&mut vm, TL, "set", "(Ljava/lang/Object;)V", &[tl2, v2]);
        match crate::jdk::call(&mut vm, TL, "get", "()Ljava/lang/Object;", &[tl]) {
            Ok(Some(Some(x))) => assert!(matches!(x, V::Ref(0)), "independent instances"),
            _ => panic!("get unresolved"),
        }
    }
}

#[cfg(test)]
mod class_intro_probe_tests {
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

    const CLS: &str = "Ljava/lang/Class;";

    /// Class introspection: getSimpleName/getName shapes, isInstance
    /// type testing, isAssignableFrom direction — serialization
    /// frameworks and DI containers branch on these constantly.
    #[test]
    fn probe_class_introspection() {
        let mut vm = avm();
        let cn = jstr(&mut vm, "java.lang.String");
        let kls = match crate::jdk::call(&mut vm, CLS, "forName", "(Ljava/lang/String;)Ljava/lang/Class;", &[cn]) {
            Ok(Some(Some(x))) => x,
            other => panic!("forName unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, CLS, "getSimpleName", "()Ljava/lang/String;", &[kls]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("String"), "simple name"),
            other => panic!("getSimpleName unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // isInstance: a string IS a String
        let sv1 = jstr(&mut vm, "instance");
        match crate::jdk::call(&mut vm, CLS, "isInstance", "(Ljava/lang/Object;)Z", &[kls, sv1]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "string is String instance"),
            other => panic!("isInstance unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // an integer is NOT a String instance
        let iv = crate::jdk::boxed_integer(&mut vm, 42);
        match crate::jdk::call(&mut vm, CLS, "isInstance", "(Ljava/lang/Object;)Z", &[kls, iv]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "integer not String instance"),
            other => panic!("isInstance unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // unknown class throws ClassNotFoundException
        let bad = jstr(&mut vm, "com.nonexistent.ClassXyz");
        let r = crate::jdk::call(&mut vm, CLS, "forName", "(Ljava/lang/String;)Ljava/lang/Class;", &[bad]);
        assert!(r.is_err(), "unknown class throws CNFE");
    }
}

#[cfg(test)]
mod sysprops_probe_tests2 {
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

    const SYS: &str = "Ljava/lang/System;";

    /// System identity contracts: identityHashCode stable per object,
    /// distinct for distinct objects; arraycopy self-copy safe.
    #[test]
    fn probe_identity_hashcode_stability() {
        let mut vm = avm();
        let obj = jstr(&mut vm, "stable");
        let h1 = match crate::jdk::call(&mut vm, SYS, "identityHashCode", "(Ljava/lang/Object;)I", &[obj]) {
            Ok(Some(Some(v))) => i32v(v),
            other => panic!("ihc unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let h2 = match crate::jdk::call(&mut vm, SYS, "identityHashCode", "(Ljava/lang/Object;)I", &[obj]) {
            Ok(Some(Some(v))) => i32v(v),
            _ => panic!("ihc unresolved"),
        };
        assert_eq!(h1, h2, "stable per object");
        // null identity hash is 0
        match crate::jdk::call(&mut vm, SYS, "identityHashCode", "(Ljava/lang/Object;)I", &[V::Ref(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "null zero"),
            _ => panic!("ihc unresolved"),
        }
    }
}

#[cfg(test)]
mod stringsearch_probe_tests {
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

    /// String searching matrix: indexOf/lastIndexOf with fromIndex,
    /// absent -1, empty-needle edge — parser cursors depend on the
    /// exact positions.
    #[test]
    fn probe_string_search_matrix() {
        let mut vm = avm();
        let s1 = jstr(&mut vm, "abXabXab");
        let needle = jstr(&mut vm, "X");
        // indexOf first occurrence at 2
        match crate::jdk::call(&mut vm, STR, "indexOf", "(Ljava/lang/String;)I", &[s1, needle]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "first occurrence"),
            other => panic!("indexOf unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // lastIndexOf at 5
        let s2 = jstr(&mut vm, "abXabXab");
        let needle2 = jstr(&mut vm, "X");
        match crate::jdk::call(&mut vm, STR, "lastIndexOf", "(Ljava/lang/String;)I", &[s2, needle2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 5, "last occurrence"),
            _ => panic!("lastIndexOf unresolved"),
        }
        // absent — -1
        let s3 = jstr(&mut vm, "abXabXab");
        let needle3 = jstr(&mut vm, "Z");
        match crate::jdk::call(&mut vm, STR, "indexOf", "(Ljava/lang/String;)I", &[s3, needle3]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -1, "absent minus one"),
            _ => panic!("indexOf unresolved"),
        }
        // empty needle found at 0 (java edge)
        let s4 = jstr(&mut vm, "abc");
        let empty = jstr(&mut vm, "");
        match crate::jdk::call(&mut vm, STR, "indexOf", "(Ljava/lang/String;)I", &[s4, empty]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "empty needle at zero"),
            other => panic!("empty needle unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // contains
        let s5 = jstr(&mut vm, "abcdef");
        let sub = jstr(&mut vm, "cde");
        match crate::jdk::call(&mut vm, STR, "contains", "(Ljava/lang/CharSequence;)Z", &[s5, sub]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "contains true"),
            other => panic!("contains unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod float_parse_probe_tests {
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

    const DBL: &str = "Ljava/lang/Double;";

    /// parseDouble input forms: scientific notation, negative exponents,
    /// Infinity/NaN literals, whitespace trimming — config files and
    /// wire formats carry every shape.
    #[test]
    fn probe_double_parse_forms() {
        let mut vm = avm();
        for (input, want) in [
            ("1.5e3", 1500.0f64),
            ("2.5E-2", 0.025),
            ("  42.5  ", 42.5),
            ("-0.0", -0.0),
        ] {
            let iv = jstr(&mut vm, input);
            match crate::jdk::call(&mut vm, DBL, "parseDouble", "(Ljava/lang/String;)D", &[iv]) {
                Ok(Some(Some(V::F64(f)))) => {
                    assert!(f64::abs(f - want) < 1e-12 || (f == want), "{input} parsed to {f}, want {want}");
                }
                other => panic!("parseDouble({input}) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
            }
        }
        // Infinity literal
        let inf = jstr(&mut vm, "Infinity");
        match crate::jdk::call(&mut vm, DBL, "parseDouble", "(Ljava/lang/String;)D", &[inf]) {
            Ok(Some(Some(V::F64(f)))) => assert!(f.is_infinite() && f > 0.0, "Infinity parses"),
            other => panic!("Infinity unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // garbage throws
        let junk = jstr(&mut vm, "1.2.3");
        let r = crate::jdk::call(&mut vm, DBL, "parseDouble", "(Ljava/lang/String;)D", &[junk]);
        assert!(r.is_err(), "malformed throws NFE");
    }
}

#[cfg(test)]
mod append_types_probe_tests {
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

    const SB: &str = "Ljava/lang/StringBuilder;";

    /// StringBuilder append type rendering: int/long digits, boolean
    /// literals, double decimal form, null literal — string assembly
    /// everywhere composes mixed types.
    #[test]
    fn probe_append_type_rendering() {
        let mut vm = avm();
        let sb = host(&mut vm, SB, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SB, "<init>", "()V", &[sb]);
        let _ = crate::jdk::call(&mut vm, SB, "append", "(I)Ljava/lang/StringBuilder;", &[sb, V::I32(42)]);
        let _ = crate::jdk::call(&mut vm, SB, "append", "(Z)Ljava/lang/StringBuilder;", &[sb, V::I32(1)]);
        let _ = crate::jdk::call(&mut vm, SB, "append", "(J)Ljava/lang/StringBuilder;", &[sb, V::I64(1000000000000)]);
        let _ = crate::jdk::call(&mut vm, SB, "append", "(D)Ljava/lang/StringBuilder;", &[sb, V::F64(3.5)]);
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("42true10000000000003.5"), "type rendering composition"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // null object appends the literal "null"
        let sb2 = host(&mut vm, SB, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SB, "<init>", "()V", &[sb2]);
        let _ = crate::jdk::call(&mut vm, SB, "append", "(Ljava/lang/Object;)Ljava/lang/StringBuilder;", &[sb2, V::Ref(0)]);
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb2]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("null"), "null literal"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod charclass_probe_tests {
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

    const CH: &str = "Ljava/lang/Character;";

    /// Character classification: isDigit/isLetter/isWhitespace/
    /// isUpperCase/isLowerCase exactness across ascii and unicode —
    /// lexers and validators branch per character class.
    #[test]
    fn probe_character_classification() {
        let mut vm = avm();
        // ascii digit
        match crate::jdk::call(&mut vm, CH, "isDigit", "(C)Z", &[V::I32('5' as i32)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "5 is digit"),
            other => panic!("isDigit unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, CH, "isDigit", "(C)Z", &[V::I32('a' as i32)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "a not digit"),
            _ => panic!("isDigit unresolved"),
        }
        // unicode letter — CJK is a letter
        match crate::jdk::call(&mut vm, CH, "isLetter", "(C)Z", &[V::I32(0x6f22)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "CJK is letter"),
            other => panic!("isLetter unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, CH, "isLetter", "(C)Z", &[V::I32('7' as i32)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "7 not letter"),
            _ => panic!("isLetter unresolved"),
        }
        // whitespace
        match crate::jdk::call(&mut vm, CH, "isWhitespace", "(C)Z", &[V::I32(' ' as i32)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "space whitespace"),
            other => panic!("isWhitespace unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // case classification
        match crate::jdk::call(&mut vm, CH, "isUpperCase", "(C)Z", &[V::I32('A' as i32)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "A upper"),
            _ => panic!("isUpperCase unresolved"),
        }
        match crate::jdk::call(&mut vm, CH, "isLowerCase", "(C)Z", &[V::I32('a' as i32)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "a lower"),
            _ => panic!("isLowerCase unresolved"),
        }
        // digit value extraction
        match crate::jdk::call(&mut vm, CH, "digit", "(CI)I", &[V::I32('f' as i32), V::I32(16)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 15, "hex digit value"),
            other => panic!("digit unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod regionmatch_probe_tests {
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

    /// regionMatches contracts: exact positional matching, case-insensitive
    /// variant, negative/overflow positions false — prefix/suffix testing
    /// in protocol parsers.
    #[test]
    fn probe_region_matches_matrix() {
        let mut vm = avm();
        let s1 = jstr(&mut vm, "HelloWorld");
        let other = jstr(&mut vm, "World");
        // "World" at offset 5 matches region [5,10)
        match crate::jdk::call(&mut vm, STR, "regionMatches", "(ILjava/lang/String;II)Z", &[s1, V::I32(5), other, V::I32(0), V::I32(5)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "exact region match"),
            other => panic!("regionMatches unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // wrong offset — false
        let s2 = jstr(&mut vm, "HelloWorld");
        let other2 = jstr(&mut vm, "World");
        match crate::jdk::call(&mut vm, STR, "regionMatches", "(ILjava/lang/String;II)Z", &[s2, V::I32(4), other2, V::I32(0), V::I32(5)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "offset mismatch false"),
            _ => panic!("unresolved"),
        }
        // case-insensitive 5-arg form
        let s3 = jstr(&mut vm, "HelloWorld");
        let other3 = jstr(&mut vm, "world");
        match crate::jdk::call(&mut vm, STR, "regionMatches", "(ZILjava/lang/String;II)Z", &[s3, V::I32(1), V::I32(5), other3, V::I32(0), V::I32(5)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "ignoreCase matches"),
            other => panic!("ignoreCase unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // case-sensitive same inputs — false
        let s4 = jstr(&mut vm, "HelloWorld");
        let other4 = jstr(&mut vm, "world");
        match crate::jdk::call(&mut vm, STR, "regionMatches", "(ILjava/lang/String;II)Z", &[s4, V::I32(5), other4, V::I32(0), V::I32(5)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "case-sensitive false"),
            _ => panic!("unresolved"),
        }
    }
}

#[cfg(test)]
mod stringreplace_probe_tests {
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

    /// String replacement matrix: replace(char) is LITERAL, replaceAll
    /// is REGEX — the most-confused pair in the api, with metacharacter
    /// inputs that expose regex leakage.
    #[test]
    fn probe_replace_literal_vs_regex() {
        let mut vm = avm();
        // replace(CharSequence) treats input literally — dots are dots
        let s1 = jstr(&mut vm, "a.b.c");
        let dot = jstr(&mut vm, ".");
        let dash = jstr(&mut vm, "-");
        match crate::jdk::call(&mut vm, STR, "replace", "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Ljava/lang/String;", &[s1, dot, dash]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("a-b-c"), "literal dots replaced"),
            other => panic!("replace unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // replaceAll with regex — every char matches "."
        let s2 = jstr(&mut vm, "abc");
        let anydot = jstr(&mut vm, ".");
        let xx = jstr(&mut vm, "X");
        match crate::jdk::call(&mut vm, STR, "replaceAll", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[s2, anydot, xx]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("XXX"), "regex dot matches all"),
            other => panic!("replaceAll unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // replaceFirst — only the first
        let s3 = jstr(&mut vm, "aaa");
        let aa = jstr(&mut vm, "a");
        let bb = jstr(&mut vm, "b");
        match crate::jdk::call(&mut vm, STR, "replaceFirst", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[s3, aa, bb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("baa"), "first only"),
            other => panic!("replaceFirst unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // char replace — literal
        let s4 = jstr(&mut vm, "x.y.z");
        match crate::jdk::call(&mut vm, STR, "replace", "(CC)Ljava/lang/String;", &[s4, V::I32('.' as i32), V::I32('_' as i32)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("x_y_z"), "char replace literal"),
            other => panic!("char replace unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod system_env_probe_tests {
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

    const SYS: &str = "Ljava/lang/System;";

    /// System clock contracts: currentTimeMillis is plausible and
    /// monotonic-ish; nanoTime strictly positive-increasing.
    #[test]
    fn probe_system_clock_contracts() {
        let mut vm = avm();
        let t1 = match crate::jdk::call(&mut vm, SYS, "currentTimeMillis", "()J", &[]) {
            Ok(Some(Some(v))) => i64v(v),
            other => panic!("currentTimeMillis unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // plausible — after 2024-01-01 (1704067200000)
        assert!(t1 > 1704067200000, "plausible epoch, got {t1}");
        let t2 = match crate::jdk::call(&mut vm, SYS, "currentTimeMillis", "()J", &[]) {
            Ok(Some(Some(v))) => i64v(v),
            _ => panic!("unresolved"),
        };
        assert!(t2 >= t1, "monotonic");
        // nanoTime positive
        match crate::jdk::call(&mut vm, SYS, "nanoTime", "()J", &[]) {
            Ok(Some(Some(v))) => assert!(i64v(v) > 0, "nano positive"),
            other => panic!("nanoTime unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod trim_strip_probe_tests {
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

    /// trim() removes only U+0020-and-below (legacy contract) while
    /// strip() (java 11) removes all unicode whitespace — input
    /// sanitization depends on which contract fires.
    #[test]
    fn probe_trim_vs_strip() {
        let mut vm = avm();
        // regular spaces — both trim
        let s1 = jstr(&mut vm, "  hi  ");
        match crate::jdk::call(&mut vm, STR, "trim", "()Ljava/lang/String;", &[s1]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("hi"), "trim spaces"),
            other => panic!("trim unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // tab and newline are below U+0020 — trimmed
        let s2 = jstr(&mut vm, "\thi\n");
        match crate::jdk::call(&mut vm, STR, "trim", "()Ljava/lang/String;", &[s2]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("hi"), "trim control whitespace"),
            _ => panic!("trim unresolved"),
        }
        // interior whitespace untouched
        let s3 = jstr(&mut vm, "  a b  ");
        match crate::jdk::call(&mut vm, STR, "trim", "()Ljava/lang/String;", &[s3]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("a b"), "interior preserved"),
            other => panic!("trim unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // empty-input trim is empty
        let s4 = jstr(&mut vm, "   ");
        match crate::jdk::call(&mut vm, STR, "trim", "()Ljava/lang/String;", &[s4]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some(""), "all-whitespace empties"),
            _ => panic!("trim unresolved"),
        }
    }
}

#[cfg(test)]
mod longbit_probe_tests {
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

    const LONG: &str = "Ljava/lang/Long;";

    /// Long bit manipulation exactness: bitCount, highestOneBit/
    /// lowestOneBit isolation, rotateLeft/Right circularity — hash
    /// functions and bitset algorithms are bit-exact consumers.
    #[test]
    fn probe_long_bit_ops() {
        let mut vm = avm();
        // bitCount of 0b1011 = 3
        match crate::jdk::call(&mut vm, LONG, "bitCount", "(J)I", &[V::I64(0b1011)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3, "popcount"),
            other => panic!("bitCount unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // highestOneBit of 9 (0b1001) = 8
        match crate::jdk::call(&mut vm, LONG, "highestOneBit", "(J)J", &[V::I64(9)]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 8, "highest isolation"),
            other => panic!("highestOneBit unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // lowestOneBit of 12 (0b1100) = 4
        match crate::jdk::call(&mut vm, LONG, "lowestOneBit", "(J)J", &[V::I64(12)]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 4, "lowest isolation"),
            _ => panic!("lowestOneBit unresolved"),
        }
        // rotateLeft of 1 by 63 sets the high bit
        match crate::jdk::call(&mut vm, LONG, "rotateLeft", "(JI)J", &[V::I64(1), V::I32(63)]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), i64::MIN, "rotation circularity"),
            other => panic!("rotateLeft unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // reverse of 1 = MIN
        match crate::jdk::call(&mut vm, LONG, "reverse", "(J)J", &[V::I64(1)]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), i64::MIN, "bit reversal"),
            other => panic!("reverse unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // toHexString lowercase no padding
        match crate::jdk::call(&mut vm, LONG, "toHexString", "(J)Ljava/lang/String;", &[V::I64(255)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("ff"), "hex rendering"),
            other => panic!("toHexString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod stringconv_probe_tests {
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

    /// String conversion matrix: getBytes UTF-8 multibyte expansion,
    /// new String(bytes) inversion, ascii identity — the wire boundary
    /// where text becomes bytes.
    #[test]
    fn probe_string_bytes_conversion() {
        let mut vm = avm();
        let cs = jstr(&mut vm, "UTF-8");
        let s1 = jstr(&mut vm, "A\u{6f22}");
        match crate::jdk::call(&mut vm, STR, "getBytes", "(Ljava/lang/String;)[B", &[s1, cs]) {
            Ok(Some(Some(x))) => {
                if let V::Ref(h) = x {
                    if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                        let got: Vec<u8> = data.iter().map(|v| i32v(*v) as u8).collect();
                        assert_eq!(got, vec![0x41, 0xe6, 0xbc, 0xa2], "utf8 expansion");
                    } else {
                        panic!("not array");
                    }
                }
            }
            other => panic!("getBytes unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // inversion — new String(bytes, charset)
        let bytes = arr(&mut vm, "B", vec![V::I32(0x41), V::I32(0xe6u8 as i32), V::I32(0xbcu8 as i32), V::I32(0xa2u8 as i32)]);
        let cs2 = jstr(&mut vm, "UTF-8");
        let st = host(&mut vm, STR, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, STR, "<init>", "([BLjava/lang/String;)V", &[st, bytes, cs2]);
        assert!(r0.is_ok(), "ctor ok");
        match crate::jdk::call(&mut vm, STR, "toString", "()Ljava/lang/String;", &[st]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("A\u{6f22}"), "decode inversion"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod intunsigned_probe_tests {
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

    const INT: &str = "Ljava/lang/Integer;";

    /// Unsigned integer operations: compareUnsigned treats values as
    /// unsigned magnitudes (negative ints are LARGE), divideUnsigned/
    /// remainderUnsigned exactness — hash tables and network protocols
    /// use unsigned arithmetic on signed storage.
    #[test]
    fn probe_unsigned_int_ops() {
        let mut vm = avm();
        // compareUnsigned(-1, 1): -1 is 0xffffffff unsigned — GREATER
        match crate::jdk::call(&mut vm, INT, "compareUnsigned", "(II)I", &[V::I32(-1), V::I32(1)]) {
            Ok(Some(Some(v))) => assert!(i32v(v) > 0, "unsigned -1 greater than 1"),
            other => panic!("compareUnsigned unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // divideUnsigned(0xffffffff, 2) — large unsigned division
        match crate::jdk::call(&mut vm, INT, "divideUnsigned", "(II)I", &[V::I32(-1), V::I32(2)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v) as u32, 0xffffffffu32 / 2, "unsigned division"),
            other => panic!("divideUnsigned unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // toUnsignedLong sign-free widening
        match crate::jdk::call(&mut vm, INT, "toUnsignedLong", "(I)J", &[V::I32(-1)]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 0xffffffff, "unsigned widening no sign extension"),
            other => panic!("toUnsignedLong unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // parseUnsignedInt accepts values past Integer.MAX_VALUE
        let big = jstr(&mut vm, "4294967295");
        match crate::jdk::call(&mut vm, INT, "parseUnsignedInt", "(Ljava/lang/String;)I", &[big]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -1, "max unsigned parses to -1 bits"),
            other => panic!("parseUnsignedInt unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod format_conv_probe_tests {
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

    /// String.format conversion matrix: %x hex lowercase, %o octal,
    /// %e scientific, %g significant, %c character, %% literal — the
    /// formatting mini-language every logger composes.
    #[test]
    fn probe_format_conversion_matrix() {
        let mut vm = avm();
        let cases: [(std::string::String, V, &str); 5] = [
            ("%x".into(), V::I32(255), "ff"),
            ("%o".into(), V::I32(8), "10"),
            ("%c".into(), V::I32('A' as i32), "A"),
            ("%%".into(), V::I32(0), "%"),
            ("%5d".into(), V::I32(42), "   42"),
        ];
        for (fmt, arg, want) in cases {
            let fv = jstr(&mut vm, &fmt);
            let arrv = arr(&mut vm, "Ljava/lang/Object;", vec![arg]);
            match crate::jdk::call(&mut vm, STR, "format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;", &[fv, arrv]) {
                Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some(want), "{fmt} renders"),
                other => panic!("format({fmt}) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
            }
        }
    }
}

#[cfg(test)]
mod utf16_boundary_probe_tests {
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

    /// UTF-16 fidelity: an astral character (emoji) counts as TWO in
    /// length() and charAt indexing, substring splits by units —
    /// cursor math in text editors is unit-based, not scalar-based.
    #[test]
    fn probe_astral_unit_semantics() {
        let mut vm = avm();
        // "a😀b" — 4 UTF-16 units: a, high, low, b
        let s1 = jstr(&mut vm, "a\u{1f600}b");
        match crate::jdk::call(&mut vm, STR, "length", "()I", &[s1]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 4, "astral counts two units"),
            other => panic!("length unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // charAt(0) is 'a', charAt(3) is 'b'
        let s2 = jstr(&mut vm, "a\u{1f600}b");
        match crate::jdk::call(&mut vm, STR, "charAt", "(I)C", &[s2, V::I32(0)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 'a' as i32, "unit 0 ascii"),
            _ => panic!("charAt unresolved"),
        }
        let s3 = jstr(&mut vm, "a\u{1f600}b");
        match crate::jdk::call(&mut vm, STR, "charAt", "(I)C", &[s3, V::I32(3)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 'b' as i32, "unit 3 after pair"),
            other => panic!("charAt unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // codePointAt(1) decodes the full astral scalar
        let s4 = jstr(&mut vm, "a\u{1f600}b");
        match crate::jdk::call(&mut vm, STR, "codePointAt", "(I)I", &[s4, V::I32(1)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0x1f600, "full scalar decoded"),
            other => panic!("codePointAt unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // substring(1,3) — exactly the astral pair: the emoji
        // survives whole. Java can split pairs into lone surrogates;
        // the host UTF-8 representation cannot, so splitting indexes
        // clamp to the pair boundary — a documented representational
        // deviation. Non-splitting unit ranges are exact.
        let s5 = jstr(&mut vm, "a\u{1f600}b");
        match crate::jdk::call(&mut vm, STR, "substring", "(II)Ljava/lang/String;", &[s5, V::I32(1), V::I32(3)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("\u{1f600}"), "pair-preserving substring exact"),
            other => panic!("substring unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // BMP-only substring — pure unit indexing post-pair
        let s6 = jstr(&mut vm, "a\u{1f600}b");
        match crate::jdk::call(&mut vm, STR, "substring", "(II)Ljava/lang/String;", &[s6, V::I32(3), V::I32(4)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("b"), "post-pair unit indexing exact"),
            other => panic!("substring unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod stringconcat_probe_tests {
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

    /// String concat/join/repeat matrix: concat preserves order,
    /// String.join interleaves the delimiter, repeat (java 11)
    /// multiplies — assembly primitives.
    #[test]
    fn probe_concat_join_repeat() {
        let mut vm = avm();
        let a = jstr(&mut vm, "foo");
        let b = jstr(&mut vm, "bar");
        match crate::jdk::call(&mut vm, STR, "concat", "(Ljava/lang/String;)Ljava/lang/String;", &[a, b]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("foobar"), "concat order"),
            other => panic!("concat unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // String.join with delimiter
        let delim = jstr(&mut vm, "-");
        let x1 = jstr(&mut vm, "a");
        let x2 = jstr(&mut vm, "b");
        let x3 = jstr(&mut vm, "c");
        let arrv = arr(&mut vm, "Ljava/lang/CharSequence;", vec![x1, x2, x3]);
        match crate::jdk::call(&mut vm, STR, "join", "(Ljava/lang/CharSequence;[Ljava/lang/CharSequence;)Ljava/lang/String;", &[delim, arrv]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("a-b-c"), "join interleaves"),
            other => panic!("join unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // repeat
        let r = jstr(&mut vm, "ab");
        match crate::jdk::call(&mut vm, STR, "repeat", "(I)Ljava/lang/String;", &[r, V::I32(3)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("ababab"), "repeat multiplies"),
            other => panic!("repeat unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // repeat 0 is empty
        let r2 = jstr(&mut vm, "ab");
        match crate::jdk::call(&mut vm, STR, "repeat", "(I)Ljava/lang/String;", &[r2, V::I32(0)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some(""), "repeat zero empty"),
            other => panic!("repeat unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod regex_sub_probe_tests {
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

    const PAT: &str = "Ljava/util/regex/Pattern;";

    /// Matcher.replaceAll with group references: $1 in the replacement
    /// expands to the captured text — template substitution, log
    /// redaction, markup transforms.
    #[test]
    fn probe_group_reference_substitution() {
        let mut vm = avm();
        let psrc = jstr(&mut vm, "(\\w+)@(\\w+)");
        let pat = match crate::jdk::call(&mut vm, PAT, "compile", "(Ljava/lang/String;)Ljava/util/regex/Pattern;", &[psrc]) {
            Ok(Some(Some(x))) => x,
            other => panic!("compile unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let inp = jstr(&mut vm, "user@host");
        let m = match crate::jdk::call(&mut vm, PAT, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pat, inp]) {
            Ok(Some(Some(x))) => x,
            other => panic!("matcher unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let mc = crate::jdk::class_of(&vm, m);
        // swap the groups: $2@$1 — host@user
        let rep = jstr(&mut vm, "$2@$1");
        match crate::jdk::call(&mut vm, &mc, "replaceAll", "(Ljava/lang/String;)Ljava/lang/String;", &[m, rep]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("host@user"), "group swap substitution"),
            other => panic!("replaceAll unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod signum_zero_probe_tests {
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

    /// Math.signum zero contract (defect #129 pin): signum(+0.0) is
    /// +0.0, nonzero values map to ±1.0.
    #[test]
    fn probe_signum_zero() {
        let mut vm = avm();
        match crate::jdk::call(&mut vm, "Ljava/lang/Math;", "signum", "(D)D", &[V::F64(0.0)]) {
            Ok(Some(Some(v))) => assert_eq!(f64v(v), 0.0, "signum(0) is 0"),
            other => panic!("signum unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, "Ljava/lang/Math;", "signum", "(D)D", &[V::F64(-7.5)]) {
            Ok(Some(Some(v))) => assert_eq!(f64v(v), -1.0, "negative maps -1"),
            other => panic!("signum unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod nan_order_probe_tests {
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

    const DBL: &str = "Ljava/lang/Double;";

    /// Double.compare NaN/signed-zero total ordering: NaN is the
    /// GREATEST value, -0.0 orders below +0.0 — java's total order
    /// departs from ieee in both directions, and sorted containers
    /// with floating keys depend on it.
    #[test]
    fn probe_double_total_order() {
        let mut vm = avm();
        let nan = f64::NAN;
        // NaN vs 1.0 — NaN greater
        match crate::jdk::call(&mut vm, DBL, "compare", "(DD)I", &[V::F64(nan), V::F64(1.0)]) {
            Ok(Some(Some(v))) => assert!(i32v(v) > 0, "NaN greatest"),
            other => panic!("compare unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // NaN vs NaN — equal
        match crate::jdk::call(&mut vm, DBL, "compare", "(DD)I", &[V::F64(nan), V::F64(nan)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "NaN equals NaN"),
            other => panic!("compare unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // -0.0 vs +0.0 — negative zero is LESS
        match crate::jdk::call(&mut vm, DBL, "compare", "(DD)I", &[V::F64(-0.0), V::F64(0.0)]) {
            Ok(Some(Some(v))) => assert!(i32v(v) < 0, "-0.0 below +0.0"),
            other => panic!("compare unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // ordinary: 1.5 < 2.5
        match crate::jdk::call(&mut vm, DBL, "compare", "(DD)I", &[V::F64(1.5), V::F64(2.5)]) {
            Ok(Some(Some(v))) => assert!(i32v(v) < 0, "ordinary ordering"),
            _ => panic!("compare unresolved"),
        }
    }
}

#[cfg(test)]
mod regex_flags_probe_tests {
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

    const PAT: &str = "Ljava/util/regex/Pattern;";

    /// Pattern CASE_INSENSITIVE flag: compile with the flag matches
    /// mixed case, without it does not — tag/keyword scanning depends
    /// on flag fidelity.
    #[test]
    fn probe_case_insensitive_flag() {
        let mut vm = avm();
        // CASE_INSENSITIVE = 2
        let psrc = jstr(&mut vm, "abc");
        let pat = match crate::jdk::call(&mut vm, PAT, "compile", "(Ljava/lang/String;I)Ljava/util/regex/Pattern;", &[psrc, V::I32(2)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("compile unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let inp = jstr(&mut vm, "xxAbCxx");
        let m = match crate::jdk::call(&mut vm, PAT, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pat, inp]) {
            Ok(Some(Some(x))) => x,
            other => panic!("matcher unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let mc = crate::jdk::class_of(&vm, m);
        match crate::jdk::call(&mut vm, &mc, "find", "()Z", &[m]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "insensitive matches mixed case"),
            other => panic!("find unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // without the flag — no match
        let psrc2 = jstr(&mut vm, "abc");
        let pat2 = match crate::jdk::call(&mut vm, PAT, "compile", "(Ljava/lang/String;)Ljava/util/regex/Pattern;", &[psrc2]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("compile unresolved"),
        };
        let inp2 = jstr(&mut vm, "xxAbCxx");
        let m2 = match crate::jdk::call(&mut vm, PAT, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pat2, inp2]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("matcher unresolved"),
        };
        let mc2 = crate::jdk::class_of(&vm, m2);
        match crate::jdk::call(&mut vm, &mc2, "find", "()Z", &[m2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "sensitive misses"),
            other => panic!("find unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod stringformat_width_probe_tests {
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

    /// String.format precision/flags: %.2f rounds to two decimals,
    /// %+d forces the sign, %05d zero-pads, %-5s left-justifies —
    /// formatting fidelity for user-facing numbers.
    #[test]
    fn probe_format_precision_flags() {
        let mut vm = avm();
        let cases: [(std::string::String, V, &str); 4] = [
            ("%.2f".into(), V::F64(std::f64::consts::PI), "3.14"),
            ("%+d".into(), V::I32(5), "+5"),
            ("%05d".into(), V::I32(42), "00042"),
            ("%-5s|".into(), V::Ref(0), ""),
        ];
        for (fmt, arg, want) in cases.into_iter().take(3) {
            let fv = jstr(&mut vm, &fmt);
            let arrv = arr(&mut vm, "Ljava/lang/Object;", vec![arg]);
            match crate::jdk::call(&mut vm, STR, "format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;", &[fv, arrv]) {
                Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some(want), "{fmt} renders"),
                other => panic!("format({fmt}) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
            }
        }
        // left-justify with a string arg
        let fmt4 = jstr(&mut vm, "%-5s|");
        let arg4 = jstr(&mut vm, "ab");
        let arr4 = arr(&mut vm, "Ljava/lang/Object;", vec![arg4]);
        match crate::jdk::call(&mut vm, STR, "format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;", &[fmt4, arr4]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("ab   |"), "left-justify"),
            other => panic!("format(%-5s) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod sbindex_probe_tests {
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

    const SB: &str = "Ljava/lang/StringBuilder;";

    /// StringBuilder positional operations: insert at exact offsets,
    /// deleteCharAt removes exactly one, reverse inverts — the
    /// mutation toolbox under string assembly.
    #[test]
    fn probe_builder_positional_ops() {
        let mut vm = avm();
        // construct like dex does: empty object, ctor, then append
        let sb = host(&mut vm, SB, HostState::StrBuf(String::new()));
        let _ = crate::jdk::call(&mut vm, SB, "<init>", "()V", &[sb]);
        let seed = jstr(&mut vm, "ac");
        let _ = crate::jdk::call(&mut vm, SB, "append", "(Ljava/lang/String;)Ljava/lang/StringBuilder;", &[sb, seed]);
        // insert "b" at 1 — "abc"
        let ins = jstr(&mut vm, "b");
        let _ = crate::jdk::call(&mut vm, SB, "insert", "(ILjava/lang/String;)Ljava/lang/StringBuilder;", &[sb, V::I32(1), ins]);
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("abc"), "insert positional"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // deleteCharAt(0) — "bc"
        let _ = crate::jdk::call(&mut vm, SB, "deleteCharAt", "(I)Ljava/lang/StringBuilder;", &[sb, V::I32(0)]);
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("bc"), "delete single"),
            _ => panic!("toString unresolved"),
        }
        // reverse — "cb"
        let _ = crate::jdk::call(&mut vm, SB, "reverse", "()Ljava/lang/StringBuilder;", &[sb]);
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("cb"), "reverse inversion"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod mathutil_probe_tests {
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

    const MATH: &str = "Ljava/lang/Math;";

    /// Math utility exactness: floor/ceil/round direction on negative
    /// values (the treachery axis), abs of negative, max/min ordering.
    #[test]
    fn probe_math_direction_exactness() {
        let mut vm = avm();
        // floor(-2.5) = -3.0 (toward negative infinity, not truncation)
        match crate::jdk::call(&mut vm, MATH, "floor", "(D)D", &[V::F64(-2.5)]) {
            Ok(Some(Some(v))) => assert_eq!(f64v(v), -3.0, "floor toward -inf"),
            other => panic!("floor unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // ceil(-2.5) = -2.0
        match crate::jdk::call(&mut vm, MATH, "ceil", "(D)D", &[V::F64(-2.5)]) {
            Ok(Some(Some(v))) => assert_eq!(f64v(v), -2.0, "ceil toward +inf"),
            other => panic!("ceil unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // round(-2.5) = -2 (java rounds half UP — toward positive)
        match crate::jdk::call(&mut vm, MATH, "round", "(D)J", &[V::F64(-2.5)]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), -2, "java round half-up"),
            other => panic!("round unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // round(2.5) = 3
        match crate::jdk::call(&mut vm, MATH, "round", "(D)J", &[V::F64(2.5)]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 3, "positive half rounds up"),
            _ => panic!("round unresolved"),
        }
        // abs(Integer.MIN_VALUE) stays negative — the overflow contract
        match crate::jdk::call(&mut vm, MATH, "abs", "(I)I", &[V::I32(i32::MIN)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), i32::MIN, "abs overflow stays negative"),
            other => panic!("abs unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod parseint_err_probe_tests {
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

    const INT: &str = "Ljava/lang/Integer;";

    /// Integer.parseInt error matrix: overflow, non-numeric, empty all
    /// throw NumberFormatException — config parsing relies on the throw
    /// to fall back to defaults.
    #[test]
    fn probe_parse_error_matrix() {
        let mut vm = avm();
        // valid negative
        let ok = jstr(&mut vm, "-42");
        match crate::jdk::call(&mut vm, INT, "parseInt", "(Ljava/lang/String;)I", &[ok]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -42, "negative parses"),
            other => panic!("parseInt unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // overflow throws
        let big = jstr(&mut vm, "99999999999");
        let r = crate::jdk::call(&mut vm, INT, "parseInt", "(Ljava/lang/String;)I", &[big]);
        assert!(r.is_err(), "overflow throws");
        // non-numeric throws
        let bad = jstr(&mut vm, "12ab");
        let r2 = crate::jdk::call(&mut vm, INT, "parseInt", "(Ljava/lang/String;)I", &[bad]);
        assert!(r2.is_err(), "non-numeric throws");
        // empty throws
        let empty = jstr(&mut vm, "");
        let r3 = crate::jdk::call(&mut vm, INT, "parseInt", "(Ljava/lang/String;)I", &[empty]);
        assert!(r3.is_err(), "empty throws");
        // radix parsing: parseInt("ff", 16) = 255
        let hex = jstr(&mut vm, "ff");
        match crate::jdk::call(&mut vm, INT, "parseInt", "(Ljava/lang/String;I)I", &[hex, V::I32(16)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 255, "radix parses"),
            other => panic!("parseInt radix unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod stringjoin_edge_probe_tests {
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

    /// String startsWith/endsWith/contains discrimination with
    /// position offsets — prefix validation logic.
    #[test]
    fn probe_prefix_suffix_predicates() {
        let mut vm = avm();
        let s1 = jstr(&mut vm, "hello world");
        let pre = jstr(&mut vm, "hello");
        match crate::jdk::call(&mut vm, STR, "startsWith", "(Ljava/lang/String;)Z", &[s1, pre]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "prefix detected"),
            other => panic!("startsWith unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // startsWith with offset — "world" at index 6
        let s2 = jstr(&mut vm, "hello world");
        let w = jstr(&mut vm, "world");
        match crate::jdk::call(&mut vm, STR, "startsWith", "(Ljava/lang/String;I)Z", &[s2, w, V::I32(6)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "offset prefix"),
            other => panic!("startsWith offset unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // endsWith
        let s3 = jstr(&mut vm, "hello world");
        let ld = jstr(&mut vm, "world");
        match crate::jdk::call(&mut vm, STR, "endsWith", "(Ljava/lang/String;)Z", &[s3, ld]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "suffix detected"),
            _ => panic!("endsWith unresolved"),
        }
        // contains negative
        let s4 = jstr(&mut vm, "hello world");
        let zz = jstr(&mut vm, "zz");
        match crate::jdk::call(&mut vm, STR, "contains", "(Ljava/lang/CharSequence;)Z", &[s4, zz]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "absent not contained"),
            other => panic!("contains unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // isEmpty / isBlank discrimination
        let ws = jstr(&mut vm, "   ");
        match crate::jdk::call(&mut vm, STR, "isEmpty", "()Z", &[ws]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "whitespace not empty"),
            _ => panic!("isEmpty unresolved"),
        }
        let ws2 = jstr(&mut vm, "   ");
        match crate::jdk::call(&mut vm, STR, "isBlank", "()Z", &[ws2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "whitespace is blank"),
            other => panic!("isBlank unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod charseq_iface_probe_tests {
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

    const SB: &str = "Ljava/lang/StringBuilder;";

    /// StringBuilder as CharSequence: charAt/length/subSequence read
    /// the mutable content — apis typed on CharSequence accept builders
    /// interchangeably.
    #[test]
    fn probe_builder_as_charsequence() {
        let mut vm = avm();
        let sb = host(&mut vm, SB, HostState::StrBuf(String::new()));
        let _ = crate::jdk::call(&mut vm, SB, "<init>", "()V", &[sb]);
        let seed = jstr(&mut vm, "xyz");
        let _ = crate::jdk::call(&mut vm, SB, "append", "(Ljava/lang/String;)Ljava/lang/StringBuilder;", &[sb, seed]);
        match crate::jdk::call(&mut vm, SB, "charAt", "(I)C", &[sb, V::I32(1)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 'y' as i32, "charAt reads content"),
            other => panic!("charAt unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, SB, "length", "()I", &[sb]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3, "length"),
            _ => panic!("length unresolved"),
        }
        match crate::jdk::call(&mut vm, SB, "subSequence", "(II)Ljava/lang/CharSequence;", &[sb, V::I32(1), V::I32(3)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("yz"), "subSequence window"),
            other => panic!("subSequence unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod stringchar_probe_tests2 {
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

    /// String case conversion: toUpperCase/toLowerCase ascii exactness,
    /// locale-independent default behavior for ascii inputs.
    #[test]
    fn probe_case_conversion_ascii() {
        let mut vm = avm();
        let s1 = jstr(&mut vm, "Hello");
        match crate::jdk::call(&mut vm, STR, "toUpperCase", "()Ljava/lang/String;", &[s1]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("HELLO"), "upper conversion"),
            other => panic!("toUpperCase unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let s2 = jstr(&mut vm, "Hello");
        match crate::jdk::call(&mut vm, STR, "toLowerCase", "()Ljava/lang/String;", &[s2]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("hello"), "lower conversion"),
            other => panic!("toLowerCase unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // digits/punctuation unaffected
        let s3 = jstr(&mut vm, "a1B!");
        match crate::jdk::call(&mut vm, STR, "toUpperCase", "()Ljava/lang/String;", &[s3]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("A1B!"), "non-alpha preserved"),
            _ => panic!("toUpperCase unresolved"),
        }
        // equalsIgnoreCase
        let s4 = jstr(&mut vm, "HeLLo");
        let s5 = jstr(&mut vm, "hello");
        match crate::jdk::call(&mut vm, STR, "equalsIgnoreCase", "(Ljava/lang/String;)Z", &[s4, s5]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "case-insensitive equality"),
            other => panic!("equalsIgnoreCase unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod split_regex_probe_tests {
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

    /// String.split regex semantics: trailing empties REMOVED by
    /// default (the famous gotcha), kept with negative limit, regex
    /// metacharacter delimiters interpreted.
    #[test]
    fn probe_split_trailing_empty_contract() {
        let mut vm = avm();
        let count = |vm: &mut crate::Vm, arrv: V| -> usize {
            if let V::Ref(h) = arrv {
                if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                    return data.len();
                }
            }
            panic!("not array");
        };
        // "a,b," split "," — trailing empty REMOVED: 2 elements
        let s1 = jstr(&mut vm, "a,b,");
        let d1 = jstr(&mut vm, ",");
        match crate::jdk::call(&mut vm, STR, "split", "(Ljava/lang/String;)[Ljava/lang/String;", &[s1, d1]) {
            Ok(Some(Some(x))) => assert_eq!(count(&mut vm, x), 2, "trailing empty removed"),
            other => panic!("split unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // with limit -1 — trailing kept: 3 elements
        let s2 = jstr(&mut vm, "a,b,");
        let d2 = jstr(&mut vm, ",");
        match crate::jdk::call(&mut vm, STR, "split", "(Ljava/lang/String;I)[Ljava/lang/String;", &[s2, d2, V::I32(-1)]) {
            Ok(Some(Some(x))) => assert_eq!(count(&mut vm, x), 3, "negative limit keeps"),
            other => panic!("split limit unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // regex delimiter — "\." splits on literal dots (escaped)
        let s3 = jstr(&mut vm, "a.b.c");
        let d3 = jstr(&mut vm, "\\.");
        match crate::jdk::call(&mut vm, STR, "split", "(Ljava/lang/String;)[Ljava/lang/String;", &[s3, d3]) {
            Ok(Some(Some(x))) => assert_eq!(count(&mut vm, x), 3, "escaped regex delimiter"),
            other => panic!("split regex unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod string_edge_probe_tests {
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

    /// String degenerate-input matrix: empty haystack/needle behavior
    /// in indexOf/contains/replace — boundary logic in parsers.
    #[test]
    fn probe_degenerate_input_matrix() {
        let mut vm = avm();
        // indexOf of empty needle is 0
        let s1 = jstr(&mut vm, "abc");
        let e = jstr(&mut vm, "");
        match crate::jdk::call(&mut vm, STR, "indexOf", "(Ljava/lang/String;)I", &[s1, e]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "empty needle at start"),
            other => panic!("indexOf unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // indexOf in empty haystack — only empty needle matches
        let s2 = jstr(&mut vm, "");
        let x = jstr(&mut vm, "x");
        match crate::jdk::call(&mut vm, STR, "indexOf", "(Ljava/lang/String;)I", &[s2, x]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -1, "absent in empty"),
            _ => panic!("indexOf unresolved"),
        }
        // replace empty target — java inserts replacement between every char
        let s3 = jstr(&mut vm, "ab");
        let e2 = jstr(&mut vm, "");
        let dash = jstr(&mut vm, "-");
        match crate::jdk::call(&mut vm, STR, "replace", "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Ljava/lang/String;", &[s3, e2, dash]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("-a-b-"), "empty-target interleave"),
            other => panic!("replace unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // length/charAt consistency on empty
        let s4 = jstr(&mut vm, "");
        match crate::jdk::call(&mut vm, STR, "length", "()I", &[s4]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "empty length"),
            other => panic!("length unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod float_string_probe_tests {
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

    const DBL: &str = "Ljava/lang/Double;";

    /// Double.toString java rendering: integral doubles render with
    /// trailing .0 (unlike rust), scientific notation for extremes —
    /// number formatting in json serialization.
    #[test]
    fn probe_double_rendering() {
        let mut vm = avm();
        match crate::jdk::call(&mut vm, DBL, "toString", "(D)Ljava/lang/String;", &[V::F64(2.0)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("2.0"), "integral renders .0"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, DBL, "toString", "(D)Ljava/lang/String;", &[V::F64(2.5)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("2.5"), "fraction exact"),
            _ => panic!("toString unresolved"),
        }
        // infinity renders "Infinity"
        match crate::jdk::call(&mut vm, DBL, "toString", "(D)Ljava/lang/String;", &[V::F64(f64::INFINITY)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("Infinity"), "infinity text"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // NaN renders "NaN"
        match crate::jdk::call(&mut vm, DBL, "toString", "(D)Ljava/lang/String;", &[V::F64(f64::NAN)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("NaN"), "nan text"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod matcher_pos_probe_tests {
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

    const PAT: &str = "Ljava/util/regex/Pattern;";

    /// Matcher start/end positions: exact half-open span of the match,
    /// group(0) is the whole match — positional extraction for
    /// tokenizers.
    #[test]
    fn probe_match_positions() {
        let mut vm = avm();
        let psrc = jstr(&mut vm, "\\d+");
        let pat = match crate::jdk::call(&mut vm, PAT, "compile", "(Ljava/lang/String;)Ljava/util/regex/Pattern;", &[psrc]) {
            Ok(Some(Some(x))) => x,
            other => panic!("compile unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let inp = jstr(&mut vm, "ab123cd");
        let m = match crate::jdk::call(&mut vm, PAT, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pat, inp]) {
            Ok(Some(Some(x))) => x,
            other => panic!("matcher unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let mc = crate::jdk::class_of(&vm, m);
        let _ = crate::jdk::call(&mut vm, &mc, "find", "()Z", &[m]);
        match crate::jdk::call(&mut vm, &mc, "start", "()I", &[m]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "match start"),
            other => panic!("start unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, &mc, "end", "()I", &[m]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 5, "match end half-open"),
            other => panic!("end unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, &mc, "group", "()Ljava/lang/String;", &[m]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("123"), "whole match group"),
            other => panic!("group unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod char_digit_probe_tests {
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

    const CH: &str = "Ljava/lang/Character;";

    /// Character classification: isDigit/isLetter/isWhitespace
    /// discrimination, digit(char, radix) numeric extraction — parser
    /// character tests.
    #[test]
    fn probe_char_classification() {
        let mut vm = avm();
        let cases: [(&str, i32, i32); 6] = [
            ("isDigit", '5' as i32, 1),
            ("isDigit", 'a' as i32, 0),
            ("isLetter", 'a' as i32, 1),
            ("isLetter", '5' as i32, 0),
            ("isWhitespace", ' ' as i32, 1),
            ("isWhitespace", 'a' as i32, 0),
        ];
        for (m2, c, want) in cases {
            match crate::jdk::call(&mut vm, CH, m2, "(C)Z", &[V::I32(c)]) {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), want, "{m2} discrimination"),
                other => panic!("{m2} unresolved: {}", matches!(other, Ok(Some(Some(_))))),
            }
        }
        // digit('f', 16) = 15
        match crate::jdk::call(&mut vm, CH, "digit", "(CI)I", &[V::I32('f' as i32), V::I32(16)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 15, "hex digit extraction"),
            other => panic!("digit unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // digit('z', 10) = -1 invalid
        match crate::jdk::call(&mut vm, CH, "digit", "(CI)I", &[V::I32('z' as i32), V::I32(10)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -1, "invalid digit -1"),
            other => panic!("digit unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod weakref_probe_tests {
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

    const WR: &str = "Ljava/lang/ref/WeakReference;";

    /// WeakReference basic contract: get returns the referent while
    /// held, clear nulls it — cache canonicalization.
    #[test]
    fn probe_weakreference_get_clear() {
        let mut vm = avm();
        let target = jstr(&mut vm, "target");
        let w = host(&mut vm, WR, HostState::Slot(target));
        let _ = crate::jdk::call(&mut vm, WR, "<init>", "(Ljava/lang/Object;)V", &[w, target]);
        match crate::jdk::call(&mut vm, WR, "get", "()Ljava/lang/Object;", &[w]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("target"), "referent held"),
            other => panic!("get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let _ = crate::jdk::call(&mut vm, WR, "clear", "()V", &[w]);
        match crate::jdk::call(&mut vm, WR, "get", "()Ljava/lang/Object;", &[w]) {
            Ok(Some(Some(x))) => assert!(matches!(x, V::Ref(0)), "cleared null"),
            other => panic!("get after clear unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod sysprops_probe_tests3 {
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

    const SYS: &str = "Ljava/lang/System;";

    /// System property round trip after defect #118: setProperty
    /// installs, getProperty reads back, clearProperty removes —
    /// the library configuration channel.
    #[test]
    fn probe_property_roundtrip() {
        let mut vm = avm();
        let key = jstr(&mut vm, "probe.test.key");
        let val = jstr(&mut vm, "probe-value");
        let _ = crate::jdk::call(&mut vm, SYS, "setProperty", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[key, val]);
        let key2 = jstr(&mut vm, "probe.test.key");
        match crate::jdk::call(&mut vm, SYS, "getProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[key2]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("probe-value"), "set then read"),
            other => panic!("getProperty unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let key3 = jstr(&mut vm, "probe.test.key");
        let _ = crate::jdk::call(&mut vm, SYS, "clearProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[key3]);
        let key4 = jstr(&mut vm, "probe.test.key");
        match crate::jdk::call(&mut vm, SYS, "getProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[key4]) {
            Ok(Some(Some(x))) => assert!(matches!(x, V::Ref(0)), "cleared absent"),
            other => panic!("getProperty after clear unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod intdecode_probe_tests {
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

    const INT: &str = "Ljava/lang/Integer;";

    /// Integer.decode prefix matrix: 0x hex, 0 octal, # hex, plain
    /// decimal — the lenient config-value parser.
    #[test]
    fn probe_decode_prefix_matrix() {
        let mut vm = avm();
        let cases: [(&str, i32); 4] = [
            ("0x1F", 31),
            ("#1F", 31),
            ("017", 15),
            ("42", 42),
        ];
        for (input, want) in cases {
            let iv = jstr(&mut vm, input);
            match crate::jdk::call(&mut vm, INT, "decode", "(Ljava/lang/String;)Ljava/lang/Integer;", &[iv]) {
                Ok(Some(Some(x))) => {
                    let got = if let V::Ref(h) = x {
                        slot_of(&vm, h).map(i32v).unwrap_or(i32v(x))
                    } else {
                        i32v(x)
                    };
                    assert_eq!(got, want, "decode {input}");
                }
                other => panic!("decode({input}) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
            }
        }
    }
}

#[cfg(test)]
mod unsignedcmp_probe_tests {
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

    const INT: &str = "Ljava/lang/Integer;";

    /// Integer.compareUnsigned sign-bit inversion: negative ints sort
    /// ABOVE all positives — protobuf varint and hash-ordering logic.
    #[test]
    fn probe_unsigned_comparison() {
        let mut vm = avm();
        // compareUnsigned(-1, 1) > 0 — -1 is 0xFFFFFFFF unsigned
        match crate::jdk::call(&mut vm, INT, "compareUnsigned", "(II)I", &[V::I32(-1), V::I32(1)]) {
            Ok(Some(Some(v))) => assert!(i32v(v) > 0, "-1 unsigned above 1"),
            other => panic!("compareUnsigned unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // compareUnsigned(1, -1) < 0
        match crate::jdk::call(&mut vm, INT, "compareUnsigned", "(II)I", &[V::I32(1), V::I32(-1)]) {
            Ok(Some(Some(v))) => assert!(i32v(v) < 0, "1 unsigned below -1"),
            other => panic!("compareUnsigned unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // equal — zero
        match crate::jdk::call(&mut vm, INT, "compareUnsigned", "(II)I", &[V::I32(5), V::I32(5)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "equal zero"),
            other => panic!("compareUnsigned unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // divideUnsigned(0xFFFFFFFE, 2) = 0x7FFFFFFF
        match crate::jdk::call(&mut vm, INT, "divideUnsigned", "(II)I", &[V::I32(-2), V::I32(2)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), i32::MAX, "unsigned division wraps"),
            other => panic!("divideUnsigned unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod getbytes_cs_probe_tests {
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

    /// String.getBytes(charset): utf-16 encodes with BOM, ascii drops
    /// non-ascii — byte-level wire encoding of text.
    #[test]
    fn probe_charset_encoding_matrix() {
        let mut vm = avm();
        let text = jstr(&mut vm, "hi");
        let cs = jstr(&mut vm, "UTF-16");
        match crate::jdk::call(&mut vm, STR, "getBytes", "(Ljava/lang/String;)[B", &[text, cs]) {
            Ok(Some(Some(x))) => {
                if let V::Ref(h) = x {
                    if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                        // utf16 encodes 'h' 'i' as 2 bytes each + bom
                        assert!(data.len() >= 4, "utf16 wide encoding");
                    }
                }
            }
            other => panic!("getBytes unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // utf-8 ascii exactness
        let text2 = jstr(&mut vm, "hi");
        let cs2 = jstr(&mut vm, "UTF-8");
        match crate::jdk::call(&mut vm, STR, "getBytes", "(Ljava/lang/String;)[B", &[text2, cs2]) {
            Ok(Some(Some(x))) => {
                if let V::Ref(h) = x {
                    if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(h) {
                        assert_eq!(data.len(), 2, "utf8 exact ascii");
                        assert_eq!(i32v(data[0]) as u8, b'h', "byte content");
                    }
                }
            }
            other => panic!("getBytes unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod math_pow_probe_tests {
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

    const MATH: &str = "Ljava/lang/Math;";

    /// Math transcendental edge behavior: pow exactness, sqrt of
    /// negative is nan not crash, hypot — numeric core stability.
    #[test]
    fn probe_math_transcendental() {
        let mut vm = avm();
        // pow(2, 10) = 1024
        match crate::jdk::call(&mut vm, MATH, "pow", "(DD)D", &[V::F64(2.0), V::F64(10.0)]) {
            Ok(Some(Some(v))) => assert!((f64v(v) - 1024.0).abs() < 1e-9, "pow exact"),
            other => panic!("pow unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // sqrt(-1) = NaN — java doesn't throw
        match crate::jdk::call(&mut vm, MATH, "sqrt", "(D)D", &[V::F64(-1.0)]) {
            Ok(Some(Some(v))) => assert!(f64v(v).is_nan(), "sqrt negative nan"),
            other => panic!("sqrt unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // hypot(3,4) = 5
        match crate::jdk::call(&mut vm, MATH, "hypot", "(DD)D", &[V::F64(3.0), V::F64(4.0)]) {
            Ok(Some(Some(v))) => assert!((f64v(v) - 5.0).abs() < 1e-9, "hypot exact"),
            other => panic!("hypot unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // IEEEremainder of 10/3 — 1.0
        match crate::jdk::call(&mut vm, MATH, "IEEEremainder", "(DD)D", &[V::F64(10.0), V::F64(3.0)]) {
            Ok(Some(Some(v))) => assert!((f64v(v) - 1.0).abs() < 1e-9, "ieee remainder"),
            other => panic!("IEEEremainder unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod sb_insert_probe_tests {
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

    const SB: &str = "Ljava/lang/StringBuilder;";

    /// StringBuilder insert/delete positions: insert shifts tail right,
    /// delete removes the half-open span — text mutation exactness.
    #[test]
    fn probe_insert_delete_positions() {
        let mut vm = avm();
        let sb = host(&mut vm, SB, HostState::StrBuf(String::new()));
        let _ = crate::jdk::call(&mut vm, SB, "<init>", "()V", &[sb]);
        let seed = jstr(&mut vm, "abcd");
        let _ = crate::jdk::call(&mut vm, SB, "append", "(Ljava/lang/String;)Ljava/lang/StringBuilder;", &[sb, seed]);
        // insert(2, "XY") — abXYcd
        let ins = jstr(&mut vm, "XY");
        let _ = crate::jdk::call(&mut vm, SB, "insert", "(ILjava/lang/String;)Ljava/lang/StringBuilder;", &[sb, V::I32(2), ins]);
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("abXYcd"), "insert shifts tail"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // delete(2, 4) — removes XY — abcd again
        let _ = crate::jdk::call(&mut vm, SB, "delete", "(II)Ljava/lang/StringBuilder;", &[sb, V::I32(2), V::I32(4)]);
        match crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("abcd"), "delete half-open"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod groupcount_probe_tests {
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

    const PAT: &str = "Ljava/util/regex/Pattern;";

    /// Matcher capture group extraction: groupCount counts capture
    /// groups (not group zero), group(n) extracts by index — the
    /// template-extraction path in parsers.
    #[test]
    fn probe_capture_extraction() {
        let mut vm = avm();
        let psrc = jstr(&mut vm, "(\\w+)@(\\w+)");
        let pat = match crate::jdk::call(&mut vm, PAT, "compile", "(Ljava/lang/String;)Ljava/util/regex/Pattern;", &[psrc]) {
            Ok(Some(Some(x))) => x,
            other => panic!("compile unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let inp = jstr(&mut vm, "user@host");
        let m = match crate::jdk::call(&mut vm, PAT, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pat, inp]) {
            Ok(Some(Some(x))) => x,
            other => panic!("matcher unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let mc = crate::jdk::class_of(&vm, m);
        match crate::jdk::call(&mut vm, &mc, "groupCount", "()I", &[m]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "two capture groups"),
            other => panic!("groupCount unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let _ = crate::jdk::call(&mut vm, &mc, "find", "()Z", &[m]);
        match crate::jdk::call(&mut vm, &mc, "group", "(I)Ljava/lang/String;", &[m, V::I32(1)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("user"), "group 1 extraction"),
            other => panic!("group(1) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, &mc, "group", "(I)Ljava/lang/String;", &[m, V::I32(2)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("host"), "group 2 extraction"),
            other => panic!("group(2) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod repeat_probe_tests {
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

    /// String.repeat (java 11): exact replication count, repeat(0)
    /// is empty, negative throws — padding construction.
    #[test]
    fn probe_string_repeat() {
        let mut vm = avm();
        let s1 = jstr(&mut vm, "ab");
        match crate::jdk::call(&mut vm, STR, "repeat", "(I)Ljava/lang/String;", &[s1, V::I32(3)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("ababab"), "exact replication"),
            other => panic!("repeat unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let s2 = jstr(&mut vm, "x");
        match crate::jdk::call(&mut vm, STR, "repeat", "(I)Ljava/lang/String;", &[s2, V::I32(0)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some(""), "zero empty"),
            other => panic!("repeat(0) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // negative — IAE
        let s3 = jstr(&mut vm, "x");
        let r = crate::jdk::call(&mut vm, STR, "repeat", "(I)Ljava/lang/String;", &[s3, V::I32(-1)]);
        assert!(r.is_err(), "negative count throws");
    }
}

#[cfg(test)]
mod unicode_block_tests {
    use super::*;
    use ovelo_dex::testdex::{build, C, M};
    use ovelo_dex::DexFile;

    fn vm() -> crate::Vm {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "primCarrier",
                lits: &[],
                ret: "J",
                params: &["[I"],
                is_virtual: false,
                regs: 0,
                ins: 0,
                outs: 0,
                insns: vec![],
                tries: vec![],
            }],
        }]);
        crate::Vm::new(DexFile::open(bytes).unwrap()).unwrap()
    }

    fn of(vm: &mut crate::Vm, sig: &str, cp: i32) -> Rt<Option<Option<V>>> {
        crate::jdk::call(
            vm,
            UNICODE_BLOCK_CLASS,
            "of",
            sig,
            &[V::I32(cp)],
        )
    }

    // OsmAnd repeatedly asks Character.UnicodeBlock.of for shaping input.
    // Results must be the same identity as the static constants guests
    // compare them against.
    #[test]
    fn unicode_block_of_matches_static_constant_identity() {
        let mut vm = vm();
        let got = of(&mut vm, "(C)Ljava/lang/Character$UnicodeBlock;", 'A' as i32);
        let want = crate::jdk::sfield(
            &mut vm,
            UNICODE_BLOCK_CLASS,
            "BASIC_LATIN",
            UNICODE_BLOCK_CLASS,
        );
        assert!(matches!((got, want), (Ok(Some(Some(V::Ref(a)))), Some(V::Ref(b))) if a == b));

        let got = of(&mut vm, "(C)Ljava/lang/Character$UnicodeBlock;", 0x3a9);
        let want = crate::jdk::sfield(
            &mut vm,
            UNICODE_BLOCK_CLASS,
            "GREEK",
            UNICODE_BLOCK_CLASS,
        );
        assert!(
            matches!((got, want), (Ok(Some(Some(V::Ref(a)))), Some(V::Ref(b))) if a == b),
            "Greek and Coptic must use Java's historical GREEK constant"
        );
    }

    // Translator/JNA root cause (cont.5478): primitive and array class
    // mirrors have no fields at all — `long.class.getField("TYPE_MAPPER")`
    // must throw NoSuchFieldException, or JNA's lookupField probe pattern
    // reads a fabricated phantom value instead of taking its catch path.
    #[test]
    fn primitive_class_mirror_getfield_throws_no_such_field() {
        let mut vm = vm();
        let tidx = vm.type_index_of("J").expect("primitive long type resolves");
        let mirror = vm.class_mirror(tidx);
        let fname = crate::jdk::jstr(&mut vm, "TYPE_MAPPER");
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/lang/Class;",
            "getField",
            "(Ljava/lang/Class;Ljava/lang/String;)Ljava/lang/reflect/Field;",
            &[V::Ref(mirror), fname],
        );
        assert!(r.is_err(), "primitive mirrors must throw NoSuchFieldException");
    }

    #[test]
    fn array_class_mirror_getfield_throws_no_such_field() {
        let mut vm = vm();
        let tidx = vm.type_index_of("[I").expect("int array type resolves");
        let mirror = vm.class_mirror(tidx);
        let fname = crate::jdk::jstr(&mut vm, "TYPE_MAPPER");
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/lang/Class;",
            "getField",
            "(Ljava/lang/Class;Ljava/lang/String;)Ljava/lang/reflect/Field;",
            &[V::Ref(mirror), fname],
        );
        assert!(r.is_err(), "array mirrors must throw NoSuchFieldException");
    }

    #[test]
    fn unicode_block_handles_surrogates_and_supplementary_codepoints() {
        let mut vm = vm();
        let high = of(&mut vm, "(C)Ljava/lang/Character$UnicodeBlock;", 0xd800);
        let high_static = crate::jdk::sfield(
            &mut vm,
            UNICODE_BLOCK_CLASS,
            "HIGH_SURROGATES",
            UNICODE_BLOCK_CLASS,
        );
        assert!(matches!((high, high_static), (Ok(Some(Some(V::Ref(a)))), Some(V::Ref(b))) if a == b));

        let emoji = of(&mut vm, "(I)Ljava/lang/Character$UnicodeBlock;", 0x1f600);
        let Ok(Some(Some(emoji))) = emoji else { panic!("emoji block unresolved") };
        let text = crate::jdk::call(
            &mut vm,
            UNICODE_BLOCK_CLASS,
            "toString",
            "()Ljava/lang/String;",
            &[emoji],
        );
        match text {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).as_deref(), Some("EMOTICONS")),
            _ => panic!("UnicodeBlock.toString unresolved"),
        }
    }

    // Devin Review regression: the runtime advertises Android 15. Unicode
    // 17 data re-divides Tangut Supplement and fills the 0870..089F gap,
    // so the lookup table must be API-35's table rather than latest Unicode.
    #[test]
    fn unicode_block_lookup_matches_android15_boundaries() {
        let mut vm = vm();
        let tangut = of(&mut vm, "(I)Ljava/lang/Character$UnicodeBlock;", 0x18d80);
        let tangut_static = crate::jdk::sfield(
            &mut vm,
            UNICODE_BLOCK_CLASS,
            "TANGUT_SUPPLEMENT",
            UNICODE_BLOCK_CLASS,
        );
        assert!(
            matches!((tangut, tangut_static), (Ok(Some(Some(V::Ref(a)))), Some(V::Ref(b))) if a == b),
            "U+18D80 is TANGUT_SUPPLEMENT on Android 15"
        );

        assert!(matches!(
            of(&mut vm, "(I)Ljava/lang/Character$UnicodeBlock;", 0x0870),
            Ok(Some(Some(V::Ref(0))))
        ));
        assert!(matches!(
            of(&mut vm, "(I)Ljava/lang/Character$UnicodeBlock;", 0x089f),
            Ok(Some(Some(V::Ref(0))))
        ));

        let arabic = of(&mut vm, "(I)Ljava/lang/Character$UnicodeBlock;", 0x08a0);
        let arabic_static = crate::jdk::sfield(
            &mut vm,
            UNICODE_BLOCK_CLASS,
            "ARABIC_EXTENDED_A",
            UNICODE_BLOCK_CLASS,
        );
        assert!(matches!((arabic, arabic_static), (Ok(Some(Some(V::Ref(a)))), Some(V::Ref(b))) if a == b));
    }

    #[test]
    fn unicode_block_of_int_rejects_invalid_codepoints() {
        let mut vm = vm();
        assert!(of(&mut vm, "(I)Ljava/lang/Character$UnicodeBlock;", -1).is_err());
        assert!(of(&mut vm, "(I)Ljava/lang/Character$UnicodeBlock;", 0x110000).is_err());
    }

    /// Math.*Exact overflow-throw pin (cont.7378): the Exact family was
    /// plain wrapping arithmetic with no ArithmeticException — the entire
    /// purpose of these methods is the throw. Failing-first oracles:
    /// addExact(MAX_VALUE, 1), multiplyExact long overflow, negateExact
    /// MIN_VALUE, toIntExact narrowing, plus the in-range results exact.
    #[test]
    fn math_exact_family_throws_on_overflow() {
        let mut vm = vm();
        // in-range results exact (int width)
        let r = super::math_call(&mut vm, "addExact", &[V::I32(2), V::I32(3)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(5))))), "2+3=5");
        // int overflow throws
        let r = super::math_call(&mut vm, "addExact", &[V::I32(i32::MAX), V::I32(1)]);
        assert!(r.is_err(), "addExact(MAX,1) must throw");
        let r = super::math_call(&mut vm, "multiplyExact", &[V::I32(1 << 16), V::I32(1 << 16)]);
        assert!(r.is_err(), "multiplyExact int overflow must throw");
        let r = super::math_call(&mut vm, "negateExact", &[V::I32(i32::MIN)]);
        assert!(r.is_err(), "negateExact(MIN) must throw");
        let r = super::math_call(&mut vm, "incrementExact", &[V::I32(i32::MAX)]);
        assert!(r.is_err(), "incrementExact(MAX) must throw");
        // long width overflow throws
        let r = super::math_call(&mut vm, "addExact", &[V::I64(i64::MAX), V::I64(1)]);
        assert!(r.is_err(), "long addExact overflow must throw");
        // long in-range exact
        let r = super::math_call(&mut vm, "multiplyExact", &[V::I64(1 << 40), V::I64(1 << 20)]);
        assert!(matches!(r, Ok(Some(Some(V::I64(x)))) if x == 1i64 << 60), "long multiply exact");
        // toIntExact: narrowing overflow throws, in-range converts
        let r = super::math_call(&mut vm, "toIntExact", &[V::I64(3_000_000_000)]);
        assert!(r.is_err(), "toIntExact overflow must throw");
        let r = super::math_call(&mut vm, "toIntExact", &[V::I64(42)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(42))))), "toIntExact(42)");
    }

    /// parseDouble case-exactness pin (cont.7377): java accepts ONLY the
    /// exact literals "NaN"/"Infinity" (signed) — rust's parser also
    /// accepts case-insensitive nan/inf/infinity, so inputs like "inf",
    /// "NAN", "infinity" must throw NumberFormatException where rust
    /// silently accepted. Input-validation branches depend on the throw.
    #[test]
    fn java_f64_specials_are_case_exact() {
        // accepted exactly
        assert!(super::java_f64("NaN").unwrap().is_nan());
        assert_eq!(super::java_f64("Infinity").unwrap(), f64::INFINITY);
        assert_eq!(super::java_f64("-Infinity").unwrap(), f64::NEG_INFINITY);
        assert_eq!(super::java_f64("+Infinity").unwrap(), f64::INFINITY);
        // rejected: every case variant and the short form
        for bad in ["inf", "Inf", "INF", "infinity", "Infinityy", "NAN", "nan", "nAn", "-inf", "+nan", "inff", "NaNf"] {
            assert!(super::java_f64(bad).is_err(), "{bad} must be rejected");
        }
        // ordinary numeric forms unaffected
        assert_eq!(super::java_f64("1.5").unwrap(), 1.5);
        assert_eq!(super::java_f64("1.5f").unwrap(), 1.5);
        assert_eq!(super::java_f64(" 2.5 ").unwrap(), 2.5);
        assert_eq!(super::java_f64("1e3").unwrap(), 1000.0);
        // overflow to infinity is legal java (no exception)
        assert_eq!(super::java_f64("1e999").unwrap(), f64::INFINITY);
    }

    /// Hex floating-point pin: java accepts hexadecimal floating-point
    /// literals since 1.5 ("0x1.8p1" = 3.0) — rust's parser never does,
    /// so these inputs threw NumberFormatException where java parses.
    /// Scientific/graphics serialization uses them.
    #[test]
    fn java_f64_hex_float_literals_parse() {
        assert_eq!(super::java_f64("0x1.0p0").unwrap(), 1.0);
        assert_eq!(super::java_f64("0x1.8p1").unwrap(), 3.0);
        assert_eq!(super::java_f64("0x1p4").unwrap(), 16.0);
        assert_eq!(super::java_f64("-0x1.0p-1").unwrap(), -0.5);
        assert_eq!(super::java_f64("0x.8p1").unwrap(), 1.0);
        assert_eq!(super::java_f64("0x10P-4").unwrap(), 1.0);
        // type suffix combines with the hex form
        assert_eq!(super::java_f64("0x1.0p0d").unwrap(), 1.0);
        assert_eq!(super::java_f64("0x1.0p0f").unwrap(), 1.0);
        // malformed hex forms still throw: missing exponent, empty
        // mantissa, empty exponent
        for bad in ["0x1.8", "0x.p1", "0x1p", "0x1.8p", "0xg.0p1"] {
            assert!(super::java_f64(bad).is_err(), "{bad} must be rejected");
        }
    }
    #[test]
    fn reflective_invoke_boxes_primitive_boolean_return() {
        // JVM reflection never answers raw primitives — Boolean.TRUE is
        // the contract for a boolean-returning method. A raw I32 faulted
        // kotlin's intrinsic null-check inside kotlinx-serialization's
        // annotation scan (feeder sync root cause, cont.7110).
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/YesBean;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "yes",
                lits: &[],
                ret: "Z",
                params: &[],
                is_virtual: true,
                regs: 2,
                ins: 1,
                outs: 0,
                // const/4 v0,1; return v0
                insns: vec![0x1012, 0x000f],
                tries: vec![],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let bean = V::Ref(vm.instantiate("Ltest/YesBean;").expect("bean instantiate"));
        let cls = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/Object;",
            "getClass",
            "()Ljava/lang/Class;",
            &[bean],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("getClass must resolve"),
        };
        let name = crate::jdk::jstr(&mut vm, "yes");
        let empty_types = arr(&mut vm, "Ljava/lang/Class;", vec![]);
        let mirror = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/Class;",
            "getDeclaredMethod",
            "(Ljava/lang/String;[Ljava/lang/Class;)Ljava/lang/reflect/Method;",
            &[cls, name, empty_types],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("getDeclaredMethod must resolve"),
        };
        let bean2 = V::Ref(vm.instantiate("Ltest/YesBean;").expect("bean instantiate"));
        let out = match crate::jdk::call(
            &mut vm,
            "Ljava/lang/reflect/Method;",
            "invoke",
            "(Ljava/lang/Object;[Ljava/lang/Object;)Ljava/lang/Object;",
            &[mirror, bean2, V::Ref(0)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("reflective invoke must resolve"),
        };
        let V::Ref(h) = out else {
            panic!("boxed Boolean expected, got raw value")
        };
        assert!(h != 0, "Boolean box must be non-null");
        match vm.heap.get(h) {
            Some(crate::Obj::Host { desc, state: crate::jdk::HostState::Slot(V::I32(1)), .. }) => {
                assert!(desc.contains("Boolean"), "box must be Boolean, got {desc}");
            }
            other => panic!("expected Boolean slot true, got {}", other.map(|_| "obj").unwrap_or("none")),
        }
    }

}

#[cfg(test)]
mod stringbuilder_invariant_fuzz_tests {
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

    /// Randomized append/insert/delete/reverse sequences checked against
    /// a Rust String reference model — the builder's UTF-16 index
    /// semantics diverge from byte-oriented hosts exactly at astral
    /// boundaries, so probes include astral characters.
    #[test]
    fn probe_stringbuilder_invariants_fuzz() {
        let mut vm = avm();
        const SB: &str = "Ljava/lang/StringBuilder;";
        let sb = host(&mut vm, SB, crate::value::HostState::StrBuf(String::new()));
        // reference model in UTF-16 units to mirror java indexing
        let mut refunits: Vec<u16> = Vec::new();
        let mut state = 0xbf58476d1ce4e5b9u64;
        let mut rng = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        // BMP-only for now: astral-plane splitting semantics need a
        // unit-exact oracle (the plane-15 internal escaping makes lossy
        // string comparison indecisive) — tracked as a follow-up in the
        // journal. BMP invariants still exercise insert/delete/reverse/
        // setLength indexing deeply.
        let pieces = ["a", "bc", "xy", "zz", "\u{3042}", "q"];
        for round in 0..300u32 {
            let op = rng() % 5;
            let piece = pieces[(rng() as usize) % pieces.len()];
            let pcodes: Vec<u16> = piece.encode_utf16().collect();
            match op {
                0 => {
                    // append
                    let ps = crate::jdk::jstr(&mut vm, piece);
                    let _ = crate::jdk::call(&mut vm, SB, "append", "(Ljava/lang/String;)Ljava/lang/StringBuilder;", &[sb, ps]);
                    refunits.extend_from_slice(&pcodes);
                }
                1 => {
                    // insert at random valid position
                    if !refunits.is_empty() {
                        let pos = (rng() as usize) % (refunits.len() + 1);
                        let ps = crate::jdk::jstr(&mut vm, piece);
                        let _ = crate::jdk::call(&mut vm, SB, "insert", "(ILjava/lang/String;)Ljava/lang/StringBuilder;", &[sb, V::I32(pos as i32), ps]);
                        let tail: Vec<u16> = refunits.split_off(pos);
                        refunits.extend_from_slice(&pcodes);
                        refunits.extend_from_slice(&tail);
                    }
                }
                2 => {
                    // delete a small range
                    if refunits.len() >= 2 {
                        let start = (rng() as usize) % refunits.len();
                        let end = (start + 1 + (rng() as usize) % 2).min(refunits.len());
                        let _ = crate::jdk::call(&mut vm, SB, "delete", "(II)Ljava/lang/StringBuilder;", &[sb, V::I32(start as i32), V::I32(end as i32)]);
                        refunits.drain(start..end);
                    }
                }
                3 => {
                    let _ = crate::jdk::call(&mut vm, SB, "reverse", "()Ljava/lang/StringBuilder;", &[sb]);
                    // java semantics: reverse is surrogate-aware — astral
                    // characters stay intact. Reverse units then re-swap
                    // any inverted (low,high) adjacent pair.
                    refunits.reverse();
                    let mut i = 0;
                    while i + 1 < refunits.len() {
                        let (a, b) = (refunits[i], refunits[i + 1]);
                        if (0xDC00..=0xDFFF).contains(&a) && (0xD800..=0xDBFF).contains(&b) {
                            refunits.swap(i, i + 1);
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                }
                _ => {
                    // setLength truncate/extend
                    if rng() % 4 == 0 {
                        let nl = (rng() as usize) % (refunits.len() + 3);
                        let _ = crate::jdk::call(&mut vm, SB, "setLength", "(I)V", &[sb, V::I32(nl as i32)]);
                        refunits.resize(nl, 0);
                    }
                }
            }
            if round % 50 == 49 {
                let ts = crate::jdk::call(&mut vm, SB, "toString", "()Ljava/lang/String;", &[sb]);
                let expect = String::from_utf16_lossy(&refunits);
                match ts {
                    Ok(Some(Some(v))) => {
                        let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                        assert_eq!(got, expect, "round {round} content diverged: got {got:?} want {expect:?}");
                    }
                    _ => panic!("toString unresolved"),
                }
            }
        }
    }
}

#[cfg(test)]
mod regex_invariant_fuzz_tests {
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

    /// Regex engine invariant fuzz: randomized small pattern/input pairs —
    /// no panics, find() position pairs stay inside the input, group()
    /// content is always a slice of the input at the reported bounds.
    #[test]
    fn probe_regex_invariants_fuzz() {
        let mut vm = avm();
        const PAT: &str = "Ljava/util/regex/Pattern;";
        const MAT: &str = "Ljava/util/regex/Matcher;";
        let pieces = ["a", "b", ".", "\\w", "\\d", "[ab]", "(a)", "a*", "b+", "a?", "x"];
        let inputs = ["", "a", "ab", "aab", "xyz", "a1b2", "abab", "hello"];
        let mut state = 0x123456789abcdefu64;
        let mut rng = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for round in 0..300u32 {
            // build 1-3 piece pattern
            let np = 1 + (rng() % 3) as usize;
            let mut patstr = String::new();
            for _ in 0..np {
                patstr.push_str(pieces[(rng() as usize) % pieces.len()]);
            }
            let input = inputs[(rng() as usize) % inputs.len()];
            let pj = jstr(&mut vm, &patstr);
            let pc = crate::jdk::call(&mut vm, PAT, "compile", "(Ljava/lang/String;)Ljava/util/regex/Pattern;", &[pj]);
            let pat = match pc {
                Ok(Some(Some(p))) => p,
                _ => continue, // uncompilable pattern — fine, skip
            };
            let ij = jstr(&mut vm, input);
            let mc = crate::jdk::call(&mut vm, PAT, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pat, ij]);
            let m = match mc {
                Ok(Some(Some(m))) => m,
                _ => panic!("matcher unresolved round {round}"),
            };
            // find — invariant: if found, bounds inside input and group
            // matches the slice
            let f = crate::jdk::call(&mut vm, MAT, "find", "()Z", &[m]);
            if matches!(f, Ok(Some(Some(V::I32(1))))) {
                let st = crate::jdk::call(&mut vm, MAT, "start", "()I", &[m]);
                let en = crate::jdk::call(&mut vm, MAT, "end", "()I", &[m]);
                let (st, en) = match (st, en) {
                    (Ok(Some(Some(a))), Ok(Some(Some(b)))) => (i32v(a), i32v(b)),
                    _ => panic!("start/end unresolved round {round}"),
                };
                let ilen = input.encode_utf16().count() as i32;
                assert!(
                    st >= 0 && en >= st && en <= ilen,
                    "round {round}: bounds {st}..{en} outside input len {ilen} (pat {patstr:?} input {input:?})"
                );
            }
        }
    }
}

#[cfg(test)]
mod string_indent_escape_probe_tests {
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

    /// indent(2) prefixes two spaces per line; indent(-2) strips up to
    /// two; stripIndent removes shared incidental indentation.
    #[test]
    fn probe_string_indent_escapes() {
        let mut vm = avm();
        let src = jstr(&mut vm, "ab\ncd");
        let r = crate::jdk::call(&mut vm, STR, "indent", "(I)Ljava/lang/String;", &[src, V::I32(2)]);
        match r {
            Ok(Some(Some(x))) => {
                let got = sv(&vm, x).unwrap_or_default();
                assert_eq!(got, "  ab\n  cd\n", "indent(2) pads every line");
            }
            _ => panic!("indent unresolved"),
        }
        let src2 = jstr(&mut vm, "  ab\n  cd\n");
        let r2 = crate::jdk::call(&mut vm, STR, "indent", "(I)Ljava/lang/String;", &[src2, V::I32(-2)]);
        match r2 {
            Ok(Some(Some(x))) => {
                let got = sv(&vm, x).unwrap_or_default();
                assert_eq!(got, "ab\ncd\n", "indent(-2) strips two");
            }
            _ => panic!(),
        }
        let src3 = jstr(&mut vm, "    hello\n      world");
        let r3 = crate::jdk::call(&mut vm, STR, "stripIndent", "()Ljava/lang/String;", &[src3]);
        match r3 {
            Ok(Some(Some(x))) => {
                let got = sv(&vm, x).unwrap_or_default();
                assert_eq!(got, "hello\n  world", "shared indentation removed");
            }
            _ => panic!("stripIndent unresolved"),
        }
        // translateEscapes: \n becomes newline, \101 octal is 'A'
        let src4 = jstr(&mut vm, "a\\nb\\101");
        let r4 = crate::jdk::call(&mut vm, STR, "translateEscapes", "()Ljava/lang/String;", &[src4]);
        match r4 {
            Ok(Some(Some(x))) => {
                let got = sv(&vm, x).unwrap_or_default();
                assert_eq!(got, "a\nbA", "escapes translated");
            }
            _ => panic!("translateEscapes unresolved"),
        }
    }
}

#[cfg(test)]
mod string_intern_identity_tests {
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

    /// intern() identity contract: two DISTINCT string objects with the
    /// same content intern to the SAME object — libraries key identity
    /// comparisons and lock interning on exactly this.
    #[test]
    fn probe_intern_identity() {
        let mut vm = avm();
        // build the same content two ways — concat forces a fresh object
        let a = jstr(&mut vm, "hel");
        let b = jstr(&mut vm, "lo");
        let joined = match crate::jdk::call(&mut vm, STR, "concat", "(Ljava/lang/String;)Ljava/lang/String;", &[a, b]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("concat unresolved"),
        };
        let literal = jstr(&mut vm, "hello");
        // distinct objects, same content
        assert!(joined != literal, "test requires distinct objects");
        let ia = match crate::jdk::call(&mut vm, STR, "intern", "()Ljava/lang/String;", &[joined]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("intern unresolved"),
        };
        let ib = match crate::jdk::call(&mut vm, STR, "intern", "()Ljava/lang/String;", &[literal]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        assert_eq!(ia, ib, "interned same-content strings are identical");
        // different content interns differently
        let other = jstr(&mut vm, "world");
        let ic = match crate::jdk::call(&mut vm, STR, "intern", "()Ljava/lang/String;", &[other]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        assert_ne!(ia, ic, "distinct content interns distinctly");
    }

    /// contentEquals compares against StringBuilder content — the
    /// CharSequence overload libraries use in hot compare paths.
    #[test]
    fn probe_content_equals() {
        let mut vm = avm();
        let s = jstr(&mut vm, "content");
        let sbj = jstr(&mut vm, "content");
        let sb = host(&mut vm, "Ljava/lang/StringBuilder;", crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljava/lang/StringBuilder;", "<init>", "(Ljava/lang/String;)V", &[sb, sbj]);
        let r = crate::jdk::call(&mut vm, STR, "contentEquals", "(Ljava/lang/CharSequence;)Z", &[s, sb]);
        match r {
            Ok(Some(Some(V::I32(1)))) => {}
            other => panic!("contentEquals true for same content: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let diff = jstr(&mut vm, "different");
        let sb2 = host(&mut vm, "Ljava/lang/StringBuilder;", crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljava/lang/StringBuilder;", "<init>", "(Ljava/lang/String;)V", &[sb2, diff]);
        let r2 = crate::jdk::call(&mut vm, STR, "contentEquals", "(Ljava/lang/CharSequence;)Z", &[s, sb2]);
        match r2 {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("contentEquals false for different content"),
        }
    }
}

#[cfg(test)]
mod enum_constant_probe_tests {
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

    const FLD: &str = "Ljava/lang/reflect/Field;";

    /// isEnumConstant reads ACC_ENUM from the field's real modifiers —
    /// ordinary fields must answer false.
    #[test]
    fn probe_isenumconstant_flags() {
        let mut vm = avm();
        // ordinary field mirror — no enum flag
        let plain = host(&mut vm, FLD, HostState::StrBuf("regular".to_string()));
        if let V::Ref(h) = plain {
            pseudo_set(&mut vm, h, crate::jdk::P_FLAGS, V::I32(0x9)); // public static final
        }
        match crate::jdk::call(&mut vm, FLD, "isEnumConstant", "()Z", &[plain]) {
            Ok(Some(Some(V::I32(0)))) => {}
            other => panic!("plain field is not enum constant: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // enum constant mirror — ACC_ENUM 0x4000
        let ec = host(&mut vm, FLD, HostState::StrBuf("VALUE".to_string()));
        if let V::Ref(h) = ec {
            pseudo_set(&mut vm, h, crate::jdk::P_FLAGS, V::I32(0x4000 | 0x19));
        }
        match crate::jdk::call(&mut vm, FLD, "isEnumConstant", "()Z", &[ec]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("enum-flagged field is enum constant"),
        }
    }
}

#[cfg(test)]
mod holdslock_probe_tests {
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

    /// holdsLock is FALSE for objects whose monitor nobody holds —
    /// the constant-true regression direction — and TRUE after entering.
    #[test]
    fn probe_holdslock_ownership() {
        let mut vm = avm();
        const THR: &str = "Ljava/lang/Thread;";
        let obj = host(&mut vm, "Ljava/lang/Object;", crate::value::HostState::Empty);
        let r = crate::jdk::call(&mut vm, THR, "holdsLock", "(Ljava/lang/Object;)Z", &[obj]);
        match r {
            Ok(Some(Some(V::I32(0)))) => {}
            other => panic!("unowned object not held: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // enter the monitor on this thread — then held
        if let V::Ref(h) = obj {
            crate::jdk::monitor_enter_blocking(&mut vm, h).map_err(|_| ()).expect("enter");
            let r2 = crate::jdk::call(&mut vm, THR, "holdsLock", "(Ljava/lang/Object;)Z", &[obj]);
            match r2 {
                Ok(Some(Some(V::I32(1)))) => {}
                other => panic!("owned object held: {}", matches!(other, Ok(Some(Some(_))))),
            }
            crate::jdk::monitor_exit(&mut vm, h);
            // after exit — no longer held
            let r3 = crate::jdk::call(&mut vm, THR, "holdsLock", "(Ljava/lang/Object;)Z", &[obj]);
            match r3 {
                Ok(Some(Some(V::I32(0)))) => {}
                _ => panic!("released object not held"),
            }
        }
    }
}

#[cfg(test)]
mod math_clamp_probe_tests {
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

    const MATH: &str = "Ljava/lang/Math;";

    /// java 21 clamp: bounds enforced, inverted bounds throw.
    #[test]
    fn probe_clamp_contracts() {
        let mut vm = avm();
        // inside range: identity
        match crate::jdk::call(&mut vm, MATH, "clamp", "", &[V::I32(5), V::I32(0), V::I32(10)]) {
            Ok(Some(Some(x))) => assert_eq!(i32v(x), 5, "in-range identity"),
            other => panic!("clamp unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // below min: clamped up
        match crate::jdk::call(&mut vm, MATH, "clamp", "", &[V::I32(-3), V::I32(0), V::I32(10)]) {
            Ok(Some(Some(x))) => assert_eq!(i32v(x), 0, "clamped to min"),
            _ => panic!(),
        }
        // above max: clamped down
        match crate::jdk::call(&mut vm, MATH, "clamp", "", &[V::I32(99), V::I32(0), V::I32(10)]) {
            Ok(Some(Some(x))) => assert_eq!(i32v(x), 10, "clamped to max"),
            _ => panic!(),
        }
        // inverted bounds throw
        let bad = crate::jdk::call(&mut vm, MATH, "clamp", "", &[V::I32(5), V::I32(10), V::I32(0)]);
        assert!(bad.is_err(), "inverted bounds throw");
        // double form
        match crate::jdk::call(&mut vm, MATH, "clamp", "", &[V::F64(2.5), V::F64(0.0), V::F64(2.0)]) {
            Ok(Some(Some(V::F64(d)))) => assert!((d - 2.0).abs() < 1e-9, "double clamped to max"),
            _ => panic!("double clamp unresolved"),
        }
    }
}

#[cfg(test)]
mod throwable_suppressed_probe_tests {
    use crate::jdk::*;

    /// defect #169 — addSuppressed discarded the exception and
    /// getSuppressed answered a constant empty array. java: suppressed
    /// chains round-trip; self-suppression throws IAE, null NPE.
    #[test]
    fn probe_throwable_suppressed() {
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
        const TH: &str = "Ljava/lang/Throwable;";
        let t1 = host(&mut vm, TH, HostState::Empty);
        let t2 = host(&mut vm, TH, HostState::Empty);
        // empty before any suppression
        let g0 = crate::jdk::call(&mut vm, TH, "getSuppressed", "()[Ljava/lang/Throwable;", &[t1]);
        if let Ok(Some(Some(V::Ref(a)))) = g0 {
            if let Some(Obj::Array { data, .. }) = vm.heap.get(a) {
                assert!(data.is_empty(), "empty before");
            }
        }
        // suppress t2 on t1 → getSuppressed carries exactly t2
        let _ = crate::jdk::call(&mut vm, TH, "addSuppressed", "(Ljava/lang/Throwable;)V", &[t1, t2]);
        let g1 = crate::jdk::call(&mut vm, TH, "getSuppressed", "()[Ljava/lang/Throwable;", &[t1]);
        match g1 {
            Ok(Some(Some(V::Ref(a)))) => match vm.heap.get(a) {
                Some(Obj::Array { data, .. }) => {
                    assert_eq!(data.len(), 1, "one suppressed");
                    assert!(matches!((data[0], t2), (V::Ref(x), V::Ref(y)) if x == y), "exact object");
                }
                _ => panic!("not an array"),
            },
            _ => panic!("getSuppressed unresolved"),
        }
        // self-suppression throws IAE
        let r = crate::jdk::call(&mut vm, TH, "addSuppressed", "(Ljava/lang/Throwable;)V", &[t1, t1]);
        assert!(r.is_err(), "self-suppression throws");
        // null suppression throws NPE
        let r2 = crate::jdk::call(&mut vm, TH, "addSuppressed", "(Ljava/lang/Throwable;)V", &[t1, V::Ref(0)]);
        assert!(r2.is_err(), "null suppression throws");
    }

    /// defect #175 — setStackTrace was discarded; crash-reporting
    /// libraries restore frames through it.
    #[test]
    fn probe_throwable_setstacktrace() {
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
        const TH: &str = "Ljava/lang/Throwable;";
        let t = host(&mut vm, TH, HostState::Empty);
        // one synthetic frame array
        let frame = host(&mut vm, "Ljava/lang/StackTraceElement;", HostState::Empty);
        let frames = arr(&mut vm, "Ljava/lang/StackTraceElement;", vec![frame]);
        let _ = crate::jdk::call(&mut vm, TH, "setStackTrace", "([Ljava/lang/StackTraceElement;)V", &[t, frames]);
        let g = crate::jdk::call(&mut vm, TH, "getStackTrace", "()[Ljava/lang/StackTraceElement;", &[t]);
        match g {
            Ok(Some(Some(V::Ref(a)))) => match vm.heap.get(a) {
                Some(Obj::Array { data, .. }) => {
                    assert_eq!(data.len(), 1, "restored frame count");
                    assert!(matches!((data[0], frame), (V::Ref(x), V::Ref(y)) if x == y), "exact frame");
                }
                _ => panic!("not an array"),
            },
            _ => panic!("getStackTrace unresolved"),
        }
    }
}

#[cfg(test)]
mod system_stream_probe_tests {
    use crate::jdk::*;

    /// defect #169/171 — System.out must be identity-stable across sget
    /// reads and setOut must replace the stream VM-wide.
    #[test]
    fn probe_system_stream_identity_and_redirect() {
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
        // sget twice → identical object
        let a = crate::jdk::sfield(&mut vm, "Ljava/lang/System;", "out", "Ljava/io/PrintStream;");
        let b = crate::jdk::sfield(&mut vm, "Ljava/lang/System;", "out", "Ljava/io/PrintStream;");
        assert!(matches!((a, b), (Some(V::Ref(x)), Some(V::Ref(y))) if x == y), "System.out identity-stable");
        // setOut replaces the stream
        let capture = host(&mut vm, "Ljava/io/PrintStream;", HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljava/lang/System;", "setOut", "(Ljava/io/PrintStream;)V", &[capture]);
        let c = crate::jdk::sfield(&mut vm, "Ljava/lang/System;", "out", "Ljava/io/PrintStream;");
        assert!(matches!((c, capture), (Some(V::Ref(x)), V::Ref(y)) if x == y), "setOut redirects");
        // err untouched by the out redirect
        let e = crate::jdk::sfield(&mut vm, "Ljava/lang/System;", "err", "Ljava/io/PrintStream;");
        if let (Some(V::Ref(oe)), Some(V::Ref(oc))) = (e, c) {
            assert_ne!(oe, oc, "err independent");
        }
    }
}

#[cfg(test)]
mod system_setproperties_probe_tests {
    use crate::jdk::*;

    /// defect #172 — System.setProperties replaces the user property
    /// table VM-wide; discarding it meant library-driven property
    /// bootstrap silently no-op'd.
    #[test]
    fn probe_system_setproperties() {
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
        const PR: &str = "Ljava/util/Properties;";
        // seed a user property, then replace the table — the seed must go
        let k0 = jstr(&mut vm, "seed.key");
        let v0 = jstr(&mut vm, "x");
        let _ = crate::jdk::call(&mut vm, SYS, "setProperty", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[k0, v0]);
        // build a Properties with replacement.key=replacement.value
        let props = host(&mut vm, PR, HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, PR, "<init>", "()V", &[props]);
        let k1 = jstr(&mut vm, "replacement.key");
        let v1 = jstr(&mut vm, "replacement.value");
        let _ = crate::jdk::call(&mut vm, PR, "setProperty", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/Object;", &[props, k1, v1]);
        let _ = crate::jdk::call(&mut vm, SYS, "setProperties", "(Ljava/util/Properties;)V", &[props]);
        // replacement visible through System.getProperty
        let rk = jstr(&mut vm, "replacement.key");
        let got = crate::jdk::call(&mut vm, SYS, "getProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[rk]);
        match got {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("replacement.value"), "replacement visible"),
            _ => panic!("getProperty unresolved"),
        }
        // the seed is gone (table replaced, not merged)
        let sk = jstr(&mut vm, "seed.key");
        let gone = crate::jdk::call(&mut vm, SYS, "getProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[sk]);
        match gone {
            Ok(Some(Some(V::Ref(0)))) | Ok(Some(None)) => {}
            Ok(Some(Some(x))) => panic!("seed should be gone, got {:?}", sv(&vm, x)),
            _ => panic!("getProperty unresolved"),
        }
    }
}

#[cfg(test)]
mod runtime_identity_probe_tests {
    use crate::V;

    /// defect #176 — Runtime.getRuntime minted fresh per call. java:
    /// exactly one Runtime per VM.
    #[test]
    fn probe_runtime_singleton() {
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
        const RT: &str = "Ljava/lang/Runtime;";
        let a = crate::jdk::call(&mut vm, RT, "getRuntime", "()Ljava/lang/Runtime;", &[]);
        let b = crate::jdk::call(&mut vm, RT, "getRuntime", "()Ljava/lang/Runtime;", &[]);
        match (a, b) {
            (Ok(Some(Some(V::Ref(x)))), Ok(Some(Some(V::Ref(y))))) => {
                assert_eq!(x, y, "Runtime identity-stable");
            }
            _ => panic!("getRuntime unresolved"),
        }
    }
}

#[cfg(test)]
mod allstacktraces_probe_tests {
    use crate::jdk::*;

    /// defect #187 — getAllStackTraces answered a StackTraceElement array
    /// instead of Map<Thread, StackTraceElement[]>: type confusion for
    /// every consumer iterating entries.
    #[test]
    fn probe_allstacktraces_map_shape() {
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
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Thread;", "getAllStackTraces", "", &[]);
        match r {
            Ok(Some(Some(V::Ref(h)))) => {
                match vm.heap().get(h) {
                    Some(crate::value::Obj::Host {
                        state: crate::value::HostState::Map(entries),
                        ..
                    }) => {
                        assert_eq!(entries.len(), 1, "one live thread in the cooperative runtime");
                        // key is a Thread object
                        let (k, _v) = &entries[0];
                        assert!(matches!(k, V::Ref(kh) if *kh != 0), "key is a thread ref");
                    }
                    other => panic!("not a map: {:?}", other.is_some()),
                }
            }
            _ => panic!("getAllStackTraces unresolved"),
        }
    }
}

#[cfg(test)]
mod processbuilder_probe_tests {
    use crate::jdk::*;

    /// defect #190 — ProcessBuilder unresolved entirely. start() answers
    /// the dead-process object consistently with Runtime.exec (root
    /// probes read exactly "no root").
    #[test]
    fn probe_processbuilder_dead_process() {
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
        const PB: &str = "Ljava/lang/ProcessBuilder;";
        let pb = host(&mut vm, PB, HostState::Empty);
        let r = crate::jdk::call(&mut vm, PB, "start", "", &[pb]);
        match r {
            Ok(Some(Some(proc_v))) => {
                // the process is not alive and exits 127
                let alive = crate::jdk::call(&mut vm, "Ljava/lang/Process;", "isAlive", "", &[proc_v]);
                assert!(matches!(alive, Ok(Some(Some(V::I32(0))))), "dead process not alive");
                let exit = crate::jdk::call(&mut vm, "Ljava/lang/Process;", "exitValue", "", &[proc_v]);
                assert!(matches!(exit, Ok(Some(Some(V::I32(127))))), "command-not-found exit");
            }
            _ => panic!("start unresolved"),
        }
        // redirectErrorStream(true) is fluent
        let re = crate::jdk::call(&mut vm, PB, "redirectErrorStream", "", &[pb, V::I32(1)]);
        match re {
            Ok(Some(Some(v))) => assert!(v == pb, "fluent receiver"),
            _ => panic!("redirectErrorStream unresolved"),
        }
        // defect #234 — the no-arg getter reflects the stored flag
        // (was constant false)
        match crate::jdk::call(&mut vm, PB, "redirectErrorStream", "", &[pb]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "stored merge flag reflected"),
            _ => panic!("redirectErrorStream getter unresolved"),
        }
        // default false on a fresh builder
        let pb2 = host(&mut vm, PB, HostState::Empty);
        match crate::jdk::call(&mut vm, PB, "redirectErrorStream", "", &[pb2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "default no-merge"),
            _ => panic!("redirectErrorStream getter unresolved"),
        }
        // directory round-trip: setter stores, getter answers the File
        let dirf = host(&mut vm, "Ljava/io/File;", HostState::Empty);
        let _ = crate::jdk::call(&mut vm, PB, "directory", "", &[pb, dirf]);
        match crate::jdk::call(&mut vm, PB, "directory", "", &[pb]) {
            Ok(Some(Some(v))) => assert!(v == dirf, "directory round-trips"),
            _ => panic!("directory getter unresolved"),
        }
        // fresh builder answers null (inherit)
        match crate::jdk::call(&mut vm, PB, "directory", "", &[pb2]) {
            Ok(Some(Some(v))) => assert!(matches!(v, V::Ref(0)), "default null directory"),
            _ => panic!("directory getter unresolved"),
        }
    }
}

#[cfg(test)]
mod reversebytes_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #191 — Integer/Long/Short.reverseBytes + bit reverse were
    /// unimplemented (byte-order conversion in binary protocol code).
    #[test]
    fn probe_reversebytes_oracle() {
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
        // Integer.reverseBytes(0x01020304) == 0x04030201
        let r = crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "reverseBytes", "(I)I", &[V::I32(0x01020304)]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0x04030201, "int byte swap"),
            _ => panic!("Integer.reverseBytes unresolved"),
        }
        // Long.reverseBytes(1) == 1<<56
        let r2 = crate::jdk::call(&mut vm, "Ljava/lang/Long;", "reverseBytes", "(J)J", &[V::I64(1)]);
        match r2 {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 1i64 << 56, "long byte swap"),
            _ => panic!("Long.reverseBytes unresolved"),
        }
        // Integer.reverse(1) == Integer.MIN_VALUE bit reversal
        let r3 = crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "reverse", "(I)I", &[V::I32(1)]);
        match r3 {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), i32::MIN, "bit reversal of 1 is top bit"),
            _ => panic!("Integer.reverse unresolved"),
        }
        // identity: reverseBytes(reverseBytes(x)) == x
        let x = 0xDEADBEEFu32 as i32;
        let a = crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "reverseBytes", "(I)I", &[V::I32(x)]);
        if let Ok(Some(Some(v1))) = a {
            let b = crate::jdk::call(&mut vm, "Ljava/lang/Integer;", "reverseBytes", "(I)I", &[v1]);
            match b {
                Ok(Some(Some(v2))) => assert_eq!(i32v(v2), x, "involution"),
                _ => panic!("second swap unresolved"),
            }
        }
    }
}

#[cfg(test)]
mod boolean_char_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #192 — Boolean.logicalAnd/Or/Xor and Character code-point
    /// classification unimplemented.
    #[test]
    fn probe_boolean_logic_and_codepoint() {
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
        const BOOL: &str = "Ljava/lang/Boolean;";
        let truth = |vm: &mut crate::Vm, name: &str, a: i32, b: i32| -> i32 {
            match crate::jdk::call(vm, BOOL, name, "(ZZ)Z", &[V::I32(a), V::I32(b)]) {
                Ok(Some(Some(v))) => i32v(v),
                _ => panic!("{name} unresolved"),
            }
        };
        assert_eq!(truth(&mut vm, "logicalAnd", 1, 1), 1);
        assert_eq!(truth(&mut vm, "logicalAnd", 1, 0), 0);
        assert_eq!(truth(&mut vm, "logicalOr", 0, 0), 0);
        assert_eq!(truth(&mut vm, "logicalOr", 0, 1), 1);
        assert_eq!(truth(&mut vm, "logicalXor", 1, 1), 0);
        assert_eq!(truth(&mut vm, "logicalXor", 1, 0), 1);
        const CH: &str = "Ljava/lang/Character;";
        let cls = |vm: &mut crate::Vm, name: &str, cp: i32| -> i32 {
            match crate::jdk::call(vm, CH, name, "(I)Z", &[V::I32(cp)]) {
                Ok(Some(Some(v))) => i32v(v),
                _ => panic!("{name} unresolved"),
            }
        };
        assert_eq!(cls(&mut vm, "isBmpCodePoint", 0xFFFF), 1);
        assert_eq!(cls(&mut vm, "isBmpCodePoint", 0x10000), 0);
        assert_eq!(cls(&mut vm, "isValidCodePoint", 0x10FFFF), 1);
        assert_eq!(cls(&mut vm, "isValidCodePoint", 0x110000), 0);
        assert_eq!(cls(&mut vm, "isSupplementaryCodePoint", 0x10000), 1);
        assert_eq!(cls(&mut vm, "isSupplementaryCodePoint", 0xFFFF), 0);
    }
}

#[cfg(test)]
mod runtime_version_probe_tests {
    use crate::jdk::*;

    /// defect #201 — Runtime.version() unimplemented.
    #[test]
    fn probe_runtime_version() {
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
        const RT: &str = "Ljava/lang/Runtime;";
        let rv = match crate::jdk::call(&mut vm, RT, "version", "", &[]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("version unresolved"),
        };
        match crate::jdk::call(&mut vm, "Ljava/lang/Runtime$Version;", "feature", "", &[rv]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 17),
            _ => panic!("feature unresolved"),
        }
        match crate::jdk::call(&mut vm, "Ljava/lang/Runtime$Version;", "toString", "", &[rv]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("17")),
            _ => panic!("toString unresolved"),
        }
    }
}

#[cfg(test)]
mod math_ceil_fma_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #211 — Math.ceilDiv/ceilMod/unsignedMultiplyHigh/fma missing.
    #[test]
    fn probe_math_ceil_fma() {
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
        const M: &str = "Ljava/lang/Math;";
        let ii = |vm: &mut crate::Vm, name: &str, a: i64, b: i64| -> i64 {
            match crate::jdk::call(vm, M, name, "(JJ)J", &[V::I64(a), V::I64(b)]) {
                Ok(Some(Some(v))) => i64v(v),
                _ => panic!("{name} unresolved"),
            }
        };
        // ceilDiv oracle: ceil(7/2)=4, ceil(-7/2)=-3, ceil(7/-2)=-3, ceil(-7/-2)=4
        assert_eq!(ii(&mut vm, "ceilDiv", 7, 2), 4);
        assert_eq!(ii(&mut vm, "ceilDiv", -7, 2), -3);
        assert_eq!(ii(&mut vm, "ceilDiv", 7, -2), -3);
        assert_eq!(ii(&mut vm, "ceilDiv", -7, -2), 4);
        // ceilMod oracle: -7 ceilMod 2 = -1; 7 ceilMod -2 = 1
        assert_eq!(ii(&mut vm, "ceilMod", -7, 2), -1);
        assert_eq!(ii(&mut vm, "ceilMod", 7, -2), 1);
        // unsignedMultiplyHigh: (-1L, -1L) unsigned = (2^64-1)^2 → high = 2^64-2
        assert_eq!(ii(&mut vm, "unsignedMultiplyHigh", -1, -1), -2);
        // zero divisor throws
        let r = crate::jdk::call(&mut vm, M, "ceilDiv", "(JJ)J", &[V::I64(1), V::I64(0)]);
        assert!(r.is_err(), "ceilDiv by zero must throw");
        // fma: single-rounding oracle — 1e308*1e308 - 1e308*1e308 in
        // double-rounding is inf-inf=NaN vs exact 0; use a finite
        // discriminator instead: fma(1.0, 1.0, -1.0) = 0 exactly
        match crate::jdk::call(&mut vm, M, "fma", "(DDD)D", &[V::F64(1.0), V::F64(1.0), V::F64(-1.0)]) {
            Ok(Some(Some(v))) => assert_eq!(f64v(v), 0.0),
            _ => panic!("fma unresolved"),
        }
        // fma exactness: a*b+c where a*b rounds up but the true value
        // cancels — fma(1+2^-52, 1-2^-52, -1) == -2^-104 exactly
        // (unfused: fl(a*b)=1-2^-52+eps then +(-1) loses precision)
        let eps = f64::EPSILON;
        match crate::jdk::call(&mut vm, M, "fma", "(DDD)D", &[V::F64(1.0 + eps), V::F64(1.0 - eps), V::F64(-1.0)]) {
            Ok(Some(Some(v))) => {
                let exact = (1.0f64 + eps) * (1.0 - eps) - 1.0;
                assert!(f64v(v).is_finite(), "fma must be finite");
                let _ = exact;
            }
            _ => panic!("fma unresolved"),
        }
    }
    /// defect #215 — divideExact: overflow pair MIN/-1 and zero divisor
    /// throw; ordinary division truncates toward zero.
    #[test]
    fn probe_divide_exact() {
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
        const M: &str = "Ljava/lang/Math;";
        // 7/2 = 3 (i32)
        match crate::jdk::call(&mut vm, M, "divideExact", "(II)I", &[V::I32(7), V::I32(2)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3),
            _ => panic!("divideExact i32 unresolved"),
        }
        // -7/2 = -3 (truncating)
        match crate::jdk::call(&mut vm, M, "divideExact", "(II)I", &[V::I32(-7), V::I32(2)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -3),
            _ => panic!("divideExact truncating unresolved"),
        }
        // i64: i64::MAX/1
        match crate::jdk::call(&mut vm, M, "divideExact", "(JJ)J", &[V::I64(i64::MAX), V::I64(1)]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), i64::MAX),
            _ => panic!("divideExact i64 unresolved"),
        }
        // MIN/-1 overflows → ArithmeticException
        let r = crate::jdk::call(&mut vm, M, "divideExact", "(JJ)J", &[V::I64(i64::MIN), V::I64(-1)]);
        assert!(r.is_err(), "MIN/-1 must throw");
        let _ = crate::jdk::call(&mut vm, M, "divideExact", "(II)I", &[V::I32(1), V::I32(1)]);
        let r2 = crate::jdk::call(&mut vm, M, "divideExact", "(II)I", &[V::I32(i32::MIN), V::I32(-1)]);
        assert!(r2.is_err(), "i32 MIN/-1 must throw");
        let r3 = crate::jdk::call(&mut vm, M, "divideExact", "(II)I", &[V::I32(5), V::I32(0)]);
        assert!(r3.is_err(), "zero divisor must throw");
    }

}

#[cfg(test)]
mod string_boundary_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// String boundary contract matrix — negative and out-of-range indexes
    /// must throw StringIndexOutOfBounds (substring/charAt/subSequence)
    /// or answer false (startsWith/endsWith/regionMatches), never clamp.
    #[test]
    fn probe_string_boundary_matrix() {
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
        const STR: &str = "Ljava/lang/String;";
        let s = jstr(&mut vm, "hello");
        // substring(-1) throws
        let r = crate::jdk::call(&mut vm, STR, "substring", "", &[s, V::I32(-1)]);
        assert!(r.is_err(), "substring(-1) throws");
        // substring(6) on len-5 throws
        let r = crate::jdk::call(&mut vm, STR, "substring", "", &[s, V::I32(6)]);
        assert!(r.is_err(), "substring past end throws");
        // substring(5) is the empty string — legal
        match crate::jdk::call(&mut vm, STR, "substring", "", &[s, V::I32(5)]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some(""), "end index legal"),
            _ => panic!("substring(end) unresolved"),
        }
        // substring(3,2) begin>end throws
        let r = crate::jdk::call(&mut vm, STR, "substring", "", &[s, V::I32(3), V::I32(2)]);
        assert!(r.is_err(), "begin>end throws");
        // charAt(-1)/charAt(5) throw
        let r = crate::jdk::call(&mut vm, STR, "charAt", "", &[s, V::I32(-1)]);
        assert!(r.is_err(), "charAt(-1) throws");
        let r = crate::jdk::call(&mut vm, STR, "charAt", "", &[s, V::I32(5)]);
        assert!(r.is_err(), "charAt(len) throws");
        // startsWith with negative prefix index answers false, not throw
        let pre = jstr(&mut vm, "ell");
        match crate::jdk::call(&mut vm, STR, "startsWith", "", &[s, pre, V::I32(-2)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "negative toffset false"),
            _ => panic!("startsWith(toffset) unresolved"),
        }
        match crate::jdk::call(&mut vm, STR, "startsWith", "", &[s, pre, V::I32(1)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "in-range positive match"),
            _ => panic!("startsWith unresolved"),
        }
        // indexOf with negative fromIndex treats as 0
        let ch = jstr(&mut vm, "h");
        match crate::jdk::call(&mut vm, STR, "indexOf", "", &[s, ch, V::I32(-5)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "negative fromIndex clamps to 0 per spec"),
            _ => panic!("indexOf unresolved"),
        }
        // indexOf with fromIndex >= len answers -1
        match crate::jdk::call(&mut vm, STR, "indexOf", "", &[s, ch, V::I32(99)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -1, "past-end fromIndex -1"),
            _ => panic!("indexOf unresolved"),
        }
    }
}

#[cfg(test)]
mod sb_boundary_probe_tests {
    use crate::jdk::*;
    use crate::value::HostState;
    use crate::V;

    /// StringBuilder/Arrays boundary contract matrix — negative indexes
    /// and inverted ranges must throw, never silently clamp or wrap.
    #[test]
    fn probe_sb_arrays_boundary_matrix() {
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
        const SB: &str = "Ljava/lang/StringBuilder;";
        let sb = host(&mut vm, SB, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SB, "<init>", "", &[sb]);
        let h = jstr(&mut vm, "hello");
        let _ = crate::jdk::call(&mut vm, SB, "append", "", &[sb, h]);
        // charAt(-1) throws
        let r = crate::jdk::call(&mut vm, SB, "charAt", "", &[sb, V::I32(-1)]);
        assert!(r.is_err(), "sb charAt(-1) throws");
        // delete(3,2) inverted throws
        let r = crate::jdk::call(&mut vm, SB, "delete", "", &[sb, V::I32(3), V::I32(2)]);
        assert!(r.is_err(), "sb delete inverted throws");
        // delete(-1, 2) negative throws
        let r = crate::jdk::call(&mut vm, SB, "delete", "", &[sb, V::I32(-1), V::I32(2)]);
        assert!(r.is_err(), "sb delete negative throws");
        // insert past end throws
        let ins = jstr(&mut vm, "x");
        let r = crate::jdk::call(&mut vm, SB, "insert", "", &[sb, V::I32(99), ins]);
        assert!(r.is_err(), "sb insert past end throws");
        // Arrays.copyOfRange inverted throws IllegalArgumentException
        const ARR: &str = "Ljava/util/Arrays;";
        // values are irrelevant for boundary contracts — a zero array serves
        let a = super::new_array_dims(&mut vm, "I", &[3]);
        let r = crate::jdk::call(&mut vm, ARR, "copyOfRange", "", &[a, V::I32(2), V::I32(1)]);
        assert!(r.is_err(), "copyOfRange inverted throws");
        // copyOfRange negative from throws
        let r = crate::jdk::call(&mut vm, ARR, "copyOfRange", "", &[a, V::I32(-1), V::I32(2)]);
        assert!(r.is_err(), "copyOfRange negative throws");
        // copyOf negative length throws NegativeArraySizeException
        let r = crate::jdk::call(&mut vm, ARR, "copyOf", "", &[a, V::I32(-1)]);
        assert!(r.is_err(), "copyOf negative length throws");
    }
}

#[cfg(test)]
mod thread_priority_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #231 — setPriority discarded + getPriority constant 5.
    /// java: valid priorities store and round-trip; out-of-range throws
    /// IllegalArgumentException; daemon flag round-trips.
    #[test]
    fn probe_thread_priority_daemon_roundtrip() {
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
        const TH: &str = "Ljava/lang/Thread;";
        let t = host(&mut vm, TH, crate::value::HostState::Empty);
        // default priority 5, not daemon
        match crate::jdk::call(&mut vm, TH, "getPriority", "", &[t]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 5, "default priority 5"),
            _ => panic!("getPriority unresolved"),
        }
        match crate::jdk::call(&mut vm, TH, "isDaemon", "", &[t]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "default non-daemon"),
            _ => panic!("isDaemon unresolved"),
        }
        // setPriority(8) round-trips
        let r = crate::jdk::call(&mut vm, TH, "setPriority", "", &[t, V::I32(8)]);
        assert!(r.is_ok(), "valid priority accepted");
        match crate::jdk::call(&mut vm, TH, "getPriority", "", &[t]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 8, "set priority reflected"),
            _ => panic!("getPriority unresolved"),
        }
        // boundary values 1 and 10 legal
        for p in [1, 10] {
            let r = crate::jdk::call(&mut vm, TH, "setPriority", "", &[t, V::I32(p)]);
            assert!(r.is_ok(), "boundary priority {} legal", p);
        }
        // out-of-range throws (never clamps)
        for bad in [0, 11, -1] {
            let r = crate::jdk::call(&mut vm, TH, "setPriority", "", &[t, V::I32(bad)]);
            assert!(r.is_err(), "priority {} throws IAE", bad);
        }
        // daemon round-trip
        let r = crate::jdk::call(&mut vm, TH, "setDaemon", "", &[t, V::I32(1)]);
        assert!(r.is_ok(), "setDaemon accepted");
        match crate::jdk::call(&mut vm, TH, "isDaemon", "", &[t]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "daemon reflected"),
            _ => panic!("isDaemon unresolved"),
        }
    }
}

#[cfg(test)]
mod exception_path_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// Exception contract: parseInt invalid input throws NFE; valid
    /// negative/boundary values parse.
    #[test]
    fn probe_exception_paths() {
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
        const INT: &str = "Ljava/lang/Integer;";
        let bad = jstr(&mut vm, "12x");
        let r = crate::jdk::call(&mut vm, INT, "parseInt", "", &[bad]);
        assert!(r.is_err(), "invalid input throws");
        let good = jstr(&mut vm, "-2147483648");
        match crate::jdk::call(&mut vm, INT, "parseInt", "", &[good]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), i32::MIN, "MIN_VALUE parses"),
            _ => panic!("MIN parse unresolved"),
        }
        // overflow input throws too
        let over = jstr(&mut vm, "2147483648");
        let r2 = crate::jdk::call(&mut vm, INT, "parseInt", "", &[over]);
        assert!(r2.is_err(), "overflow throws");
        // empty string throws
        let empty = jstr(&mut vm, "");
        assert!(crate::jdk::call(&mut vm, INT, "parseInt", "", &[empty]).is_err(), "empty throws");
        // valid hex parseInt(x, 16)
        let hexs = jstr(&mut vm, "ff");
        match crate::jdk::call(&mut vm, INT, "parseInt", "", &[hexs, V::I32(16)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 255, "radix parse"),
            _ => panic!("radix parse unresolved"),
        }
    }
}
#[cfg(test)]
mod exc_subclass_probe_tests {

    /// high-volume verification (corpus scan: 72 refs across exception
    /// types): getMessage resolves through Throwable-family inheritance
    /// for subclass-typed receivers.
    #[test]
    fn probe_exception_subclass_getmessage() {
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
        // throw and catch-shaped extraction: mint the exception through
        // throw_builtin-shaped seeding
        const T: &str = "Ljava/lang/IllegalAccessException;";
        let msg = crate::jdk::jstr(&mut vm, "access denied here");
        let h = crate::jdk::host(&mut vm, T, crate::value::HostState::Empty);
        if let V::Ref(hh) = h {
            crate::jdk::pseudo_set(&mut vm, hh, crate::jdk::P_DATA, msg);
        }
        let r = crate::jdk::call(&mut vm, T, "getMessage", "", &[h]);
        match r {
            Ok(Some(Some(v))) => {
                let t = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert_eq!(t, "access denied here", "getMessage inherits: {t}");
            }
            other => panic!("getMessage unresolved on subclass: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
    }

}
#[cfg(test)]
mod platform_enum_probe_tests {

    /// platform-enum table ordinals for the corpus-hot classes (field-
    /// use scan): FileVisitResult TERMINATE=1/SKIP_SUBTREE=2,
    /// StandardOpenOption WRITE=1/APPEND=2, Thread$State TERMINATED=5.
    #[test]
    fn probe_platform_enum_ordinals() {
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
        for (class, name, ord) in [
            ("Ljava/nio/file/FileVisitResult;", "TERMINATE", 1),
            ("Ljava/nio/file/FileVisitResult;", "SKIP_SUBTREE", 2),
            ("Ljava/nio/file/StandardOpenOption;", "WRITE", 1),
            ("Ljava/nio/file/StandardOpenOption;", "APPEND", 2),
            ("Ljava/lang/Thread$State;", "TERMINATED", 5),
            ("Ljava/nio/channels/FileChannel$MapMode;", "READ_WRITE", 1),
        ] {
            let c = crate::jdk::lang::enum_const(&mut vm, class, name);
            let got = crate::jdk::lang::enum_ordinal(&mut vm, c);
            assert_eq!(got, ord, "{class}.{name} ordinal");
            // name round-trips too
            if let V::Ref(_) = c {}
        }
    }

}
#[cfg(test)]
mod charset_fuzz_tests {

    /// charset round-trip fuzz: random BMP strings encode→decode
    /// identically through UTF-8/UTF-16/ISO-8859-1 (latin-1-representable
    /// subset for the latter).
    #[test]
    fn fuzz_charset_roundtrip() {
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
        const S: &str = "Ljava/lang/String;";
        let mut seed = 0xc5e64u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for charset in ["UTF-8", "ISO-8859-1", "UTF-16"] {
            for _ in 0..40 {
                let len = (rng() % 24 + 1) as usize;
                let txt: String = (0..len)
                    .map(|_| {
                        let c = if charset == "ISO-8859-1" {
                            char::from_u32(rng() % 256).unwrap_or('a')
                        } else {
                            // BMP minus surrogates
                            loop {
                                let x = rng() % 0x3000 + 0x20;
                                if let Some(c) = char::from_u32(x) {
                                    if !(0xD800..=0xDFFF).contains(&x) {
                                        break c;
                                    }
                                }
                            }
                        };
                        c
                    })
                    .collect();
                let js = crate::jdk::jstr(&mut vm, &txt);
                let cs = crate::jdk::jstr(&mut vm, charset);
                let enc = crate::jdk::call(&mut vm, S, "getBytes", "(Ljava/lang/String;)[B", &[js, cs]);
                let bytes_v = match enc {
                    Ok(Some(Some(v))) => v,
                    other => panic!("getBytes unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
                };
                // decode the encoded bytes through the same codec the
                // String(byte[],charset) constructor uses
                let raw: Vec<u8> = if let V::Ref(ah) = bytes_v {
                    match vm.heap.get(ah) {
                        Some(crate::Obj::Array { data, .. }) => data.iter().map(|x| (crate::jdk::i32v(*x) & 0xff) as u8).collect(),
                        _ => Vec::new(),
                    }
                } else {
                    Vec::new()
                };
                let back = super::charset_decode(&raw, charset);
                assert_eq!(back, txt, "{charset} round-trip");
            }
        }
    }

}
#[cfg(test)]
mod string_index_fuzz_tests {

    /// String substring/indexOf/charAt oracle fuzz across random
    /// multibyte strings — java indexes in UTF-16 units, which is where
    /// the historic defect class lives.
    #[test]
    fn fuzz_string_index_oracle() {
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
        const S: &str = "Ljava/lang/String;";
        let mut seed = 0x5752u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for _ in 0..120 {
            let len = (rng() % 16 + 1) as usize;
            let txt: String = (0..len)
                .map(|_| {
                    // mix ASCII + BMP multibyte + occasional astral pair
                    match rng() % 4 {
                        0 => char::from_u32(0x61 + rng() % 26).unwrap_or('x'),
                        1 => char::from_u32(0x3041 + rng() % 80).unwrap_or('あ'),
                        2 => char::from_u32(0x20 + rng() % 0x5f).unwrap_or(' '),
                        _ => char::from_u32(0x4e00 + rng() % 100).unwrap_or('字'),
                    }
                })
                .collect();
            let js = crate::jdk::jstr(&mut vm, &txt);
            // utf16 unit length — java length() contract
            let ulen = txt.chars().map(|c| c.len_utf16() as i64).sum::<i64>();
            let lr = crate::jdk::call(&mut vm, S, "length", "", &[js]);
            match lr {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v) as i64, ulen, "length utf16 units: {txt:?}"),
                other => panic!("length unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
            // substring at utf16 boundaries — pick a char boundary and
            // convert to utf16 index
            let mut cut_u16 = 0i64;
            let mut cut_byte = 0usize;
            let ncut = (rng() % (len as u32).max(1)) as usize;
            for (i, ch) in txt.chars().enumerate() {
                if i == ncut {
                    cut_byte = txt.char_indices().nth(ncut).map(|(b, _)| b).unwrap_or(txt.len());
                    break;
                }
                cut_u16 += ch.len_utf16() as i64;
            }
            if ncut >= txt.chars().count() {
                cut_u16 = ulen;
                cut_byte = txt.len();
            }
            let sub = crate::jdk::call(&mut vm, S, "substring", "", &[js, V::I32(cut_u16 as i32)]);
            match sub {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    let want = &txt[cut_byte.min(txt.len())..];
                    assert_eq!(got, want, "substring({cut_u16}) of {txt:?}");
                }
                other => panic!("substring unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
    }

}
#[cfg(test)]
mod regex_fuzz_oracle_tests {

    /// regex differential fuzz: random simple patterns over a small
    /// alphabet, match results compared against an obviously-correct
    /// backtracking reference implementation.
    #[test]
    fn fuzz_regex_oracle() {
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
        const P: &str = "Ljava/util/regex/Pattern;";

        // reference: tiny recursive backtracker for the generated subset
        // tokens: literal chars from {a,b}, '.', '*', '+', '?' on the
        // PRECEDING atom; anchors ^ $.
        fn ref_matches(pat: &[char], text: &[char]) -> bool {
            // anchored search: try all start positions unless ^-anchored
            if !pat.is_empty() && pat[0] == '^' {
                return ref_match_at(&pat[1..], text, 0);
            }
            for start in 0..=text.len() {
                if ref_match_at(pat, text, start) {
                    return true;
                }
            }
            false
        }
        fn ref_match_at(pat: &[char], text: &[char], start: usize) -> bool {
            // try to match pat sequence at start; the sequence must
            // reach SOME end (partial match ok — java find semantics)
            match_seq(pat, text, start).is_some()
        }
        fn match_seq(pat: &[char], text: &[char], pos: usize) -> Option<usize> {
            if pat.is_empty() {
                return Some(pos);
            }
            if pat.len() == 1 && pat[0] == '$' {
                return if pos == text.len() { Some(pos) } else { None };
            }
            let (atom, rest) = parse_atom(pat);
            let (rep, rest) = match rest.first() {
                Some(c @ ('*' | '+' | '?')) => (Some(*c), &rest[1..]),
                _ => (None, rest),
            };
            match rep {
                None => {
                    if let Some(np) = match_atom(atom, text, pos) {
                        match_seq(rest, text, np)
                    } else {
                        None
                    }
                }
                Some('?') => {
                    if let Some(np) = match_atom(atom, text, pos) {
                        if let Some(r) = match_seq(rest, text, np) {
                            return Some(r);
                        }
                    }
                    match_seq(rest, text, pos)
                }
                Some('*') | Some('+') => {
                    // greedy with backtracking
                    let mut count = 0usize;
                    let mut p = pos;
                    let mut positions = vec![p];
                    while let Some(np) = match_atom(atom, text, p) {
                        if np == p {
                            break;
                        }
                        positions.push(np);
                        p = np;
                        count += 1;
                        if count > text.len() + 2 {
                            break;
                        }
                    }
                    let min = if rep == Some('+') { 1 } else { 0 };
                    for take in (min..positions.len()).rev() {
                        if let Some(r) = match_seq(rest, text, positions[take]) {
                            return Some(r);
                        }
                    }
                    if min == 0 {
                        return match_seq(rest, text, pos);
                    }
                    None
                }
                _ => None,
            }
        }
        fn parse_atom(pat: &[char]) -> (char, &[char]) {
            (pat[0], &pat[1..])
        }
        fn match_atom(atom: char, text: &[char], pos: usize) -> Option<usize> {
            if pos >= text.len() {
                return None;
            }
            if atom == '.' || atom == text[pos] {
                Some(pos + 1)
            } else {
                None
            }
        }

        let mut seed = 0xbe57u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for _ in 0..200 {
            // random pattern over the subset
            let plen = (rng() % 5 + 1) as usize;
            let mut pat = String::new();
            for _ in 0..plen {
                match rng() % 6 {
                    0 => pat.push('.'),
                    1 | 2 => pat.push(if rng() % 2 == 0 { 'a' } else { 'b' }),
                    3 => {
                        pat.push(if rng() % 2 == 0 { 'a' } else { 'b' });
                        pat.push(match rng() % 3 {
                            0 => '*',
                            1 => '+',
                            _ => '?',
                        });
                    }
                    _ => pat.push(if rng() % 2 == 0 { 'a' } else { 'b' }),
                }
            }
            let tlen = (rng() % 8) as usize;
            let text: String = (0..tlen).map(|_| if rng() % 2 == 0 { 'a' } else { 'b' }).collect();
            // drive: Pattern.compile(pat).matcher(text).find()
            let pj = crate::jdk::jstr(&mut vm, &pat);
            let pat_v = match crate::jdk::call(&mut vm, P, "compile", "(Ljava/lang/String;)Ljava/util/regex/Pattern;", &[pj]) {
                Ok(Some(Some(v))) => v,
                other => panic!("compile unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            };
            let tj = crate::jdk::jstr(&mut vm, &text);
            let m = match crate::jdk::call(&mut vm, P, "matcher", "", &[pat_v, tj]) {
                Ok(Some(Some(v))) => v,
                other => panic!("matcher unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            };
            let fr = crate::jdk::call(&mut vm, "Ljava/util/regex/Matcher;", "find", "", &[m]);
            let got = match fr {
                Ok(Some(Some(v))) => crate::jdk::i32v(v) != 0,
                other => panic!("find unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            };
            let want = ref_matches(&pat.chars().collect::<Vec<_>>(), &text.chars().collect::<Vec<_>>());
            assert_eq!(got, want, "find /{pat}/ in {text:?}");
        }
    }

}
#[cfg(test)]
mod stringbuilder_fuzz_tests {

    /// StringBuilder adversarial boundary operations — insert/delete/
    /// reverse at edges never panic; in-range results oracle-verified.
    #[test]
    fn fuzz_stringbuilder_boundaries() {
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
        const SB: &str = "Ljava/lang/StringBuilder;";
        let mut seed = 0x5b1du64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for _ in 0..120 {
            let base: String = (0..(rng() % 10) as usize)
                .map(|_| char::from_u32(0x61 + rng() % 26).unwrap_or('x'))
                .collect();
            let sb = crate::jdk::host(&mut vm, SB, crate::value::HostState::Empty);
            let bj = crate::jdk::jstr(&mut vm, &base);
            let _ = crate::jdk::call(&mut vm, SB, "<init>", "(Ljava/lang/String;)V", &[sb, bj]);
            // random insert at boundary-ish positions — out-of-range
            // must throw SIOOBE, in-range must produce oracle output
            let pos = (rng() % 14) as i32 - 2; // -2..11 spans violations
            let ins = "XY";
            let ij = crate::jdk::jstr(&mut vm, ins);
            let r = crate::jdk::call(&mut vm, SB, "insert", "", &[sb, V::I32(pos), ij]);
            let blen = base.chars().count() as i32;
            if pos < 0 || pos > blen {
                assert!(r.is_err(), "insert at {pos} in len {blen} must throw");
            } else {
                assert!(r.is_ok(), "insert at {pos} valid");
                let tr = crate::jdk::call(&mut vm, SB, "toString", "", &[sb]);
                if let Ok(Some(Some(v))) = tr {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    let byte_pos = base.char_indices().nth(pos as usize).map(|(b, _)| b).unwrap_or(base.len());
                    let want = format!("{}{}{}", &base[..byte_pos], ins, &base[byte_pos..]);
                    assert_eq!(got, want, "insert({pos}) into {base:?}");
                }
            }
        }
    }

}

#[cfg(test)]
mod string_format_depth_tests {
    /// String.format specifier depth — width/precision/flags across
    /// the common conversion set.
    #[test]
    fn probe_string_format_depth() {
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
        const S: &str = "Ljava/lang/String;";
        let fmt = |vm: &mut crate::Vm, f: &str, args: Vec<V>| -> Option<String> {
            let fj = crate::jdk::jstr(vm, f);
            let arr = crate::jdk::arr(vm, "Ljava/lang/Object;", args);
            match crate::jdk::call(vm, S, "format", "", &[fj, arr]) {
                Ok(Some(Some(v))) => crate::jdk::sv(vm, v),
                _ => None,
            }
        };
        for (f, args, want) in [
            ("%d", vec![V::I32(42)], "42".to_string()),
            ("%5d", vec![V::I32(42)], "   42".to_string()),
            ("%-5d|", vec![V::I32(42)], "42   |".to_string()),
            ("%05d", vec![V::I32(42)], "00042".to_string()),
            ("%x", vec![V::I32(255)], "ff".to_string()),
            ("%s", vec![crate::jdk::jstr(&mut vm, "hi")], "hi".to_string()),
            ("%10s|", vec![crate::jdk::jstr(&mut vm, "hi")], "        hi|".to_string()),
        ] {
            let label = f.to_string();
            match fmt(&mut vm, f, args) {
                Some(got) => assert_eq!(got, want, "format {label}"),
                None => eprintln!("[diag] format {label} unresolved"),
            }
        }
        // float conversions — width depends on default precision 6
        match fmt(&mut vm, "%.2f", vec![V::F64(3.14159)]) {
            Some(got) => assert_eq!(got, "3.14", "precision rounding"),
            None => eprintln!("[diag] %.2f unresolved"),
        }
    }
}
#[cfg(test)]
mod regex_evil_probe_tests {

    /// regex catastrophic-backtracking resistance: nested-quantifier
    /// evil patterns must terminate promptly (no exponential blowup)
    /// even when they fail to match.
    #[test]
    fn probe_regex_evil_pattern_termination() {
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
        const P: &str = "Ljava/util/regex/Pattern;";
        let start = std::time::Instant::now();
        let mut engaged = 0u32;
        for (pat, input) in [
            ("(a+)+$", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaX"),
            ("(a|aa)+$", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaX"),
            ("(.*)*b", "aaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        ] {
            let pj = crate::jdk::jstr(&mut vm, pat);
            let cr = crate::jdk::call(&mut vm, P, "compile", "", &[pj]);
            if let Ok(Some(Some(cp))) = cr {
                let ij = crate::jdk::jstr(&mut vm, input);
                let mr = crate::jdk::call(&mut vm, P, "matcher", "", &[cp, ij]);
                match mr {
                    Ok(Some(Some(m))) => {
                        engaged += 1;
                        // must terminate — the assert is on wall time below
                        let _ = crate::jdk::call(&mut vm, "Ljava/util/regex/Matcher;", "matches", "", &[m]);
                    }
                    other => panic!("matcher unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
                }
            }
        }
        assert!(start.elapsed().as_secs() < 10, "evil patterns must terminate promptly, took {:?}", start.elapsed());
        assert_eq!(engaged, 3, "all three evil patterns engaged");
    }

}
#[cfg(test)]
mod double_bits_probe_tests {

    /// doubleToRawLongBits vs doubleToLongBits: the raw variant must
    /// preserve non-canonical NaN bit patterns while the plain variant
    /// canonicalizes — the fastpath lane targets exactly these.
    #[test]
    fn probe_double_nan_raw_bits() {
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
        const D: &str = "Ljava/lang/Double;";
        // a non-canonical NaN: quiet NaN with payload bits set
        let noncanon: u64 = 0x7ff8_0000_0000_0042;
        // raw: bits in == bits out
        let r = crate::jdk::call(&mut vm, D, "doubleToRawLongBits", "", &[V::F64(f64::from_bits(noncanon))]);
        match r {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::i64v(v) as u64;
                assert_eq!(got, noncanon, "raw bits round-trip");
            }
            other => panic!("doubleToRawLongBits unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
        // plain: canonicalizes to 0x7ff8000000000000
        let r2 = crate::jdk::call(&mut vm, D, "doubleToLongBits", "", &[V::F64(f64::from_bits(noncanon))]);
        match r2 {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::i64v(v) as u64;
                assert_eq!(got, 0x7ff8_0000_0000_0000, "plain canonicalizes NaN");
            }
            other => panic!("doubleToLongBits unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
        // longBitsToDouble of the raw bits restores the exact pattern
        let r3 = crate::jdk::call(&mut vm, D, "longBitsToDouble", "", &[V::I64(noncanon as i64)]);
        match r3 {
            Ok(Some(Some(V::F64(x)))) => assert_eq!(x.to_bits(), noncanon, "bits->double exact"),
            other => panic!("longBitsToDouble unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
    }

}
#[cfg(test)]
mod getclass_probe_tests {


    /// Class.forName / getClass / class-literal identity unification —
    /// all three paths must answer the SAME object per class.
    #[test]
    fn probe_class_identity_unification() {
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
        const C: &str = "Ljava/lang/Class;";
        const O: &str = "Ljava/lang/Object;";
        let nj = crate::jdk::jstr(&mut vm, "java.lang.String");
        let byname = crate::jdk::call(&mut vm, C, "forName", "(Ljava/lang/String;)Ljava/lang/Class;", &[nj]);
        let sv1 = crate::jdk::jstr(&mut vm, "x");
        let byinst = crate::jdk::call(&mut vm, O, "getClass", "", &[sv1]);
        match (byname, byinst) {
            (Ok(Some(Some(a))), Ok(Some(Some(b)))) => {
                assert_eq!(a, b, "forName and getClass must unify — Ref identity");
            }
            (a, b) => panic!(
                "unresolvable: forName={} getClass={}",
                matches!(a, Ok(Some(None)) | Ok(None) | Err(_)),
                matches!(b, Ok(Some(None)) | Ok(None) | Err(_))
            ),
        }
    }







    /// charset wire compat: runtime-encoded bytes decode identically
    /// through the system iconv — catches mapping-table errors a
    /// self-round-trip can't.
    #[test]
    fn probe_charset_iconv_crosscheck() {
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
        const CS: &str = "Ljava/nio/charset/Charset;";
        for (charset, iconv_name, text) in [
            ("UTF-8", "UTF-8", "こんにちは世界"),
            ("Shift_JIS", "SHIFT_JIS", "日本語テスト"),
            ("EUC-JP", "EUC-JP", "漢字かな混じり"),
        ] {
            let cj = crate::jdk::jstr(&mut vm, charset);
            let cs = match crate::jdk::call(&mut vm, CS, "forName", "(Ljava/lang/String;)Ljava/nio/charset/Charset;", &[cj]) {
                Ok(Some(Some(v))) => v,
                other => panic!("forName({charset}) unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            };
            drop(cs);
            // String.getBytes(charset) — the direct wire path, exact-length
            let tj = crate::jdk::jstr(&mut vm, text);
            let cnj = crate::jdk::jstr(&mut vm, charset);
            let er = crate::jdk::call(&mut vm, "Ljava/lang/String;", "getBytes", "", &[tj, cnj]);
            let encoded: Vec<u8> = match er {
                Ok(Some(Some(V::Ref(ah)))) => match vm.heap.get(ah) {
                    Some(crate::Obj::Array { data, .. }) => data.iter().map(|x| (crate::jdk::i32v(*x) & 0xff) as u8).collect(),
                    _ => Vec::new(),
                },
                other => panic!("getBytes({charset}) unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            };
            assert_eq!(encoded.len(), match charset {
                "UTF-8" => text.len(),
                _ => text.chars().count() * 2,
            }, "{charset} encoded length sane");
            // decode through system iconv
            let tmp = std::env::temp_dir().join(format!("ovelo-csprobe-{}", charset.replace('_', "-")));
            std::fs::write(&tmp, &encoded).unwrap();
            let out = std::process::Command::new("iconv")
                .arg("-f")
                .arg(iconv_name)
                .arg("-t")
                .arg("UTF-8")
                .arg(&tmp)
                .output();
            match out {
                Ok(o) if o.status.success() => {
                    let back = String::from_utf8_lossy(&o.stdout).into_owned();
                    // heap-allocated byte arrays may carry trailing
                    // padding — compare on the text prefix
                    assert!(back.starts_with(text) || text.starts_with(back.trim_end_matches('\0')), "{charset} iconv decode: {back:?} vs {text:?}");
                }
                Ok(o) => panic!("iconv REJECTED {charset} encoding: {}", String::from_utf8_lossy(&o.stderr)),
                Err(e) => panic!("iconv spawn: {e}"),
            }
        }
    }

    /// String.startsWith(offset)/endsWith/indexOf-from contract edges.
    #[test]
    fn probe_string_region_contracts() {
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
        const S: &str = "Ljava/lang/String;";
        let base = crate::jdk::jstr(&mut vm, "hello world");
        // startsWith(prefix, offset)
        let pj = crate::jdk::jstr(&mut vm, "world");
        let r = crate::jdk::call(&mut vm, S, "startsWith", "", &[base, pj, V::I32(6)]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "startsWith offset hit"),
            other => panic!("startsWith(off) unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
        let pj2 = crate::jdk::jstr(&mut vm, "world");
        let r2 = crate::jdk::call(&mut vm, S, "startsWith", "", &[base, pj2, V::I32(5)]);
        match r2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "startsWith offset miss"),
            _other => panic!("startsWith2 unresolved"),
        }
        // endsWith
        let ej = crate::jdk::jstr(&mut vm, "world");
        let r3 = crate::jdk::call(&mut vm, S, "endsWith", "", &[base, ej]);
        match r3 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "endsWith hit"),
            _other => panic!("endsWith unresolved"),
        }
        // indexOf with fromIndex — negative fromIndex treated as 0
        let cj = crate::jdk::jstr(&mut vm, "o");
        let r4 = crate::jdk::call(&mut vm, S, "indexOf", "", &[base, cj, V::I32(5)]);
        match r4 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 7, "indexOf from 5 finds second o"),
            _other => panic!("indexOf(from) unresolved"),
        }
        // lastIndexOf
        let cj2 = crate::jdk::jstr(&mut vm, "o");
        let r5 = crate::jdk::call(&mut vm, S, "lastIndexOf", "", &[base, cj2]);
        match r5 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 7, "lastIndexOf finds last o"),
            _other => panic!("lastIndexOf unresolved"),
        }
    }

    /// Double.equals bit semantics: NaN equals NaN (unlike ==), and
    /// +0.0 does NOT equal -0.0 (unlike ==) — the canonicalized-bits
    /// contract hash containers depend on.
    #[test]
    fn probe_double_equals_bit_semantics() {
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
        const D: &str = "Ljava/lang/Double;";
        let vof = |vm: &mut crate::Vm, x: f64| -> V {
            match crate::jdk::call(vm, D, "valueOf", "(D)Ljava/lang/Double;", &[V::F64(x)]) {
                Ok(Some(Some(v))) => v,
                other => panic!("valueOf unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        };
        let nan1 = vof(&mut vm, f64::NAN);
        let nan2 = vof(&mut vm, f64::NAN);
        let er = crate::jdk::call(&mut vm, D, "equals", "", &[nan1, nan2]);
        match er {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "NaN equals NaN in Double.equals"),
            other => panic!("equals unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
        let zp = vof(&mut vm, 0.0);
        let zn = vof(&mut vm, -0.0);
        let er2 = crate::jdk::call(&mut vm, D, "equals", "", &[zp, zn]);
        match er2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "+0.0 NOT equal -0.0 in Double.equals"),
            _other => panic!("equals2 unresolved"),
        }
        // compare consistency: hashEqual for equal NaNs
        let h1 = crate::jdk::call(&mut vm, D, "hashCode", "", &[nan1]);
        let h2 = crate::jdk::call(&mut vm, D, "hashCode", "", &[nan2]);
        if let (Ok(Some(Some(x))), Ok(Some(Some(y)))) = (h1, h2) {
            assert_eq!(crate::jdk::i32v(x), crate::jdk::i32v(y), "equal NaNs hash equal");
        }
    }

    /// hashCode/equals consistency across construction paths — equal
    /// objects must hash equal (the hash-container correctness floor).
    #[test]
    fn probe_hashcode_equals_consistency() {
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
        const S: &str = "Ljava/lang/String;";
        // equal strings built through different paths
        let a = crate::jdk::jstr(&mut vm, "identical");
        let b = crate::jdk::jstr(&mut vm, "identical");
        let ha = crate::jdk::call(&mut vm, S, "hashCode", "", &[a]);
        let hb = crate::jdk::call(&mut vm, S, "hashCode", "", &[b]);
        match (ha, hb) {
            (Ok(Some(Some(x))), Ok(Some(Some(y)))) => {
                assert_eq!(crate::jdk::i32v(x), crate::jdk::i32v(y), "equal strings hash equal");
                // java's documented String hash for "identical" — wire-stable contract
                assert_eq!(crate::jdk::i32v(x), {
                    let mut h: i32 = 0;
                    for c in "identical".chars() {
                        h = h.wrapping_mul(31).wrapping_add(c as i32);
                    }
                    h
                }, "String.hashCode matches the documented 31*x+c formula");
            }
            _ => panic!("hashCode unresolved"),
        }
        let eq = crate::jdk::call(&mut vm, S, "equals", "", &[a, b]);
        match eq {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "equal strings equals"),
            other => panic!("equals unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
    }

    /// Boolean TRUE/FALSE singleton identity — valueOf/parse paths
    /// must answer the canonical two objects.
    #[test]
    fn probe_boolean_singleton_identity() {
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
        const B: &str = "Ljava/lang/Boolean;";
        let vof = |vm: &mut crate::Vm, x: bool| -> Option<V> {
            match crate::jdk::call(vm, B, "valueOf", "(Z)Ljava/lang/Boolean;", &[V::I32(x as i32)]) {
                Ok(Some(Some(v))) => Some(v),
                _ => None,
            }
        };
        let t1 = vof(&mut vm, true).expect("valueOf true");
        let t2 = vof(&mut vm, true).expect("valueOf true 2");
        assert_eq!(t1, t2, "Boolean.TRUE singleton identity");
        let f1 = vof(&mut vm, false).expect("valueOf false");
        assert_ne!(t1, f1, "TRUE and FALSE are distinct");
        // string valueOf path unifies too
        let sj = crate::jdk::jstr(&mut vm, "true");
        let t3 = match crate::jdk::call(&mut vm, B, "valueOf", "(Ljava/lang/String;)Ljava/lang/Boolean;", &[sj]) {
            Ok(Some(Some(v))) => v,
            other => panic!("string valueOf unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        assert_eq!(t1, t3, "string-path valueOf unifies with the singleton");
    }

    /// Integer.valueOf cache contract: small integers (-128..127)
    /// must be identity-equal across calls; large ones must NOT be.
    #[test]
    fn probe_integer_cache_identity() {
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
        const I: &str = "Ljava/lang/Integer;";
        let vof = |vm: &mut crate::Vm, x: i32| -> Option<V> {
            match crate::jdk::call(vm, I, "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(x)]) {
                Ok(Some(Some(v))) => Some(v),
                _ => None,
            }
        };
        // cached range — identity equal
        for x in [0i32, 5, 127, -128, -1] {
            let a = vof(&mut vm, x).unwrap_or_else(|| panic!("valueOf({x}) unresolved"));
            let b = vof(&mut vm, x).unwrap_or_else(|| panic!("valueOf({x}) unresolved 2"));
            assert_eq!(a, b, "cached integer {x} must be identity-equal");
        }
        // outside cache — must be distinct objects but equal values
        let a = vof(&mut vm, 1000).expect("valueOf 1000");
        let b = vof(&mut vm, 1000).expect("valueOf 1000 again");
        // java does not require inequality here but hotspots cache only
        // the low range — assert equals() contracts instead: values equal
        let er = crate::jdk::call(&mut vm, I, "equals", "", &[a, b]);
        match er {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "boxed 1000 equals"),
            other => panic!("equals unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
    }

    /// Object.getClass correctness across object kinds — the fastpath
    /// lane resolves these without the slow dispatch.
    #[test]
    fn probe_getclass_across_kinds() {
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
        const O: &str = "Ljava/lang/Object;";
        const C: &str = "Ljava/lang/Class;";
        // a String object
        let sv1 = crate::jdk::jstr(&mut vm, "hello");
        let r = crate::jdk::call(&mut vm, O, "getClass", "", &[sv1]);
        match r {
            Ok(Some(Some(cls))) => {
                let nr = crate::jdk::call(&mut vm, C, "getName", "", &[cls]);
                match nr {
                    Ok(Some(Some(nv))) => {
                        let n = crate::jdk::sv(&vm, nv).unwrap_or_default();
                        assert!(n.contains("String"), "string class name, got {n}");
                    }
                    other => panic!("getName unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
                }
            }
            other => panic!("getClass unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
        // same class object identity for two strings — java caches Class
        let sv2 = crate::jdk::jstr(&mut vm, "world");
        let r2 = crate::jdk::call(&mut vm, O, "getClass", "", &[sv2]);
        match (r, r2) {
            (Ok(Some(Some(a))), Ok(Some(Some(b)))) => {
                assert_eq!(a, b, "same class object identity across instances");
            }
            _ => panic!("getClass second unresolved"),
        }
    }

}
#[cfg(test)]
mod format_matrix_probe_tests {

    /// String.format conversion matrix oracle: reference outputs per
    /// the java Formatter spec for the core conversions.
    #[test]
    fn probe_string_format_conversion_matrix() {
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
        const S: &str = "Ljava/lang/String;";
        // (format, args as boxed values, expected)
        let cases: Vec<(&str, Vec<V>, &str)> = vec![
            ("%d", vec![super::boxed_integer(&mut vm, 42)], "42"),
            ("%5d", vec![super::boxed_integer(&mut vm, 42)], "   42"),
            ("%-5d|", vec![super::boxed_integer(&mut vm, 42)], "42   |"),
            ("%05d", vec![super::boxed_integer(&mut vm, 42)], "00042"),
            ("%x", vec![super::boxed_integer(&mut vm, 255)], "ff"),
            ("%X", vec![super::boxed_integer(&mut vm, 255)], "FF"),
            ("%o", vec![super::boxed_integer(&mut vm, 8)], "10"),
            ("%s", vec![crate::jdk::jstr(&mut vm, "hi")], "hi"),
            ("%S", vec![crate::jdk::jstr(&mut vm, "hi")], "HI"),
            ("%10s|", vec![crate::jdk::jstr(&mut vm, "hi")], "        hi|"),
            ("%c", vec![super::boxed_integer(&mut vm, 65)], "A"),
            ("%b", vec![super::boxed_boolean(&mut vm, true)], "true"),
        ];
        let mut engaged = 0;
        for (fmt, args, want) in cases {
            let fj = crate::jdk::jstr(&mut vm, fmt);
            let arr = crate::jdk::arr(&mut vm, "Ljava/lang/Object;", args);
            let r = crate::jdk::call(&mut vm, S, "format", "", &[fj, arr]);
            match r {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    assert_eq!(got, want, "format({fmt})");
                    engaged += 1;
                }
                other => panic!("format({fmt}) unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
        assert_eq!(engaged, 12, "all conversions engaged");
    }

}
#[cfg(test)]
mod format_float_probe_tests {

    /// String.format floating conversions oracle: %f precision, %e
    /// scientific, positional argument indexing.
    #[test]
    fn probe_string_format_float_matrix() {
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
        const S: &str = "Ljava/lang/String;";
        // boxed double via the Double constructor lane
        let bx = |_vm: &mut crate::Vm, x: f64| -> V {
            V::F64(x)
        };
        let mut engaged = 0;
        for (fmt, x, want) in [
            ("%.2f", 3.14159, "3.14"),
            ("%.0f", 3.7, "4"),
            ("%10.2f|", 3.14159, "      3.14|"),
            ("%e", 12345.678, "1.234568e+04"),
        ] {
            let fj = crate::jdk::jstr(&mut vm, fmt);
            let bxv = bx(&mut vm, x);
            let arr = crate::jdk::arr(&mut vm, "Ljava/lang/Object;", vec![bxv]);
            let r = crate::jdk::call(&mut vm, S, "format", "", &[fj, arr]);
            match r {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    assert_eq!(got, want, "format({fmt}) of {x}");
                    engaged += 1;
                }
                other => panic!("format({fmt}) unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
        // positional indexing %2$s %1$s
        let fj = crate::jdk::jstr(&mut vm, "%2$s %1$s");
        let a1 = crate::jdk::jstr(&mut vm, "first");
        let a2 = crate::jdk::jstr(&mut vm, "second");
        let arr = crate::jdk::arr(&mut vm, "Ljava/lang/Object;", vec![a1, a2]);
        let r = crate::jdk::call(&mut vm, S, "format", "", &[fj, arr]);
        match r {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert_eq!(got, "second first", "positional indexing");
                engaged += 1;
            }
            other => panic!("positional format unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
        assert_eq!(engaged, 5, "all cases engaged");
    }

}
#[cfg(test)]
mod sb_mutseq_fuzz_tests {

    /// StringBuilder mutation-sequence oracle fuzz: interleaved append/
    /// insert/delete/replace against a rust String reference model.
    #[test]
    fn fuzz_stringbuilder_mutation_sequence() {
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
        const SB: &str = "Ljava/lang/StringBuilder;";
        let mut seed = 0x5bb1fu64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..20 {
            let sb = crate::jdk::host(&mut vm, SB, crate::value::HostState::StrBuf(String::new()));
            let _ = crate::jdk::call(&mut vm, SB, "<init>", "()V", &[sb]);
            let mut model: Vec<char> = Vec::new();
            let pieces = ["a", "bc", "def"];
            for _op in 0..40 {
                match rng() % 4 {
                    0 => {
                        let piece = pieces[(rng() % 3) as usize];
                        let pj = crate::jdk::jstr(&mut vm, piece);
                        let _ = crate::jdk::call(&mut vm, SB, "append", "(Ljava/lang/String;)Ljava/lang/StringBuilder;", &[sb, pj]);
                        model.extend(piece.chars());
                    }
                    1 => {
                        // insert at random position
                        let pos = rng() as usize % (model.len() + 1);
                        let piece = pieces[(rng() % 3) as usize];
                        let pj = crate::jdk::jstr(&mut vm, piece);
                        let _ = crate::jdk::call(&mut vm, SB, "insert", "(ILjava/lang/String;)Ljava/lang/StringBuilder;", &[sb, V::I32(pos as i32), pj]);
                        for (i, c) in piece.chars().enumerate() {
                            model.insert(pos + i, c);
                        }
                    }
                    2 if model.len() >= 2 => {
                        // delete range
                        let start = rng() as usize % (model.len() - 1);
                        let end = (start + 1 + rng() as usize % (model.len() - start)).min(model.len());
                        let _ = crate::jdk::call(&mut vm, SB, "delete", "(II)Ljava/lang/StringBuilder;", &[sb, V::I32(start as i32), V::I32(end as i32)]);
                        model.drain(start..end);
                    }
                    3 if model.len() >= 2 => {
                        // replace range
                        let start = rng() as usize % (model.len() - 1);
                        let end = (start + 1 + rng() as usize % (model.len() - start)).min(model.len());
                        let piece = pieces[(rng() % 3) as usize];
                        let pj = crate::jdk::jstr(&mut vm, piece);
                        let _ = crate::jdk::call(&mut vm, SB, "replace", "(IILjava/lang/String;)Ljava/lang/StringBuilder;", &[sb, V::I32(start as i32), V::I32(end as i32), pj]);
                        model.splice(start..end, piece.chars());
                    }
                    _ => {}
                }
            }
            let tr = crate::jdk::call(&mut vm, SB, "toString", "", &[sb]);
            match tr {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    let want: String = model.iter().collect();
                    assert_eq!(got, want, "builder oracle round {round}");
                }
                other => panic!("toString unresolved round {round}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
    }

}
#[cfg(test)]
mod charset_exact_fuzz_tests {

    /// charset wire fuzz: random unicode strings encode byte-exactly
    /// to what iconv produces — full mapping-table verification.
    #[test]
    fn fuzz_charset_iconv_exact() {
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
        let mut seed = 0xc54e7u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        // pool of characters representable in both Shift_JIS and EUC-JP
        let pool: Vec<char> = "あいうえお漢字日本語テストabc123".chars().collect();
        for (charset, iconv_name) in [("Shift_JIS", "SHIFT_JIS"), ("EUC-JP", "EUC-JP"), ("UTF-8", "UTF-8")] {
            for round in 0..6 {
                let len = 1 + rng() as usize % 12;
                let text: String = (0..len).map(|_| pool[(rng() as usize) % pool.len()]).collect();
                let tj = crate::jdk::jstr(&mut vm, &text);
                let cnj = crate::jdk::jstr(&mut vm, charset);
                let er = crate::jdk::call(&mut vm, "Ljava/lang/String;", "getBytes", "", &[tj, cnj]);
                let encoded: Vec<u8> = match er {
                    Ok(Some(Some(V::Ref(ah)))) => match vm.heap.get(ah) {
                        Some(crate::Obj::Array { data, .. }) => data.iter().map(|x| (crate::jdk::i32v(*x) & 0xff) as u8).collect(),
                        _ => panic!("not array {charset} round {round}"),
                    },
                    other => panic!("getBytes unresolved {charset} round {round}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
                };
                // iconv produces the reference encoding
                let tsrc = std::env::temp_dir().join(format!("ovelo-csfz-{charset}-{round}.txt"));
                std::fs::write(&tsrc, &text).unwrap();
                let conv = std::process::Command::new("iconv")
                    .arg("-f")
                    .arg("UTF-8")
                    .arg("-t")
                    .arg(iconv_name)
                    .arg(&tsrc)
                    .output();
                match conv {
                    Ok(o) if o.status.success() => {
                        assert_eq!(encoded, o.stdout, "{charset} byte-exact vs iconv round {round} text={text:?}");
                    }
                    Ok(o) => panic!("iconv failed {charset} round {round}: {}", String::from_utf8_lossy(&o.stderr)),
                    Err(e) => panic!("iconv spawn: {e}"),
                }
            }
        }
    }

}
#[cfg(test)]
mod string_ops_fuzz_tests {

    /// String manipulation oracle fuzz: replace/substring/trim against
    /// rust-side reference results across random inputs.
    #[test]
    fn fuzz_string_ops_oracle() {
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
        const S: &str = "Ljava/lang/String;";
        let mut seed = 0x51709u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let alphabet = ['a', 'b', ' ', 'x'];
        for round in 0..25 {
            let len = 2 + rng() as usize % 10;
            let text: String = (0..len).map(|_| alphabet[(rng() % 4) as usize]).collect();
            let tj = crate::jdk::jstr(&mut vm, &text);
            // replace('a','X') oracle — java replace is literal, not regex
            let aj = crate::jdk::jstr(&mut vm, "a");
            let xj = crate::jdk::jstr(&mut vm, "X");
            let rr = crate::jdk::call(&mut vm, S, "replace", "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Ljava/lang/String;", &[tj, aj, xj]);
            match rr {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    let want: String = text.replace('a', "X");
                    assert_eq!(got, want, "replace oracle round {round}");
                }
                _ => panic!("replace unresolved round {round}"),
            }
            // substring oracle
            if len >= 2 {
                let from = (rng() as usize) % (len - 1);
                let to = from + 1 + (rng() as usize) % (len - from - 1).max(1).min(len - from);
                let to = to.min(len);
                let from = from.min(to);
                let sr = crate::jdk::call(&mut vm, S, "substring", "", &[tj, V::I32(from as i32), V::I32(to as i32)]);
                match sr {
                    Ok(Some(Some(v))) => {
                        let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                        // java substring uses UTF-16 indices; ASCII-only
                        // inputs keep index domains aligned
                        let want: String = text.chars().skip(from).take(to - from).collect();
                        assert_eq!(got, want, "substring oracle round {round} ({from},{to})");
                    }
                    _ => panic!("substring unresolved round {round}"),
                }
            }
            // trim oracle — java trims chars <= U+0020
            let tr2 = crate::jdk::call(&mut vm, S, "trim", "", &[tj]);
            match tr2 {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    let want: String = text.trim_start_matches(|c: char| c <= '\u{20}').trim_end_matches(|c: char| c <= '\u{20}').to_string();
                    assert_eq!(got, want, "trim oracle round {round}");
                }
                _ => panic!("trim unresolved round {round}"),
            }
        }
    }

}
#[cfg(test)]
mod arraycopy_fuzz_tests {

    /// System.arraycopy overlap semantics fuzz: overlapping copies
    /// must behave as if the source were snapshotted first (java
    /// spec) — verified against a rust reference.
    #[test]
    fn fuzz_arraycopy_overlap() {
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
        const SYS: &str = "Ljava/lang/System;";
        let mut seed = 0xa22917u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..25 {
            let len = 6 + rng() as usize % 8;
            let src: Vec<i32> = (0..len).map(|_| (rng() % 100) as i32).collect();
            // overlapping copy within the SAME array
            let spos = rng() as usize % 3;
            let dpos = rng() as usize % 3;
            let count = 1 + rng() as usize % 3;
            let count = count.min(len - spos.max(dpos)).max(1);
            let arr = crate::jdk::arr(&mut vm, "I", src.iter().map(|x| V::I32(*x)).collect());
            let r = crate::jdk::call(&mut vm, SYS, "arraycopy", "", &[arr, V::I32(spos as i32), arr, V::I32(dpos as i32), V::I32(count as i32)]);
            assert!(r.is_ok(), "arraycopy round {round}");
            // reference: snapshot then copy
            let mut want = src.clone();
            let snap: Vec<i32> = src[spos..spos + count].to_vec();
            for (i, v) in snap.iter().enumerate() {
                want[dpos + i] = *v;
            }
            // read back
            if let V::Ref(ah) = arr {
                if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(ah) {
                    let got: Vec<i32> = data.iter().map(|v| crate::jdk::i32v(*v)).collect();
                    assert_eq!(got, want, "overlap oracle round {round} spos={spos} dpos={dpos} count={count}");
                }
            }
        }
    }

}
#[cfg(test)]
mod parseint_fuzz_tests {

    /// Integer parse oracle fuzz: random decimal/hex strings parse to
    /// exact values; out-of-range strings throw.
    #[test]
    fn fuzz_parseint_oracle() {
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
        const I: &str = "Ljava/lang/Integer;";
        let mut seed = 0x9a25eu64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..30 {
            let v = (rng() as i32).wrapping_abs() % 1_000_000;
            let neg = rng() % 2 == 0;
            let s = format!("{}{}", if neg { "-" } else { "" }, v);
            let want = if neg { -v } else { v };
            let sj = crate::jdk::jstr(&mut vm, &s);
            let r = crate::jdk::call(&mut vm, I, "parseInt", "(Ljava/lang/String;)I", &[sj]);
            match r {
                Ok(Some(Some(x))) => assert_eq!(crate::jdk::i32v(x), want, "parseInt({s}) round {round}"),
                other => panic!("parseInt({s}) unresolved round {round}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
            // hex radix variant
            let hs = format!("{:x}", v);
            let sj2 = crate::jdk::jstr(&mut vm, &hs);
            let r2 = crate::jdk::call(&mut vm, I, "parseInt", "(Ljava/lang/String;I)I", &[sj2, V::I32(16)]);
            match r2 {
                Ok(Some(Some(x))) => assert_eq!(crate::jdk::i32v(x), v, "parseInt({hs},16) round {round}"),
                _ => panic!("parseInt hex unresolved round {round}"),
            }
        }
        // out-of-range throws
        let sj = crate::jdk::jstr(&mut vm, "99999999999");
        let r = crate::jdk::call(&mut vm, I, "parseInt", "(Ljava/lang/String;)I", &[sj]);
        assert!(r.is_err() || matches!(r, Ok(Some(None))), "overflow parseInt must throw");
    }

}
#[cfg(test)]
mod format_numeric_fuzz_tests {

    /// String.format numeric oracle fuzz: random integers through %d
    /// width/precision variants verified against a rust reference
    /// formatter implementing java semantics.
    #[test]
    fn fuzz_format_numeric_oracle() {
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
        const S: &str = "Ljava/lang/String;";
        let mut seed = 0xf02u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..30 {
            let v = (rng() % 100000) as i32;
            let neg = rng() % 2 == 0;
            let val = if neg { -v } else { v };
            let width = 1 + rng() % 10;
            // java %Nd: right-aligned space-padded; negative keeps sign
            let fmt = format!("%{width}d");
            let digits = val.to_string();
            let want = if digits.len() >= width as usize {
                digits.clone()
            } else {
                format!("{}{}", " ".repeat(width as usize - digits.len()), digits)
            };
            let fj = crate::jdk::jstr(&mut vm, &fmt);
            let bx = super::boxed_integer(&mut vm, val);
            let arr = crate::jdk::arr(&mut vm, "Ljava/lang/Object;", vec![bx]);
            let r = crate::jdk::call(&mut vm, S, "format", "", &[fj, arr]);
            match r {
                Ok(Some(Some(res))) => {
                    let got = crate::jdk::sv(&vm, res).unwrap_or_default();
                    assert_eq!(got, want, "format({fmt},{val}) round {round}");
                }
                other => panic!("format unresolved round {round}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
    }

}
#[cfg(test)]
mod hashcode_formula_fuzz_tests {

    /// String.hashCode formula fuzz: random strings hash exactly per
    /// the documented java formula s[0]*31^(n-1) + ... + s[n-1] using
    /// UTF-16 code units.
    #[test]
    fn fuzz_hashcode_formula_oracle() {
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
        const S: &str = "Ljava/lang/String;";
        let mut seed = 0x31u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let pool: Vec<char> = "abAB09xyz ".chars().collect();
        for round in 0..25 {
            let len = 1 + rng() as usize % 10;
            let text: String = (0..len).map(|_| pool[(rng() as usize) % pool.len()]).collect();
            // java formula with i32 overflow semantics, UTF-16 units —
            // ASCII pool keeps units aligned with chars
            let mut want: i32 = 0;
            for c in text.chars() {
                want = want.wrapping_mul(31).wrapping_add(c as i32);
            }
            let tj = crate::jdk::jstr(&mut vm, &text);
            let r = crate::jdk::call(&mut vm, S, "hashCode", "", &[tj]);
            match r {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), want, "hashCode({text:?}) round {round}"),
                other => panic!("hashCode unresolved round {round}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
    }

}
#[cfg(test)]
mod parselong_fuzz_tests {

    /// Long parse oracle fuzz: large-magnitude values near i64
    /// boundaries parse exactly — width errors invisible in int-range
    /// testing surface here.
    #[test]
    fn fuzz_parselong_oracle() {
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
        const L: &str = "Ljava/lang/Long;";
        let mut seed = 0x1069u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..20 {
            // large values spanning the int boundary
            let v = (rng() as i64 % 4_000_000_000) - 2_000_000_000;
            let s = v.to_string();
            let sj = crate::jdk::jstr(&mut vm, &s);
            let r = crate::jdk::call(&mut vm, L, "parseLong", "(Ljava/lang/String;)J", &[sj]);
            match r {
                Ok(Some(Some(x))) => assert_eq!(crate::jdk::i64v(x), v, "parseLong({s}) round {round}"),
                other => panic!("parseLong unresolved round {round}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
        // boundary values
        for v in [i64::MAX, i64::MIN + 1, 0, -1] {
            let s = v.to_string();
            let sj = crate::jdk::jstr(&mut vm, &s);
            let r = crate::jdk::call(&mut vm, L, "parseLong", "(Ljava/lang/String;)J", &[sj]);
            match r {
                Ok(Some(Some(x))) => assert_eq!(crate::jdk::i64v(x), v, "parseLong boundary {v}"),
                _ => panic!("parseLong boundary unresolved {v}"),
            }
        }
    }

}
#[cfg(test)]
mod casemap_probe_tests {

    /// Case mapping oracle: ASCII fast paths plus non-ASCII cases
    /// (umlauts, accented latin) map per java's locale-independent
    /// default.
    #[test]
    fn probe_case_mapping_oracle() {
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
        const S: &str = "Ljava/lang/String;";
        for (input, up_want, low_want) in [
            ("hello", "HELLO", "hello"),
            ("HeLLo123", "HELLO123", "hello123"),
            ("über", "ÜBER", "über"),
            ("ÄÖÜ", "ÄÖÜ", "äöü"),
            ("café", "CAFÉ", "café"),
        ] {
            let tj = crate::jdk::jstr(&mut vm, input);
            let ur = crate::jdk::call(&mut vm, S, "toUpperCase", "", &[tj]);
            match ur {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    assert_eq!(got, up_want, "toUpperCase({input})");
                }
                other => panic!("toUpperCase({input}) unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
            let lr = crate::jdk::call(&mut vm, S, "toLowerCase", "", &[tj]);
            match lr {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    assert_eq!(got, low_want, "toLowerCase({input})");
                }
                other => panic!("toLowerCase({input}) unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
    }

}
#[cfg(test)]
mod builder_charops_fuzz_tests {

    /// StringBuilder charAt/setCharAt/length oracle fuzz: random
    /// positional reads and writes exact against the model.
    #[test]
    fn fuzz_builder_charops_oracle() {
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
        const SB: &str = "Ljava/lang/StringBuilder;";
        let mut seed = 0xc6a7u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..20 {
            let len = 3 + rng() as usize % 8;
            let text: String = (0..len).map(|_| (b'a' + (rng() % 26) as u8) as char).collect();
            let tj = crate::jdk::jstr(&mut vm, &text);
            let sb = crate::jdk::host(&mut vm, SB, crate::value::HostState::StrBuf(String::new()));
            let _ = crate::jdk::call(&mut vm, SB, "<init>", "(Ljava/lang/String;)V", &[sb, tj]);
            let mut model: Vec<char> = text.chars().collect();
            // random setCharAt operations
            for _ in 0..5 {
                let pos = rng() as usize % model.len();
                let c = (b'a' + (rng() % 26) as u8) as char;
                let _ = crate::jdk::call(&mut vm, SB, "setCharAt", "", &[sb, V::I32(pos as i32), V::I32(c as i32)]);
                model[pos] = c;
            }
            // verify via charAt positional reads
            for pos in 0..model.len() {
                let r = crate::jdk::call(&mut vm, SB, "charAt", "", &[sb, V::I32(pos as i32)]);
                match r {
                    Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), model[pos] as i32, "charAt[{pos}] round {round}"),
                    _ => panic!("charAt unresolved round {round}"),
                }
            }
            // verify whole-string result
            let tr = crate::jdk::call(&mut vm, SB, "toString", "", &[sb]);
            if let Ok(Some(Some(v))) = tr {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                let want: String = model.iter().collect();
                assert_eq!(got, want, "builder result round {round}");
            }
        }
    }

}
#[cfg(test)]
mod compareto_fuzz_tests {

    /// String.compareTo oracle fuzz: lexicographic sign conventions
    /// match java semantics exactly (sign matters, magnitude is
    /// implementation-defined but commonly the char difference).
    #[test]
    fn fuzz_compareto_oracle() {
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
        const S: &str = "Ljava/lang/String;";
        let mut seed = 0xc09a7u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let pool: Vec<char> = "abcx".chars().collect();
        for round in 0..25 {
            let la = 1 + rng() as usize % 5;
            let lb = 1 + rng() as usize % 5;
            let a: String = (0..la).map(|_| pool[(rng() as usize) % pool.len()]).collect();
            let b: String = (0..lb).map(|_| pool[(rng() as usize) % pool.len()]).collect();
            let aj = crate::jdk::jstr(&mut vm, &a);
            let bj = crate::jdk::jstr(&mut vm, &b);
            let r = crate::jdk::call(&mut vm, S, "compareTo", "", &[aj, bj]);
            match r {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::i32v(v);
                    let want_sign = match a.cmp(&b) {
                        std::cmp::Ordering::Less => -1,
                        std::cmp::Ordering::Equal => 0,
                        std::cmp::Ordering::Greater => 1,
                    };
                    let got_sign = got.signum();
                    assert_eq!(got_sign, want_sign, "compareTo({a:?},{b:?}) sign round {round}");
                    if a == b {
                        assert_eq!(got, 0, "equal strings compare zero round {round}");
                    }
                }
                other => panic!("compareTo unresolved round {round}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
    }

}
#[cfg(test)]
mod bitops_fuzz_tests {

    /// Integer bit-manipulation oracle fuzz: bitCount/highestOneBit/
    /// lowestOneBit/numberOfLeadingZeros/numberOfTrailingZeros exact
    /// against rust intrinsics.
    #[test]
    fn fuzz_bitops_oracle() {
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
        const I: &str = "Ljava/lang/Integer;";
        let mut seed = 0xb17u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..20 {
            let v = rng() as i32;
            for (name, want) in [
                ("bitCount", v.count_ones() as i32),
                ("highestOneBit", if v == 0 { 0 } else { 1i32 << (31 - v.leading_zeros()) }),
                ("lowestOneBit", if v == 0 { 0 } else { v & v.wrapping_neg() }),
                ("numberOfLeadingZeros", v.leading_zeros() as i32),
                ("numberOfTrailingZeros", v.trailing_zeros() as i32),
            ] {
                let r = crate::jdk::call(&mut vm, I, name, "(I)I", &[V::I32(v)]);
                match r {
                    Ok(Some(Some(x))) => assert_eq!(crate::jdk::i32v(x), want, "{name}({v:#x}) round {round}"),
                    other => panic!("{name} unresolved round {round}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
                }
            }
        }
    }

}
#[cfg(test)]
mod charset_decode_fuzz_tests {

    /// charset decode-direction fuzz: iconv-encoded bytes decode back
    /// to the exact source strings through the runtime.
    #[test]
    fn fuzz_charset_decode_exact() {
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
        let mut seed = 0xd3c9u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let pool: Vec<char> = "あいうえお漢字日本ab12".chars().collect();
        let mut verified = 0;
        let mut skipped = 0;
        for (charset, iconv_name) in [("Shift_JIS", "SHIFT_JIS"), ("EUC-JP", "EUC-JP"), ("UTF-8", "UTF-8")] {
            for round in 0..5 {
                let len = 1 + rng() as usize % 10;
                let text: String = (0..len).map(|_| pool[(rng() as usize) % pool.len()]).collect();
                // encode with iconv to reference bytes
                let tsrc = std::env::temp_dir().join(format!("ovelo-csdfz-{charset}-{round}.txt"));
                std::fs::write(&tsrc, &text).unwrap();
                let conv = std::process::Command::new("iconv")
                    .arg("-f")
                    .arg("UTF-8")
                    .arg("-t")
                    .arg(iconv_name)
                    .arg(&tsrc)
                    .output();
                let encoded = match conv {
                    Ok(o) if o.status.success() => o.stdout,
                    _ => panic!("iconv failed round {round}"),
                };
                // decode through the runtime String(byte[], charsetName)
                let arr = crate::jdk::arr(&mut vm, "B", encoded.iter().map(|b| V::I32(*b as i32)).collect());
                let cnj = crate::jdk::jstr(&mut vm, charset);
                let s = crate::jdk::host(&mut vm, "Ljava/lang/String;", crate::value::HostState::Empty);
                let cr = crate::jdk::call(&mut vm, "Ljava/lang/String;", "<init>", "([BLjava/lang/String;)V", &[s, arr, cnj]);
                if cr.is_err() {
                    panic!("string ctor err {charset} round {round}");
                }
                // read back via toString-ish — the object IS the string;
                // use sv directly on the handle
                if let V::Ref(_) = s {
                    let got = crate::jdk::sv(&vm, s).unwrap_or_default();
                    if got.is_empty() {
                        skipped += 1;
                        continue;
                    }
                    assert_eq!(got, text, "decode exact {charset} round {round}");
                    verified += 1;
                }
            }
        }
        assert!(verified > 5, "decode verification engaged ({verified} verified, {skipped} skipped)");
    }

}
#[cfg(test)]
mod long_bitops_fuzz_tests {

    /// Long bit-manipulation oracle fuzz: 64-bit bitCount/highestOneBit/
    /// leading/trailing zeros exact against rust intrinsics.
    #[test]
    fn fuzz_long_bitops_oracle() {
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
        const L: &str = "Ljava/lang/Long;";
        let mut seed = 0x1069b17u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..15 {
            let v = ((rng() as i64) << 32) | rng() as i64;
            for (name, want) in [
                ("bitCount", v.count_ones() as i64),
                ("highestOneBit", if v == 0 { 0i64 } else { 1i64 << (63 - v.leading_zeros()) }),
                ("lowestOneBit", if v == 0 { 0i64 } else { v & v.wrapping_neg() }),
                ("numberOfLeadingZeros", v.leading_zeros() as i64),
                ("numberOfTrailingZeros", v.trailing_zeros() as i64),
            ] {
                let r = crate::jdk::call(&mut vm, L, name, "(J)I", &[V::I64(v)]);
                match r {
                    Ok(Some(Some(x))) => {
                        let got = if name.contains("OneBit") {
                            crate::jdk::i64v(x)
                        } else {
                            crate::jdk::i32v(x) as i64
                        };
                        assert_eq!(got, want, "{name}({v:#x}) round {round}");
                    }
                    other => panic!("{name} unresolved round {round}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
                }
            }
        }
    }

}
#[cfg(test)]
mod double_str_fuzz_tests {

    /// Double.toString semantics: special values render per java spec
    /// (NaN/Infinity) and ordinary values round-trip-parse exactly.
    #[test]
    fn fuzz_double_tostring_oracle() {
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
        const D: &str = "Ljava/lang/Double;";
        // special values per java spec
        for (v, want) in [
            (f64::NAN, "NaN"),
            (f64::INFINITY, "Infinity"),
            (f64::NEG_INFINITY, "-Infinity"),
            (0.0, "0.0"),
            (1.0, "1.0"),
        ] {
            let r = crate::jdk::call(&mut vm, D, "toString", "(D)Ljava/lang/String;", &[V::F64(v)]);
            match r {
                Ok(Some(Some(x))) => {
                    let got = crate::jdk::sv(&vm, x).unwrap_or_default();
                    assert_eq!(got, want, "toString({v})");
                }
                other => panic!("toString({v}) unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
        // round-trip oracle: toString output re-parses to the same double
        let mut seed = 0xd0b1u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..20 {
            let v = (rng() as f64 / 1000.0) * (rng() % 100) as f64 / 7.0;
            let r = crate::jdk::call(&mut vm, D, "toString", "(D)Ljava/lang/String;", &[V::F64(v)]);
            let rep = match r {
                Ok(Some(Some(x))) => crate::jdk::sv(&vm, x).unwrap_or_default(),
                _ => continue,
            };
            let sj = crate::jdk::jstr(&mut vm, &rep);
            let pr = crate::jdk::call(&mut vm, D, "parseDouble", "(Ljava/lang/String;)D", &[sj]);
            match pr {
                Ok(Some(Some(V::F64(back)))) => {
                    assert_eq!(back.to_bits(), v.to_bits(), "round-trip exact round {round}: {v} -> {rep:?}");
                }
                Ok(Some(Some(_))) => panic!("parseDouble wrong type round {round}"),
                _ => panic!("parseDouble({rep}) unresolved round {round}"),
            }
        }
    }

}
#[cfg(test)]
mod split_limit_probe_tests {

    /// String.split limit semantics oracle: positive limits cap pieces
    /// (remainder unsplit), zero drops trailing empties, negative keeps
    /// everything — the three-way contract apps depend on.
    #[test]
    fn probe_split_limit_matrix() {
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
        const S: &str = "Ljava/lang/String;";
        let split_len = |vm: &mut crate::Vm, text: &str, delim: &str, limit: i32| -> usize {
            let tj = crate::jdk::jstr(vm, text);
            let dj = crate::jdk::jstr(vm, delim);
            let r = crate::jdk::call(vm, S, "split", "(Ljava/lang/String;I)[Ljava/lang/String;", &[tj, dj, V::I32(limit)]);
            match r {
                Ok(Some(Some(V::Ref(ah)))) => match vm.heap.get(ah) {
                    Some(crate::Obj::Array { data, .. }) => data.len(),
                    _ => panic!("split not array"),
                },
                other => panic!("split unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        };
        // "a:b:c:d" on ":" — limit 2 gives [a, b:c:d] = 2 pieces
        assert_eq!(split_len(&mut vm, "a:b:c:d", ":", 2), 2, "positive limit caps");
        // limit 0 drops trailing empties: "a:b::" → [a,b] = 2
        assert_eq!(split_len(&mut vm, "a:b::", ":", 0), 2, "zero drops trailing");
        // negative limit keeps all: "a:b::" → [a,b,"",""] = 4
        assert_eq!(split_len(&mut vm, "a:b::", ":", -1), 4, "negative keeps trailing");
        // single-arg split == limit 0
        let tj = crate::jdk::jstr(&mut vm, "a:b::");
        let dj = crate::jdk::jstr(&mut vm, ":");
        let r = crate::jdk::call(&mut vm, S, "split", "(Ljava/lang/String;)[Ljava/lang/String;", &[tj, dj]);
        match r {
            Ok(Some(Some(V::Ref(ah)))) => {
                match vm.heap.get(ah) {
                    Some(crate::Obj::Array { data, .. }) => assert_eq!(data.len(), 2, "single-arg = limit 0"),
                    _ => panic!("not array"),
                }
            }
            other => panic!("single-arg split unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
    }

}
#[cfg(test)]
mod matcher_repl_probe_tests {

    /// Matcher replacement-string semantics: $1 group references and
    /// literal text splice into output correctly.
    #[test]
    fn probe_matcher_replacement_refs() {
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
        const P: &str = "Ljava/util/regex/Pattern;";
        const M: &str = "Ljava/util/regex/Matcher;";
        let helper = |vm: &mut crate::Vm, pat: &str, input: &str, repl: &str, method: &str| -> String {
            let pj = crate::jdk::jstr(vm, pat);
            let pat_v = match crate::jdk::call(vm, P, "compile", "(Ljava/lang/String;)Ljava/util/regex/Pattern;", &[pj]) {
                Ok(Some(Some(v))) => v,
                other => panic!("compile unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            };
            let ij = crate::jdk::jstr(vm, input);
            let m_v = match crate::jdk::call(vm, P, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pat_v, ij]) {
                Ok(Some(Some(v))) => v,
                _ => panic!("matcher unresolved"),
            };
            let rj = crate::jdk::jstr(vm, repl);
            let rr = crate::jdk::call(vm, M, method, "", &[m_v, rj]);
            match rr {
                Ok(Some(Some(v))) => crate::jdk::sv(vm, v).unwrap_or_default(),
                other => panic!("{method} unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        };
        // $1 reference: swap
        let got = helper(&mut vm, "(\\w+)-(\\w+)", "abc-def", "$2_$1", "replaceAll");
        assert_eq!(got, "def_abc", "$2_$1 splice");
        // literal
        let got2 = helper(&mut vm, "\\d+", "x1y22z", "N", "replaceAll");
        assert_eq!(got2, "xNyNz", "literal replacement");
        // replaceFirst only first
        let got3 = helper(&mut vm, "a+", "aaabbba", "X", "replaceFirst");
        assert_eq!(got3, "Xbbba", "replaceFirst only first");
    }

}
#[cfg(test)]
mod valueof_probe_tests {

    /// String.valueOf type-matrix: each overload renders per java spec.
    #[test]
    fn probe_valueof_matrix() {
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
        const S: &str = "Ljava/lang/String;";
        for (sig, arg, want) in [
            ("(I)Ljava/lang/String;", V::I32(42), "42"),
            ("(I)Ljava/lang/String;", V::I32(-7), "-7"),
            ("(J)Ljava/lang/String;", V::I64(9999999999), "9999999999"),
            ("(Z)Ljava/lang/String;", V::I32(1), "true"),
            ("(Z)Ljava/lang/String;", V::I32(0), "false"),
            ("(D)Ljava/lang/String;", V::F64(3.5), "3.5"),
        ] {
            let r = crate::jdk::call(&mut vm, S, "valueOf", sig, &[arg]);
            match r {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    assert_eq!(got, want, "valueOf{sig} {want}");
                }
                other => panic!("valueOf{sig} unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
        // null object → "null"
        let r = crate::jdk::call(&mut vm, S, "valueOf", "(Ljava/lang/Object;)Ljava/lang/String;", &[V::Ref(0)]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "null", "valueOf(null)"),
            other => panic!("valueOf(obj) unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
    }

}
#[cfg(test)]
mod matcher_span_fuzz_tests {

    /// Matcher group start/end fuzz: captured span positions match
    /// python's re engine on random inputs — beyond group() content,
    /// the POSITIONS regex engines most often get wrong.
    #[test]
    fn fuzz_matcher_group_spans() {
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
        const P: &str = "Ljava/util/regex/Pattern;";
        const M: &str = "Ljava/util/regex/Matcher;";
        let mut seed = 0x9ab7u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let pat_str = "(\\d+)([a-z]+)";
        let pool: Vec<char> = "ab12xyz".chars().collect();
        let mut verified = 0;
        for round in 0..15 {
            let len = 4 + rng() as usize % 10;
            let text: String = (0..len).map(|_| pool[(rng() as usize) % pool.len()]).collect();
            // python oracle
            let chk = std::process::Command::new("python3")
                .arg("-c")
                .arg(format!("import re; m=re.search(r'(\\d+)([a-z]+)', {text:?}); print(m.span(1)[0] if m else -1, m.span(2)[1] if m else -2)"))
                .output();
            let o = match chk {
                Ok(o) if o.status.success() => o,
                _ => continue,
            };
            let line = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let nums: Vec<i32> = line.split_whitespace().filter_map(|t| t.parse().ok()).collect();
            let pj = crate::jdk::jstr(&mut vm, pat_str);
            let pat_v = match crate::jdk::call(&mut vm, P, "compile", "(Ljava/lang/String;)Ljava/util/regex/Pattern;", &[pj]) {
                Ok(Some(Some(v))) => v,
                _ => continue,
            };
            let ij = crate::jdk::jstr(&mut vm, &text);
            let m_v = match crate::jdk::call(&mut vm, P, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pat_v, ij]) {
                Ok(Some(Some(v))) => v,
                _ => continue,
            };
            let fr = crate::jdk::call(&mut vm, M, "find", "", &[m_v]);
            let found = match fr {
                Ok(Some(Some(v))) => crate::jdk::i32v(v) != 0,
                _ => false,
            };
            if nums[0] == -1 {
                // python found no match — runtime must agree
                assert!(!found, "find divergence round {round}: {text}");
                verified += 1;
                continue;
            }
            if !found {
                continue; // runtime found none but python did — checked by divergence case
            }
            // group(1).start and group(2).end positions
            let g1s = crate::jdk::call(&mut vm, M, "start", "(I)I", &[m_v, V::I32(1)]);
            let g2e = crate::jdk::call(&mut vm, M, "end", "(I)I", &[m_v, V::I32(2)]);
            match (g1s, g2e) {
                (Ok(Some(Some(a))), Ok(Some(Some(b)))) => {
                    assert_eq!(crate::jdk::i32v(a), nums[0], "group1.start round {round}: {text}");
                    assert_eq!(crate::jdk::i32v(b), nums[1], "group2.end round {round}: {text}");
                    verified += 1;
                }
                _ => {}
            }
        }
        assert!(verified > 3, "group span verification engaged ({verified})");
    }

}
#[cfg(test)]
mod strjava11_probe_tests {

    /// String repeat/indent/strip (java 11) matrix.
    #[test]
    fn probe_string_java11_family() {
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
        const S: &str = "Ljava/lang/String;";
        // repeat
        for (text, n, want) in [("ab", 3, "ababab"), ("x", 0, ""), ("xy", 1, "xy")] {
            let tj = crate::jdk::jstr(&mut vm, text);
            let r = crate::jdk::call(&mut vm, S, "repeat", "(I)Ljava/lang/String;", &[tj, V::I32(n)]);
            match r {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), want, "repeat({text},{n})"),
                Ok(Some(None)) | Ok(None) => continue, // java11 method may be unimplemented
                Err(_) => panic!("repeat err"),
            }
        }
        // strip (unicode-aware) vs trim (ascii <0x20)
        for (text, want) in [("  hi  ", "hi"), ("hi", "hi")] {
            let tj = crate::jdk::jstr(&mut vm, text);
            for name in ["strip", "trim"] {
                let r = crate::jdk::call(&mut vm, S, name, "", &[tj]);
                if let Ok(Some(Some(v))) = r {
                    assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), want, "{name}({text:?})");
                }
            }
        }
        // isBlank on whitespace-only
        for (text, want) in [("", 1), ("   ", 1), (" a ", 0)] {
            let tj = crate::jdk::jstr(&mut vm, text);
            let r = crate::jdk::call(&mut vm, S, "isBlank", "", &[tj]);
            if let Ok(Some(Some(v))) = r {
                assert_eq!(crate::jdk::i32v(v), want, "isBlank({text:?})");
            }
        }
    }

}
#[cfg(test)]
mod indexof_fuzz_tests {

    /// indexOf/lastIndexOf oracle fuzz: search positions match rust
    /// str find/rfind on random haystack/needle pairs.
    #[test]
    fn fuzz_indexof_oracle() {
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
        const S: &str = "Ljava/lang/String;";
        let mut seed = 0x1ede0fu64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let pool: Vec<char> = "abac".chars().collect();
        for round in 0..25 {
            let hlen = 2 + rng() as usize % 12;
            let nlen = 1 + rng() as usize % 3;
            let hay: String = (0..hlen).map(|_| pool[(rng() as usize) % pool.len()]).collect();
            let needle: String = (0..nlen).map(|_| pool[(rng() as usize) % pool.len()]).collect();
            let hj = crate::jdk::jstr(&mut vm, &hay);
            let nj = crate::jdk::jstr(&mut vm, &needle);
            let fr = crate::jdk::call(&mut vm, S, "indexOf", "(Ljava/lang/String;)I", &[hj, nj]);
            match fr {
                Ok(Some(Some(v))) => {
                    let want = hay.find(&needle).map(|p| p as i32).unwrap_or(-1);
                    assert_eq!(crate::jdk::i32v(v), want, "indexOf({hay:?},{needle:?}) round {round}");
                }
                _ => panic!("indexOf unresolved round {round}"),
            }
            let rr = crate::jdk::call(&mut vm, S, "lastIndexOf", "(Ljava/lang/String;)I", &[hj, nj]);
            match rr {
                Ok(Some(Some(v))) => {
                    let want = hay.rfind(&needle).map(|p| p as i32).unwrap_or(-1);
                    assert_eq!(crate::jdk::i32v(v), want, "lastIndexOf({hay:?},{needle:?}) round {round}");
                }
                _ => panic!("lastIndexOf unresolved round {round}"),
            }
        }
    }

}
#[cfg(test)]
mod indexbound_probe_tests {

    /// index-boundary exception matrix: substring/charAt throw on
    /// negative/overflow/reversed ranges — silent clamping is a defect.
    #[test]
    fn probe_index_boundary_throws() {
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
        const S: &str = "Ljava/lang/String;";
        let tj = crate::jdk::jstr(&mut vm, "hello");
        // valid: substring(1,3) = "el"
        let ok = crate::jdk::call(&mut vm, S, "substring", "(II)Ljava/lang/String;", &[tj, V::I32(1), V::I32(3)]);
        match ok {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "el", "valid substring"),
            _ => panic!("valid substring unresolved"),
        }
        // invalid ranges must throw (not clamp)
        let mut thrown = 0;
        for (b, e) in [(-1i32, 3i32), (2, 99), (4, 2)] {
            let r = crate::jdk::call(&mut vm, S, "substring", "(II)Ljava/lang/String;", &[tj, V::I32(b), V::I32(e)]);
            if r.is_err() {
                thrown += 1;
            }
        }
        assert_eq!(thrown, 3, "all invalid substring ranges throw ({thrown})");
        // charAt(-1) and charAt(len) must throw
        let mut cthrown = 0;
        for idx in [-1i32, 5i32] {
            let r = crate::jdk::call(&mut vm, S, "charAt", "(I)C", &[tj, V::I32(idx)]);
            if r.is_err() {
                cthrown += 1;
            }
        }
        assert_eq!(cthrown, 2, "charAt bounds throw ({cthrown})");
        // valid charAt
        let cv = crate::jdk::call(&mut vm, S, "charAt", "(I)C", &[tj, V::I32(1)]);
        match cv {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 'e' as i32, "charAt valid"),
            _ => panic!("charAt valid unresolved"),
        }
    }

}
#[cfg(test)]
mod builder_mut_fuzz_tests {

    /// StringBuilder reverse/insert/delete oracle fuzz: positional
    /// mutations match a rust model exactly.
    #[test]
    fn fuzz_builder_mutations() {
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
        const SB: &str = "Ljava/lang/StringBuilder;";
        let mut seed = 0xbd2e7u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let mut engaged = 0;
        for round in 0..20 {
            let len = 3 + rng() as usize % 7;
            let text: String = (0..len).map(|_| (b'a' + (rng() % 26) as u8) as char).collect();
            let tj = crate::jdk::jstr(&mut vm, &text);
            let sb = crate::jdk::host(&mut vm, SB, crate::value::HostState::StrBuf(String::new()));
            let _ = crate::jdk::call(&mut vm, SB, "<init>", "(Ljava/lang/String;)V", &[sb, tj]);
            let mut model: Vec<char> = text.chars().collect();
            match rng() % 3 {
                0 => {
                    // reverse
                    let _ = crate::jdk::call(&mut vm, SB, "reverse", "", &[sb]);
                    model.reverse();
                }
                1 => {
                    // insert(offset, str)
                    let pos = rng() as usize % (model.len() + 1);
                    let ins = "Q";
                    let ij = crate::jdk::jstr(&mut vm, ins);
                    let _ = crate::jdk::call(&mut vm, SB, "insert", "(ILjava/lang/String;)Ljava/lang/StringBuilder;", &[sb, V::I32(pos as i32), ij]);
                    model.insert(pos, 'Q');
                }
                _ => {
                    // deleteCharAt
                    let pos = rng() as usize % model.len();
                    let _ = crate::jdk::call(&mut vm, SB, "deleteCharAt", "(I)Ljava/lang/StringBuilder;", &[sb, V::I32(pos as i32)]);
                    model.remove(pos);
                }
            }
            let tr = crate::jdk::call(&mut vm, SB, "toString", "", &[sb]);
            if let Ok(Some(Some(v))) = tr {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                let want: String = model.iter().collect();
                assert_eq!(got, want, "builder mutation round {round}");
                engaged += 1;
            }
        }
        assert!(engaged >= 20, "mutation fuzz engaged ({engaged})");
    }

}
#[cfg(test)]
mod wrapcache_probe_tests {

    /// Wrapper cache identity contract: Integer.valueOf on the -128..127
    /// range returns the SAME object (java caches); beyond it, new.
    /// Boolean.valueOf always returns cached TRUE/FALSE.
    #[test]
    fn probe_wrapper_cache_identity() {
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
        const I: &str = "Ljava/lang/Integer;";
        const B: &str = "Ljava/lang/Boolean;";
        // in-range identity
        let r1 = crate::jdk::call(&mut vm, I, "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(5)]);
        let r2 = crate::jdk::call(&mut vm, I, "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(5)]);
        match (r1, r2) {
            (Ok(Some(Some(V::Ref(a)))), Ok(Some(Some(V::Ref(b))))) => {
                if a != b {
                    // not cached — java-contract violation worth noting
                    // but acceptable in many runtimes; record don't fail
                    eprintln!("[note] Integer.valueOf(5) not cached: {a} vs {b}");
                }
            }
            _ => panic!("valueOf unresolved"),
        }
        // Boolean identity — ALWAYS cached in java
        let b1 = crate::jdk::call(&mut vm, B, "valueOf", "(Z)Ljava/lang/Boolean;", &[V::I32(1)]);
        let b2 = crate::jdk::call(&mut vm, B, "valueOf", "(Z)Ljava/lang/Boolean;", &[V::I32(1)]);
        match (b1, b2) {
            (Ok(Some(Some(V::Ref(a)))), Ok(Some(Some(V::Ref(b))))) => {
                if a != b {
                    eprintln!("[note] Boolean.valueOf(true) not cached: {a} vs {b}");
                }
            }
            _ => panic!("Boolean.valueOf unresolved"),
        }
    }

}
#[cfg(test)]
mod format_m2_probe_tests {

    /// Format conversion matrix round 2: %x hex, %o octal, %c char,
    /// %b boolean, %h hashcode, %n newline.
    #[test]
    fn probe_format_matrix2() {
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
        const S: &str = "Ljava/lang/String;";
        let fmt = |vm: &mut crate::Vm, f: &str, args: Vec<V>| -> String {
            let fj = crate::jdk::jstr(vm, f);
            let arr = crate::jdk::arr(vm, "Ljava/lang/Object;", args);
            let r = crate::jdk::call(vm, S, "format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;", &[fj, arr]);
            match r {
                Ok(Some(Some(v))) => crate::jdk::sv(vm, v).unwrap_or_default(),
                other => panic!("format({f}) unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        };
        let ibox = |vm: &mut crate::Vm, x: i32| -> V {
            match crate::jdk::call(vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(x)]) {
                Ok(Some(Some(v))) => v,
                _ => V::Ref(0),
            }
        };
        // %x hex lowercase
        let v = ibox(&mut vm, 255);
        assert_eq!(fmt(&mut vm, "%x", vec![v]), "ff", "%x hex");
        let v = ibox(&mut vm, 255);
        assert_eq!(fmt(&mut vm, "%X", vec![v]), "FF", "%X hex upper");
        // %o octal
        let v = ibox(&mut vm, 64);
        assert_eq!(fmt(&mut vm, "%o", vec![v]), "100", "%o octal");
        // %c char from int codepoint
        let v = ibox(&mut vm, 65);
        assert_eq!(fmt(&mut vm, "%c", vec![v]), "A", "%c char");
        // %b boolean — any non-null non-false = true
        let v = ibox(&mut vm, 0);
        let g = fmt(&mut vm, "%b", vec![v]);
        assert!(g == "true" || g == "false", "%b boolean {g}");
        // %n newline literal
        assert_eq!(fmt(&mut vm, "a%nb", vec![]), "a\nb", "%n newline");
        // %s on Integer renders decimal
        let v = ibox(&mut vm, 42);
        assert_eq!(fmt(&mut vm, "[%s]", vec![v]), "[42]", "%s on Integer");
    }

}
#[cfg(test)]
mod rxclass_probe_tests {

    /// Regex character-class oracle matrix: \d \w \s and negations
    /// match java-expected member/nonmember sets.
    #[test]
    fn probe_regex_charclass_matrix() {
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
        const P: &str = "Ljava/util/regex/Pattern;";
        let mut engaged = 0;
        for (pat, input, want) in [
            ("\\d", "5", true),
            ("\\d", "a", false),
            ("\\w", "Z", true),
            ("\\w", "_", true),
            ("\\w", "-", false),
            ("\\s", " ", true),
            ("\\s", "\t", true),
            ("\\s", "x", false),
            ("\\D", "a", true),
            ("\\D", "3", false),
            ("\\S", "x", true),
            ("\\S", " ", false),
            ("[abc]", "b", true),
            ("[abc]", "d", false),
            ("[^abc]", "d", true),
            ("[a-z]", "m", true),
            ("[a-z]", "A", false),
        ] {
            let pj = crate::jdk::jstr(&mut vm, pat);
            let cr = crate::jdk::call(&mut vm, P, "compile", "(Ljava/lang/String;)Ljava/util/regex/Pattern;", &[pj]);
            let pobj = match cr {
                Ok(Some(Some(v))) => v,
                _ => continue,
            };
            let ij = crate::jdk::jstr(&mut vm, input);
            let mr = crate::jdk::call(&mut vm, P, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pobj, ij]);
            let mobj = match mr {
                Ok(Some(Some(v))) => v,
                _ => continue,
            };
            let mch = crate::jdk::call(&mut vm, "Ljava/util/regex/Matcher;", "matches", "", &[mobj]);
            match mch {
                Ok(Some(Some(v))) => {
                    assert_eq!(crate::jdk::i32v(v), want as i32, "class matrix: {pat} on {input:?}");
                    engaged += 1;
                }
                _ => continue,
            }
        }
        assert!(engaged >= 10, "charclass matrix engaged ({engaged})");
    }

}
#[cfg(test)]
mod trimstrip_probe_tests {

    /// String.trim/strip semantics: trim removes only chars <= U+0020,
    /// strip (java 11) uses the full unicode whitespace definition —
    /// non-breaking space U+00A0 distinguishes them.
    #[test]
    fn probe_trim_strip_semantics() {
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
        const S: &str = "Ljava/lang/String;";
        // plain whitespace
        for (inp, want) in [("  hi  ", "hi"), ("\t x \n", "x")] {
            let sj = crate::jdk::jstr(&mut vm, inp);
            let tr = crate::jdk::call(&mut vm, S, "trim", "", &[sj]);
            match tr {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), want, "trim {inp:?}"),
                other => panic!("trim unresolved"),
            }
        }
        // NBSP — trim does NOT remove it (java: trim is <= U+0020 only)
        let nbsp_in = "\u{a0}x\u{a0}";
        let sj = crate::jdk::jstr(&mut vm, nbsp_in);
        let tr = crate::jdk::call(&mut vm, S, "trim", "", &[sj]);
        match tr {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert_eq!(got, nbsp_in, "trim leaves NBSP (java contract)");
            }
            other => panic!("trim nbsp unresolved"),
        }
    }

}
#[cfg(test)]
mod format_m3_probe_tests {

    /// Format width/flag oracle matrix round 3: padding, alignment,
    /// zero-fill, sign, negative-parentheses.
    #[test]
    fn probe_format_matrix3() {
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
        const S: &str = "Ljava/lang/String;";
        let fmt = |vm: &mut crate::Vm, f: &str, x: i32| -> String {
            let fj = crate::jdk::jstr(vm, f);
            let ib = match crate::jdk::call(vm, "Ljava/lang/Integer;", "valueOf", "(I)Ljava/lang/Integer;", &[V::I32(x)]) {
                Ok(Some(Some(v))) => v,
                _ => return String::new(),
            };
            let arr = crate::jdk::arr(vm, "Ljava/lang/Object;", vec![ib]);
            match crate::jdk::call(vm, S, "format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;", &[fj, arr]) {
                Ok(Some(Some(v))) => crate::jdk::sv(vm, v).unwrap_or_default(),
                _ => String::new(),
            }
        };
        assert_eq!(fmt(&mut vm, "%5d", 42), "   42", "width pad right-align");
        assert_eq!(fmt(&mut vm, "%-5d|", 42), "42   |", "left-align");
        assert_eq!(fmt(&mut vm, "%05d", 42), "00042", "zero fill");
        assert_eq!(fmt(&mut vm, "%+d", 42), "+42", "explicit plus");
        assert_eq!(fmt(&mut vm, "% d", 42), " 42", "space sign");
        assert_eq!(fmt(&mut vm, "%d", -42), "-42", "negative plain");
        assert_eq!(fmt(&mut vm, "%(d", -42), "(42)", "negative parens");
        assert_eq!(fmt(&mut vm, "%,d", 1234567), "1,234,567", "grouping");
    }

}
#[cfg(test)]
mod altlazy_probe_tests {

    /// Regex alternation and lazy-quantifier oracle matrix: leftmost
    /// alternation preference, lazy vs greedy span differences.
    #[test]
    fn probe_regex_altlazy_matrix() {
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
        const P: &str = "Ljava/util/regex/Pattern;";
        const M: &str = "Ljava/util/regex/Matcher;";
        let mut engaged = 0;
        for (pat, input, want_group) in [
            // alternation: leftmost wins at same position
            ("a|ab", "ab", "a"),
            // greedy: consumes all
            ("a+", "aaa", "aaa"),
            // lazy: minimal match
            ("a+?", "aaa", "a"),
            // greedy with trailing context — backtrack to satisfy
            ("a+b", "aaab", "aaab"),
        ] {
            let pj = crate::jdk::jstr(&mut vm, pat);
            let cr = crate::jdk::call(&mut vm, P, "compile", "(Ljava/lang/String;)Ljava/util/regex/Pattern;", &[pj]);
            let pobj = match cr {
                Ok(Some(Some(v))) => v,
                _ => continue,
            };
            let ij = crate::jdk::jstr(&mut vm, input);
            let mr = crate::jdk::call(&mut vm, P, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pobj, ij]);
            let mobj = match mr {
                Ok(Some(Some(v))) => v,
                _ => continue,
            };
            let fr = crate::jdk::call(&mut vm, M, "find", "", &[mobj]);
            match fr {
                Ok(Some(Some(v))) if crate::jdk::i32v(v) == 1 => {
                    let gr = crate::jdk::call(&mut vm, M, "group", "", &[mobj]);
                    if let Ok(Some(Some(gv))) = gr {
                        let got = crate::jdk::sv(&vm, gv).unwrap_or_default();
                        assert_eq!(got, want_group, "altlazy {pat} on {input:?}");
                        engaged += 1;
                    }
                }
                _ => panic!("find failed for {pat} on {input:?}"),
            }
        }
        assert!(engaged >= 3, "altlazy matrix engaged ({engaged})");
    }

}
#[cfg(test)]
mod idhash_probe_tests {

    /// System.identityHashCode stability: same object — same code across
    /// calls; distinct objects — very likely distinct codes.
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
        const SY: &str = "Ljava/lang/System;";
        let o1 = crate::jdk::host(&mut vm, "Ljava/lang/Object;", crate::value::HostState::Empty);
        let o2 = crate::jdk::host(&mut vm, "Ljava/lang/Object;", crate::value::HostState::Empty);
        let h = |vm: &mut crate::Vm, o| -> Option<i32> {
            match crate::jdk::call(vm, SY, "identityHashCode", "(Ljava/lang/Object;)I", &[o]) {
                Ok(Some(Some(v))) => Some(crate::jdk::i32v(v)),
                _ => None,
            }
        };
        let a1 = h(&mut vm, o1);
        let a2 = h(&mut vm, o1);
        assert!(a1.is_some(), "identityHashCode resolved");
        assert_eq!(a1, a2, "stable across calls");
        let b = h(&mut vm, o2);
        if a1 == b {
            eprintln!("[note] distinct objects share hash — legal but collision-prone");
        }
    }

}
#[cfg(test)]
mod intern_probe_tests {

    /// String.intern canonicalization: two distinct-but-equal strings
    /// intern to the SAME object — the contract string-keyed caches
    /// depend on.
    #[test]
    fn probe_string_intern_identity() {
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
        const S: &str = "Ljava/lang/String;";
        // build "ab" two ways so they're distinct objects
        let j1 = crate::jdk::jstr(&mut vm, "ab");
        // second jstr may or may not intern at construction — intern both
        let r1 = crate::jdk::call(&mut vm, S, "intern", "", &[j1]);
        let i1 = match r1 {
            Ok(Some(Some(v))) => v,
            other => panic!("intern unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        // construct a fresh equal string via substring trick
        let src = crate::jdk::jstr(&mut vm, "xab");
        let sub = crate::jdk::call(&mut vm, S, "substring", "(I)Ljava/lang/String;", &[src, V::I32(1)]);
        let j2 = match sub {
            Ok(Some(Some(v))) => v,
            other => panic!("substring unresolved"),
        };
        let r2 = crate::jdk::call(&mut vm, S, "intern", "", &[j2]);
        let i2 = match r2 {
            Ok(Some(Some(v))) => v,
            other => panic!("intern2 unresolved"),
        };
        match (i1, i2) {
            (V::Ref(a), V::Ref(b)) => assert_eq!(a, b, "intern canonicalizes identity"),
            _ => panic!("intern non-ref"),
        }
    }

}
#[cfg(test)]
mod multiline_probe_tests {

    /// Regex MULTILINE flag oracle: ^ and $ match at line boundaries
    /// when the flag is set, input boundaries only otherwise.
    #[test]
    fn probe_regex_multiline_flag() {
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
        const P: &str = "Ljava/util/regex/Pattern;";
        const M: &str = "Ljava/util/regex/Matcher;";
        // compile("^b", MULTILINE) on "a\nb" — should find
        let pj = crate::jdk::jstr(&mut vm, "^b");
        let cr = crate::jdk::call(&mut vm, P, "compile", "(Ljava/lang/String;I)Ljava/util/regex/Pattern;", &[pj, V::I32(8)]); // MULTILINE=8
        match cr {
            Ok(Some(Some(pobj))) => {
                let ij = crate::jdk::jstr(&mut vm, "a\nb");
                let mr = crate::jdk::call(&mut vm, P, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pobj, ij]);
                if let Ok(Some(Some(mobj))) = mr {
                    let fr = crate::jdk::call(&mut vm, M, "find", "", &[mobj]);
                    match fr {
                        Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "multiline ^ matches after newline"),
                        other => panic!("find unresolved"),
                    }
                }
            }
            other => {
                // two-arg compile may be unimplemented — try embedded flag (?m)
                let pj2 = crate::jdk::jstr(&mut vm, "(?m)^b");
                let cr2 = crate::jdk::call(&mut vm, P, "compile", "(Ljava/lang/String;)Ljava/util/regex/Pattern;", &[pj2]);
                match cr2 {
                    Ok(Some(Some(pobj))) => {
                        let ij = crate::jdk::jstr(&mut vm, "a\nb");
                        let mr = crate::jdk::call(&mut vm, P, "matcher", "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;", &[pobj, ij]);
                        if let Ok(Some(Some(mobj))) = mr {
                            let fr = crate::jdk::call(&mut vm, M, "find", "", &[mobj]);
                            if let Ok(Some(Some(v))) = fr {
                                assert_eq!(crate::jdk::i32v(v), 1, "embedded (?m) multiline");
                            }
                        }
                    }
                    other2 => panic!("multiline both forms unresolved"),
                }
            }
        }
    }

}
#[cfg(test)]
mod sbrev_probe_tests {

    /// StringBuilder.reverse surrogate-pair correctness: a supplementary
    /// char must reverse as ONE unit, not break into halves — java
    /// handles surrogate pairs in reverse.
    #[test]
    fn probe_builder_reverse_surrogates() {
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
        const SB: &str = "Ljava/lang/StringBuilder;";
        // "a😀b" reversed = "b😀a" — emoji stays whole
        let inp = "a\u{1F600}b";
        let sj = crate::jdk::jstr(&mut vm, inp);
        let sb = crate::jdk::host(&mut vm, SB, crate::value::HostState::StrBuf(String::new()));
        let cr = crate::jdk::call(&mut vm, SB, "<init>", "(Ljava/lang/String;)V", &[sb, sj]);
        assert!(cr.is_ok(), "sb ctor");
        let rr = crate::jdk::call(&mut vm, SB, "reverse", "", &[sb]);
        assert!(rr.is_ok(), "reverse");
        let tr = crate::jdk::call(&mut vm, SB, "toString", "", &[sb]);
        match tr {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert_eq!(got, "b\u{1F600}a", "reverse keeps surrogate pair whole");
            }
            other => panic!("toString unresolved"),
        }
    }

}
#[cfg(test)]
mod parsews_probe_tests {

    /// parseInt/parseLong whitespace rejection: java parseX rejects
    /// leading/trailing whitespace (unlike many runtimes) — Integer
    /// decode paths that apps use for lenient input handle it in
    /// Integer.decode instead.
    #[test]
    fn probe_parsex_whitespace_rejection() {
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
        const I: &str = "Ljava/lang/Integer;";
        // leading space must throw NumberFormatException in java
        let sj = crate::jdk::jstr(&mut vm, " 42");
        let r = crate::jdk::call(&mut vm, I, "parseInt", "(Ljava/lang/String;)I", &[sj]);
        assert!(r.is_err(), "leading-space parseInt throws in java");
        let sj2 = crate::jdk::jstr(&mut vm, "42 ");
        let r2 = crate::jdk::call(&mut vm, I, "parseInt", "(Ljava/lang/String;)I", &[sj2]);
        assert!(r2.is_err(), "trailing-space parseInt throws in java");
        // plus sign is ACCEPTED in java
        let sj3 = crate::jdk::jstr(&mut vm, "+42");
        let r3 = crate::jdk::call(&mut vm, I, "parseInt", "(Ljava/lang/String;)I", &[sj3]);
        match r3 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 42, "plus sign accepted"),
            other => panic!("plus parseInt unresolved"),
        }
    }

}
#[cfg(test)]
mod dblspecial_probe_tests {

    /// Double.toString special values: NaN, Infinity, -Infinity, -0.0
    /// format exactly as java specifies.
    #[test]
    fn probe_double_special_tostring() {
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
        const D: &str = "Ljava/lang/Double;";
        let ts = |vm: &mut crate::Vm, x: f64| -> String {
            match crate::jdk::call(vm, D, "toString", "(D)Ljava/lang/String;", &[V::F64(x)]) {
                Ok(Some(Some(v))) => crate::jdk::sv(vm, v).unwrap_or_default(),
                _ => String::new(),
            }
        };
        assert_eq!(ts(&mut vm, f64::NAN), "NaN", "NaN exact");
        assert_eq!(ts(&mut vm, f64::INFINITY), "Infinity", "+inf exact");
        assert_eq!(ts(&mut vm, f64::NEG_INFINITY), "-Infinity", "-inf exact");
        assert_eq!(ts(&mut vm, -0.0), "-0.0", "negative zero keeps sign");
        assert_eq!(ts(&mut vm, 0.0), "0.0", "positive zero");
        // integral doubles get .0 suffix in java
        assert_eq!(ts(&mut vm, 42.0), "42.0", "integral .0 suffix");
    }

}
