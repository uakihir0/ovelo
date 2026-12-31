#![allow(missing_docs)]
//! find all writes to a named field and all allocations of a class in an apk's dexes
use ovelo_apk::zip::{parse_central_directory, read_entry};
use ovelo_dex::*;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let want_field = std::env::args().nth(2).unwrap(); // e.g. Lb0/L;.u
    let want_alloc = std::env::args().nth(3).unwrap_or_default(); // e.g. Lb0/v;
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
                let Ok(Some(code)) = dex.code_item(m.code_off) else {
                    continue;
                };
                let Ok(insns) = decode_all(&code.insns) else {
                    continue;
                };
                for ins in &insns {
                    let Some(ix) = ins.idx else { continue };
                    if ins.name.starts_with("iput") || ins.name.starts_with("sput") {
                        if let Ok(f) = dex.field(ix) {
                            let o = dex
                                .type_descriptor(f.class_idx.into())
                                .unwrap_or_else(|_| "?".into());
                            let n = dex.string(f.name_idx).unwrap_or_default();
                            if format!("{o}.{n}") == want_field {
                                println!("WRITE {want_field} in {owner}.{mn}");
                            }
                        }
                    }
                    if ins.name == "new-instance" && !want_alloc.is_empty() {
                        if let Ok(t) = dex.type_descriptor(ix.into()) {
                            if t == want_alloc {
                                println!("ALLOC {want_alloc} in {owner}.{mn}");
                            }
                        }
                    }
                }
            }
        }
    }
}
