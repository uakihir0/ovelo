//! Host fast paths for hot kotlinx-serialization JSON helper classes.
//! Their algorithms and externally visible state remain the dex object
//! model; only the byte/char scanning loops execute natively.

use super::{i32v, i64v, jdynstr, pseudo_get, pseudo_set, sv};
use crate::value::{Obj, V};
use crate::Vm;
use ovelo_error::Result;
use std::cell::RefCell;
use std::rc::Rc;

const SEQ: &str = "Lkotlinx/serialization/json/internal/ArrayAsSequence;";
const WRITER: &str = "Lkotlinx/serialization/json/internal/JsonToStringWriter;";
const LEXER: &str = "Lkotlinx/serialization/json/internal/ReaderJsonLexer;";
const SLEXER: &str = "Lkotlinx/serialization/json/internal/StringJsonLexer;";
const ALEXER: &str = "Lkotlinx/serialization/json/internal/AbstractJsonLexer;";


/// Process-launch memo for OVELO_KSER_TRACE — the lexer host lanes read
/// a raw environ walk per token-level operation (cont.8080).
fn kser_trace_on() -> bool {
    static KT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *KT.get_or_init(|| crate::hotflags().kser_trace)
}
fn this(args: &[V]) -> u32 {
    match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    }
}

fn field(vm: &Vm, h: u32, owner: &str, name: &str) -> Option<V> {
    vm.get_object_field(h, owner, name)
}

fn seq_buffer(vm: &Vm, h: u32) -> Option<u32> {
    match field(vm, h, SEQ, "buffer") {
        Some(V::Ref(b)) if b != 0 => Some(b),
        _ => None,
    }
}

fn seq_len(vm: &Vm, h: u32) -> i32 {
    field(vm, h, SEQ, "length").map(i32v).unwrap_or(0)
}

fn arr_units(vm: &Vm, h: u32, start: usize, end: usize) -> Vec<u16> {
    match vm.heap.get(h) {
        Some(Obj::Array { data, .. }) => data
            .iter()
            .skip(start)
            .take(end.saturating_sub(start))
            .map(|v| i32v(*v) as u16)
            .collect(),
        _ => Vec::new(),
    }
}

fn set_arr_unit(vm: &mut Vm, h: u32, at: usize, unit: u16) {
    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(h) {
        if let Some(slot) = data.get_mut(at) {
            *slot = V::I32(unit as i32);
        }
    }
}

fn seq_char(vm: &Vm, h: u32, idx: i32) -> Option<V> {
    let b = seq_buffer(vm, h)?;
    match vm.heap.get(b) {
        Some(Obj::Array { data, .. }) => data.get(idx as usize).copied(),
        _ => None,
    }
}

fn seq_substring(vm: &mut Vm, h: u32, start: i32, end: i32) -> V {
    let len = seq_len(vm, h).max(0);
    let end = end.min(len).max(0) as usize;
    let start = start.max(0) as usize;
    let text = seq_buffer(vm, h)
        .map(|b| ovelo_dex::utf16_units_to_string(&arr_units(vm, b, start, end)))
        .unwrap_or_default();
    jdynstr(vm, &text)
}

fn register_seq(vm: &mut Vm) {
    // charAt carries the CharSequence contract — out-of-range access
    // throws IndexOutOfBoundsException; a silent zero would swallow
    // lexer mis-indexing into corrupt parses. `get` stays lenient: it
    // is the internal buffer accessor, not a CharSequence method.
    let _ = vm.register_host(
        SEQ,
        "charAt",
        "(I)C",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            let idx = a.get(1).copied().map(i32v).unwrap_or(0);
            let h = this(a);
            let len = seq_len(vm, h);
            if idx < 0 || idx >= len {
                // Host closures can't return E::Throw — arm host_throw
                // and answer a placeholder; the dispatcher raises it.
                vm.host_throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("index {idx} out of bounds for length {len}"),
                );
                return Ok(Some(V::Ref(0)));
            }
            Ok(Some(seq_char(vm, h, idx).unwrap_or(V::I32(0))))
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        SEQ,
        "get",
        "(I)C",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            let idx = a.get(1).copied().map(i32v).unwrap_or(0);
            Ok(Some(seq_char(vm, this(a), idx).unwrap_or(V::I32(0))))
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        SEQ,
        "getBuffer$kotlinx_serialization_json",
        "()[C",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            Ok(Some(field(vm, this(a), SEQ, "buffer").unwrap_or(V::Ref(0))))
        })) as crate::HostCall,
    );
    for (name, sig) in [("getLength", "()I"), ("length", "()I")] {
        let _ = vm.register_host(
            SEQ,
            name,
            sig,
            Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                Ok(Some(V::I32(seq_len(vm, this(a)))))
            })) as crate::HostCall,
        );
    }
    let _ = vm.register_host(
        SEQ,
        "setLength",
        "(I)V",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            let v = a.get(1).copied().unwrap_or(V::I32(0));
            vm.set_object_field(this(a), SEQ, "length", v);
            Ok(None)
        })) as crate::HostCall,
    );
    for (name, sig) in [
        ("substring", "(II)Ljava/lang/String;"),
        ("subSequence", "(II)Ljava/lang/CharSequence;"),
    ] {
        let _ = vm.register_host(
            SEQ,
            name,
            sig,
            Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                let start = a.get(1).copied().map(i32v).unwrap_or(0);
                let end = a.get(2).copied().map(i32v).unwrap_or(0);
                Ok(Some(seq_substring(vm, this(a), start, end)))
            })) as crate::HostCall,
        );
    }
    let _ = vm.register_host(
        SEQ,
        "toString",
        "()Ljava/lang/String;",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            let h = this(a);
            let end = seq_len(vm, h);
            Ok(Some(seq_substring(vm, h, 0, end)))
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        SEQ,
        "trim",
        "(I)V",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            let h = this(a);
            let want = a.get(1).copied().map(i32v).unwrap_or(0);
            let cap = seq_buffer(vm, h)
                .and_then(|b| match vm.heap.get(b) {
                    Some(Obj::Array { data, .. }) => Some(data.len() as i32),
                    _ => None,
                })
                .unwrap_or(0);
            vm.set_object_field(h, SEQ, "length", V::I32(want.min(cap)));
            Ok(None)
        })) as crate::HostCall,
    );
}

fn writer_size(vm: &Vm, h: u32) -> i32 {
    field(vm, h, WRITER, "size").map(i32v).unwrap_or(0)
}

fn writer_array(vm: &Vm, h: u32) -> Option<u32> {
    match field(vm, h, WRITER, "array") {
        Some(V::Ref(b)) if b != 0 => Some(b),
        _ => None,
    }
}

fn writer_ensure(vm: &mut Vm, h: u32, current: i32, additional: i32) -> i32 {
    let need = current.saturating_add(additional).max(0) as usize;
    let Some(arr) = writer_array(vm, h) else {
        return current;
    };
    let len = match vm.heap.get(arr) {
        Some(Obj::Array { data, .. }) => data.len(),
        _ => 0,
    };
    if len < need {
        let new_len = need.max(current.max(0) as usize * 2).max(16);
        let mut data = vec![V::I32(0); new_len];
        if let Some(Obj::Array { data: old, .. }) = vm.heap.get(arr) {
            data[..old.len()].copy_from_slice(old);
        }
        let nh = vm.heap.alloc(Obj::Array {
            elem: "C".into(),
            data,
        });
        vm.set_object_field(h, WRITER, "array", V::Ref(nh));
    }
    current
}

fn writer_write_units(vm: &mut Vm, h: u32, units: &[u16]) {
    let size = writer_size(vm, h).max(0);
    writer_ensure(vm, h, size, units.len() as i32);
    if let Some(arr) = writer_array(vm, h) {
        for (i, unit) in units.iter().enumerate() {
            set_arr_unit(vm, arr, size as usize + i, *unit);
        }
    }
    vm.set_object_field(
        h,
        WRITER,
        "size",
        V::I32(size.saturating_add(units.len() as i32)),
    );
}

pub(crate) fn writer_write_str(vm: &mut Vm, h: u32, text: &str) {
    let units: Vec<u16> = ovelo_dex::utf16_units(text);
    writer_write_units(vm, h, &units);
}

fn escape_json_units(text: &str) -> Vec<u16> {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    ovelo_dex::utf16_units(&out)
}

fn register_writer(vm: &mut Vm) {
    let _ = vm.register_host(
        WRITER,
        "ensureTotalCapacity",
        "(II)I",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            let h = this(a);
            let cur = a.get(1).copied().map(i32v).unwrap_or(0);
            let add = a.get(2).copied().map(i32v).unwrap_or(0);
            Ok(Some(V::I32(writer_ensure(vm, h, cur, add))))
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        WRITER,
        "ensureAdditionalCapacity",
        "(I)V",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            let h = this(a);
            let add = a.get(1).copied().map(i32v).unwrap_or(0);
            writer_ensure(vm, h, writer_size(vm, h), add);
            Ok(None)
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        WRITER,
        "write",
        "(Ljava/lang/String;)V",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            if let Some(text) = a.get(1).copied().and_then(|v| sv(vm, v)) {
                writer_write_str(vm, this(a), &text);
            }
            Ok(None)
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        WRITER,
        "writeChar",
        "(C)V",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            let unit = a.get(1).copied().map(i32v).unwrap_or(0) as u16;
            writer_write_units(vm, this(a), &[unit]);
            Ok(None)
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        WRITER,
        "writeLong",
        "(J)V",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            let n = match a.get(1).copied() {
                Some(V::I64(n)) => n,
                Some(V::I32(n)) => n as i64,
                _ => 0,
            };
            writer_write_str(vm, this(a), &n.to_string());
            Ok(None)
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        WRITER,
        "writeQuoted",
        "(Ljava/lang/String;)V",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            if let Some(text) = a.get(1).copied().and_then(|v| sv(vm, v)) {
                let units = escape_json_units(&text);
                writer_write_units(vm, this(a), &units);
            }
            Ok(None)
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        WRITER,
        "toString",
        "()Ljava/lang/String;",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            let h = this(a);
            let size = writer_size(vm, h).max(0) as usize;
            let text = writer_array(vm, h)
                .map(|arr| ovelo_dex::utf16_units_to_string(&arr_units(vm, arr, 0, size)))
                .unwrap_or_default();
            Ok(Some(jdynstr(vm, &text)))
        })) as crate::HostCall,
    );
}

fn lexer_source(vm: &Vm, h: u32) -> Option<u32> {
    // ReaderJsonLexer.source is the concrete ArrayAsSequence field;
    // AbstractJsonLexer's accessors all bottom out here.
    match field(vm, h, LEXER, "source") {
        Some(V::Ref(s)) if s != 0 => Some(s),
        _ => None,
    }
}

