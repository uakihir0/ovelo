#![allow(missing_docs)]
use ovelo_dex::{decode_all, DexFile};

fn desc_insn(d: &DexFile, i: &ovelo_dex::Insn) -> String {
    let mut s = format!("{:04x} {} regs={:?}", i.offset, i.name, i.regs);
    if let Some(idx) = i.idx {
        s.push_str(&format!(" idx={idx}"));
        if let Ok(strv) = d.string(idx) { s.push_str(&format!(" str={strv:?}")); }
        if let Ok(m) = d.method(idx) {
            if let (Ok(owner), Ok(name)) = (d.type_descriptor(m.class_idx as u32), d.string(m.name_idx)) {
                s.push_str(&format!(" meth={owner}->{name}"));
            }
        }
        if let Ok(f) = d.field(idx) {
            if let (Ok(owner), Ok(name), Ok(ty)) = (d.type_descriptor(f.class_idx as u32), d.string(f.name_idx), d.type_descriptor(f.type_idx as u32)) {
                s.push_str(&format!(" field={owner}->{name}:{ty}"));
            }
        }
        if let Ok(ty) = d.type_descriptor(idx) { s.push_str(&format!(" type={ty}")); }
    }
    if let Some(lit) = i.lit { s.push_str(&format!(" lit={lit}")); }
    if let Some(t) = i.target { s.push_str(&format!(" target={t:x}")); }
    s
}

fn main() {
    let target = std::env::args().nth(1).unwrap();
    let cls = std::env::args().nth(2).unwrap();
    let mname = std::env::args().nth(3);
    let bytes = std::fs::read(&target).unwrap();
    let d = DexFile::parse(bytes).unwrap();
    let Some(ci) = d.type_index_of(&cls).unwrap() else { println!("class not found"); return };
    for def in d.class_defs() {
        if def.class_idx != ci { continue }
        let cd = d.class_data(def).unwrap();
        for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
            let Ok(mi) = d.method(m.method_idx) else { continue };
            let Ok(name) = d.string(mi.name_idx) else { continue };
            if let Some(want) = &mname { if name != *want { continue } }
            let Ok(owner) = d.type_descriptor(mi.class_idx as u32) else { continue };
            println!("== {owner}->{name} code_off={:#x}", m.code_off);
            if let Ok(Some(code)) = d.code_item(m.code_off) {
                for i in decode_all(&code.insns).unwrap_or_default() {
                    println!("  {}", desc_insn(&d, &i));
                }
                for t in &code.tries {
                    println!("  try start={:#x} count={} hnd={}", t.start_addr, t.insn_count, t.handler_idx);
                }
                for (hi, h) in code.handlers.iter().enumerate() {
                    for (ty, addr) in &h.handlers {
                        let tyd = d.type_descriptor(*ty).unwrap_or_default();
                        println!("  handler[{hi}] catch {tyd} at {addr:#x}");
                    }
                    if let Some(ca) = h.catch_all_addr {
                        println!("  handler[{hi}] catch-all at {ca:#x}");
                    }
                }
            }
        }
    }
}
