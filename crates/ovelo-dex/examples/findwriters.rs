#![allow(missing_docs)]
//! Dex analysis/debugging example tool.

use ovelo_dex::{decode_all, DexFile};
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).unwrap();
    let d = DexFile::parse(bytes).unwrap();
    // fields of Placeable
    let mut targets: Vec<(u32, String)> = vec![];
    for i in 0..d.field_ids_len() as u32 {
        if let Ok(f) = d.field(i) {
            let owner = d.type_descriptor(f.class_idx as u32).unwrap_or_default();
            if owner == "Landroidx/compose/ui/layout/Placeable;" {
                let n = d.string(f.name_idx).unwrap_or_default();
                targets.push((i, format!("{owner}.{n}")));
            }
        }
    }
    println!("placeable fields: {:?}", targets);
    for def in d.class_defs() {
        let cdesc = d
            .type_descriptor(def.class_idx)
            .unwrap_or_default()
            .to_string();
        let cd = match d.class_data(def) {
            Ok(c) => c,
            _ => continue,
        };
        for enc in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
            if enc.code_off == 0 {
                continue;
            }
            let m = d.method(enc.method_idx).unwrap();
            let name = d.string(m.name_idx).unwrap_or_default().to_string();
            let code = match d.code_item(enc.code_off) {
                Ok(Some(c)) => c,
                _ => continue,
            };
            let insns = decode_all(&code.insns).unwrap_or_default();
            for ins in &insns {
                if !ins.name.starts_with("iput") {
                    continue;
                }
                if let Some(idx) = ins.idx {
                    if let Some((_, fname)) = targets.iter().find(|(t, _)| *t == idx) {
                        println!(
                            "writer: {cdesc}.{name} @{:x} writes {fname} ({})",
                            ins.offset, ins.name
                        );
                    }
                }
            }
        }
    }
}
