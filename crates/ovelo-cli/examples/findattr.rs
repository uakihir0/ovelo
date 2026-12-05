use ovelo_dexrt::res::ApkResources;
fn main() {
    let path = std::env::args().nth(1).expect("apk");
    let bytes = std::fs::read(&path).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    let attr = u32::from_str_radix(
        std::env::args().nth(2).unwrap().trim_start_matches("0x"),
        16,
    )
    .unwrap();
    // scan all styles for the attr — need a style listing; use style_attrs over a range
    let mut found = 0;
    for id in 0x7f120000u32..0x7f120500 {
        let items = r.style_attrs(id);
        if items.iter().any(|(k, _)| *k == attr) {
            println!("{id:#x} {:?} defines it", r.entry_name(id));
            found += 1;
            if found > 6 {
                break;
            }
        }
    }
    if found == 0 {
        println!("no style defines {attr:#x}");
    }
}
