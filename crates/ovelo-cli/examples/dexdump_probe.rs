//! Dump bytecode of obfuscated protobuf writer methods from chompass dex.
use ovelo_apk::zip::{parse_central_directory, read_entry, ZipLimits};
use ovelo_dex::DexFile;

fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let cls_filter = std::env::args().nth(2).unwrap_or_else(|| "Lzv0;".into());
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
        for def in dex.class_defs() {
            let desc = match dex.type_descriptor(def.class_idx) {
                Ok(d) => d,
                Err(_) => continue,
            };
            if desc != cls_filter {
                continue;
            }
            println!("== class {desc} in {}", e.name);
            let cd = match dex.class_data(def) {
                Ok(c) => c,
                Err(_) => continue,
            };
            for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                let mid = match dex.method(m.method_idx) {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                let name = dex.string(mid.name_idx).unwrap_or_default();
                println!(
                    "-- method {} (idx {}) code_off {:#x}",
                    name, m.method_idx, m.code_off
                );
                if let Some(code) = dex.code_item(m.code_off).unwrap_or(None) {
                    println!("   insns len {}", code.insns.len());
                    // hex dump first 200 code units
                    let hex: Vec<String> = code
                        .insns
                        .iter()
                        .take(120)
                        .map(|u| format!("{:04x}", u))
                        .collect();
                    for chunk in hex.chunks(8) {
                        println!("   {}", chunk.join(" "));
                    }
                }
            }
        }
    }
}
