//! AOT tier-2 census analysis: classify every method in a real app's
//! dex files by what blocks compilation, and disassemble the hottest
//! interpreted methods from a runtime census. Data input for the
//! tier-2 scoping decision (which callback families are worth building).
//!
//! usage: cargo test -p ovelo-dex --test census -- --ignored --nocapture
//! expects dex files extracted under /tmp/feeder-dex (or CENSUS_DEX_DIR).

use ovelo_dex::{decode_all, DexFile};

// category bits
const INVOKE: u32 = 0x1;
const ALLOC: u32 = 0x2; // new-instance/new-array/filled-new-array
const TRYCATCH: u32 = 0x4;
const FLOAT: u32 = 0x8;
const FIELD: u32 = 0x10; // iget/iput/sget/sput family
const ARRAY: u32 = 0x20; // aget/aput/array-length
const CAST: u32 = 0x40; // check-cast/instance-of
const STRCONST: u32 = 0x80; // const-string*/const-class
const SWITCHFILL: u32 = 0x100; // switches + fill-array-data
const MONITOR: u32 = 0x200; // monitor-enter/exit + throw
const OTHER: u32 = 0x400;

fn classify_op(op: u8) -> u32 {
    match op {
        0x6e..=0x72 | 0x74..=0x78 => INVOKE,
        0x22..=0x25 => ALLOC,
        0x2d..=0x30 => FLOAT,                        // float/double cmps
        0xa6..=0xbb => FLOAT,                        // float/double binops
        0x82 | 0x83 | 0x85..=0x8c => FLOAT,          // float conversions
        0x52..=0x6d => FIELD,                        // all iget/iput/sget/sput
        0x44..=0x51 | 0x21 => ARRAY,                 // aget/aput family + array-length
        0x1f | 0x20 => CAST,
        0x1a..=0x1c => STRCONST,
        0x2b | 0x2c | 0x26 => SWITCHFILL,
        0x1d | 0x1e | 0x27 => MONITOR,
        // whitelisted tier-1 or benign
        0x00..=0x19 | 0x28..=0x2a | 0x31 | 0x32..=0x3d | 0x7b..=0x81 | 0x84 | 0x8d..=0x8f
        | 0x90..=0xa5 | 0xb0..=0xc5 | 0xd0..=0xe2 => 0,
        _ => OTHER,
    }
}

fn int_typed_desc(desc: &str) -> bool {
    !matches!(desc, "F" | "D")
}

fn int_typed_signature(dex: &DexFile, method_idx: u32) -> bool {
    let Ok(mid) = dex.method(method_idx) else { return false };
    let Ok(proto) = dex.proto(mid.proto_idx.into()) else { return false };
    if !int_typed_desc(&dex.type_descriptor(proto.return_type_idx).unwrap_or_default()) {
        return false;
    }
    dex.proto_params(proto).unwrap_or_default().iter().all(|t| {
        int_typed_desc(&dex.type_descriptor(*t as u32).unwrap_or_default())
    })
}

fn classify_method(dex: &DexFile, code_off: u32) -> Option<(u32, usize)> {
    let code = dex.code_item(code_off).ok()??;
    let mut mask = if code.tries.is_empty() { 0 } else { TRYCATCH };
    let table = decode_all(&code.insns).ok()?;
    for ins in &table {
        if !ins.is_payload() {
            mask |= classify_op(ins.opcode);
        }
    }
    Some((mask, table.len()))
}

fn mask_str(mask: u32) -> String {
    let mut s = String::new();
    for (bit, name) in [
        (INVOKE, "invoke"),
        (ALLOC, "alloc"),
        (TRYCATCH, "try"),
        (FLOAT, "float"),
        (FIELD, "field"),
        (ARRAY, "array"),
        (CAST, "cast"),
        (STRCONST, "strconst"),
        (SWITCHFILL, "switch"),
        (MONITOR, "monitor"),
        (OTHER, "other"),
    ] {
        if mask & bit != 0 {
            if !s.is_empty() {
                s.push('+');
            }
            s.push_str(name);
        }
    }
    if s.is_empty() {
        s.push_str("TIER1-OK");
    }
    s
}

