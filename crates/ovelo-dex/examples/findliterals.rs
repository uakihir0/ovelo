#![allow(missing_docs)]
//! Dex analysis/debugging example tool.

use ovelo_dex::DexFile;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let needle = std::env::args().nth(2).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let d = DexFile::parse(bytes).unwrap();
    for i in 0.. {
        match d.string(i) {
            Ok(s) => {
                if s.contains(&needle) {
                    println!("str#{i}: {s:?}");
                }
            }
            Err(_) => break,
        }
        if i > 200000 {
            break;
        }
    }
}
