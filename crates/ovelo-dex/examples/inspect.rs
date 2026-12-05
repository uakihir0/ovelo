#![allow(missing_docs)]
//! Dex analysis/debugging example tool.

use ovelo_dex::{decode_all, DexFile};

fn desc_insn(d: &DexFile, i: &ovelo_dex::Insn) -> String {
    let mut s = format!("{:04x} {} regs={:?}", i.offset, i.name, i.regs);
    if let Some(idx) = i.idx {
        s.push_str(&format!(" idx={idx}"));
        if let Ok(strv) = d.string(idx) {
            s.push_str(&format!(" str={strv:?}"));
        }
        if let Ok(m) = d.method(idx) {
            if let (Ok(owner), Ok(name)) =
                (d.type_descriptor(m.class_idx as u32), d.string(m.name_idx))
            {
                s.push_str(&format!(" meth={owner}->{name}"));
            }
        }
        if let Ok(f) = d.field(idx) {
            if let (Ok(owner), Ok(name), Ok(ty)) = (
                d.type_descriptor(f.class_idx as u32),
                d.string(f.name_idx),
                d.type_descriptor(f.type_idx as u32),
            ) {
                s.push_str(&format!(" field={owner}->{name}:{ty}"));
            }
        }
        if let Ok(ty) = d.type_descriptor(idx) {
            s.push_str(&format!(" type={ty}"));
        }
    }
    if let Some(lit) = i.lit {
        s.push_str(&format!(" lit={lit}"));
    }
    if let Some(t) = i.target {
        s.push_str(&format!(" target={t:x}"));
    }
    s
}

fn main() {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).unwrap();
        let d = DexFile::parse(bytes).unwrap();
        println!("== {path}");
        for target in [
            "Lj;",
            "Lgd1;",
            "Lid1;",
            "Luu0;",
            "Lwe2;",
            "Lnf2;",
            "Lw60;",
            "Law2;",
            "Landroid/widget/ImageView$ScaleType;",
        ] {
            let Some(ci) = d.type_index_of(target).unwrap() else {
                continue;
            };
            println!("-- {target} class_idx={ci}");
            for def in d.class_defs() {
                if def.class_idx != ci {
                    continue;
                }
                if let Ok(src) = d.string(def.source_file_idx) {
                    println!("source {src}");
                }
                let cd = d.class_data(def).unwrap();
                println!(
                    "static_fields {} instance_fields {} direct {} virtual {}",
                    cd.static_fields.len(),
                    cd.instance_fields.len(),
                    cd.direct_methods.len(),
                    cd.virtual_methods.len()
                );
                for enc in cd.static_fields.iter().chain(cd.instance_fields.iter()) {
                    let f = d.field(enc.field_idx).unwrap();
                    println!(
                        " field {} {}:{} flags={:x} static={:?}",
                        enc.field_idx,
                        d.string(f.name_idx).unwrap(),
                        d.type_descriptor(f.type_idx as u32).unwrap(),
                        enc.access_flags,
                        d.static_value(def, enc.field_idx).ok().flatten()
                    );
                }
                for enc in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                    let m = d.method(enc.method_idx).unwrap();
                    let name = d.string(m.name_idx).unwrap();
                    println!(
                        " method {} {} code={:x} flags={:x}",
                        enc.method_idx, name, enc.code_off, enc.access_flags
                    );
                    if (target == "Lj;" || target == "Lw60;" || target == "Law2;")
                        && name == "<clinit>"
                        || target == "Lgd1;" && name == "a"
                        || target == "Luu0;" && name == "m"
                        || (target == "Lw60;" || target == "Law2;")
                            && (name == "values" || name == "valueOf")
                    {
                        if let Ok(Some(code)) = d.code_item(enc.code_off) {
                            for ins in decode_all(&code.insns).unwrap() {
                                println!("  {}", desc_insn(&d, &ins));
                            }
                        }
                    }
                }
            }
        }
    }
}