#[test]
#[ignore]
fn census_analysis() {
    let dir = std::env::var("CENSUS_DEX_DIR").unwrap_or_else(|_| "/tmp/feeder-dex".into());
    let mut dexes = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("dex dir") {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|e| e == "dex") {
            dexes.push(DexFile::open(std::fs::read(&p).unwrap()).unwrap());
        }
    }
    assert!(!dexes.is_empty(), "no dex files in {dir}");

    // ---- whole-dex static census ----
    let mut total = 0usize;
    let mut compiled_today = 0usize;
    let mut leaf_tier2 = 0usize; // ONLY field/array blockers, nothing else
    let mut invoke_only = 0usize;
    let mut invoke_field = 0usize;
    let mut invoke_field_array = 0usize;
    let mut invoke_field_array_str = 0usize;
    let mut invoke_only_sig_ok = 0usize;
    let mut tier1_sig_ok = 0usize;
    let mut cat_counts = [0usize; 11];
    let mut combo_counts: std::collections::HashMap<String, usize> = Default::default();
    for dex in &dexes {
        for (_cidx, em) in dex.methods().unwrap() {
            if em.code_off == 0 {
                continue;
            }
            total += 1;
            let Some((mask, _len)) = classify_method(dex, em.code_off) else {
                continue;
            };
            let sig_ok = int_typed_signature(dex, em.method_idx);
            if mask == 0 {
                compiled_today += 1;
                if sig_ok { tier1_sig_ok += 1; }
            }
            if mask & !INVOKE == 0 {
                invoke_only += 1;
                if sig_ok { invoke_only_sig_ok += 1; }
            }
            if mask & !(INVOKE | FIELD) == 0 {
                invoke_field += 1;
            }
            if mask & !(INVOKE | FIELD | ARRAY) == 0 {
                invoke_field_array += 1;
            }
            if mask & !(INVOKE | FIELD | ARRAY | STRCONST) == 0 {
                invoke_field_array_str += 1;
            }
            // leaf tier-2: field/array present allowed, but no invoke/alloc/try/float/cast/strconst/switch/monitor/other
            if mask & !(FIELD | ARRAY) == 0 {
                leaf_tier2 += 1;
            }
            for (i, bit) in [INVOKE, ALLOC, TRYCATCH, FLOAT, FIELD, ARRAY, CAST, STRCONST, SWITCHFILL, MONITOR, OTHER].iter().enumerate() {
                if mask & bit != 0 {
                    cat_counts[i] += 1;
                }
            }
            *combo_counts.entry(mask_str(mask)).or_default() += 1;
        }
    }
    println!("== static census over {total} methods with code ==");
    println!("tier-1 opcode-clean today: {compiled_today} ({:.1}%)", compiled_today as f64 / total as f64 * 100.0);
    println!("tier-1 opcode+signature compilable today: {tier1_sig_ok} ({:.1}%)", tier1_sig_ok as f64 / total as f64 * 100.0);
    println!("tier-2a invoke-only candidates: {invoke_only} ({:.1}%), signature-ok {invoke_only_sig_ok} ({:.1}%)", invoke_only as f64 / total as f64 * 100.0, invoke_only_sig_ok as f64 / total as f64 * 100.0);
    println!("tier-2 invoke+field candidates: {invoke_field} ({:.1}%)", invoke_field as f64 / total as f64 * 100.0);
    println!("tier-2 invoke+field+array candidates: {invoke_field_array} ({:.1}%)", invoke_field_array as f64 / total as f64 * 100.0);
    println!("tier-2 invoke+field+array+strconst candidates: {invoke_field_array_str} ({:.1}%)", invoke_field_array_str as f64 / total as f64 * 100.0);
    println!("leaf tier-2 candidates (only field/array blockers): {leaf_tier2} ({:.1}%)", leaf_tier2 as f64 / total as f64 * 100.0);
    for (i, name) in ["invoke", "alloc", "try", "float", "field", "array", "cast", "strconst", "switch", "monitor", "other"].iter().enumerate() {
        println!("  {name:>9}: {:>6} ({:.1}%)", cat_counts[i], cat_counts[i] as f64 / total as f64 * 100.0);
    }
    let mut combos: Vec<_> = combo_counts.into_iter().collect();
    combos.sort_by_key(|e| std::cmp::Reverse(e.1));
    println!("== top category combinations ==");
    for (combo, n) in combos.iter().take(15) {
        println!("  {n:>6}  {combo}");
    }

    // ---- top-missed hot methods from the runtime census ----
    let targets: &[(&str, &str)] = &[
        ("Lry2;", "h(Ljava/lang/Object;Ljava/lang/Object;)Z"),
        ("Loc7;", "f()J"),
        ("Luu0;", "j()I"),
        ("Lc71;", "getContext()Li81;"),
        ("Llc6;", "b()Ljava/lang/Object;"),
        ("Lf44;", "g(Ljava/lang/Object;)Ljava/lang/Object;"),
        ("Luu0;", "m()I"),
        ("Lhz6;", "c(I)Z"),
        ("Lzv6;", "h()Luv6;"),
        ("Lf44;", "c(Ljava/lang/Object;)Z"),
        ("Ltw2;", "b(I)Ljava/lang/Object;"),
        ("Lwk;", "u0([Ljava/lang/Object;ILjava/lang/Object;I)V"),
        ("Lwk;", "x0([JJ)V"),
        ("Lgk;", "isEmpty()Z"),
    ];
    println!("== hot-method composition ==");
    for dex in &dexes {
        for (cidx, em) in dex.methods().unwrap() {
            if em.code_off == 0 {
                continue;
            }
            let cdesc = dex.type_descriptor(cidx).unwrap_or_default();
            let mid = dex.method(em.method_idx).unwrap();
            let mname = dex.string(mid.name_idx).unwrap_or_default();
            let proto = dex.proto(mid.proto_idx.into()).unwrap();
            let ret = dex.type_descriptor(proto.return_type_idx).unwrap_or_default();
            let params: Vec<String> = dex
                .proto_params(proto)
                .unwrap_or_default()
                .iter()
                .map(|t| dex.type_descriptor(*t as u32).unwrap_or_default())
                .collect();
            let sig = format!("{mname}({}){ret}", params.concat());
            if targets.iter().any(|(c, s)| *c == cdesc && *s == sig) {
                let (mask, len) = classify_method(dex, em.code_off).unwrap();
                let code = dex.code_item(em.code_off).unwrap().unwrap();
                let table = decode_all(&code.insns).unwrap();
                let ops: Vec<String> = table.iter().filter(|i| !i.is_payload()).map(|i| format!("{:#04x}", i.opcode)).collect();
                println!("{cdesc}.{sig} len={len} categories={} tries={}", mask_str(mask), code.tries.len());
                println!("    ops: {}", ops.join(" "));
            }
        }
    }
}

