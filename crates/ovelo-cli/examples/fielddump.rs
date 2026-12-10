#![allow(missing_docs)]
use ovelo_apk::zip::{parse_central_directory, read_entry, ZipLimits};
use ovelo_dex::DexFile;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let pat = std::env::args().nth(2).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &ZipLimits::default()).unwrap();
    for e in &ents {
        if !e.name.starts_with("classes") || !e.name.ends_with(".dex") { continue; }
        let buf = read_entry(&bytes, e).unwrap();
        let Ok(d) = DexFile::parse(buf) else { continue };
        for def in d.class_defs() {
            let owner = d.type_descriptor(def.class_idx).unwrap_or_default();
            if !owner.contains(&pat) { continue; }
            println!("== {owner}");
            if let Ok(cd) = d.class_data(def) {
                for f in &cd.instance_fields {
                    if let Ok(fid) = d.field(f.field_idx) {
                        println!("  ifield {}", d.string(fid.name_idx).unwrap_or_default());
                    }
                }
                for m in &cd.direct_methods {
                    if let Ok(mid) = d.method(m.method_idx) {
                        let proto = d.proto(mid.proto_idx as u32).ok();
                        let params: Vec<String> = proto.map(|p| {
                            d.type_list(p.parameters_off).unwrap_or_default().iter().map(|t| d.type_descriptor(*t as u32).unwrap_or_default().to_string()).collect()
                        }).unwrap_or_default();
                        println!("  dmethod {}({})", d.string(mid.name_idx).unwrap_or_default(), params.join(","));
                    }
                }
                for m in &cd.virtual_methods {
                    if let Ok(mid) = d.method(m.method_idx) {
                        println!("  vmethod {}", d.string(mid.name_idx).unwrap_or_default());
                    }
                }
            }
        }
    }
}
