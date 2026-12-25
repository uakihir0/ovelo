//! Print the app manifest theme and whether its chain binds key attrs.
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    // find theme-ish app styles: names starting with AppTheme or containing .Theme
    for probe in ["AppTheme", "AppTheme.Base", "Theme.Haven", "Base.Theme.Haven"] {
        if let Some(sid) = res.style_id_by_name(probe) {
            println!("{probe} -> {sid:#x}");
            let mut cur = sid;
            for _ in 0..16 {
                let Some((par, items)) = res.styles_dbg(cur) else { break };
                let nm = res.entry_name(cur).unwrap_or("?").to_string();
                println!("  chain {cur:#x} {nm} parent={par:#x} items={}", items.len());
                for (k, v) in &items {
                    let an = res.attr_name(*k).unwrap_or("?").to_string();
                    if an.contains("utton") || an.contains("textAppearance") || an == "buttonStyle" || k == &0x01010048 {
                        println!("      {an} key={k:#x} dt={:#x} data={:#x}", v.data_type, v.data);
                    }
                }
                if par == 0 || par == cur { break }
                cur = par;
            }
        }
    }
    // what does materialButtonStyle attr id look like + the M3 button's textAppearance attr
    if let Some(mattr) = res.attr_id_named("materialButtonStyle") {
        println!("materialButtonStyle attr id = {mattr:#x}");
    }
    if let Some(ta) = res.attr_id_named("textAppearanceLabelLarge") {
        println!("textAppearanceLabelLarge attr id = {ta:#x}");
    }
}