#[test]
#[ignore]
fn invoke_kind_census() {
    let dir = std::env::var("CENSUS_DEX_DIR").unwrap_or_else(|_| "/tmp/feeder-dex".into());
    let mut dexes = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("dex dir") {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|e| e == "dex") {
            dexes.push(DexFile::open(std::fs::read(&p).unwrap()).unwrap());
        }
    }
    assert!(!dexes.is_empty(), "no dex files in {dir}");

    let names = [
        "invoke-virtual",
        "invoke-super",
        "invoke-direct",
        "invoke-static",
        "invoke-interface",
    ];
    let dynamic_names = [
        "invoke-custom",
        "invoke-custom/range",
        "invoke-polymorphic",
        "invoke-polymorphic/range",
        "const-method-handle",
        "const-method-type",
    ];
    let mut kind_counts = [0usize; 5];
    let mut kind_methods = [0usize; 5];
    let mut dynamic_counts = [0usize; 6];
    let mut dynamic_methods = [0usize; 6];
    let mut instructions = 0usize;
    let mut methods = 0usize;
    let mut per_dex = Vec::new();
    for (dex_i, dex) in dexes.iter().enumerate() {
        let mut local = [0usize; 11];
        for (_cidx, em) in dex.methods().unwrap() {
            if em.code_off == 0 {
                continue;
            }
            let Some(code) = dex.code_item(em.code_off).unwrap() else {
                continue;
            };
            let Ok(table) = decode_all(&code.insns) else {
                continue;
            };
            methods += 1;
            let mut seen = [false; 11];
            for ins in &table {
                if ins.is_payload() {
                    continue;
                }
                instructions += 1;
                let slot = match ins.opcode {
                    0x6e | 0x74 => 0,
                    0x6f | 0x75 => 1,
                    0x70 | 0x76 => 2,
                    0x71 | 0x77 => 3,
                    0x72 | 0x78 => 4,
                    0xfa..=0xff => 5 + usize::from(ins.opcode - 0xfa),
                    _ => continue,
                };
                if slot < 5 {
                    kind_counts[slot] += 1;
                    seen[slot] = true;
                } else {
                    dynamic_counts[slot - 5] += 1;
                    seen[slot] = true;
                }
                local[slot] += 1;
            }
            for (i, hit) in seen.iter().enumerate() {
                if *hit {
                    if i < 5 {
                        kind_methods[i] += 1;
                    } else {
                        dynamic_methods[i - 5] += 1;
                    }
                }
            }
        }
        if local.iter().any(|n| *n != 0) {
            per_dex.push((dex_i + 1, local));
        }
    }

    println!("== invoke-kind census over {methods} methods / {instructions} executable instructions ==");
    for (i, name) in names.iter().enumerate() {
        println!(
            "  {name:>20}: {:>7} insns ({:>5.1}% of all), in {:>6} methods",
            kind_counts[i],
            kind_counts[i] as f64 / instructions as f64 * 100.0,
            kind_methods[i]
        );
    }
    println!("== dynamic invoke/method-handle opcodes ==");
    for (i, name) in dynamic_names.iter().enumerate() {
        println!(
            "  {name:>20}: {:>7} insns ({:>5.3}% of all), in {:>6} methods",
            dynamic_counts[i],
            dynamic_counts[i] as f64 / instructions as f64 * 100.0,
            dynamic_methods[i]
        );
    }
    println!("== per-dex totals (virtual,super,direct,static,interface,custom,custom/range,polymorphic,polymorphic/range,mhandle,mtype) ==");
    for (dex_i, local) in per_dex {
        println!("  classes{dex_i}.dex: {:?}", local);
    }
}

