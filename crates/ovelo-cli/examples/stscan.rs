//! Scan entry names for a substring and print res ids.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).expect("read");
    let res = ovelo_dexrt::res::ApkResources::open(bytes).expect("open");
    let needle = args[2].to_lowercase();
    for (id, name) in res.entry_names_dbg() {
        if name.to_lowercase().contains(&needle) {
            println!("{id:#x} {name}");
        }
    }
}
