#![allow(missing_docs)]
//! Find design-library NavigationView styles in an apk and check whether
//! they carry android:background (0x01010031).
use ovelo_apk::zip::{parse_central_directory, read_entry, ZipLimits};
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &ZipLimits::default()).unwrap();
    let e = ents.iter().find(|e| e.name == "resources.arsc").unwrap();
    let buf = read_entry(&bytes, e).unwrap();
    let pkgs = ovelo_apk::arsc::parse_arsc(&buf).unwrap();
    for p in &pkgs {
        for t in &p.types {
            if t.name != "style" { continue; }
            for en in &t.entries {
                if en.key.contains("NavigationView") || en.key.contains("navigationview") {
                    println!("{} id={:#x} cfg={}", en.key, en.res_id, en.config);
                    for (k, v) in &en.items {
                        println!("  attr {k:#x} dt={:#x} data={:#x}", v.data_type, v.data);
                    }
                }
            }
        }
    }
}
