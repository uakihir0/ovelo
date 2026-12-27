#![allow(missing_docs)]
use ovelo_apk::zip::{parse_central_directory, read_entry, ZipLimits};
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &ZipLimits::default()).unwrap();
    let e = ents.iter().find(|e| e.name == "resources.arsc").unwrap();
    let buf = read_entry(&bytes, e).unwrap();
    let pkgs = ovelo_apk::arsc::parse_arsc(&buf).unwrap();
    let mut rows = vec![];
    for p in &pkgs {
        for t in &p.types {
            if t.name != "string" { continue; }
            for en in &t.entries {
                if en.key == "library" {
                    rows.push((en.config.clone(), en.value.as_ref().map(|v| v.data).unwrap_or(0),
                        en.value.as_ref().and_then(|v| v.string.as_ref()).map(|s| s.chars().take(20).collect::<String>())));
                }
            }
        }
    }
    rows.sort();
    rows.dedup();
    println!("configs for library: {}", rows.len());
    for (c, d, v) in &rows { println!("  {c} data={d:#x} val={v:?}"); }
}
