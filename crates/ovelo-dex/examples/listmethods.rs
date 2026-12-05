#![allow(missing_docs)]
//! Dex analysis/debugging example tool.

use ovelo_dex::DexFile;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).unwrap();
    let d = DexFile::parse(bytes).unwrap();
    let cls = args[2].clone();
    for def in d.class_defs() {
        let cdesc = d.type_descriptor(def.class_idx).unwrap_or_default();
        if !cdesc.contains(&cls) {
            continue;
        }
        println!("== {cdesc}");
        let cd = match d.class_data(def) {
            Ok(c) => c,
            _ => continue,
        };
        for enc in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
            let m = d.method(enc.method_idx).unwrap();
            let name = d.string(m.name_idx).unwrap_or_default();
            println!("  {} code={:x}", name, enc.code_off);
        }
    }
}
