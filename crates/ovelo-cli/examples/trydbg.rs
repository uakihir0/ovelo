//! dump try items + catch types for methods matching owner/name substrings
use ovelo_apk::zip::{parse_central_directory, read_entry};
use ovelo_dex::*;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let owner_pat = std::env::args().nth(2).unwrap();
    let name_pat = std::env::args().nth(3).unwrap_or_default();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &Default::default()).unwrap();
    for e in &ents {
        if !e.name.starts_with("classes") || !e.name.ends_with(".dex") {
            continue;
        }
        let buf = read_entry(&bytes, e).unwrap();
        let dex = match DexFile::parse(buf) {
            Ok(d) => d,
            Err(_) => continue,
        };
        for cd in dex.class_defs() {
            let owner = dex.type_descriptor(cd.class_idx).unwrap_or_default();
            if !owner.contains(&owner_pat) {
                continue;
            }
            let Ok(data) = dex.class_data(cd) else {
                continue;
            };
            for m in data
                .direct_methods
                .iter()
                .chain(data.virtual_methods.iter())
            {
                let Ok(mm) = dex.method(m.method_idx) else {
                    continue;
                };
                let mn = dex.string(mm.name_idx).unwrap_or_default();
                if !mn.contains(&name_pat) {
                    continue;
                }
                let Ok(Some(code)) = dex.code_item(m.code_off) else {
                    continue;
                };
                if code.tries.is_empty() {
                    continue;
                }
                println!("== {owner}.{mn} tries:");
                for t in &code.tries {
                    println!(
                        "  try {:04x}..{:04x} handler_idx={}",
                        t.start_addr,
                        t.start_addr + t.insn_count as u32,
                        t.handler_idx
                    );
                    if let Some(h) = code.handlers.get(t.handler_idx) {
                        for (ty, addr) in &h.handlers {
                            let td = dex.type_descriptor((*ty).into()).unwrap_or_default();
                            println!("    catch {td} -> {:04x}", addr);
                        }
                        if let Some(a) = h.catch_all_addr {
                            println!("    catchall -> {:04x}", a);
                        }
                    }
                }
            }
        }
    }
}
