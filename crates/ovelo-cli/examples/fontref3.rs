#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let bytes = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    // entry name for 0x7f090001 and which type chunk it is
    for (id, path) in r.file_paths_iter() {
        println!("{id:#x} {path}");
    }
}
