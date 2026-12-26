//! Scan styles binding a given attr and dump backgroundTint/containerColor items in target chains.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).expect("read");
    let attr = u32::from_str_radix(&args[2], 16).expect("hex");
    let res = ovelo_dexrt::res::ApkResources::open(bytes).expect("open");
    for (sid, items) in res.style_items_dbg_all() {
        for (a, ev) in &items {
            if *a == attr && ev.data_type == 0x01 {
                let target = ev.data;
                println!("style {sid:#x} binds attr -> {target:#x}");
                // walk target chain for backgroundTint
                let mut cur = Some(target);
                for _ in 0..8 {
                    let Some(st) = cur else { break };
                    if let Some((_p, items2)) = res.styles_dbg(st) {
                        for (a2, ev2) in &items2 {
                            let nm = res.attr_name(*a2).unwrap_or("?");
                            if nm.contains("backgroundTint") || nm.contains("containerColor") {
                                println!("  chain {st:#x} item {nm} dt={:#x} data={:#x}", ev2.data_type, ev2.data);
                            }
                        }
                    }
                    cur = res.style_parent(st);
                }
            }
        }
    }
}
