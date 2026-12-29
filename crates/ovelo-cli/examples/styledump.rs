#![allow(missing_docs)]
//! generic style-chain dump: styledump <apk-or-arsc> <hex-style-id>
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    let start = u32::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap();
    let mut cur = start;
    for _ in 0..12 {
        let Some((par, items)) = res.styles_dbg(cur) else {
            println!("{cur:#x}: no style entry");
            break;
        };
        println!("chain {cur:#x} ({:?}) parent={par:#x} items={}", res.resource_name(cur), items.len());
        for (k, v) in &items {
            let name = res.attr_name(*k).unwrap_or("?");
            println!("    {k:#x} {name} dt={:#x} data={:#x} str={:?}", v.data_type, v.data, v.string);
        }
        if par == 0 || par == cur {
            break;
        }
        cur = par;
    }
}
