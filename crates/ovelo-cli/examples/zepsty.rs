//! Inspect style resolution for a target widget family inside an apk.

use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob.clone()).unwrap();
    let style = u32::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap();
    let mut cur = style;
    for _ in 0..8 {
        let Some((par, items)) = res.styles_dbg(cur) else { println!("end {cur:#x}"); break };
        let nm = res.entry_name(cur).unwrap_or("?").to_string();
        println!("chain {cur:#x} {nm} items={} parent={par:#x}", items.len());
        for (k, v) in &items {
            let an = res.attr_name(*k).unwrap_or("?");
            println!("  item {an} {k:#x} dt={:#x} data={:#x}", v.data_type, v.data);
        }
        if par == 0 || par == cur { break }
        cur = par;
    }
}
