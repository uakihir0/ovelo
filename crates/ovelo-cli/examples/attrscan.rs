#![allow(missing_docs)]
// scan which attr ids the m3 bottom navigation styles reference
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let Some(res) = ovelo_dexrt::res::ApkResources::open(bytes) else { println!("open fail"); return };
    for id in 0x7f01_0000u32..0x7f20_0000 {
        let name = res.entry_name(id).unwrap_or("");
        if (name.contains("BottomNavigation") || name.contains("NavigationBar")) && res.type_name(id) == Some("style") {
            println!("style {id:#x} {name}");
            let items = res.style_attrs(id);
            if !items.is_empty() {
                for (a, ev) in &items {
                    println!("  attr {a:#x} dt={:#x} data={:#x} {}", ev.data_type, ev.data, res.entry_name(ev.data).unwrap_or(""));
                }
            }
        }
    }
}
