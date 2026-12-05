#![allow(missing_docs)]
//! Dex analysis/debugging example tool.

use ovelo_dex::DexFile;
fn main() {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).unwrap();
        let d = DexFile::parse(bytes).unwrap();
        for def in d.class_defs() {
            let Ok(owner) = d.type_descriptor(def.class_idx) else {
                continue;
            };
            let cd = match d.class_data(def) {
                Ok(c) => c,
                Err(_) => continue,
            };
            let mut has_ml = false;
            let mut has_urc = false;
            let mut has_om = false;
            for enc in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                let Ok(m) = d.method(enc.method_idx) else {
                    continue;
                };
                let Ok(name) = d.string(m.name_idx) else {
                    continue;
                };
                if name == "measureAndLayout" {
                    has_ml = true;
                }
                if name.starts_with("updateRootConstraints") {
                    has_urc = true;
                }
                if name == "onMeasure" {
                    has_om = true;
                }
            }
            if has_ml || (has_urc && has_om) {
                println!("{path}: {owner} measureAndLayout={has_ml} updateRootConstraints={has_urc} onMeasure={has_om} superclass_idx={}", def.superclass_idx);
            }
        }
    }
}
