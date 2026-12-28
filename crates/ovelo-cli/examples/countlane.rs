#![allow(missing_docs)]
use ovelo_apk::zip::{parse_central_directory, read_entry};
use ovelo_dex::*;
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let probe = std::env::args().nth(2).unwrap();
    let mut n = 0u32;
    let mut entries: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for ent in entries {
        let path = ent.path();
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let Ok((_cd, ents)) = parse_central_directory(&bytes, &Default::default()) else { continue };
        let mut hit = false;
        for e in &ents {
            if hit { break; }
            if !e.name.starts_with("classes") || !e.name.ends_with(".dex") { continue; }
            let Ok(buf) = read_entry(&bytes, e) else { continue };
            let Ok(dex) = DexFile::parse(buf) else { continue };
            for midx in 0..dex.method_ids_len() as u32 {
                let Ok(mid) = dex.method(midx) else { continue };
                let Ok(class) = dex.type_descriptor(mid.class_idx as u32) else { continue };
                if class.starts_with(&probe) { hit = true; break; }
            }
        }
        if hit { n += 1; println!("{}", ent.file_name().to_string_lossy()); }
    }
    eprintln!("TOTAL {n}");
}
