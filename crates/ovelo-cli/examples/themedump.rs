#![allow(missing_docs)]
//! Dump all items of a style chain with names — theme diagnostics.
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    let style = u32::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap();
    let depth: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(3);
    let mut cur = style;
    for _ in 0..depth {
        let Some((par, items)) = res.styles_dbg(cur) else { println!("{cur:#x} no entry"); break };
        let nm = res.entry_name(cur).unwrap_or("?").to_string();
        println!("{cur:#x} {nm} parent={par:#x} items={}", items.len());
        for (k, v) in &items {
            let an = res.attr_name(*k).unwrap_or("?").to_string();
            if an.contains("olor") || an.contains("Background") {
                println!("    {an} dt={:#x} data={:#x}", v.data_type, v.data);
            }
        }
        if par == 0 || par == cur { break }
        cur = par;
    }
}
