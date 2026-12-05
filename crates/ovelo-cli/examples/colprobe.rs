use ovelo_dexrt::res::ApkResources;
fn main() {
    let path = std::env::args().nth(1).expect("apk");
    let bytes = std::fs::read(&path).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    for a in std::env::args().skip(2) {
        let id = u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap();
        let ev = r.entry_value(id);
        println!(
            "{id:#x} {:?} -> {:?}",
            r.entry_name(id),
            ev.map(|e| (
                format!("dt={:#x}", e.data_type),
                format!("data={:#x}", e.data),
                e.string.as_deref().map(|s| s.to_string())
            ))
        );
    }
}
