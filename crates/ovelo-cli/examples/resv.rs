#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let blob = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let res = ApkResources::open(blob).unwrap();
    for a in std::env::args().skip(2) {
        let id = u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap();
        println!("{id:#x} name={:?} val={:?}", res.resource_name(id), res.entry_value(id).map(|e| (e.data_type, format!("{:#x}", e.data))));
    }
}
