#![allow(missing_docs)]
use ovelo_apk::zip::{parse_central_directory, read_entry};
use ovelo_dex::*;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &Default::default()).unwrap();
    let mut seen = std::collections::HashSet::new();
    for e in &ents {
        if !e.name.starts_with("classes") || !e.name.ends_with(".dex") { continue; }
        let Ok(buf) = read_entry(&bytes, e) else { continue };
        let Ok(dex) = DexFile::parse(buf) else { continue };
        for midx in 0..dex.method_ids_len() as u32 {
            let Ok(mid) = dex.method(midx) else { continue };
            let Ok(class) = dex.type_descriptor(mid.class_idx as u32) else { continue };
            for fam in ["Lio/ktor/client", "Lretrofit2/", "Lokhttp3/", "Ljava/net/HttpURLConnection", "Lcom/android/volley"] {
                if class.starts_with(fam) && seen.insert(fam) {
                    println!("USES {fam}");
                }
            }
        }
    }
}
