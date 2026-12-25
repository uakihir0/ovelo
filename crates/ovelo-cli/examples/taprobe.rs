#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let bytes = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    // find styles defining android:background (0x010100d4)
    let users = r.styles_with_attr(0x010100d4);
    for (sid, name) in users.iter().take(30) {
        if name.contains("extAppearance") || name.contains("Header") || name.contains("header") {
            let ev = r.style_item(*sid, 0x010100d4).unwrap();
            println!("{sid:#x} {name}: bg dt={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
        }
    }
    println!("total styles with bg: {}", users.len());
}
