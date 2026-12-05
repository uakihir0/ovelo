#![allow(missing_docs)]
//! Dex analysis/debugging example tool.

use ovelo_dex::DexFile;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let d = DexFile::parse(bytes).unwrap();
    // print the superclass chain of Lokio/FileMetadata; with method name lists
    let mut cur: Option<u32> = None;
    for def in d.class_defs() {
        if let Ok(owner) = d.type_descriptor(def.class_idx) {
            if owner == "Lokio/FileMetadata;" {
                cur = Some(def.superclass_idx);
                println!("== {owner} methods:");
                if let Ok(cd) = d.class_data(def) {
                    let names: Vec<String> = cd
                        .direct_methods
                        .iter()
                        .chain(cd.virtual_methods.iter())
                        .filter_map(|enc| {
                            let m = d.method(enc.method_idx).ok()?;
                            Some(d.string(m.name_idx).ok()?.to_string())
                        })
                        .collect();
                    println!("{}", names.join(","));
                }
            }
        }
    }
    while let Some(idx) = cur {
        if idx == 0 || idx as usize == 0xffff {
            break;
        }
        let Ok(owner) = d.type_descriptor(idx) else {
            break;
        };
        println!("super: {owner}");
        cur = None;
        for def in d.class_defs() {
            if let Ok(o2) = d.type_descriptor(def.class_idx) {
                if o2 == owner {
                    if let Ok(cd) = d.class_data(def) {
                        let names: Vec<String> = cd
                            .virtual_methods
                            .iter()
                            .filter_map(|enc| {
                                let m = d.method(enc.method_idx).ok()?;
                                Some(d.string(m.name_idx).ok()?.to_string())
                            })
                            .collect();
                        println!("  virtuals: {}", names.join(","));
                    }
                    cur = Some(def.superclass_idx);
                    break;
                }
            }
        }
    }
}
