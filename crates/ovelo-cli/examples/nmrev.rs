use ovelo_dexrt::res::ApkResources;
fn main() {
    let path = std::env::args().nth(1).expect("apk");
    let bytes = std::fs::read(&path).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    for name in std::env::args().skip(2) {
        println!(
            "{name} -> {:?}",
            r.attr_id_named(&name).map(|i| format!("{i:#x}"))
        );
    }
}
