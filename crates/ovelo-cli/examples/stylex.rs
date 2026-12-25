//! Dump one style's full parent chain with textAppearance/caps-relevant items.
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    let style = u32::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap();
    let mut cur = style;
    for _ in 0..10 {
        let Some((par, items)) = res.styles_dbg(cur) else { println!("{cur:#x} no style entry"); break };
        let nm = res.entry_name(cur).unwrap_or("?").to_string();
        println!("{cur:#x} {nm} parent={par:#x}");
        for (k, v) in &items {
            let an = res.attr_name(*k).unwrap_or("?").to_string();
            if an.contains("extAppearance") || an.contains("AllCaps") || an == "textAppearanceLabelLarge" {
                println!("    {an} dt={:#x} data={:#x}", v.data_type, v.data);
            }
        }
        if par == 0 || par == cur { break }
        cur = par;
    }
    // resolve the labelLarge attr in AppTheme chain
    if let Some(ta) = res.attr_id_named("textAppearanceLabelLarge") {
        println!("textAppearanceLabelLarge attr={ta:#x}");
        let theme = 0x7f110010u32;
        let mut c = res.style_item(theme, ta).cloned();
        for _ in 0..5 {
            let Some(ev) = c else { println!("  theme lookup MISS"); break };
            println!("  theme item dt={:#x} data={:#x}", ev.data_type, ev.data);
            if ev.data_type == 0x02 { c = res.style_item(theme, ev.data).cloned(); } else {
                if ev.data_type == 0x01 {
                    // what caps does the target declare
                    let caps = res.style_item(ev.data, 0x0101038c);
                    println!("  target style {:#x} caps = {:?}", ev.data, caps.map(|e| format!("{:#x}", e.data)));
                }
                break;
            }
        }
    }
}