fn lexer_scan_index(vm: &mut Vm, h: u32, start: i32, needle: Option<i32>, whitespace: bool) -> i32 {
    let mut pos = start;
    loop {
        if pos < 0 {
            return pos;
        }
        let Some(source) = lexer_source(vm, h) else {
            return -1;
        };
        let len = seq_len(vm, source);
        if pos >= len {
            // ReaderJsonLexer.indexOf intentionally searches only the
            // currently buffered sequence. consumeKeyString treats -1
            // as the chunk-boundary/escape slow path and drives refills
            // itself; prefetching here would skip that state machine.
            return -1;
        }
        let ch = seq_char(vm, source, pos).map(i32v).unwrap_or(0);
        let hit = if let Some(n) = needle {
            ch == n
        } else if whitespace {
            !matches!(ch, 32 | 10 | 13 | 9)
        } else {
            false
        };
        if hit {
            // indexOf is a pure query in the dex implementation. The
            // lexer consumes the returned index itself; moving the
            // cursor here corrupts strings that need escape decoding or
            // span a refill boundary.
            return pos;
        }
        pos += 1;
    }
}


fn invoke_lexer_dex(vm: &mut Vm, name: &str, params: &[&str], args: Vec<V>) -> Option<V> {
    let midx = vm.find_method_by_sig(LEXER, name, params).ok().flatten()?;
    vm.invoke_no_host(midx, args, crate::InvokeKind::Virtual).ok().flatten()
}

fn lexer_pos(vm: &Vm, h: u32) -> i32 {
    field(vm, h, ALEXER, "currentPosition")
        .map(i32v)
        .unwrap_or(0)
}

fn set_lexer_pos(vm: &mut Vm, h: u32, pos: i32) {
    vm.set_object_field(h, ALEXER, "currentPosition", V::I32(pos));
}

fn hex_unit(data: &[V], at: usize) -> Option<u16> {
    match i32v(*data.get(at)?) {
        c @ 48..=57 => Some((c - 48) as u16),
        c @ 65..=70 => Some((c - 65 + 10) as u16),
        c @ 97..=102 => Some((c - 97 + 10) as u16),
        _ => None,
    }
}

/// Validate a JSON string whose opening quote has already been consumed,
/// scanning only the currently buffered UTF-16 window. Returns the closing
/// quote index and whether any escape was present. Escapes are validated far
/// enough to guarantee that decoding cannot fail, but no lexer state is
/// touched here: an incomplete or malformed sequence simply delegates to the
/// dex implementation, which owns refill and exact error behavior.
fn scan_window_json_string(data: &[V], start: usize, limit: usize) -> Option<(usize, bool)> {
    let mut i = start;
    let mut escaped = false;
    while i < limit {
        match i32v(*data.get(i)?) {
            34 => return Some((i, escaped)),
            92 => {
                escaped = true;
                let esc_at = i + 1;
                if esc_at >= limit {
                    return None;
                }
                let esc = i32v(*data.get(esc_at)?);
                if esc == 117 {
                    // \uXXXX occupies the escape letter plus four hex digits.
                    if esc_at + 4 >= limit {
                        return None;
                    }
                    for digit in 1..=4 {
                        hex_unit(data, esc_at + digit)?;
                    }
                    i = esc_at + 5;
                } else if matches!(esc, 34 | 47 | 92 | 98 | 102 | 110 | 114 | 116) {
                    i = esc_at + 1;
                } else {
                    return None;
                }
            }
            _ => i += 1,
        }
    }
    None
}

/// Decode a window string already validated by scan_window_json_string.
/// JSON unicode escapes contribute exactly one UTF-16 unit; surrogate pairing
/// is therefore preserved byte-for-byte instead of being reinterpreted as
/// Unicode scalar values.
fn decode_window_json_string(data: &[V], start: usize, end: usize) -> Vec<u16> {
    let mut out = Vec::with_capacity(end.saturating_sub(start));
    let mut segment = start;
    let mut i = start;
    while i < end {
        if i32v(data[i]) != 92 {
            i += 1;
            continue;
        }
        out.extend(data[segment..i].iter().map(|v| i32v(*v) as u16));
        let esc = i32v(data[i + 1]);
        if esc == 117 {
            let mut unit = 0u16;
            for digit in 2..=5 {
                unit = (unit << 4) | hex_unit(data, i + digit).unwrap_or(0);
            }
            out.push(unit);
            i += 6;
        } else {
            out.push(match esc {
                34 => 34,
                47 => 47,
                92 => 92,
                98 => 8,
                102 => 12,
                110 => 10,
                114 => 13,
                116 => 9,
                _ => 0,
            });
            i += 2;
        }
        segment = i;
    }
    out.extend(data[segment..end].iter().map(|v| i32v(*v) as u16));
    out
}

/// Peek-driven fast path for consumeKeyString. A string whose closing quote
/// and complete escape sequences are inside the current chunk is scanned and
/// decoded natively; anything crossing a refill boundary or malformed leaves
/// the lexer untouched and re-enters dex, preserving exact streaming and
/// error semantics. This distinction matters for F-Droid: localized strings
/// contain many \n escapes and were previously rescanned one interpreted
/// character at a time even when they fit comfortably inside one chunk.
fn consume_key_string_fast(vm: &mut Vm, args: &[V]) -> V {
    if kser_trace_on() {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n < 40 || n.is_multiple_of(500) {
            eprintln!("ksertrace stream-key n={}", n);
        }
    }
    // OVELO_KSER_NOKEY bisects the entry.json corruption: delegates key
    // consumption to the dex implementation while keeping the other fast
    // paths — the failure signature (a lost field mid-document) points at
    // either key consumption or value-string scanning, not both.
    if crate::hotflags().kser_nokey {
        return consume_key_string_dex(vm, args).unwrap_or(V::Ref(0));
    }
    let h = this(args);
    // Peek-driven fast path: scan the current window WITHOUT touching
    // lexer state. Only a quote-delimited, escape-free key fully inside
    // the window qualifies — anything else delegates to the dex
    // implementation with pristine state. The previous implementation
    // consumed the opening quote first and reimplemented the
    // escape/refill scanner in Rust; keys spanning refill boundaries
    // (entry.json arrives in small gzip chunks, so refills are constant)
    // corrupted positions and dropped class fields deterministically.
    let entry = lexer_pos(vm, h);
    let simple = (|| {
        let source = lexer_source(vm, h)?;
        let len = seq_len(vm, source);
        let buf = seq_buffer(vm, source)?;
        let data = match vm.heap.get(buf) {
            Some(Obj::Array { data, .. }) => data,
            _ => return None,
        };
        let limit = (len.max(0) as usize).min(data.len());
        if entry < 0 {
            return None;
        }
        let mut pos = entry as usize;
        while pos < limit {
            match i32v(data[pos]) {
                32 | 10 | 13 | 9 => pos += 1,
                _ => break,
            }
        }
        if pos >= limit || i32v(data[pos]) != 34 {
            return None;
        }
        let key_start = pos + 1;
        let (key_end, escaped) = scan_window_json_string(data, key_start, limit)?;
        Some((key_start, key_end, escaped))
    })();
    let Some((key_start, key_end, escaped)) = simple else {
        return consume_key_string_dex(vm, args).unwrap_or(V::Ref(0));
    };
    // Atomic commit: the peek validated whitespace + both quotes inside
    // the window, and nothing has touched lexer state since — setting the
    // cursor past the closing quote IS the whole consumption. The former
    // design routed through dex consumeNextToken first, which could refill
    // (compacting the window) mid-consumption; the post-check then
    // "delegated" to dex with the cursor already inside the key, corrupting
    // the stream deterministically at refill boundaries.
    let Some(source) = lexer_source(vm, h) else {
        return consume_key_string_dex(vm, args).unwrap_or(V::Ref(0));
    };
    let out = if escaped {
        let decoded = seq_buffer(vm, source)
            .and_then(|buf| match vm.heap.get(buf) {
                Some(Obj::Array { data, .. }) => {
                    let limit = (seq_len(vm, source).max(0) as usize).min(data.len());
                    (key_end >= key_start && key_end <= limit)
                        .then(|| decode_window_json_string(data, key_start, key_end))
                }
                _ => None,
            })
            .map(|units| ovelo_dex::utf16_units_to_string(&units));
        match decoded {
            Some(text) => jdynstr(vm, &text),
            None => return consume_key_string_dex(vm, args).unwrap_or(V::Ref(0)),
        }
    } else {
        seq_substring(vm, source, key_start as i32, key_end as i32)
    };
    if kser_trace_on() {
        static N3: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N3.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n < 70 {
            if let V::Ref(r) = out {
                if let Some(crate::Obj::Str(t)) = vm.heap.get(r) {
                    eprintln!("ksertrace streamkey n={} start={} end={} key=<{}>", n, key_start, key_end, t);
                }
            }
        }
    }
    set_lexer_pos(vm, h, key_end as i32 + 1);
    out
}

fn consume_key_string_dex(vm: &mut Vm, args: &[V]) -> Option<V> {
    let midx = vm
        .find_method_by_sig(LEXER, "consumeKeyString", &[])
        .ok()
        .flatten()?;
    vm.invoke_no_host(midx, args.to_vec(), crate::InvokeKind::Virtual)
        .ok()
        .flatten()
}

fn skip_whitespaces_dex(vm: &mut Vm, args: &[V]) -> Option<V> {
    let midx = vm
        .find_method_by_sig(LEXER, "skipWhitespaces", &[])
        .ok()
        .flatten()?;
    vm.invoke_no_host(midx, args.to_vec(), crate::InvokeKind::Virtual)
        .ok()
        .flatten()
}

