#![allow(missing_docs)]
//! dump decoded instructions of a named method in an apk's dexes
use ovelo_apk::zip::{parse_central_directory, read_entry};
use ovelo_dex::*;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let want_class = std::env::args().nth(2).unwrap();
    let want_name = std::env::args().nth(3).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &Default::default()).unwrap();
    for e in &ents {
        if !e.name.starts_with("classes") || !e.name.ends_with(".dex") {
            continue;
        }
        let buf = read_entry(&bytes, e).unwrap();
        let dex = match DexFile::parse(buf) {
            Ok(d) => d,
            Err(_) => continue,
        };
        for cd in dex.class_defs() {
            let owner = dex
                .type_descriptor(cd.class_idx)
                .unwrap_or_else(|_| "?".into());
            if owner != want_class {
                continue;
            }
            let Ok(data) = dex.class_data(cd) else {
                continue;
            };
            for m in data
                .direct_methods
                .iter()
                .chain(data.virtual_methods.iter())
            {
                let Ok(mm) = dex.method(m.method_idx) else {
                    continue;
                };
                let mn = dex.string(mm.name_idx).unwrap_or_default();
                if mn != want_name {
                    continue;
                }
                println!("{} {}.{} proto={:?}", e.name, owner, mn, mm.proto_idx);
                let Ok(Some(code)) = dex.code_item(m.code_off) else {
                    println!("  (no code)");
                    continue;
                };
                let Ok(insns) = decode_all(&code.insns) else {
                    println!("  (decode_all failed)");
                    continue;
                };
                println!(
                    "  code_units={} decoded={} insns_size={}",
                    code.insns.len(),
                    insns.len(),
                    code.insns.len()
                );
                let hex: Vec<String> = code.insns.iter().map(|u| format!("{u:04x}")).collect();
                println!("  raw: {}", hex.join(" "));
                for ins in &insns {
                    let mut extra = String::new();
                    if let Some(ix) = ins.idx {
                        if let Ok(mm2) = dex.method(ix) {
                            let o = dex
                                .type_descriptor(mm2.class_idx.into())
                                .unwrap_or_else(|_| "?".into());
                            let n = dex.string(mm2.name_idx).unwrap_or_default();
                            extra = format!(" -> {}.{}", o, n);
                        } else if let Ok(s) = dex.string(ix) {
                            extra = format!(" str={:?}", s);
                        } else if let Ok(t) = dex.type_descriptor(ix) {
                            extra = format!(" type={}", t);
                        }
                    }
                    println!("  {} {:?}{}", ins.offset, ins.name, extra);
                }
            }
        }
    }
}
