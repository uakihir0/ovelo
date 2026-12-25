#![allow(missing_docs)]
//! Dump spinnerStyle bindings through a theme chain + the resolved style's background.
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    let theme = u32::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap();
    // find spinnerStyle attr ids (app ns)
    let spin_attr = res.attr_id_named("spinnerStyle");
    println!("spinnerStyle attr id: {spin_attr:#x?}");
    let drop_attr = res.attr_id_named("dropDownSpinnerStyle");
    println!("dropDownSpinnerStyle attr id: {drop_attr:#x?}");
    for (label, aid) in [("spinnerStyle", spin_attr), ("dropDownSpinnerStyle", drop_attr)] {
        let Some(aid) = aid else { continue };
        let mut cur = theme;
        for _ in 0..24 {
            let Some((par, items)) = res.styles_dbg(cur) else { break };
            if let Some((_, v)) = items.iter().find(|(k, _)| *k == aid) {
                let nm = res.entry_name(cur).unwrap_or("?").to_string();
                println!("{label}: bound at {cur:#x} {nm} dt={:#x} data={:#x}", v.data_type, v.data);
                // chase the style ref and dump its background item
                if v.data_type == 0x01 && v.data != 0 {
                    let mut c2 = v.data;
                    for _ in 0..10 {
                        let Some((p2, it2)) = res.styles_dbg(c2) else { break };
                        let nm2 = res.entry_name(c2).unwrap_or("?").to_string();
                        for (k, val) in &it2 {
                            let an = res.attr_name(*k).unwrap_or("?").to_string();
                            if an == "background" || *k == 0x01010064 {
                                println!("  style {c2:#x} {nm2} background dt={:#x} data={:#x}", val.data_type, val.data);
                            }
                        }
                        if p2 == 0 || p2 == c2 { break }
                        c2 = p2;
                    }
                }
                break;
            }
            if par == 0 || par == cur { break }
            cur = par;
        }
    }
}
