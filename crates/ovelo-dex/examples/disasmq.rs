#![allow(missing_docs)]
//! Dex analysis/debugging example tool.

use ovelo_dex::{decode_all, DexFile};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).unwrap();
    let d = DexFile::parse(bytes).unwrap();
    let cls_filter = args.get(2).cloned().unwrap_or_default();
    let meth_filter = args.get(3).cloned().unwrap_or_default();
    for def in d.class_defs() {
        let cdesc = d.type_descriptor(def.class_idx).unwrap_or_default();
        if !cdesc.contains(&cls_filter) {
            continue;
        }
        let cd = d.class_data(def).unwrap();
        for enc in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
            let m = d.method(enc.method_idx).unwrap();
            let name = d.string(m.name_idx).unwrap_or_default();
            if !name.contains(&meth_filter) {
                continue;
            }
            println!("== {cdesc}.{name} code_off={:x}", enc.code_off);
            if enc.code_off == 0 {
                println!("  (no code)");
                continue;
            }
            let insns = match d.code_item(enc.code_off) {
                Ok(Some(c)) => decode_all(&c.insns).unwrap_or_default(),
                _ => {
                    println!("  (no insns)");
                    continue;
                }
            };
            for i in &insns {
                let mut s = format!("{:04x} {} regs={:?}", i.offset, i.name, i.regs);
                if let Some(idx) = i.idx {
                    // The idx operand's table depends on the instruction:
                    // invoke-* use the method table, *get/*put use fields,
                    // const-string uses strings, type ops (new-instance,
                    // check-cast, const-class) use type descriptors. Trying
                    // method first mislabels every colliding index.
                    let is_invoke = i.name.starts_with("invoke");
                    let is_fieldop = i.name.starts_with("iget")
                        || i.name.starts_with("iput")
                        || i.name.starts_with("sget")
                        || i.name.starts_with("sput");
                    let is_stringop = i.name.starts_with("const-string");
                    if is_fieldop {
                        if let Ok(f) = d.field(idx) {
                            if let (Ok(o), Ok(n), Ok(t)) = (
                                d.type_descriptor(f.class_idx as u32),
                                d.string(f.name_idx),
                                d.type_descriptor(f.type_idx as u32),
                            ) {
                                s.push_str(&format!(" field={o}->{n}:{t}"));
                            }
                        }
                    } else if is_stringop {
                        if let Ok(strv) = d.string(idx) {
                            s.push_str(&format!(" str={strv:?}"));
                        }
                    } else if is_invoke {
                        if let Ok(mm) = d.method(idx) {
                            if let (Ok(o), Ok(n)) = (
                                d.type_descriptor(mm.class_idx as u32),
                                d.string(mm.name_idx),
                            ) {
                                s.push_str(&format!(" meth={o}->{n}"));
                            }
                        }
                    } else if let Ok(mm) = d.method(idx) {
                        if let (Ok(o), Ok(n)) = (
                            d.type_descriptor(mm.class_idx as u32),
                            d.string(mm.name_idx),
                        ) {
                            s.push_str(&format!(" meth={o}->{n}"));
                        }
                    } else if let Ok(f) = d.field(idx) {
                        if let (Ok(o), Ok(n), Ok(t)) = (
                            d.type_descriptor(f.class_idx as u32),
                            d.string(f.name_idx),
                            d.type_descriptor(f.type_idx as u32),
                        ) {
                            s.push_str(&format!(" field={o}->{n}:{t}"));
                        }
                    } else if let Ok(strv) = d.string(idx) {
                        s.push_str(&format!(" str={strv:?}"));
                    }
                }
                if let Some(lit) = i.lit {
                    s.push_str(&format!(" lit={lit}"));
                }
                if let Some(t) = i.target {
                    s.push_str(&format!(" tgt={t:x}"));
                }
                println!("  {s}");
            }
        }
    }
}
