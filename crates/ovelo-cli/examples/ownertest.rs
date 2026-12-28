use ovelo_apk::zip::{parse_central_directory, read_entry};
use ovelo_dex::*;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &Default::default()).unwrap();
    for e in &ents {
        if !e.name.starts_with("classes") || !e.name.ends_with(".dex") { continue; }
        let Ok(dex) = DexFile::parse(read_entry(&bytes, e).unwrap()) else { continue; };
        for cd in dex.class_defs() {
            let owner = dex.type_descriptor(cd.class_idx).unwrap_or_default();
            if owner != "Lsk1;" { continue; }
            let Ok(data) = dex.class_data(cd) else { continue; };
            for m in data.virtual_methods.iter() {
                let mid = dex.method(m.method_idx).unwrap();
                let name = dex.string_rc(mid.name_idx).unwrap().to_string();
                if name != "B" { continue; }
                println!("B code_off={:#x}", m.code_off);
                let code = dex.code_item(m.code_off).unwrap().unwrap();
                let insns = decode_all(&code.insns).unwrap();
                println!("insns len={}", insns.len());
                for (i, insn) in insns.iter().enumerate() {
                    println!("  [{i}] op={:#04x} {} idx={:?}", insn.opcode, insn.name, insn.idx);
                }
                let first = &insns[0];
                if let Some(fidx) = first.idx {
                    let fid = dex.field(fidx).unwrap();
                    let fty = dex.type_descriptor(fid.type_idx as u32).unwrap();
                    let fowner = dex.type_descriptor(fid.class_idx as u32).unwrap();
                    println!("  field owner={} type={}", fowner, fty);
                }
            }
        }
    }
}
