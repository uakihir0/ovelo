//! Style chain probe: walks style parents/items and theme-attr resolution.
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    let style = u32::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap();
    {
        let mut cur = style;
        for _ in 0..10 {
            let Some((par, items)) = res.styles_dbg(cur) else { break };
            println!("chain {cur:#x} parent={par:#x} items={}", items.len());
            for (k, v) in &items {
                let name = res.attr_name(*k).unwrap_or("?").to_string();
                println!("    {k:#x} {name} dt={:#x} data={:#x}", v.data_type, v.data);
            }
            if par == 0 || par == cur { break }
            cur = par;
        }
    }
    let (parent, items) = res.styles_dbg(style).unwrap_or((0, vec![]));
    println!("style {style:#x} parent={parent:#x} items={}", items.len());
    for (k, v) in &items {
        let name = res.attr_name(*k).unwrap_or("?").to_string();
        println!("  {k:#x} {name} dt={:#x} data={:#x} str={:?}", v.data_type, v.data, v.string);
    }
    if let Some(tint) = res.attr_id_named("backgroundTint") {
        println!("backgroundTint attr = {tint:#x} resolved = {:?}", res.style_item(style, tint).map(|e| (e.data_type, format!("{:#x}", e.data), e.string.clone())));
    }
    if let Some(tint) = res.attr_id_named("materialButtonStyle") {
        println!("materialButtonStyle attr = {tint:#x} theme-value = {:?}", res.style_item(style, tint).map(|e| (e.data_type, format!("{:#x}", e.data), e.string.clone())));
    }
    if args.len() > 3 {
        let cid = u32::from_str_radix(args[3].trim_start_matches("0x"), 16).unwrap();
        let mut cur = cid;
        for _ in 0..6 {
            match res.entry_value(cur).cloned() {
                Some(ev) => {
                    println!("  entry {cur:#x} dt={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
                    if ev.data_type == 0x01 { cur = ev.data; } else { break; }
                }
                None => { println!("  entry {cur:#x} MISSING"); break; }
            }
        }
    }
    if args.len() > 3 {
        let cid = u32::from_str_radix(args[3].trim_start_matches("0x"), 16).unwrap();
        match res.document(cid) {
            Some(doc) => for el in doc.iter().take(10) {
                println!("  doc d{} {} {:?}", el.depth, el.name, el.attrs.iter().map(|a| (a.name.clone(), format!("{:?}", a.value))).collect::<Vec<_>>());
            },
            None => println!("  doc NONE"),
        }
    }
    if args.len() > 3 {
        let cid = u32::from_str_radix(args[3].trim_start_matches("0x"), 16).unwrap();
        match res.style_item(style, cid).cloned() {
            Some(ev) => println!("  theme-attr {cid:#x} -> dt={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string),
            None => println!("  theme-attr {cid:#x} -> NONE"),
        }
        println!("  attrname = {:?}", res.attr_name(cid));
    }
    for (k, v) in res.style_attrs(style) {
        let name = res.attr_name(k).unwrap_or("?").to_string();
        println!("  chased {k:#x} {name} dt={:#x} data={:#x}", v.data_type, v.data);
    }
}