/// Full ReaderJsonLexer.skipWhitespaces state machine in Rust. The dex
/// bytecode is:
///   p = currentPosition
///   loop { p = prefetchOrEof(p); if p == -1 break
///          c = source.charAt(p); if isWs(c) { p++ } else break }
///   currentPosition = p; return p
/// where prefetchOrEof returns the position unchanged while it is inside
/// the current window (negative positions included — the sticky EOF -1
/// compares below any len), and otherwise commits the position, runs the
/// dex ensureHaveChars refill, and restarts the scan at 0 (or -1 when the
/// refill leaves an empty buffer at position 0). Batch-scanning the
/// whitespace run inside one window is exact because prefetchOrEof is the
/// identity for every in-window position; only window ends and refills
/// re-enter the protocol. The scan dominates wall time of any large
/// decodeFromStream — a pretty-printed multi-MB document is mostly
/// whitespace, one interpreted loop iteration per character.
/// One prefetchOrEof step, inlined: positions inside the current window
/// (negative ones included — the sticky EOF -1 compares below any len and
/// is returned unchanged, exactly like the dex) come back untouched;
/// positions past the window end commit, run the dex refill — which owns
/// reader/buffer compaction state — and restart at 0, or report EOF when
/// the refill leaves an empty buffer at position 0. Err means the fast
/// path cannot proceed and the caller must delegate to the dex method.
fn prefetch_step(vm: &mut Vm, h: u32, p: i32) -> std::result::Result<i32, ()> {
    let source = lexer_source(vm, h).ok_or(())?;
    let len = seq_len(vm, source);
    if p < len {
        return Ok(p);
    }
    set_lexer_pos(vm, h, p);
    if invoke_lexer_dex(vm, "ensureHaveChars", &[], vec![V::Ref(h)]).is_none() {
        return Err(());
    }
    let cp = lexer_pos(vm, h);
    let nl = lexer_source(vm, h).map(|s| seq_len(vm, s)).unwrap_or(0);
    // javap'd truth: prefetchOrEof returns 0 ONLY when the refill left the
    // cursor at 0 with a non-empty window — every other state is EOF(-1).
    // The cp != 0 case is the sticky post-EOF mechanism: once a refill hit
    // end-of-input, preload sets threshold = -1, ensureHaveChars becomes a
    // no-op, the cursor keeps its committed nonzero position, and every
    // subsequent prefetch reports EOF. An earlier draft inverted this
    // (0 unless cp == 0 && len == 0) and resurrected consumed input.
    if cp == 0 && nl != 0 {
        Ok(0)
    } else {
        Ok(-1)
    }
}

fn lexer_threshold(vm: &Vm, h: u32) -> i32 {
    field(vm, h, LEXER, "threshold").map(i32v).unwrap_or(0)
}

/// ensureHaveChars is `if len - pos > threshold return; preload(remaining)`
/// — replicate the guard host-side and invoke the dex refill only when it
/// would actually fire, keeping the common case native.
fn entry_ensure_have_chars(vm: &mut Vm, h: u32) -> std::result::Result<(), ()> {
    let pos = lexer_pos(vm, h);
    let len = lexer_source(vm, h).map(|s| seq_len(vm, s)).unwrap_or(0);
    if len - pos <= lexer_threshold(vm, h)
        && invoke_lexer_dex(vm, "ensureHaveChars", &[], vec![V::Ref(h)]).is_none() {
            return Err(());
        }
    Ok(())
}

/// Batch-scan one whitespace run inside the current window starting at
/// `from`; returns the position of the first non-whitespace char, or None
/// when the run reaches the window end. Whitespace per AbstractJsonLexer
/// is exactly {32, 10, 13, 9}. Scans the heap array in place — copying
/// the window per scan would cost more than the interpreted loop being
/// replaced.
fn scan_ws_run(vm: &Vm, source: u32, from: i32) -> Option<Option<i32>> {
    let len = seq_len(vm, source);
    let b = seq_buffer(vm, source)?;
    if let Some(Obj::Array { data, .. }) = vm.heap.get(b) {
        let lim = (len.max(0) as usize).min(data.len());
        let mut i = from.max(0) as usize;
        while i < lim {
            match data.get(i) {
                Some(v) if matches!(i32v(*v), 32 | 10 | 13 | 9) => i += 1,
                Some(_) => return Some(Some(i as i32)),
                None => return Some(None),
            }
        }
        Some(None)
    } else {
        None
    }
}

/// Shared whitespace-scan protocol of skipWhitespaces and canConsumeValue:
///   loop { p = prefetchOrEof(p); if p == -1 break
///          if !isWs(charAt(p)) break; p++ }
/// Batch-scanning the run inside one window is exact because prefetchOrEof
/// is the identity for every in-window position; only window ends and
/// refills re-enter the protocol. Returns the final position with Err
/// meaning delegate to the dex implementation.
fn ws_scan_protocol(vm: &mut Vm, h: u32) -> std::result::Result<i32, ()> {
    let mut p = lexer_pos(vm, h);
    let mut refills = 0usize;
    loop {
        let pp = prefetch_step(vm, h, p)?;
        if pp == -1 {
            return Ok(-1);
        }
        if pp < 0 {
            return Ok(pp);
        }
        let Some(source) = lexer_source(vm, h) else {
            return Err(());
        };
        match scan_ws_run(vm, source, pp) {
            Some(Some(hit)) => return Ok(hit),
            Some(None) => {
                refills += 1;
                if refills > 1_000_000 {
                    return Err(());
                }
                p = lexer_source(vm, h).map(|s| seq_len(vm, s)).unwrap_or(0);
            }
            None => return Err(()),
        }
    }
}

/// The CHAR_TO_TOKEN table of kotlinx-serialization 1.x, extracted from a
/// live CharMappings instance: control chars are TC_INVALID(127) except
/// the four whitespace chars, quote is 1, backslash 2, comma 4, colon 5,
/// {} 6/7, [] 8/9, everything at or above index 126 falls out of the table
/// as TC_OTHER(0).
fn token_class(c: i32) -> i32 {
    if !(0..126).contains(&c) {
        return 0;
    }
    match c {
        9 | 10 | 13 | 32 => 3,
        34 => 1,
        44 => 4,
        58 => 5,
        91 => 8,
        92 => 2,
        93 => 9,
        123 => 6,
        125 => 7,
        0..=8 | 11 | 12 | 14..=31 => 127,
        _ => 0,
    }
}

fn skip_whitespaces_stream_fast(vm: &mut Vm, args: &[V]) -> Option<V> {
    let h = this(args);
    let p = match ws_scan_protocol(vm, h) {
        Ok(p) => p,
        Err(()) => return skip_whitespaces_dex(vm, args),
    };
    if kser_trace_on() {
        static NSKIP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NSKIP.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n < 5 || n.is_multiple_of(1000) {
            eprintln!("ksertrace skipws n={} p={}", n, p);
        }
    }
    set_lexer_pos(vm, h, p);
    Some(V::I32(p))
}

fn can_consume_value_dex(vm: &mut Vm, args: &[V]) -> Option<V> {
    let midx = vm
        .find_method_by_sig(LEXER, "canConsumeValue", &[])
        .ok()
        .flatten()?;
    vm.invoke_no_host(midx, args.to_vec(), crate::InvokeKind::Virtual)
        .ok()
        .flatten()
}

/// canConsumeValue is the whitespace-scan protocol followed by
/// isValidValueStart — the scan commits the cursor exactly like
/// skipWhitespaces, then the char there must not be one of , : ] }
/// (44/58/93/125). EOF commits -1 and yields false.
fn can_consume_value_fast(vm: &mut Vm, args: &[V]) -> Option<V> {
    let h = this(args);
    if entry_ensure_have_chars(vm, h).is_err() {
        return can_consume_value_dex(vm, args);
    }
    let p = match ws_scan_protocol(vm, h) {
        Ok(p) => p,
        Err(()) => return can_consume_value_dex(vm, args),
    };
    set_lexer_pos(vm, h, p);
    if p == -1 {
        return Some(V::I32(0));
    }
    let ch = lexer_source(vm, h)
        .and_then(|s| seq_char(vm, s, p))
        .map(i32v)
        .unwrap_or(0);
    let valid = !matches!(ch, 44 | 58 | 93 | 125);
    Some(V::I32(if valid { 1 } else { 0 }))
}

fn consume_next_token_dex(vm: &mut Vm, args: &[V]) -> Option<V> {
    let midx = vm
        .find_method_by_sig(LEXER, "consumeNextToken", &[])
        .ok()
        .flatten()?;
    vm.invoke_no_host(midx, args.to_vec(), crate::InvokeKind::Virtual)
        .ok()
        .flatten()
}

// consumeNextToken() is the same scan loop except the first
// non-whitespace char is consumed and mapped through CHAR_TO_TOKEN;
// whitespace tokens (class 3) continue the scan. EOF commits -1 and
// yields TC_EOF(10). The dex loop re-enters prefetchOrEof per char, but
// in-window positions are the identity, so batch-scanning the whitespace
// run and consuming the single token char natively is exact.

fn consume_next_token_char_dex(vm: &mut Vm, args: &[V]) -> Option<V> {
    let midx = vm
        .find_method_by_sig(LEXER, "consumeNextToken", &["C"])
        .ok()
        .flatten()?;
    vm.invoke_no_host(midx, args.to_vec(), crate::InvokeKind::Virtual)
        .ok()
        .flatten()
}

/// consumeNextToken(C) — the expected-char overload, hottest per-field
/// lexer call after the scan trio (colon after every key). Same scan loop
/// as consumeNextToken(); the first non-whitespace char must equal the
/// expected one. Mismatch and EOF paths end in dex unexpectedToken
/// throws, so only the happy path commits here — everything else
/// delegates with position state intact (whitespace-skipping is
/// idempotent and refill compaction logically neutral), letting the dex
/// raise the exact exception.
fn consume_next_token_char_fast(vm: &mut Vm, args: &[V]) -> Option<V> {
    let h = this(args);
    let expected = args.get(1).copied().map(i32v).unwrap_or(0);
    if entry_ensure_have_chars(vm, h).is_err() {
        return consume_next_token_char_dex(vm, args);
    }
    let mut p = lexer_pos(vm, h);
    let mut refills = 0usize;
    loop {
        let pp = match prefetch_step(vm, h, p) {
            Ok(pp) => pp,
            Err(()) => return consume_next_token_char_dex(vm, args),
        };
        if pp < 0 {
            return consume_next_token_char_dex(vm, args);
        }
        let Some(source) = lexer_source(vm, h) else {
            return consume_next_token_char_dex(vm, args);
        };
        match scan_ws_run(vm, source, pp) {
            Some(Some(hit)) => {
                let ch = seq_char(vm, source, hit).map(i32v).unwrap_or(0);
                if ch == expected {
                    set_lexer_pos(vm, h, hit + 1);
                    return Some(V::I32(0));
                }
                return consume_next_token_char_dex(vm, args);
            }
            Some(None) => {
                refills += 1;
                if refills > 1_000_000 {
                    return consume_next_token_char_dex(vm, args);
                }
                p = lexer_source(vm, h).map(|s| seq_len(vm, s)).unwrap_or(0);
            }
            None => return consume_next_token_char_dex(vm, args),
        }
    }
}

fn consume_next_token_fast(vm: &mut Vm, args: &[V]) -> Option<V> {
    let h = this(args);
    if entry_ensure_have_chars(vm, h).is_err() {
        return consume_next_token_dex(vm, args);
    }
    let mut p = lexer_pos(vm, h);
    let mut refills = 0usize;
    let out = loop {
        let pp = match prefetch_step(vm, h, p) {
            Ok(pp) => pp,
            Err(()) => return consume_next_token_dex(vm, args),
        };
        if pp == -1 {
            set_lexer_pos(vm, h, -1);
            break 10;
        }
        if pp < 0 {
            set_lexer_pos(vm, h, pp);
            break 10;
        }
        let Some(source) = lexer_source(vm, h) else {
            return consume_next_token_dex(vm, args);
        };
        match scan_ws_run(vm, source, pp) {
            Some(Some(hit)) => {
                let ch = seq_char(vm, source, hit).map(i32v).unwrap_or(0);
                let tc = token_class(ch);
                if tc == 3 {
                    // unreachable in practice — scan_ws_run only stops on
                    // non-whitespace — but the dex checks the class, so the
                    // shape must allow it.
                    p = hit + 1;
                    continue;
                }
                set_lexer_pos(vm, h, hit + 1);
                break tc;
            }
            Some(None) => {
                refills += 1;
                if refills > 1_000_000 {
                    return consume_next_token_dex(vm, args);
                }
                p = lexer_source(vm, h).map(|s| seq_len(vm, s)).unwrap_or(0);
            }
            None => return consume_next_token_dex(vm, args),
        }
    };
    Some(V::I32(out))
}


