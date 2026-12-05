#![allow(missing_docs)]
use ovelo_dex::DexFile;
fn main() {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).unwrap();
        let d = DexFile::parse(bytes).unwrap();
        for def in d.class_defs() {
            let Ok(owner) = d.type_descriptor(def.class_idx) else {
                continue;
            };
            if owner == "Landroidx/compose/ui/platform/u;" {
                println!("== {owner} in {path}");
                println!(
                    "super: {}",
                    d.type_descriptor(def.superclass_idx)
                        .unwrap_or("?".into())
                        .as_str()
                );
                if let Ok(cd) = d.class_data(def) {
                    let ifields: Vec<String> = cd
                        .instance_fields
                        .iter()
                        .filter_map(|enc| {
                            let f = d.field(enc.field_idx).ok()?;
                            Some(format!(
                                "{}:{}",
                                d.string(f.name_idx).ok()?,
                                d.type_descriptor(f.type_idx as u32).ok()?
                            ))
                        })
                        .collect();
                    println!(
                        "ifields({}): {}",
                        ifields.len(),
                        ifields
                            .iter()
                            .take(20)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(" ")
                    );
                    let vmethods: Vec<String> = cd
                        .virtual_methods
                        .iter()
                        .filter_map(|enc| {
                            let m = d.method(enc.method_idx).ok()?;
                            Some(d.string(m.name_idx).ok()?.to_string())
                        })
                        .collect();
                    println!(
                        "virtuals({}): {}",
                        vmethods.len(),
                        vmethods
                            .iter()
                            .filter(|n| n.contains("easure")
                                || n.contains("ayout")
                                || n.contains("raw"))
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(",")
                    );
                }
            }
        }
    }
}
