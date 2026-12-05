use ovelo_dexrt::res::ApkResources;
fn main() {
    let path = std::env::args().nth(1).expect("apk");
    let bytes = std::fs::read(&path).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    let theme = u32::from_str_radix(
        std::env::args().nth(2).unwrap().trim_start_matches("0x"),
        16,
    )
    .unwrap();
    for a in std::env::args().skip(3) {
        let id = u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap();
        match r.style_item(theme, id) {
            Some(ev) => println!(
                "{id:#x} {:?}: dt={:#x} data={:#x} str={:?}",
                r.entry_name(id),
                ev.data_type,
                ev.data,
                ev.string
            ),
            None => println!("{id:#x} {:?}: NOT FOUND", r.entry_name(id)),
        }
    }
}
