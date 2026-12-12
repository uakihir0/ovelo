#![allow(missing_docs)]
fn main() {
    let path = std::env::args().nth(1).expect("arsc");
    let data = std::fs::read(&path).expect("read");
    let pkgs = ovelo_apk::parse_arsc(&data).expect("parse");
    for pkg in &pkgs {
        for t in &pkg.types {
            if t.name != "attr" { continue }
            for e in &t.entries {
                println!("{:#x} {}", e.res_id, e.key);
            }
        }
    }
}
