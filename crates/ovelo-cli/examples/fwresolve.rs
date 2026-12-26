#![allow(missing_docs)]
//! static check: resolve textSize through a style chain like the runtime does
use ovelo_dexrt::res::ApkResources;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let sid = u32::from_str_radix(std::env::args().nth(2).unwrap().trim_start_matches("0x"), 16).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let Some(res) = ApkResources::open(bytes) else { println!("open fail"); return };
    for (attr, nm) in [(0x0101_0095u32, "textSize"), (0x0101_0098, "textColor"), (0x0101_03ac, "fontFamily")] {
        match res.style_item(sid, attr) {
            Some(ev) => println!("{nm}: dt={:#x} data={:#x} str={:?} px={:?}", ev.data_type, ev.data, ev.string, if ev.data_type == 0x05 { Some(ovelo_dexrt::res::typed_px(ev)) } else { None }),
            None => println!("{nm}: MISS"),
        }
    }
}
