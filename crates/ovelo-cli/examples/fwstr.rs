//! Probe framework string resources inside an apk or framework blob.

use ovelo_dexrt::res::ApkResources;
fn main() {
    let blob = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let res = ApkResources::open(blob).unwrap();
    for hex in std::env::args().skip(2) {
        let id = u32::from_str_radix(hex.trim_start_matches("0x"), 16).unwrap();
        let nm = res.entry_name(id).unwrap_or("?");
        println!("{id:#x} {nm} = {:?}", res.string_of(id));
    }
}