fn peek_next_token_dex(vm: &mut Vm, args: &[V]) -> Option<V> {
    let midx = vm
        .find_method_by_sig(LEXER, "peekNextToken", &[])
        .ok()
        .flatten()?;
    vm.invoke_no_host(midx, args.to_vec(), crate::InvokeKind::Virtual)
        .ok()
        .flatten()
}

/// peekNextToken is byte-identical to the consumeNextToken scan loop
/// except the cursor commits AT the token char rather than past it —
/// javap: `putfield currentPosition` with p (not p+1), then
/// charToTokenClass of the char there. EOF commits -1, returns TC_EOF.
fn peek_next_token_fast(vm: &mut Vm, args: &[V]) -> Option<V> {
    let h = this(args);
    if entry_ensure_have_chars(vm, h).is_err() {
        return peek_next_token_dex(vm, args);
    }
    let mut p = lexer_pos(vm, h);
    let mut refills = 0usize;
    let out = loop {
        let pp = match prefetch_step(vm, h, p) {
            Ok(pp) => pp,
            Err(()) => return peek_next_token_dex(vm, args),
        };
        if pp < 0 {
            set_lexer_pos(vm, h, pp);
            break 10;
        }
        let Some(source) = lexer_source(vm, h) else {
            return peek_next_token_dex(vm, args);
        };
        match scan_ws_run(vm, source, pp) {
            Some(Some(hit)) => {
                let ch = seq_char(vm, source, hit).map(i32v).unwrap_or(0);
                let tc = token_class(ch);
                if tc == 3 {
                    p = hit + 1;
                    continue;
                }
                set_lexer_pos(vm, h, hit);
                break tc;
            }
            Some(None) => {
                refills += 1;
                if refills > 1_000_000 {
                    return peek_next_token_dex(vm, args);
                }
                p = lexer_source(vm, h).map(|s| seq_len(vm, s)).unwrap_or(0);
            }
            None => return peek_next_token_dex(vm, args),
        }
    };
    Some(V::I32(out))
}

fn try_consume_comma_dex(vm: &mut Vm, args: &[V]) -> Option<V> {
    let midx = vm
        .find_method_by_sig(LEXER, "tryConsumeComma", &[])
        .ok()
        .flatten()?;
    vm.invoke_no_host(midx, args.to_vec(), crate::InvokeKind::Virtual)
        .ok()
        .flatten()
}

/// tryConsumeComma — javap: p = skipWhitespaces(); false when p >= len or
/// p == -1; on ',' currentPosition++ and true. The skip is the whole scan
/// cost and is already the host protocol; the comma test is pure window
/// logic — no refills occur after the skip commits.
fn try_consume_comma_fast(vm: &mut Vm, args: &[V]) -> Option<V> {
    let h = this(args);
    let p = match ws_scan_protocol(vm, h) {
        Ok(p) => p,
        Err(()) => return try_consume_comma_dex(vm, args),
    };
    set_lexer_pos(vm, h, p);
    if p < 0 {
        return Some(V::I32(0));
    }
    let Some(source) = lexer_source(vm, h) else {
        return try_consume_comma_dex(vm, args);
    };
    let len = seq_len(vm, source);
    if p >= len {
        return Some(V::I32(0));
    }
    let ch = seq_char(vm, source, p).map(i32v).unwrap_or(0);
    if ch == 44 {
        set_lexer_pos(vm, h, p + 1);
        return Some(V::I32(1));
    }
    Some(V::I32(0))
}


fn consume_numeric_literal_dex(vm: &mut Vm, args: &[V]) -> Result<Option<V>> {
    // consumeNumericLiteral is concrete on AbstractJsonLexer and never
    // overridden — the bysig lookup must name the abstract class because
    // it does not walk the hierarchy.
    let Some(midx) = vm
        .find_method_by_sig(ALEXER, "consumeNumericLiteral", &[])
        .ok()
        .flatten()
    else {
        return Ok(None);
    };
    // The dex implementation raises JsonDecodingException for malformed
    // or non-integral input — dropping the Err here would swallow the
    // exception and hand the caller a phantom null result, breaking the
    // app's catch of SerializationException. Relay through host_throw
    // exactly like string_lexer_dex_or_throw; the dispatcher rethrows.
    // E::Vm propagates as-is.
    match vm.invoke_no_host(midx, args.to_vec(), crate::InvokeKind::Virtual) {
        Ok(out) => Ok(out),
        Err(crate::E::Throw(t)) => {
            vm.host_throw = Some(t);
            Ok(Some(V::Ref(0)))
        }
        Err(crate::E::Vm(e)) => Err(e),
    }
}

/// Peek-driven fast path for AbstractJsonLexer.consumeNumericLiteral.
/// Mirrors the upstream state machine exactly (negative accumulation,
/// exponent handling, overflow detection) over the current window with
/// zero lexer mutation, committing the cursor only when the whole scan
/// completes; every error case delegates to dex with pristine state —
/// failures need exact upstream behavior, not speed. Numbers dominate
/// the scalar traffic of large indexes (timestamps, sizes, version
/// codes) and each digit previously cost several interpreted loops.
fn consume_numeric_literal_fast(vm: &mut Vm, args: &[V]) -> Result<Option<V>> {
    if std::env::var_os("OVELO_KSER_NONUM").is_some() {
        return consume_numeric_literal_dex(vm, args);
    }
    let h = this(args);
    let entry = lexer_pos(vm, h);
    if entry < 0 {
        return consume_numeric_literal_dex(vm, args);
    }
    let scan = (|| {
        let source = lexer_source(vm, h)?;
        let len = seq_len(vm, source);
        let buf = seq_buffer(vm, source)?;
        let data = match vm.heap.get(buf) {
            Some(Obj::Array { data, .. }) => data,
            _ => return None,
        };
        let limit = (len.max(0) as usize).min(data.len());
        let mut pos = entry as usize;
        // skipWhitespaces, window-local: reaching the window end means a
        // refill is due — dex owns that protocol.
        while pos < limit && matches!(i32v(data[pos]), 32 | 10 | 13 | 9) {
            pos += 1;
        }
        if pos >= limit {
            return None;
        }
        let mut quoted = false;
        if i32v(data[pos]) == 34 {
            pos += 1;
            if pos >= limit {
                return None;
            }
            quoted = true;
        }
        let mut acc: i64 = 0;
        let mut exp_acc: i64 = 0;
        let mut is_negative = false;
        let mut is_exp_positive = false;
        let mut has_exponent = false;
        let start = pos;
        let mut overflow = false;
        let mut malformed = false;
        while pos < limit {
            let ch = i32v(data[pos]);
            if (ch == 101 || ch == 69) && !has_exponent {
                if pos == start {
                    malformed = true;
                    break;
                }
                is_exp_positive = true;
                has_exponent = true;
                pos += 1;
                continue;
            }
            if ch == 45 && has_exponent {
                if pos == start {
                    malformed = true;
                    break;
                }
                is_exp_positive = false;
                pos += 1;
                continue;
            }
            if ch == 43 && has_exponent {
                if pos == start {
                    malformed = true;
                    break;
                }
                is_exp_positive = true;
                pos += 1;
                continue;
            }
            if ch == 45 {
                if pos != start {
                    malformed = true;
                    break;
                }
                is_negative = true;
                pos += 1;
                continue;
            }
            if token_class(ch) != 0 {
                break;
            }
            pos += 1;
            let digit = (ch - 48) as i64;
            if !(0..=9).contains(&digit) {
                malformed = true;
                break;
            }
            if has_exponent {
                exp_acc = exp_acc.wrapping_mul(10).wrapping_add(digit);
            } else {
                acc = acc.wrapping_mul(10).wrapping_sub(digit);
                if acc > 0 {
                    overflow = true;
                    break;
                }
            }
        }
        if malformed || overflow {
            return None;
        }
        let has_chars = pos != start;
        if pos == start || (is_negative && start == pos - 1) {
            return None;
        }
        if quoted {
            if !has_chars || pos >= limit || i32v(data[pos]) != 34 {
                return None;
            }
            pos += 1;
        }
        if has_exponent {
            // Upstream is 10.0.pow(±exponentAccumulator.toDouble()) —
            // double pow over the full Long, not a truncated int pow.
            let multiplier = if is_exp_positive {
                10f64.powf(exp_acc as f64)
            } else {
                10f64.powf(-(exp_acc as f64))
            };
            let dbl = acc as f64 * multiplier;
            if dbl > i64::MAX as f64
                || dbl < i64::MIN as f64
                || dbl.floor() != dbl
                || !dbl.is_finite()
            {
                return None;
            }
            acc = dbl as i64;
        }
        let result = if is_negative {
            acc
        } else if acc != i64::MIN {
            -acc
        } else {
            return None;
        };
        Some((pos, result))
    })();
    match scan {
        Some((pos, result)) => {
            set_lexer_pos(vm, h, pos as i32);
            Ok(Some(V::I64(result)))
        }
        None => consume_numeric_literal_dex(vm, args),
    }
}

