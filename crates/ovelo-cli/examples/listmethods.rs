#![allow(missing_docs)]
//! list all methods of a named class in an apk's dexes with code sizes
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
                let size = dex
                    .code_item(m.code_off)
                    .ok()
                    .flatten()
                    .map(|c| c.insns.len())
                    .unwrap_or(0);
                println!("{mn} units={size}");
            }
        }
    }
}
