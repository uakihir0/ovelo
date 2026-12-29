#![allow(missing_docs)]
//! vtable-order scanner (cont.10549z40): print every virtual method of
//! every class matching a package pattern in declaration order with
//! its proto, so the ()V-dense state-machine classes of obfuscated
//! androidx can be identified structurally.
use ovelo_apk::zip::{parse_central_directory, read_entry, ZipLimits};
use ovelo_dex::DexFile;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let pat = std::env::args().nth(2).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &ZipLimits::default()).unwrap();
    for e in &ents {
        if !e.name.starts_with("classes") || !e.name.ends_with(".dex") {
            continue;
        }
        let buf = read_entry(&bytes, e).unwrap();
        let Ok(d) = DexFile::parse(buf) else { continue };
        for def in d.class_defs() {
            let owner = d.type_descriptor(def.class_idx).unwrap_or_default();
            if !owner.contains(&pat) {
                continue;
            }
            let Ok(cd) = d.class_data(def) else { continue };
            let voidv = cd
                .virtual_methods
                .iter()
                .filter(|m| {
                    d.method(m.method_idx)
                        .ok()
                        .and_then(|mid| {
                            let p = d.proto(mid.proto_idx as u32).ok()?;
                            let params = d.type_list(p.parameters_off).unwrap_or_default();
                            let ret = d.type_descriptor(p.return_type_idx as u32).unwrap_or_default();
                            Some(params.is_empty() && ret == "V")
                        })
                        .unwrap_or(false)
                })
                .count();
            println!("== {owner} vmethods={} voidv={voidv}", cd.virtual_methods.len());
            for m in &cd.virtual_methods {
                if let Ok(mid) = d.method(m.method_idx) {
                    let name = d.string(mid.name_idx).unwrap_or_default();
                    let proto = d.proto(mid.proto_idx as u32).ok();
                    let params: Vec<String> = proto
                        .map(|p| {
                            d.type_list(p.parameters_off)
                                .unwrap_or_default()
                                .iter()
                                .map(|t| {
                                    d.type_descriptor(*t as u32).unwrap_or_default().to_string()
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let ret = proto
                        .map(|p| {
                            d.type_descriptor(p.return_type_idx as u32)
                                .unwrap_or_default()
                                .to_string()
                        })
                        .unwrap_or_default();
                    println!("  vmethod {}({}){}", name, params.join(","), ret);
                }
            }
        }
    }
}
