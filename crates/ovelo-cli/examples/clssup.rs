#![allow(missing_docs)]
//! print superclass + method names of a class in an apk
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
            let sup = if cd.superclass_idx == u32::MAX {
                "none".to_string()
            } else {
                dex.type_descriptor(cd.superclass_idx)
                    .unwrap_or_else(|_| "?".into())
            };
            println!("class {owner} extends {sup}");
            if let Ok(data) = dex.class_data(cd) {
                for m in data.direct_methods.iter().chain(data.virtual_methods.iter()) {
                    let name = dex
                        .method(m.method_idx)
                        .and_then(|mid| dex.string(mid.name_idx))
                        .unwrap_or_else(|_| "?".into());
                    println!("  m{name}");
                }
            }
        }
    }
}
