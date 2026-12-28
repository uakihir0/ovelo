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
        // scan all method_ids for this class
        for midx in 0..dex.method_ids_len() as u32 {
            let Ok(mid) = dex.method(midx) else { continue };
            let Ok(class) = dex.type_descriptor(mid.class_idx as u32) else { continue };
            if class != want_class { continue }
            let name = dex.string(mid.name_idx).unwrap_or_default();
            if !name.contains("execute") && !name.contains("enqueue") { continue }
            // reconstruct proto
            let Ok(p) = dex.proto(mid.proto_idx as u32) else { continue };
            let mut sig = String::from("(");
            let params = dex.proto_params(&p).unwrap_or_default();
            for t in &params {
                sig.push_str(&dex.type_descriptor(*t as u32).unwrap_or_default());
            }
            sig.push(')');
            sig.push_str(&dex.type_descriptor(p.return_type_idx).unwrap_or_default());
            println!("{} {}.{}{}", e.name, class, name, sig);
        }
    }
}
