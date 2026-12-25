#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let path = std::env::args().nth(1).expect("apk");
    let bytes = std::fs::read(&path).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    for attr in [0x7f0400f3u32, 0x7f040113, 0x7f040115] {
        println!("attr {attr:#x} = {:?}", r.attr_name(attr));
    }
    for c in [0x7f060032u32, 0x7f060033, 0x7f060034] {
        if let Some(ev) = r.entry_value(c) {
            println!("color {c:#x} ty{:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
        } else {
            println!("color {c:#x} = (no entry)");
        }
    }
    // what colorControlActivated/id does the apk know
    for n in ["colorControlActivated", "colorAccent", "colorPrimary"] {
        println!("{n} id = {:?}", r.attr_id_named(n).map(|i| format!("{i:#x}")));
    }
}
