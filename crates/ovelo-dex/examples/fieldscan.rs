#![allow(missing_docs)]
//! Dump instance fields of matching classes in declared order.
use ovelo_dex::DexFile;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: fieldscan <dex> <class-filter>");
    let filter = args.next().unwrap_or_default();
    let bytes = std::fs::read(&path).unwrap();
    let d = DexFile::parse(bytes).unwrap();
    for def in d.class_defs() {
        let Ok(desc) = d.type_descriptor(def.class_idx as u32) else { continue };
        if !desc.contains(&filter) { continue }
        println!("== {desc}");
        let cd = match d.class_data(def) { Ok(cd) => cd, Err(_) => continue };
        for f in &cd.instance_fields {
            let Ok(fi) = d.field(f.field_idx) else { continue };
            let (Ok(name), Ok(ty)) = (d.string(fi.name_idx), d.type_descriptor(fi.type_idx as u32)) else { continue };
            println!("  idx={} {name}:{ty}", f.field_idx);
        }
    }
}