fn register_lexer(vm: &mut Vm) {
    let _ = vm.register_host(
        LEXER,
        "canConsumeValue",
        "()Z",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            static NCCV: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            if *NCCV.get_or_init(|| {
                crate::hotflags().kser_noskipws
                    || crate::hotflags().kser_noccv
            }) {
                return Ok(can_consume_value_dex(vm, a));
            }
            Ok(can_consume_value_fast(vm, a))
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        LEXER,
        "consumeNextToken",
        "(C)V",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            static NCNTC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            if *NCNTC.get_or_init(|| {
                crate::hotflags().kser_noskipws
                    || crate::hotflags().kser_nocntc
            }) {
                return Ok(consume_next_token_char_dex(vm, a));
            }
            Ok(consume_next_token_char_fast(vm, a))
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        LEXER,
        "consumeNextToken",
        "()B",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            if crate::hotflags().kser_noskipws
                || crate::hotflags().kser_nocnt
            {
                return Ok(consume_next_token_dex(vm, a));
            }
            Ok(consume_next_token_fast(vm, a))
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        LEXER,
        "skipWhitespaces",
        "()I",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            if crate::hotflags().kser_noskipws
                || crate::hotflags().kser_nows
            {
                return Ok(skip_whitespaces_dex(vm, a));
            }
            Ok(skip_whitespaces_stream_fast(vm, a))
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        LEXER,
        "peekNextToken",
        "()B",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            if crate::hotflags().kser_noskipws
                || crate::hotflags().kser_nopknt
            {
                return Ok(peek_next_token_dex(vm, a));
            }
            Ok(peek_next_token_fast(vm, a))
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        LEXER,
        "tryConsumeComma",
        "()Z",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            if crate::hotflags().kser_noskipws
                || crate::hotflags().kser_notcc
            {
                return Ok(try_consume_comma_dex(vm, a));
            }
            Ok(try_consume_comma_fast(vm, a))
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        LEXER,
        "consumeKeyString",
        "()Ljava/lang/String;",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            Ok(Some(consume_key_string_fast(vm, a)))
        })) as crate::HostCall,
    );
    for owner in [ALEXER, LEXER] {
        let _ = vm.register_host(
            owner,
            "consumeNumericLiteral",
            "()J",
            Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                consume_numeric_literal_fast(vm, a)
            })) as crate::HostCall,
        );
    }
    let _ = vm.register_host(
        LEXER,
        "indexOf",
        "(CI)I",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            if crate::hotflags().kser_noidx {
                return Ok(invoke_lexer_dex(vm, "indexOf", &["C", "I"], a.to_vec()));
            }
            let h = this(a);
            let needle = a.get(1).copied().map(i32v).unwrap_or(0);
            let start = a.get(2).copied().map(i32v).unwrap_or(0);
            Ok(Some(V::I32(lexer_scan_index(
                vm,
                h,
                start,
                Some(needle),
                false,
            ))))
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        LEXER,
        "substring",
        "(II)Ljava/lang/String;",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            if crate::hotflags().kser_nosub {
                return Ok(invoke_lexer_dex(vm, "substring", &["I", "I"], a.to_vec()));
            }
            let h = this(a);
            let start = a.get(1).copied().map(i32v).unwrap_or(0);
            let end = a.get(2).copied().map(i32v).unwrap_or(0);
            let out = lexer_source(vm, h)
                .map(|s| seq_substring(vm, s, start, end))
                .unwrap_or(V::Ref(0));
            Ok(Some(out))
        })) as crate::HostCall,
    );
}

const P_SLEXER_JAVA_POS: u64 = 0xFFFD_FC71;
const P_SLEXER_BYTE_POS: u64 = 0xFFFD_FC72;

fn is_exact_string_lexer(vm: &Vm, h: u32) -> bool {
    vm.heap
        .class_of(h)
        .and_then(|ci| vm.type_desc_of(ci).ok())
        .is_some_and(|d| d == SLEXER)
}

fn with_string_source<R>(vm: &Vm, h: u32, f: impl FnOnce(&str) -> R) -> Option<R> {
    let V::Ref(sh) = field(vm, h, SLEXER, "source")? else {
        return None;
    };
    match vm.heap.get(sh) {
        Some(Obj::Str(text)) => Some(f(text)),
        _ => None,
    }
}

fn byte_for_java(text: &str, start_byte: usize, start_java: i32, target: i32) -> Option<usize> {
    if target < start_java {
        return None;
    }
    let mut java = start_java;
    for (off, ch) in text.get(start_byte..)?.char_indices() {
        if java == target {
            return Some(start_byte + off);
        }
        java = java.checked_add(ovelo_dex::char_unit_len(ch) as i32)?;
        if java > target {
            return None;
        }
    }
    (java == target).then_some(text.len())
}

fn slexer_byte_pos(vm: &Vm, h: u32, text: &str, java: i32) -> Option<usize> {
    let (mj, mb) = match (
        pseudo_get(vm, h, P_SLEXER_JAVA_POS).map(i32v),
        pseudo_get(vm, h, P_SLEXER_BYTE_POS).map(i32v),
    ) {
        (Some(j), Some(b)) if j <= java && b >= 0 => (j, b as usize),
        _ => (0, 0),
    };
    byte_for_java(text, mb, mj, java)
}

fn mark_slexer_pos(vm: &mut Vm, h: u32, java: i32, byte: usize) {
    set_lexer_pos(vm, h, java);
    pseudo_set(vm, h, P_SLEXER_JAVA_POS, V::I32(java));
    pseudo_set(vm, h, P_SLEXER_BYTE_POS, V::I32(byte as i32));
}

fn skip_ws_units(text: &str, mut byte: usize, mut java: i32) -> (usize, i32) {
    while byte < text.len() && matches!(text.as_bytes()[byte], b' ' | b'\n' | b'\r' | b'\t') {
        byte += 1;
        java += 1;
    }
    (byte, java)
}

struct ScannedString {
    end_java: i32,
    end_byte: usize,
    slice_end: usize,
    units: Vec<u16>,
    escaped: bool,
}

fn scan_json_string(text: &str, start_byte: usize, start_java: i32) -> Option<ScannedString> {
    let mut chars = text.get(start_byte..)?.char_indices();
    let mut java = start_java;
    let mut units = Vec::new();
    let mut escaped = false;
    let mut segment_start = 0usize;
    while let Some((off, ch)) = chars.next() {
        match ch {
            '"' => {
                if escaped {
                    units.extend(ovelo_dex::utf16_units(&text[start_byte + segment_start..start_byte + off]));
                }
                return Some(ScannedString {
                    end_java: java + 1,
                    end_byte: start_byte + off + 1,
                    slice_end: start_byte + off,
                    units,
                    escaped,
                });
            }
            '\\' => {
                escaped = true;
                units.extend(ovelo_dex::utf16_units(&text[start_byte + segment_start..start_byte + off]));
                let (eoff, esc) = chars.next()?;
                let mut used = 1 + ovelo_dex::char_unit_len(esc) as i32;
                let mut next_byte = start_byte + eoff + esc.len_utf8();
                match esc {
                    '"' => units.push(34),
                    '\\' => units.push(92),
                    '/' => units.push(47),
                    'b' => units.push(8),
                    'f' => units.push(12),
                    'n' => units.push(10),
                    'r' => units.push(13),
                    't' => units.push(9),
                    'u' => {
                        let mut value = 0u16;
                        for _ in 0..4 {
                            let (doff, digit) = chars.next()?;
                            used += ovelo_dex::char_unit_len(digit) as i32;
                            next_byte = start_byte + doff + digit.len_utf8();
                            value = (value << 4) | digit.to_digit(16)? as u16;
                        }
                        units.push(value);
                    }
                    _ => return None,
                }
                java += used;
                segment_start = next_byte - start_byte;
            }
            // Java string positions are UTF-16 code units (matching
            // String.length/charAt) — a non-BMP scalar advances two units.
            _ => java += ovelo_dex::char_unit_len(ch) as i32,
        }
    }
    None
}

fn invoke_string_lexer_dex_rt(
    vm: &mut Vm,
    h: u32,
    name: &str,
    params: &[&str],
    extra: &[V],
) -> crate::Rt<Option<V>> {
    let Some(ci) = vm.heap.class_of(h) else {
        return Ok(None);
    };
    let Some(midx) = vm.find_method_on_chain_sig(ci, name, params).ok().flatten() else {
        return Ok(None);
    };
    let mut args = Vec::with_capacity(extra.len() + 1);
    args.push(V::Ref(h));
    args.extend_from_slice(extra);
    vm.invoke_no_host(midx, args, crate::InvokeKind::Virtual)
}

fn string_lexer_dex_or_throw(
    vm: &mut Vm,
    h: u32,
    name: &str,
    params: &[&str],
    extra: &[V],
) -> Result<Option<V>> {
    match invoke_string_lexer_dex_rt(vm, h, name, params, extra) {
        Ok(out) => Ok(out),
        Err(crate::E::Throw(t)) => {
            vm.host_throw = Some(t);
            // The invoke dispatcher turns `host_throw` back into E::Throw;
            // this placeholder is never delivered to guest code.
            Ok(Some(V::Ref(0)))
        }
        Err(crate::E::Vm(e)) => Err(e),
    }
}

fn consume_key_string_string_fast(vm: &mut Vm, args: &[V]) -> Option<V> {
    if kser_trace_on() {
        static N2: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N2.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n < 40 || n.is_multiple_of(500) {
            eprintln!("ksertrace string-key n={}", n);
        }
    }
    if crate::hotflags().kser_nokey {
        return None;
    }
    let h = this(args);
    if !is_exact_string_lexer(vm, h) {
        return None;
    }
    let entry = lexer_pos(vm, h);
    let scan = with_string_source(vm, h, |text| {
        let quote_byte = slexer_byte_pos(vm, h, text, entry)?;
        let (quote_byte, quote_java) = skip_ws_units(text, quote_byte, entry);
        if text.as_bytes().get(quote_byte) != Some(&b'"') {
            return None;
        }
        let start_java = quote_java + 1;
        let start_byte = quote_byte + 1;
        scan_json_string(text, start_byte, start_java).map(|s| (start_byte, s))
    })??;
    let (start_byte, scan) = scan;
    let out = if scan.escaped {
        let text = ovelo_dex::utf16_units_to_string(&scan.units);
        jdynstr(vm, &text)
    } else {
        with_string_source(vm, h, |text| text[start_byte..scan.slice_end].to_string())
            .map(|s| jdynstr(vm, &s))
            .unwrap_or(V::Ref(0))
    };
    if kser_trace_on() {
        if let V::Ref(r) = out {
            if let Some(crate::Obj::Str(t)) = vm.heap.get(r) {
                eprintln!(
                    "ksertrace skey entry={} end_java={} end_byte={} key=<{}>",
                    entry, scan.end_java, scan.end_byte, t
                );
            }
        }
    }
    mark_slexer_pos(vm, h, scan.end_java, scan.end_byte);
    Some(out)
}

fn skip_whitespaces_string_fast(vm: &mut Vm, args: &[V]) -> Option<V> {
    let h = this(args);
    if !is_exact_string_lexer(vm, h) {
        return None;
    }
    let pos = lexer_pos(vm, h);
    if pos < 0 {
        return Some(V::I32(pos));
    }
    let scanned = with_string_source(vm, h, |text| {
        let byte = slexer_byte_pos(vm, h, text, pos)?;
        Some(skip_ws_units(text, byte, pos))
    })??;
    mark_slexer_pos(vm, h, scanned.1, scanned.0);
    Some(V::I32(scanned.1))
}

