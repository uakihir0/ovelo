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
