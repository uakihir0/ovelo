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
                        // Field ops index the field_ids table, not
                        // methods — resolving them through dex.method
                        // printed plausible-looking method garbage
                        // (DrawableContainer/MenuItem misreads).
                        let field_op = ins.name.starts_with("iget")
                            || ins.name.starts_with("iput")
                            || ins.name.starts_with("sget")
                            || ins.name.starts_with("sput");
                        if field_op {
                            if let Ok(f) = dex.field(ix) {
                                let o = dex
                                    .type_descriptor(f.class_idx.into())
                                    .unwrap_or_else(|_| "?".into());
                                let n = dex.string(f.name_idx).unwrap_or_default();
                                let t = dex
                                    .type_descriptor(f.type_idx.into())
                                    .unwrap_or_else(|_| "?".into());
                                extra = format!(" -> {}.{}:{}", o, n, t);
                            }
                        } else if let Ok(mm2) = dex.method(ix) {
                            let o = dex
                                .type_descriptor(mm2.class_idx.into())
                                .unwrap_or_else(|_| "?".into());
                            let n = dex.string(mm2.name_idx).unwrap_or_default();
                            let ps = (|| -> String {
                                let Ok(p) = dex.proto(mm2.proto_idx as u32) else { return String::new() };
                                let mut s = String::from("(");
                                if let Ok(params) = dex.proto_params(p) {
                                    for t in params {
                                        s.push_str(&dex.type_descriptor(t as u32).unwrap_or_else(|_| "?".into()));
                                    }
                                }
                                s.push(')');
                                s.push_str(&dex.type_descriptor(p.return_type_idx).unwrap_or_else(|_| "?".into()));
                                s
                            })();
                            extra = format!(" -> {}.{}{}", o, n, ps);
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
