#![allow(missing_docs)]
//! dump super chain + virtual signatures of a class in an apk's dexes
use ovelo_apk::zip::{parse_central_directory, read_entry};
use ovelo_dex::*;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let want_class = std::env::args().nth(2).unwrap();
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
            let owner = dex.type_descriptor(cd.class_idx).unwrap_or_else(|_| "?".into());
            if owner != want_class {
                continue;
            }
            let sup = dex.type_descriptor(cd.superclass_idx).unwrap_or_else(|_| "?".into());
            println!("{} {} super={}", e.name, owner, sup);
            let Ok(data) = dex.class_data(cd) else { continue };
            let mut icount = 0usize;
            for m in data.virtual_methods.iter() {
                let Ok(mm) = dex.method(m.method_idx) else { continue };
                let Ok(p) = dex.proto(mm.proto_idx as u32) else { continue };
                let ps: Vec<String> = match dex.proto_params(p) {
                    Ok(pp) => pp.iter().map(|t| dex.type_descriptor(*t as u32).unwrap_or_default()).collect(),
                    Err(_) => Vec::new(),
                };
                let ret = dex.type_descriptor(p.return_type_idx).unwrap_or_default();
                let mn = dex.string(mm.name_idx).unwrap_or_default();
                if ps.len() == 1 && ps[0] == "I" {
                    icount += 1;
                    println!("  I->{} {}", ret, mn);
                }
            }
            println!("  (I)-shaped virtuals: {icount}");
        }
    }
}
