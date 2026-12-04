use ovelo_dexrt::res::ApkResources;
fn main() {
    let path = std::env::args().nth(1).expect("apk");
    let bytes = std::fs::read(&path).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    let theme: u32 = u32::from_str_radix(
        std::env::args().nth(2).unwrap().trim_start_matches("0x"),
        16,
    )
    .unwrap();
    // 1. find fabStyle attr id
    let fab_attr = r.entry_named("fabStyle", "attr");
    println!(
        "fabStyle attr id: {:?}",
        fab_attr.map(|i| format!("{i:#x}"))
    );
    let Some(fab_attr) = fab_attr else { return };
    // 2. resolve fabStyle in theme -> style ref
    let sv = r.style_item(theme, fab_attr);
    println!("theme fabStyle -> {:?}", sv.map(|e| (e.data_type, e.data)));
    // walk parent chain of theme for fabStyle
    let mut cur = theme;
    for _ in 0..10 {
        if let Some(ev) = r.style_item(cur, fab_attr) {
            println!(
                "  chain {cur:#x} has fabStyle -> dt={:#x} data={:#x}",
                ev.data_type, ev.data
            );
            if ev.data_type == 1 && ev.data != 0 {
                let style_ref = ev.data;
                // 3. look for backgroundTint in that style
                if let Some(bt) = r.entry_named("backgroundTint", "attr") {
                    println!("  backgroundTint attr id: {bt:#x}");
                    if let Some(ev2) = r.style_item(style_ref, bt) {
                        println!(
                            "  style {style_ref:#x} backgroundTint -> dt={:#x} data={:#x} str={:?}",
                            ev2.data_type, ev2.data, ev2.string
                        );
                        // chase ?attr/
                        if ev2.data_type == 2 {
                            let mut cur2 = theme;
                            for _ in 0..10 {
                                if let Some(ev3) = r.style_item(cur2, ev2.data) {
                                    let nm = r.entry_name(ev2.data).unwrap_or("?");
                                    println!("    chase {nm} in {cur2:#x} -> dt={:#x} data={:#x} str={:?}", ev3.data_type, ev3.data, ev3.string);
                                    break;
                                }
                                match r.style_parent(cur2) {
                                    Some(p) if p != 0 && p != cur2 => cur2 = p,
                                    _ => {
                                        println!("    chase END not found");
                                        break;
                                    }
                                }
                            }
                        }
                    } else {
                        println!("  style {style_ref:#x} has NO backgroundTint item — items:");
                        for (k, v) in r.style_attrs(style_ref).iter().take(30) {
                            let nm = r.entry_name(*k).or_else(|| r.attr_name(*k)).unwrap_or("?");
                            println!("    {k:#x} {nm} dt={:#x} data={:#x}", v.data_type, v.data);
                        }
                    }
                }
            }
            break;
        }
        match r.style_parent(cur) {
            Some(p) if p != 0 && p != cur => cur = p,
            _ => {
                println!("  chain END: fabStyle not found in theme chain");
                break;
            }
        }
    }
}