#[test]
#[ignore]
fn invoke_owner_shape_census() {
    let dir = std::env::var("CENSUS_DEX_DIR").unwrap_or_else(|_| "/tmp/feeder-dex".into());
    let mut dexes = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("dex dir") {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|e| e == "dex") {
            dexes.push(DexFile::open(std::fs::read(&p).unwrap()).unwrap());
        }
    }
    assert!(!dexes.is_empty(), "no dex files in {dir}");

    fn family(owner: &str) -> &'static str {
        if owner.starts_with("Ljava/") || owner.starts_with("Ljavax/") {
            "java/javax"
        } else if owner.starts_with("Landroid/") || owner.starts_with("Landroidx/") {
            "android/androidx"
        } else if owner.starts_with("Lkotlin/") || owner.starts_with("Lkotlinx/") {
            "kotlin/kotlinx"
        } else if owner.starts_with("Lorg/") || owner.starts_with("Lcom/google/") {
            "org+com.google"
        } else if owner.starts_with("Lokhttp3/") || owner.starts_with("Lretrofit2/") {
            "okhttp/retrofit"
        } else if owner.starts_with("Lio/") || owner.starts_with("Lcom/squareup/") {
            "io+squareup"
        } else {
            "app/other"
        }
    }
    fn filtered(owner: &str) -> bool {
        owner.starts_with("Ljava/")
            || owner.starts_with("Ljavax/")
            || owner.starts_with("Landroid/")
            || owner.starts_with("Landroidx/")
            || owner.starts_with("Lkotlin/coroutines/")
            || owner.starts_with("Lkotlin/random/")
            || owner.starts_with("Lkotlinx/")
            || owner.starts_with("Lj$/")
            || owner.starts_with("Lorg/bouncycastle/")
            || owner.starts_with("Lorg/koin/")
            || owner.starts_with("Lio/ktor/")
            || owner.starts_with("Lorg/json/")
            || owner.starts_with("Lorg/apache/")
            || owner.starts_with("Lorg/w3c/")
            || owner.starts_with("Lorg/xml/")
            || owner.starts_with("Lorg/xmlpull/")
            || owner.starts_with("Lorg/chromium/")
            || owner.starts_with("Lorg/conscrypt/")
            || owner.starts_with("Ldalvik/")
            || owner.starts_with("Lsun/")
            || owner.starts_with("Lokhttp3/")
            || owner.starts_with("Lokio/")
            || owner.starts_with("Lgofeedandroid/")
            || owner.starts_with("Ljunit/")
            || owner.starts_with("Lcoil3/")
            || owner.starts_with("Lcom/android/")
            || owner.starts_with("Lcom/sun/")
            || owner.starts_with("Lcom/google/android/")
            || owner.starts_with("Lorg/fdroid/")
            || owner.starts_with("Lorg/ietf/")
            || owner.starts_with("Lorg/jsoup/")
    }

    let kind_names = ["virtual", "super", "direct", "static", "interface"];
    let mut insn = [0usize; 5];
    let mut filtered_insn = [0usize; 5];
    let mut family_insn: std::collections::HashMap<&'static str, [usize; 5]> = Default::default();
    let mut direct_names: std::collections::HashMap<String, usize> = Default::default();
    let mut static_names: std::collections::HashMap<String, usize> = Default::default();
    let mut unique: std::collections::HashMap<(String, String, u8), usize> = Default::default();
    let mut direct_ctor = [0usize; 2];
    let mut direct_nonctor = [0usize; 2];
    for dex in &dexes {
        for (_cidx, em) in dex.methods().unwrap() {
            if em.code_off == 0 { continue }
            let Ok(Some(code)) = dex.code_item(em.code_off) else { continue };
            let Ok(table) = decode_all(&code.insns) else { continue };
            for ins in table.iter().filter(|i| !i.is_payload()) {
                let slot = match ins.opcode {
                    0x6e | 0x74 => 0,
                    0x6f | 0x75 => 1,
                    0x70 | 0x76 => 2,
                    0x71 | 0x77 => 3,
                    0x72 | 0x78 => 4,
                    _ => continue,
                };
                let Some(midx) = ins.idx else { continue };
                let Ok(mid) = dex.method(midx) else { continue };
                let owner = dex.type_descriptor(mid.class_idx.into()).unwrap_or_default();
                let name = dex.string(mid.name_idx).unwrap_or_default();
                insn[slot] += 1;
                if filtered(&owner) { filtered_insn[slot] += 1; }
                family_insn.entry(family(&owner)).or_default()[slot] += 1;
                *unique.entry((owner.clone(), name.clone(), slot as u8)).or_default() += 1;
                if slot == 2 {
                    *direct_names.entry(format!("{owner}.{name}")).or_default() += 1;
                    let fi = usize::from(filtered(&owner));
                    if name == "<init>" || name == "<clinit>" { direct_ctor[fi] += 1; } else { direct_nonctor[fi] += 1; }
                }
                if slot == 3 {
                    *static_names.entry(format!("{owner}.{name}")).or_default() += 1;
                }
            }
        }
    }
    println!("== declared-owner shape census ==");
    println!("kind: total / owner-filtered / unfiltered");
    for i in 0..5 {
        println!("  {:>9}: {} / {} / {}", kind_names[i], insn[i], filtered_insn[i], insn[i] - filtered_insn[i]);
    }
    println!("== family x kind matrix (v,super,direct,static,interface) ==");
    let mut rows: Vec<_> = family_insn.into_iter().collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.1.iter().sum::<usize>()));
    for (fam, row) in rows {
        println!("  {fam:>16}: {:?}", row);
    }
    println!("== top direct refs ==");
    let mut rows: Vec<_> = direct_names.into_iter().collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.1));
    for (n, c) in rows.iter().take(30) { println!("  {c:>6} {n}"); }
    println!("== top static refs ==");
    let mut rows: Vec<_> = static_names.into_iter().collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.1));
    for (n, c) in rows.iter().take(30) { println!("  {c:>6} {n}"); }
    println!("direct ctor filtered/unfiltered: {}/{:?}", direct_ctor[1], direct_ctor[0]);
    println!("direct nonctor filtered/unfiltered: {}/{:?}", direct_nonctor[1], direct_nonctor[0]);
    println!("unique owner/name/kind refs: {}", unique.len());
}
