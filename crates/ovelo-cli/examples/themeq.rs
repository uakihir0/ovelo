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
    let attr: u32 = u32::from_str_radix(
        std::env::args().nth(3).unwrap().trim_start_matches("0x"),
        16,
    )
    .unwrap();
    // walk the chain like style_item should
    let mut cur = theme;
    for hop in 0..12 {
        if let Some(ev) = r.style_item(cur, attr) {
            println!(
                "hit at hop {hop} style {cur:#x}: dt={:#x} data={:#x} str={:?}",
                ev.data_type, ev.data, ev.string
            );
            return;
        }
        match r.style_parent(cur) {
            Some(p) if p != 0 && p != cur => cur = p,
            _ => {
                println!("NOT FOUND in chain ({} hops)", hop);
                return;
            }
        }
    }
    println!("chain exhausted");
}
