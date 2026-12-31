#![allow(missing_docs)]
//! dump all classes matching a prefix with method signatures
use ovelo_apk::zip::{parse_central_directory, read_entry};
use ovelo_dex::*;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let prefix = std::env::args().nth(2).unwrap();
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
            if !owner.starts_with(&prefix) {
                continue;
            }
            let Ok(data) = dex.class_data(cd) else {
                println!("{owner} (no class data)");
                continue;
            };
            println!("{owner}");
            for m in data
                .direct_methods
                .iter()
                .chain(data.virtual_methods.iter())
            {
                let Ok(mm) = dex.method(m.method_idx) else {
                    continue;
                };
                let mn = dex.string(mm.name_idx).unwrap_or_default();
                let proto = dex.proto(mm.proto_idx as u32).ok();
                let mut sig = String::new();
                if let Some(p) = proto {
                    sig.push('(');
                    if let Ok(params) = dex.proto_params(p) {
                        for pi in params {
                            if let Ok(t) = dex.type_descriptor(pi as u32) {
                                sig.push_str(&t);
                            }
                        }
                    }
                    sig.push(')');
                    if let Ok(rt) = dex.type_descriptor(p.return_type_idx) {
                        sig.push_str(&rt);
                    }
                }
                println!("  {} {}", mn, sig);
            }
        }
    }
}
