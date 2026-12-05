use ovelo_dexrt::res::ApkResources;
fn main() {
    let path = std::env::args().nth(1).expect("apk");
    let bytes = std::fs::read(&path).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    let mut cur = u32::from_str_radix(
        std::env::args().nth(2).unwrap().trim_start_matches("0x"),
        16,
    )
    .unwrap();
    for _ in 0..16 {
        let nm = r.entry_name(cur).unwrap_or("?").to_string();
        let nitems = r.style_attrs(cur).len();
        println!("{cur:#x} {nm} items={nitems}");
        match r.style_parent(cur) {
            Some(p) if p != 0 && p != cur => cur = p,
            _ => {
                // try dot-notation
                if let Some((base, _)) = nm.rsplit_once('.') {
                    if let Some(id) = r.attr_id_named("") {
                        let _ = id;
                    }
                    println!("  (dot base: {base})");
                }
                break;
            }
        }
    }
}
