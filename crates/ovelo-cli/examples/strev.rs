#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let blob = std::fs::read(&apk).unwrap();
    let res = ApkResources::open(blob).unwrap();
    for id in [0x7f13019au32, 0x7f13001b, 0x7f130007] {
        if let Some(v) = res.entry_value(id) {
            println!("{id:#x} dt={:#x} data={:#x} str={:?}", v.data_type, v.data,
                v.string.as_ref().map(|s| s.chars().take(40).collect::<String>()));
        } else { println!("{id:#x} NO ENTRY"); }
    }
}
