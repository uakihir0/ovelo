use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    for sty in ["AppTheme", "AppTheme.Base"] {
        let Some(sid) = res.typed_id_named(sty, "style") else { println!("{sty} id NONE"); continue };
        println!("{sty} id={sid:#x}");
        let mut cur = sid;
        for _ in 0..12 {
            let Some((par, items)) = res.styles_dbg(cur) else { println!("  chain {cur:#x} MISSING"); break };
            println!("  chain {cur:#x} parent={par:#x} items={}", items.len());
            if par == 0 || par == cur { break }
            cur = par;
        }
        for attr in ["colorPrimaryContainer", "colorTertiaryContainer", "colorSecondaryContainer"] {
            if let Some(aid) = res.attr_id_named(attr) {
                match res.style_item(sid, aid) {
                    Some(ev) => println!("  {attr} ({aid:#x}) -> dt={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string),
                    None => println!("  {attr} ({aid:#x}) -> NONE in theme"),
                }
            } else { println!("  {attr} attr id NONE"); }
        }
    }
}
