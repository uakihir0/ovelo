//! Dump every resource table entry of an apk for bulk inspection.

use ovelo_dexrt::res::ApkResources;
fn main() {
    let blob = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let res = ApkResources::open(blob).unwrap();
    let mut cur = u32::from_str_radix(std::env::args().nth(2).unwrap().trim_start_matches("0x"), 16).unwrap();
    for _ in 0..8 {
        let Some((par, items)) = res.styles_dbg(cur) else { println!("{cur:#x} NO ENTRY"); break };
        let nm = res.entry_name(cur).unwrap_or("?").to_string();
        println!("{cur:#x} {nm} parent={par:#x}");
        for (k, v) in &items {
            let an = res.attr_name(*k).unwrap_or("?");
            println!("    {k:#x} {an} dt={:#x} data={:#x} str={:?}", v.data_type, v.data, v.string);
        }
        if par == 0 || par == cur { break }
        cur = par;
    }
}