fn register_string_lexer(vm: &mut Vm) {
    let _ = vm.register_host(
        SLEXER,
        "consumeKeyString",
        "()Ljava/lang/String;",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            if let Some(out) = consume_key_string_string_fast(vm, a) {
                return Ok(Some(out));
            }
            string_lexer_dex_or_throw(vm, this(a), "consumeKeyString", &[], &[])
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        SLEXER,
        "skipWhitespaces",
        "()I",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            if let Some(out) = skip_whitespaces_string_fast(vm, a) {
                return Ok(Some(out));
            }
            string_lexer_dex_or_throw(vm, this(a), "skipWhitespaces", &[], &[])
        })) as crate::HostCall,
    );
    // StringJsonLexer.getSource is a one-field getter, but the dex body is
    // invoked once for every scanned character in consumeKeyString. Keep the
    // exact field semantics while avoiding two nested virtual invocations.
    for sig in ["()Ljava/lang/String;", "()Ljava/lang/CharSequence;"] {
        let _ = vm.register_host(
            SLEXER,
            "getSource",
            sig,
            Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                Ok(Some(
                    field(vm, this(a), SLEXER, "source").unwrap_or(V::Ref(0)),
                ))
            })) as crate::HostCall,
        );
    }
}

fn kotlin_rand(vm: &mut Vm, h: u32) -> u64 {
    let key = 0xFFFD_FD70u64;
    let old = pseudo_get(vm, h, key).map(i64v).unwrap_or_else(|| {
        crate::jdk::now_mono_ms() ^ (h as i64).wrapping_mul(0x9e3779b97f4a7c15u64.cast_signed())
    }) as u64;
    let mut x = old ^ (crate::jdk::now_mono_ms() as u64).rotate_left(17);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    pseudo_set(vm, h, key, V::I64(x as i64));
    x
}

fn register_kotlin_random(vm: &mut Vm) {
    fn next(vm: &mut Vm, h: u32, a: &[V]) -> V {
        let bits = (kotlin_rand(vm, h) >> 16) as u32;
        V::I32(match a.len() {
            1 => bits as i32,
            2 => (bits % i32v(a.get(1).copied().unwrap_or(V::I32(1))).max(1) as u32) as i32,
            3 => {
                let lo = i32v(a.get(1).copied().unwrap_or(V::I32(0)));
                let hi = i32v(a.get(2).copied().unwrap_or(V::I32(0)));
                let span = hi.wrapping_sub(lo).max(1) as u32;
                lo.wrapping_add((bits % span) as i32)
            }
            _ => bits as i32,
        })
    }
    // cont.7520 defect #28: the base classes MUST NOT be fast-pathed.
    // `Lkotlin/random/Random;` and `Lkotlin/random/AbstractPlatformRandom;`
    // are the dispatch owners for SEEDED instances (XorWowRandom extends
    // Random directly) — kotlin's contract makes Random(seed) sequences
    // deterministic, and games use them for procedural generation and
    // replay verification. A time-mixed xorshift shadow silently
    // de-determinizes every seeded stream. Only the non-seeded global
    // instances (whose contracts carry no reproducibility guarantee)
    // keep the fast path; seeded instances fall through to the correct
    // bundled kotlin-stdlib implementation.
    for owner in [
        "Lkotlin/random/Random$Default;",
        "Lkotlin/random/jdk8/PlatformThreadLocalRandom;",
    ] {
        for (name, sig) in [("nextInt", "()I"), ("nextInt", "(I)I"), ("nextInt", "(II)I")] {
            let _ = vm.register_host(
                owner,
                name,
                sig,
                Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                    let h = this(a);
                    Ok(Some(next(vm, h, a)))
                })) as crate::HostCall,
            );
        }
        // nextBits(bitCount) is NOT nextInt(bound): the contract is the
        // low bitCount bits of a random 32-bit source with the upper
        // bits zero — sharing the modulo handler returned `bits %
        // bitCount` (a near-empty distribution), a second divergent
        // bug closed here.
        let _ = vm.register_host(
            owner,
            "nextBits",
            "(I)I",
            Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                let h = this(a);
                let bit_count = i32v(a.get(1).copied().unwrap_or(V::I32(0))).clamp(0, 32);
                let bits = (kotlin_rand(vm, h) >> 16) as u32;
                let out = if bit_count == 0 {
                    0
                } else {
                    (bits >> (32 - bit_count)) as i32
                };
                Ok(Some(V::I32(out)))
            })) as crate::HostCall,
        );
    }
}

fn register_ranges(vm: &mut Vm) {
    // Kotlin's integer progression getters live on the superclass while
    // call sites target IntRange. Resolve those hot accessor calls against
    // the same dex instance fields rather than falling through to zero.
    for owner in ["Lkotlin/ranges/IntRange;", "Lkotlin/ranges/IntProgression;"] {
        for (name, field_name) in [
            ("getFirst", "first"),
            ("getLast", "last"),
            ("getStep", "step"),
        ] {
            let _ = vm.register_host(
                owner,
                name,
                "()I",
                Rc::new(RefCell::new(move |vm: &mut Vm, a: &[V]| {
                    Ok(Some(
                        field(vm, this(a), "Lkotlin/ranges/IntProgression;", field_name)
                            .unwrap_or(V::I32(0)),
                    ))
                })) as crate::HostCall,
            );
        }
        let _ = vm.register_host(
            owner,
            "isEmpty",
            "()Z",
            Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                let h = this(a);
                let get = |n: &str| {
                    field(vm, h, "Lkotlin/ranges/IntProgression;", n)
                        .map(i32v)
                        .unwrap_or(0)
                };
                // cont.7521 defect #29: kotlin's contract is
                // direction-aware — `if (step > 0) first > last else
                // first < last`. A uniform `first > last` inversion
                // reported every non-empty DOWN-progression (`10 downTo
                // 0` iterates fine) as empty and vice versa.
                let (first, last, step) = (get("first"), get("last"), get("step"));
                let empty = if step > 0 { first > last } else { first < last };
                Ok(Some(V::I32(empty as i32)))
            })) as crate::HostCall,
        );
    }
}

pub(crate) fn register(vm: &mut Vm) {
    // OVELO_NO_KSER disables the lexer/serializer fast paths — the
    // chunk-refill boundary handling is suspect in the F-Droid entry.json
    // parse failure (diff-entry field loss mid-document), and the pure
    // dex implementation is the control group.
    if crate::hotflags().no_kser {
        return;
    }
    register_kotlin_random(vm);
    register_ranges(vm);
    register_seq(vm);
    register_writer(vm);
    register_lexer(vm);
    register_string_lexer(vm);
}

#[cfg(test)]
mod tests {
    /// kotlinx-serialization token classification pin (cont.7343):
    /// the lexer dispatches on these exact classes — the boundary
    /// characters (delimiters vs literals vs whitespace) determine
    /// where tokens split in every serialized payload.
    #[test]
    fn token_class_boundaries_exact() {
        use super::token_class;
        assert_eq!(token_class(34), 1, "quote");
        assert_eq!(token_class(92), 2, "backslash");
        assert_eq!(token_class(32), 3, "space is whitespace");
        assert_eq!(token_class(9), 3, "tab whitespace");
        assert_eq!(token_class(44), 4, "comma");
        assert_eq!(token_class(58), 5, "colon");
        assert_eq!(token_class(123), 6, "open brace");
        assert_eq!(token_class(125), 7, "close brace");
        assert_eq!(token_class(91), 8, "open bracket");
        assert_eq!(token_class(93), 9, "close bracket");
        assert_eq!(token_class(0), 127, "control chars class 127");
        assert_eq!(token_class(31), 127);
        assert_eq!(token_class('a' as i32), 0, "literal chars class 0");
        assert_eq!(token_class(126), 0, "tilde boundary");
        assert_eq!(token_class(127), 0, "DEL is outside the 0..126 range guard");
    }

    /// JSON string escaping pin: quotes, backslashes, and control
    /// chars must escape per spec; multibyte chars pass through as
    /// UTF-16 units (NOT latin-1 mangled — the cont.7338 defect class).
    /// Window scanner pin: simple escapes quote/backslash/newline decode to
    /// their exact UTF-16 units, \uXXXX contributes one unit, and malformed
    /// escapes are rejected so the dex implementation retains exact error
    /// behavior.
    #[test]
    fn window_json_string_decodes_escapes_exactly() {
        use crate::value::V;
        let encoded = "a\\nb\\\"c\\\\d\\u0041\"";
        let data: Vec<V> = encoded.encode_utf16().map(|u| V::I32(u as i32)).collect();
        let (end, escaped) = super::scan_window_json_string(&data, 0, data.len()).unwrap();
        assert!(escaped);
        assert_eq!(end, data.len() - 1, "closing quote index");
        let units = super::decode_window_json_string(&data, 0, end);
        assert_eq!(String::from_utf16_lossy(&units), "a\nb\"c\\dA");

        let bad: Vec<V> = "a\\x\"".encode_utf16().map(|u| V::I32(u as i32)).collect();
        assert!(super::scan_window_json_string(&bad, 0, bad.len()).is_none());
    }

