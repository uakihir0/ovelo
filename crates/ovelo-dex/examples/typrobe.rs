#![allow(missing_docs)]
use ovelo_dex::DexFile;
fn main() {
    let bytes = std::fs::read(&std::env::args().nth(1).unwrap()).unwrap();
    let d = DexFile::parse(bytes).unwrap();
    for a in std::env::args().skip(2) {
        let idx = u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap();
        println!("type[{idx:#x}] = {:?}", d.type_descriptor(idx));
    }
}
