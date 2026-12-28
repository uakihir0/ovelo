#![allow(missing_docs)]
use ovelo_apk::zip::{parse_central_directory, read_entry};
use ovelo_dex::*;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &Default::default()).unwrap();
    for e in &ents {
        if !e.name.starts_with("classes") || !e.name.ends_with(".dex") { continue; }
        let buf = read_entry(&bytes, e).unwrap();
        let dex = match DexFile::parse(buf) { Ok(d) => d, Err(_) => continue };
        for midx in 0..dex.method_ids_len() as u32 {
            let Ok(mid) = dex.method(midx) else { continue };
            let Ok(class) = dex.type_descriptor(mid.class_idx as u32) else { continue };
            if !class.contains("okhttp3") { continue; }
            let name = dex.string(mid.name_idx).unwrap_or_default();
            if name.contains("getResponseWithInterceptorChain") || name.contains("ResponseWithInterceptor") {
                println!("{class} {name}");
            }
        }
        // also list RealCall classes present
        let mut seen = std::collections::HashSet::new();
        for midx in 0..dex.method_ids_len() as u32 {
            let Ok(mid) = dex.method(midx) else { continue };
            let Ok(class) = dex.type_descriptor(mid.class_idx as u32) else { continue };
            if class.contains("RealCall") && seen.insert(class.to_string()) {
                println!("REALCALL-CLASS {class}");
            }
        }
    }
}
