#![allow(missing_docs)]
//! Use ovelo_apk::arsc::parse_arsc to inspect the string entries for 'library'.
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
            if t.name != "string" { continue; }
            for en in &t.entries {
                if en.key == "library" || en.key == "about" || en.key == "abc_capital_on" {
                    println!("{} id={:#x} config={} dt={:#x} data={:#x} val={:?}", en.key, en.res_id, en.config,
                        en.value.as_ref().map(|v| v.data_type).unwrap_or(0),
                        en.value.as_ref().map(|v| v.data).unwrap_or(0),
                        en.value.as_ref().and_then(|v| v.string.as_ref()).map(|s| s.chars().take(25).collect::<String>()));
                }
            }
        }
    }
}
