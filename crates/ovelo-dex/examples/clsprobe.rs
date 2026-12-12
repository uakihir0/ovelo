//! clsprobe — inspect RoomOpenDelegate class structure in aegis classes.dex
fn main() {
    let raw = std::fs::read("/tmp/aegisx/classes.dex").expect("dex");
    let df = ovelo_dex::DexFile::open(raw).expect("parse");
    for def in df.class_defs() {
        let desc = df.type_descriptor(def.class_idx as u32).unwrap_or_default();
        if !desc.contains("RoomOpenDelegate") {
            continue;
        }
        let sup = if def.superclass_idx as u32 == u32::MAX || def.superclass_idx == 65535 {
            "none".to_string()
        } else {
            df.type_descriptor(def.superclass_idx as u32).unwrap_or_else(|_| "?".into())
        };
        println!("{desc} super={sup} flags={:#x}", def.access_flags);
        match df.class_data(def) {
            Ok(cd) => {
                println!("  direct={} virtual={}", cd.direct_methods.len(), cd.virtual_methods.len());
                for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                    if let Ok(mid) = df.method(m.method_idx as u32) {
                        let name = df.string(mid.name_idx).unwrap_or_default();
                        if name.contains("offset") || name.contains("Child") || m.code_off != 0 {
                            println!("  {} idx={} code_off={:#x}", name, m.method_idx, m.code_off);
                        }
                    }
                }
            }
            Err(e) => println!("  class_data err {e}"),
        }
    }
}
