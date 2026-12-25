#![allow(missing_docs)]
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let want = std::env::args().nth(2).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (z, ents) = ovelo_apk::zip::parse_central_directory(&bytes, &Default::default()).unwrap();
    let _ = z;
    for e in &ents {
        if !e.name.starts_with("classes") || !e.name.ends_with(".dex") { continue; }
        let buf = ovelo_apk::zip::read_entry(&bytes, e).unwrap();
        let Ok(dex) = ovelo_dex::DexFile::parse(buf) else { continue };
        for cd in dex.class_defs() {
            let owner = dex.type_descriptor(cd.class_idx).unwrap_or_else(|_| "?".into());
            if owner == want {
                let sup = dex.type_descriptor(cd.superclass_idx as u32).unwrap_or_else(|_| "?".into());
                println!("{owner} extends {sup}");
            }
        }
    }
}
