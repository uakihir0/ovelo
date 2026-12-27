//! Check color-state-list resolution for a given resource inside an apk.

use ovelo_dexrt::res::ApkResources;
fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob.clone()).unwrap();
    // find mtrl_btn_stroke_color_selector resource id by name scan
    // use document scan: iterate all entries is not exposed; try known material id range dump via entry_name reverse not possible.
    // Instead: find the style item for strokeColor from the outlined button style chain
    let mut cur = u32::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap();
    for _ in 0..8 {
        let Some((par, items)) = res.styles_dbg(cur) else { println!("end {cur:#x}"); break };
        let nm = res.entry_name(cur).unwrap_or("?").to_string();
        for (k, v) in &items {
            let an = res.attr_name(*k).unwrap_or("?");
            if an.contains("stroke") {
                println!("{nm} item {an} dt={:#x} data={:#x}", v.data_type, v.data);
            }
        }
        if par == 0 || par == cur { break }
        cur = par;
    }
}
