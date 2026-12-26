#![allow(missing_docs)]
//! static check: walk theme attr resolution chains like the runtime does
use ovelo_dexrt::res::ApkResources;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let Some(res) = ApkResources::open(bytes) else { println!("open fail"); return };
    // args: theme_id attr_id — resolve attr through theme, print target style items
    if std::env::args().nth(2).as_deref() == Some("scan") {
        let attr = u32::from_str_radix(std::env::args().nth(3).unwrap().trim_start_matches("0x"), 16).unwrap();
        let mut hits = 0;
        for id in 0x7f01_0000u32..0x7f20_0000 {
            if let Some(ev) = res.style_item(id, attr) {
                if hits < 12 { println!("style {id:#x} defines {attr:#x}: dt={:#x} data={:#x}", ev.data_type, ev.data); }
                hits += 1;
            }
        }
        println!("total {hits}");
        return;
    }

    // args: chain theme_id attr_id — full emulation: walk parents, chase TYPE_ATTRIBUTE hops
    if std::env::args().nth(2).as_deref() == Some("chain") {
        let theme = u32::from_str_radix(std::env::args().nth(3).unwrap().trim_start_matches("0x"), 16).unwrap();
        let mut attr = u32::from_str_radix(std::env::args().nth(4).unwrap().trim_start_matches("0x"), 16).unwrap();
        for hop in 0..4 {
            let mut cur = Some(theme);
            let mut found = None;
            for _ in 0..12 {
                let Some(t) = cur else { break };
                if let Some(ev) = res.style_item(t, attr) { found = Some((t, ev.data_type, ev.data)); break; }
                cur = res.style_parent(t);
            }
            match found {
                Some((t, dt, data)) => {
                    println!("hop{hop}: attr {attr:#x} found in theme/style {t:#x}: dt={dt:#x} data={data:#x} ({})", res.entry_name(data).unwrap_or("?"));
                    if dt == 0x02 { attr = data; continue; }
                    if dt == 0x01 && data != 0 {
                        // print target style items incl parent walk
                        let mut scur = Some(data);
                        for _ in 0..10 {
                            let Some(s) = scur else { break };
                            println!("  style {s:#x} ({})", res.entry_name(s).unwrap_or("?"));
                            for a in [0x0101_00d4u32, 0x0101_0095, 0x0101_0098, 0x0101_0034, 0x0101_012f] {
                                if let Some(ev) = res.style_item(s, a) {
                                    println!("    {a:#x} -> dt={:#x} data={:#x} {}", ev.data_type, ev.data, res.entry_name(ev.data).unwrap_or(""));
                                }
                            }
                            scur = res.style_parent(s);
                        }
                    }
                    return;
                }
                None => { println!("hop{hop}: attr {attr:#x} MISS in theme chain"); return; }
            }
        }
        return;
    }
    let theme = u32::from_str_radix(std::env::args().nth(2).unwrap().trim_start_matches("0x"), 16).unwrap();
    let attr = u32::from_str_radix(std::env::args().nth(3).unwrap().trim_start_matches("0x"), 16).unwrap();
    println!("type of attr {attr:#x}: {:?}", res.type_name(attr));
    match res.style_item(theme, attr) {
        Some(ev) => {
            println!("theme item: dt={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
            if ev.data_type == 0x01 && ev.data != 0 {
                let sid = ev.data;
                println!("style {sid:#x} type: {:?}", res.type_name(sid));
                for (a, nm) in [(0x0101_0095u32, "textSize"), (0x0101_0098, "textColor"), (0x0101_00d4, "background"), (0x0101_012f, "minWidth"), (0x0101_020b, "borderless?")] {
                    match res.style_item(sid, a) {
                        Some(ev) => println!("  {nm}: dt={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string),
                        None => println!("  {nm}: MISS"),
                    }
                }
            }
        }
        None => println!("theme attr MISS"),
    }
}
