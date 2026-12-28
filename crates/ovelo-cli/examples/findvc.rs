#![allow(missing_docs)]
use ovelo_apk::zip::{parse_central_directory, read_entry};
use ovelo_dex::*;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &Default::default()).unwrap();
    let mut count = 0;
    for e in &ents {
        if !e.name.starts_with("classes") || !e.name.ends_with(".dex") { continue; }
        let Ok(buf) = read_entry(&bytes, e) else { continue };
        let Ok(dex) = DexFile::parse(buf) else { continue };
        for midx in 0..dex.method_ids_len() as u32 {
            let Ok(mid) = dex.method(midx) else { continue };
            let Ok(name) = dex.string(mid.name_idx as u32) else { continue };
            if name.starts_with("box-impl") || name.starts_with("unbox-impl") {
                let class = dex.type_descriptor(mid.class_idx as u32).unwrap_or_default();
                if count < 8 { println!("{class} -> {name}"); }
                count += 1;
            }
        }
    }
    println!("total box/unbox methods: {count}");
}
