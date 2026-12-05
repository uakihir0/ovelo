#![allow(missing_docs)]
//! Disassemble a target class's methods (kotlin coroutine state-machine audit).

use ovelo_dex::DexFile;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("dex path");
    let target = args.next().expect("class descriptor substring");
    let bytes = std::fs::read(&path).unwrap();
    let d = DexFile::parse(bytes).unwrap();
    for def in d.class_defs() {
        let Ok(td) = d.type_descriptor(def.class_idx) else {
            continue;
        };
        if !td.contains(&target) {
            continue;
        }
        println!("== {td}");
        let cd = d.class_data(def).unwrap();
        for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
            let Ok(mm) = d.method(m.method_idx) else {
                continue;
            };
            let name = d.string(mm.name_idx).unwrap_or_default();
            println!("-- {name} (method_idx={})", m.method_idx);
            if let Ok(Some(code)) = d.code_item(m.code_off) {
                for i in ovelo_dex::decode_all(&code.insns).unwrap() {
                    let mut s = format!("  {:04x} {} regs={:?}", i.offset, i.name, i.regs);
                    if let Some(idx) = i.idx {
                        if let Ok(strv) = d.string(idx) {
                            s.push_str(&format!(" str={strv:?}"));
                        }
                        if let Ok(mx) = d.method(idx) {
                            if let (Ok(o), Ok(n)) = (
                                d.type_descriptor(mx.class_idx as u32),
                                d.string(mx.name_idx),
                            ) {
                                s.push_str(&format!(" meth={o}->{n}"));
                            }
                        }
                        if let Ok(f) = d.field(idx) {
                            if let (Ok(o), Ok(n), Ok(t)) = (
                                d.type_descriptor(f.class_idx as u32),
                                d.string(f.name_idx),
                                d.type_descriptor(f.type_idx as u32),
                            ) {
                                s.push_str(&format!(" field={o}->{n}:{t}"));
                            }
                        }
                        if let Ok(t) = d.type_descriptor(idx) {
                            s.push_str(&format!(" type={t}"));
                        }
                    }
                    if let Some(lit) = i.lit {
                        s.push_str(&format!(" lit={lit}"));
                    }
                    if let Some(t) = i.target {
                        s.push_str(&format!(" target={t:x}"));
                    }
                    println!("{s}");
                }
            } else {
                println!("  <no code>");
            }
        }
    }
}