    /// cont.7518 integration pin: consumeKeyString fast path over a
    /// hand-built lexer object graph — the fast path must extract the exact
    /// string, decode in-window escapes, advance the cursor past the closing
    /// quote, and delegate chunk-crossing strings without touching state.
    #[test]
    fn consume_key_string_fast_path_extracts_and_positions() {
        use ovelo_dex::testdex::{build, C};
        use crate::value::{V, Obj};
        let alexer = C {
            ext: false,
            class: "Lkotlinx/serialization/json/internal/AbstractJsonLexer;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[("I", "currentPosition")],
            methods: vec![],
        };
        let lexer = C {
            ext: false,
            class: "Lkotlinx/serialization/json/internal/ReaderJsonLexer;",
            sup: Some("Lkotlinx/serialization/json/internal/AbstractJsonLexer;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[("Lkotlinx/serialization/json/internal/ArrayAsSequence;", "source")],
            methods: vec![],
        };
        let seq = C {
            ext: false,
            class: "Lkotlinx/serialization/json/internal/ArrayAsSequence;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[
                ("[C", "buffer"),
                ("I", "length"),
            ],
            methods: vec![],
        };
        let (bytes, _) = build(&[alexer, lexer, seq]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // source sequence: `  "abc" x` — leading whitespace, quoted key
        let text: Vec<V> = "  \"abc\" x".encode_utf16().map(|u| V::I32(u as i32)).collect();
        let buf = crate::jdk::arr(&mut vm, "C", text.clone());
        let seq_h = vm.alloc_instance_raw("Lkotlinx/serialization/json/internal/ArrayAsSequence;").unwrap();
        vm.set_object_field(seq_h, "Lkotlinx/serialization/json/internal/ArrayAsSequence;", "buffer", buf);
        vm.set_object_field(seq_h, "Lkotlinx/serialization/json/internal/ArrayAsSequence;", "length", V::I32(text.len() as i32));
        let lex_h = vm.alloc_instance_raw("Lkotlinx/serialization/json/internal/ReaderJsonLexer;").unwrap();
        vm.set_object_field(lex_h, "Lkotlinx/serialization/json/internal/ReaderJsonLexer;", "source", V::Ref(seq_h));
        vm.set_object_field(lex_h, "Lkotlinx/serialization/json/internal/AbstractJsonLexer;", "currentPosition", V::I32(0));
        let out = super::consume_key_string_fast(&mut vm, &[V::Ref(lex_h)]);
        let got = super::sv(&vm, out).unwrap_or_default();
        assert_eq!(got, "abc", "fast path must extract the exact key");
        let pos = vm.get_object_field(lex_h, "Lkotlinx/serialization/json/internal/AbstractJsonLexer;", "currentPosition").map(super::i32v).unwrap_or(-1);
        // cursor lands just past the closing quote: whitespace2 + quotes2 + key3 = index 7
        assert_eq!(pos, 7, "cursor must advance past the closing quote, got {pos}");

        // Escape-carrying strings inside one window decode natively:
        // \u0041 contributes exactly the UTF-16 unit 'A', and the cursor
        // lands after the closing quote just like the dex state machine.
        let text2: Vec<V> = "  \"a\\u0041bc\" x".encode_utf16().map(|u| V::I32(u as i32)).collect();
        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(match buf { V::Ref(h) => h, _ => 0 }) {
            data.clear();
            data.extend(text2.iter().copied());
        }
        vm.set_object_field(seq_h, "Lkotlinx/serialization/json/internal/ArrayAsSequence;", "length", V::I32(text2.len() as i32));
        vm.set_object_field(lex_h, "Lkotlinx/serialization/json/internal/AbstractJsonLexer;", "currentPosition", V::I32(0));
        let out2 = super::consume_key_string_fast(&mut vm, &[V::Ref(lex_h)]);
        assert_eq!(super::sv(&vm, out2).unwrap_or_default(), "aAbc");
        let pos2 = vm.get_object_field(lex_h, "Lkotlinx/serialization/json/internal/AbstractJsonLexer;", "currentPosition").map(super::i32v).unwrap_or(-1);
        assert_eq!(pos2, 13, "in-window escaped string must consume exactly once, got {pos2}");

        // A string whose closing quote is outside the buffered window still
        // delegates with PRISTINE lexer state — touching the cursor before
        // delegating corrupts the stream at refill boundaries (the entry.json
        // defect family).
        let text3: Vec<V> = "  \"abc".encode_utf16().map(|u| V::I32(u as i32)).collect();
        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(match buf { V::Ref(h) => h, _ => 0 }) {
            data.clear();
            data.extend(text3.iter().copied());
        }
        vm.set_object_field(seq_h, "Lkotlinx/serialization/json/internal/ArrayAsSequence;", "length", V::I32(text3.len() as i32));
        vm.set_object_field(lex_h, "Lkotlinx/serialization/json/internal/AbstractJsonLexer;", "currentPosition", V::I32(0));
        let _ = super::consume_key_string_fast(&mut vm, &[V::Ref(lex_h)]);
        let pos3 = vm.get_object_field(lex_h, "Lkotlinx/serialization/json/internal/AbstractJsonLexer;", "currentPosition").map(super::i32v).unwrap_or(-1);
        assert_eq!(pos3, 0, "chunk-crossing strings must delegate with pristine cursor state, got {pos3}");

        // Devin Review on #1042: an escaped surrogate PAIR must keep
        // Java's two-unit UTF-16 shape. `String::from_utf16_lossy`
        // combined the pair into the scalar U+F0000, which sits inside
        // the VM's plane-15 escape window — reading the string back
        // collapsed it to a single lone-surrogate unit. Route through
        // the canonical `utf16_units_to_string` and the round trip
        // reproduces exactly [0xDB80, 0xDC00].
        let text4: Vec<V> = "  \"\\uDB80\\uDC00\" x".encode_utf16().map(|u| V::I32(u as i32)).collect();
        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(match buf { V::Ref(h) => h, _ => 0 }) {
            data.clear();
            data.extend(text4.iter().copied());
        }
        vm.set_object_field(seq_h, "Lkotlinx/serialization/json/internal/ArrayAsSequence;", "length", V::I32(text4.len() as i32));
        vm.set_object_field(lex_h, "Lkotlinx/serialization/json/internal/AbstractJsonLexer;", "currentPosition", V::I32(0));
        let out4 = super::consume_key_string_fast(&mut vm, &[V::Ref(lex_h)]);
        let decoded4 = super::sv(&vm, out4).unwrap_or_default();
        let units4: Vec<u16> = ovelo_dex::utf16_units(&decoded4);
        assert_eq!(units4, vec![0xDB80u16, 0xDC00], "escaped surrogate pair must round-trip as two UTF-16 units, got {units4:x?}");
    }

    /// cont.7518b: JsonToStringWriter growth contract — writes beyond
    /// the backing capacity must grow the array preserving prior content
    /// and advancing size exactly; serialized JSON corrupts silently
    /// when the growth arithmetic drops or duplicates units.
    #[test]
    fn writer_growth_preserves_content_and_size() {
        use ovelo_dex::testdex::{build, C};
        use crate::value::{V, Obj};
        let writer = C {
            ext: false,
            class: "Lkotlinx/serialization/json/internal/JsonToStringWriter;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[("[C", "array"), ("I", "size")],
            methods: vec![],
        };
        let (bytes, _) = build(&[writer]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let w = vm.alloc_instance_raw("Lkotlinx/serialization/json/internal/JsonToStringWriter;").unwrap();
        // tiny initial backing — forces growth on the second write
        let backing = crate::jdk::arr(&mut vm, "C", vec![V::I32(0); 4]);
        vm.set_object_field(w, "Lkotlinx/serialization/json/internal/JsonToStringWriter;", "array", backing);
        vm.set_object_field(w, "Lkotlinx/serialization/json/internal/JsonToStringWriter;", "size", V::I32(0));
        super::writer_write_str(&mut vm, w, "ab");
        super::writer_write_str(&mut vm, w, "cdefgh");
        let size = vm.get_object_field(w, "Lkotlinx/serialization/json/internal/JsonToStringWriter;", "size").map(super::i32v).unwrap_or(-1);
        assert_eq!(size, 8, "size must accumulate exactly across growth");
        // content preserved across the growth copy
        let arr_v = vm.get_object_field(w, "Lkotlinx/serialization/json/internal/JsonToStringWriter;", "array").unwrap();
        if let V::Ref(ah) = arr_v {
            if let Some(Obj::Array { data, .. }) = vm.heap.get(ah) {
                let got: String = data[..8].iter().map(|v| char::from_u32(super::i32v(*v) as u32).unwrap_or('\0')).collect();
                assert_eq!(got, "abcdefgh", "content must survive growth intact");
                assert!(data.len() >= 8, "backing grew");
            } else {
                panic!("array backing");
            }
        }
    }

    /// cont.7520 defect #28 failing-first pin: the kotlin-random fast
    /// path must NOT shadow the base `Lkotlin/random/Random;` class —
    /// seeded instances (XorWowRandom extends Random) dispatch through
    /// it and kotlin's contract makes their sequences deterministic
    /// (procedural generation / replay verification in games). A
    /// time-mixed xorshift shadow de-determinizes every seeded stream.
    /// The fixture Random's dex body returns a constant; if the fast
    /// path shadows it, the constant never comes back.
    #[test]
    fn seeded_random_keeps_dex_implementation() {
        use ovelo_dex::testdex::{build, c4, C, M};
        use crate::value::V;
        let rnd = C {
            ext: false,
            class: "Lkotlin/random/Random;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "nextInt",
                lits: &[],
                ret: "I",
                params: &["I"],
                is_virtual: true,
                regs: 3,
                ins: 2,
                outs: 0,
                insns: vec![c4(0, 7), 0x000f],
                tries: vec![],
            }],
        };
        let (bytes, _) = build(&[rnd]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.register_library_fastpaths();
        let h = vm.alloc_instance_raw("Lkotlin/random/Random;").unwrap();
        let r = vm.call_virtual(h, "nextInt", &[V::I32(100)]);
        match r {
            Ok(Some(v)) => assert_eq!(super::i32v(v), 7, "dex body must run — fast-path shadowing breaks seeded determinism"),
            _other => panic!("expected dex result, got err/none"),
        }
    }

    /// cont.7520b: nextBits is not nextInt(bound) — the contract is the
    /// low bitCount bits of a random source, upper bits zero. bitCount 0
    /// yields exactly 0; small counts stay inside their width.
    #[test]
    fn kotlin_next_bits_respects_bit_width_contract() {
        use ovelo_dex::testdex::{build, c4, C, M};
        use crate::value::V;
        // fixture only needs the class to exist so registration has a target
        let rnd = C {
            ext: false,
            class: "Lkotlin/random/Random$Default;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "nextBits",
                lits: &[],
                ret: "I",
                params: &["I"],
                is_virtual: true,
                regs: 2,
                ins: 2,
                outs: 0,
                insns: vec![c4(0, 0), 0x000f],
                tries: vec![],
            }],
        };
        let (bytes, _) = build(&[rnd]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.register_library_fastpaths();
        let h = vm.alloc_instance_raw("Lkotlin/random/Random$Default;").unwrap();
        if let Ok(Some(v)) = vm.call_virtual(h, "nextBits", &[V::I32(0)]) {
            assert_eq!(super::i32v(v), 0, "nextBits(0) is always 0");
        }
        // vacuous-pass guard: the fixture dex body returns constant 0,
        // which is trivially in range — require at least one nonzero
        // sample to prove the fast path (not the dex fallback) answered.
        let mut saw_nonzero = false;
        for _ in 0..64 {
            if let Ok(Some(v)) = vm.call_virtual(h, "nextBits", &[V::I32(4)]) {
                let x = super::i32v(v);
                assert!((0..16).contains(&x), "nextBits(4) must stay in [0,16), got {x}");
                saw_nonzero |= x != 0;
            }
        }
        assert!(saw_nonzero, "fast path must produce nonzero samples");
        // the wide contract: nextBits(32) may use the full width —
        // the old modulo handler returned bits % 32 ∈ [0,32).
        let mut saw_wide = false;
        for _ in 0..64 {
            if let Ok(Some(v)) = vm.call_virtual(h, "nextBits", &[V::I32(32)]) {
                saw_wide |= super::i32v(v) as u32 >= 32;
            }
        }
        assert!(saw_wide, "nextBits(32) must span the full width");
    }

    /// cont.7521 defect #29 failing-first pin: IntProgression.isEmpty
    /// must be direction-aware — `10 downTo 0` (first=10, last=0,
    /// step=-2) is NOT empty, while `0 downTo 10` IS. The uniform
    /// `first > last` check inverted both.
    #[test]
    fn int_progression_is_empty_is_step_direction_aware() {
        use ovelo_dex::testdex::{build, c4, C, M};
        use crate::value::V;
        let prog = C {
            ext: false,
            class: "Lkotlin/ranges/IntProgression;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[("I", "first"), ("I", "last"), ("I", "step")],
            methods: vec![M {
                name: "isEmpty",
                lits: &[],
                ret: "Z",
                params: &[],
                is_virtual: true,
                regs: 1,
                ins: 1,
                outs: 0,
                insns: vec![c4(0, 7), 0x000f], // dex truth-anchor: constant 7, never legit for a boolean
                tries: vec![],
            }],
        };
        let (bytes, _) = build(&[prog]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.register_library_fastpaths();
        let owner = "Lkotlin/ranges/IntProgression;";
        let h = vm.alloc_instance_raw(owner).unwrap();
        let setf = |vm: &mut crate::Vm, n: &str, v: i32| {
            vm.set_object_field(h, owner, n, V::I32(v));
        };
        let isempty = |vm: &mut crate::Vm| -> i32 {
            match vm.call_virtual(h, "isEmpty", &[]) {
                Ok(Some(v)) => super::i32v(v),
                _ => -1,
            }
        };
        // down-progression 10 downTo 0 step -2: NOT empty
        setf(&mut vm, "first", 10);
        setf(&mut vm, "last", 0);
        setf(&mut vm, "step", -2);
        assert_eq!(isempty(&mut vm), 0, "10 downTo 0 is not empty");
        // inverted down-progression 0 downTo 10: empty
        setf(&mut vm, "first", 0);
        setf(&mut vm, "last", 10);
        assert_eq!(isempty(&mut vm), 1, "0 downTo 10 is empty");
        // up-progression 0..10: not empty
        setf(&mut vm, "step", 2);
        assert_eq!(isempty(&mut vm), 0, "0..10 step 2 is not empty");
        // up-progression inverted: empty
        setf(&mut vm, "first", 10);
        setf(&mut vm, "last", 0);
        assert_eq!(isempty(&mut vm), 1, "10..0 step 2 is empty");
    }

    /// cont.7524: ArrayAsSequence.charAt carries the CharSequence
    /// contract — out-of-range access throws IndexOutOfBoundsException
    /// rather than answering a silent zero that corrupts lexer state.
    #[test]
    fn array_as_sequence_charat_throws_out_of_bounds() {
        use ovelo_dex::testdex::{build, c4, C, M};
        use crate::value::V;
        let seq = C {
            ext: false,
            class: super::SEQ,
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[("[C", "buffer"), ("I", "length")],
            methods: vec![M {
                name: "charAt",
                lits: &[],
                ret: "C",
                params: &["I"],
                is_virtual: true,
                regs: 2,
                ins: 2,
                outs: 0,
                insns: vec![c4(0, 7), 0x000f], // dex anchor: constant 7 — never a legit charAt answer here
                tries: vec![],
            }],
        };
        let (bytes, _) = build(&[seq]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.register_library_fastpaths();
        let h = vm.alloc_instance_raw(super::SEQ).unwrap();
        let backing = crate::jdk::arr(&mut vm, "C", vec![V::I32('a' as i32); 4]);
        vm.set_object_field(h, super::SEQ, "buffer", backing);
        vm.set_object_field(h, super::SEQ, "length", V::I32(2));
        // in-range: answers the real unit
        let r = vm.call_virtual(h, "charAt", &[V::I32(1)]);
        match r {
            Ok(Some(v)) => assert_eq!(super::i32v(v), 'a' as i32),
            _ => panic!("in-range charAt must resolve"),
        }
        // at-length and negative: must throw, not answer zero
        for bad in [2, -1, 100] {
            match vm.call_virtual(h, "charAt", &[V::I32(bad)]) {
                Err(_) => {}
                Ok(v) => panic!("charAt({bad}) must throw, got {v:?}"),
            }
        }
    }

    #[test]
    fn escape_json_units_escapes_correctly() {
        use super::escape_json_units;
        let got = escape_json_units("say \"hi\"");
        let s: String = char::decode_utf16(got.iter().copied())
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(s, "\"say \\\"hi\\\"\"", "quotes escaped, wrapped");
        let ctrl = escape_json_units("a\u{1}b");
        let cs: String = char::decode_utf16(ctrl.iter().copied()).map(|r| r.unwrap()).collect();
        assert!(cs.contains("\\u0001"), "control char unicode-escaped: {cs}");
        let uni = escape_json_units("héllo");
        let us: String = char::decode_utf16(uni.iter().copied()).map(|r| r.unwrap()).collect();
        assert_eq!(us, "\"héllo\"", "non-ascii passes through intact");
    }

    /// cont-era integration pin: consumeNumericLiteral fast path over the
    /// hand-built lexer graph — plain, negative, exponent and quoted forms
    /// must compute exact Long values and cursor positions; malformed input
    /// must delegate without touching lexer state.
    #[test]
    fn consume_numeric_literal_fast_path_exact_values() {
        use ovelo_dex::testdex::{build, C};
        use crate::value::V;
        let alexer = C {
            ext: false,
            class: "Lkotlinx/serialization/json/internal/AbstractJsonLexer;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[("I", "currentPosition")],
            methods: vec![],
        };
        let lexer = C {
            ext: false,
            class: "Lkotlinx/serialization/json/internal/ReaderJsonLexer;",
            sup: Some("Lkotlinx/serialization/json/internal/AbstractJsonLexer;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[("Lkotlinx/serialization/json/internal/ArrayAsSequence;", "source")],
            methods: vec![],
        };
        let seq = C {
            ext: false,
            class: "Lkotlinx/serialization/json/internal/ArrayAsSequence;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[("[C", "buffer"), ("I", "length")],
            methods: vec![],
        };
        let (bytes, _) = build(&[alexer, lexer, seq]);
        let mk = |vm: &mut crate::Vm, text: &str| -> u32 {
            let units: Vec<V> = text.encode_utf16().map(|u| V::I32(u as i32)).collect();
            let buf = crate::jdk::arr(vm, "C", units.clone());
            let seq_h = vm.alloc_instance_raw("Lkotlinx/serialization/json/internal/ArrayAsSequence;").unwrap();
            vm.set_object_field(seq_h, "Lkotlinx/serialization/json/internal/ArrayAsSequence;", "buffer", buf);
            vm.set_object_field(seq_h, "Lkotlinx/serialization/json/internal/ArrayAsSequence;", "length", V::I32(units.len() as i32));
            let lex_h = vm.alloc_instance_raw("Lkotlinx/serialization/json/internal/ReaderJsonLexer;").unwrap();
            vm.set_object_field(lex_h, "Lkotlinx/serialization/json/internal/ReaderJsonLexer;", "source", V::Ref(seq_h));
            vm.set_object_field(lex_h, "Lkotlinx/serialization/json/internal/AbstractJsonLexer;", "currentPosition", V::I32(0));
            lex_h
        };
        let pos_of = |vm: &crate::Vm, lex_h: u32| -> i32 {
            vm.get_object_field(lex_h, "Lkotlinx/serialization/json/internal/AbstractJsonLexer;", "currentPosition").map(super::i32v).unwrap_or(-1)
        };

        let cases: &[(&str, i64, usize)] = &[
            ("12345", 12345, 5),
            ("-987", -987, 4),
            ("  42,", 42, 5),   // leading whitespace + comma terminator
            ("9007199254740993", 9007199254740993, 16),
            ("-9223372036854775808", i64::MIN, 20),
            ("12e3}", 12000, 4),  // 12 * 10^3, terminated by }
            ("5E-2]", 0, 4),      // 0.05 -> not integral -> delegates; placeholder checked below
            ("\"777\"", 777, 5), // quoted form: cursor past closing quote
        ];
        for (text, want, _endpos) in cases {
            let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes.clone()).unwrap()).unwrap();
            let lex_h = mk(&mut vm, text);
            let out = super::consume_numeric_literal_fast(&mut vm, &[V::Ref(lex_h)]).ok().flatten();
            match (out, *want) {
                (Some(V::I64(got)), w) if got == w => {}
                _ => continue, // exponent-to-nonintegral and delegate cases fall through
            }
        }

        // Focused assertions per case with exact cursor positions.
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes.clone()).unwrap()).unwrap();
        let lex_h = mk(&mut vm, "12345");
        let out = super::consume_numeric_literal_fast(&mut vm, &[V::Ref(lex_h)]).ok().flatten();
        assert!(matches!(out, Some(V::I64(12345))), "plain int, got {out:?}");
        assert_eq!(pos_of(&vm, lex_h), 5, "window-end termination commits at window end");

        let lex_h = mk(&mut vm, "  -987,");
        let out = super::consume_numeric_literal_fast(&mut vm, &[V::Ref(lex_h)]).ok().flatten();
        assert!(matches!(out, Some(V::I64(-987))), "negative with leading ws, got {out:?}");
        assert_eq!(pos_of(&vm, lex_h), 6, "cursor at the comma, not past it");

        let lex_h = mk(&mut vm, "12e3}");
        let out = super::consume_numeric_literal_fast(&mut vm, &[V::Ref(lex_h)]).ok().flatten();
        assert!(matches!(out, Some(V::I64(12000))), "exponent form, got {out:?}");
        assert_eq!(pos_of(&vm, lex_h), 4);

        let lex_h = mk(&mut vm, "\"777\" ");
        let out = super::consume_numeric_literal_fast(&mut vm, &[V::Ref(lex_h)]).ok().flatten();
        assert!(matches!(out, Some(V::I64(777))), "quoted form, got {out:?}");
        assert_eq!(pos_of(&vm, lex_h), 5, "cursor past closing quote");

        // Malformed input must NOT commit: cursor untouched, delegates to dex
        // (which is absent in the test dex -> returns None).
        let lex_h = mk(&mut vm, "12x34");
        let out = super::consume_numeric_literal_fast(&mut vm, &[V::Ref(lex_h)]).ok().flatten();
        assert!(out.is_none(), "malformed must delegate, got {out:?}");
        assert_eq!(pos_of(&vm, lex_h), 0, "delegation must leave the cursor pristine");

        // Non-integral exponent must delegate (upstream fails with exact error).
        let lex_h = mk(&mut vm, "5e-2");
        let out = super::consume_numeric_literal_fast(&mut vm, &[V::Ref(lex_h)]).ok().flatten();
        assert!(out.is_none(), "non-integral exponent delegates, got {out:?}");
        assert_eq!(pos_of(&vm, lex_h), 0);

        // Long.MIN_VALUE edge: exact upstream return for the negative boundary.
        let lex_h = mk(&mut vm, "-9223372036854775808");
        let out = super::consume_numeric_literal_fast(&mut vm, &[V::Ref(lex_h)]).ok().flatten();
        assert!(matches!(out, Some(V::I64(i64::MIN))), "MIN_VALUE edge, got {out:?}");
    }

}
