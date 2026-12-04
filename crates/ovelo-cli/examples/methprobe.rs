use ovelo_apk::zip::{parse_central_directory, read_entry, ZipLimits};
use ovelo_dex::DexFile;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &ZipLimits::default()).unwrap();
    for e in &ents {
        if !e.name.starts_with("classes") || !e.name.ends_with(".dex") {
            continue;
        }
        let dexb = match read_entry(&bytes, e) {
            Ok(b) => b,
            Err(_) => continue,
        };
        let dex = match DexFile::open(dexb) {
            Ok(d) => d,
            Err(_) => continue,
        };
        for &idx in &[
            0xc7a6u32, 0xc798, 0xc793, 0xc791, 0xc799, 0xc79a, 0xc7a3, 0xc7a5, 0x910f, 0x5e90,
            0xc7a8,
        ] {
            if (idx as usize) < dex.method_ids_len() {
                if let Ok(m) = dex.method(idx) {
                    let cls = dex.type_descriptor(m.class_idx as u32).unwrap_or_default();
                    let name = dex.string(m.name_idx).unwrap_or_default();
                    let proto = dex.proto(m.proto_idx as u32).ok();
                    let mut ps = String::new();
                    if let Some(p) = proto {
                        for t in dex.proto_params(&p).unwrap_or_default() {
                            ps.push_str(&dex.type_descriptor(t as u32).unwrap_or_default());
                        }
                    }
                    println!("{:#x}: {}.{}({}) [{}]", idx, cls, name, ps, e.name);
                }
            }
        }
        break;
    }
}
