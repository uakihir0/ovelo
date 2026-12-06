#![allow(missing_docs)]
// Chase a theme's parent chain and report where an attr resolves.
// usage: themecrawl <apk> <theme_id_hex> <attr_id_hex>...
use ovelo_dexrt::res::ApkResources;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(bytes).unwrap();
    let theme = u32::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap();
    let attrs: Vec<u32> = args[3..]
        .iter()
        .map(|a| u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap())
        .collect();
    // scan: which styles anywhere define each attr?
    for a in &attrs {
        let mut n = 0;
        for (sid, nm) in res.styles_with_attr(*a).into_iter().take(8) {
            println!("attr {a:#x} defined in {sid:#x} {nm}");
            n += 1;
        }
        if n == 0 {
            println!("attr {a:#x} defined in NO style in this arsc");
        }
    }
    for a in &attrs {
        match res.style_item(theme, *a) {
            Some(ev) => println!("style_item({theme:#x}, {a:#x}) = dt={:#x} data={:#x}", ev.data_type, ev.data),
            None => println!("style_item({theme:#x}, {a:#x}) = NONE"),
        }
    }
    let mut cur = theme;
    for depth in 0..32 {
        let Some((parent, items)) = res.styles_dbg(cur) else {
            println!("chain[{depth}] {cur:#x} MISSING from styles map — chase dies");
            return;
        };
        let name = res.entry_name(cur).unwrap_or_default().to_string();
        let hits: Vec<String> = attrs
            .iter()
            .filter(|a| items.iter().any(|(k, _)| k == *a))
            .map(|a| format!("{a:#x}"))
            .collect();
        println!(
            "chain[{depth}] {cur:#x} {name} parent={:#x} items={} hits={:?}",
            parent,
            items.len(),
            hits
        );
        let mut p = parent;
        if p == 0 {
            if let Some((base, _)) = name.rsplit_once('.') {
                if let Some(id) = res.style_id_by_name(base) {
                    if id != cur {
                        p = id;
                    }
                }
            }
        }
        if p == 0 {
            println!("chain ends — attrs unresolved");
            return;
        }
        cur = p;
    }
}
