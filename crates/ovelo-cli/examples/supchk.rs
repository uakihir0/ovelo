#![allow(missing_docs)]
//! print the superclass of dex classes matching a prefix
use ovelo_apk::zip::{parse_central_directory, read_entry};
use ovelo_dex::*;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let want = std::env::args().nth(2).unwrap();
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
            let desc = dex
                .type_descriptor(cd.class_idx)
                .unwrap_or_else(|_| "?".into());
            if desc.starts_with(&want) {
                let sup = if cd.superclass_idx == u32::MAX {
                    "-".to_string()
                } else {
                    dex.type_descriptor(cd.superclass_idx)
                        .unwrap_or_else(|_| "?".into())
                };
                println!("{desc} extends {sup}");
            }
        }
    }
}
