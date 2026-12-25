#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let bytes = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    for id in [0x7f040109u32, 0x7f04010b, 0x7f0400fc] {
        println!("{id:#x} name={:?}", r.attr_name(id));
    }
    // colorPrimary resolution in the actual app theme — find app theme first
}
