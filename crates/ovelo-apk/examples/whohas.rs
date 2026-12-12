#![allow(missing_docs)]
fn main() {
    let path = std::env::args().nth(1).expect("arsc");
    let want = u32::from_str_radix(std::env::args().nth(2).unwrap().trim_start_matches("0x"), 16).unwrap();
    let data = std::fs::read(&path).expect("read");
    let pkgs = ovelo_apk::parse_arsc(&data).expect("parse");
    for pkg in &pkgs {
        for t in &pkg.types {
            if t.name != "style" { continue }
            for e in &t.entries {
                // complex entries: items are (attr, value) pairs — the
                // arsc parser exposes them how? scan raw via style items if available
                if !e.items.is_empty() { let items = &e.items;
                    for (a, v) in items {
                        if *a == want {
                            println!("{} carries {want:#x} -> type={:#x} data={:#x} {:?}", e.key, v.data_type, v.data, v.string);
                        }
                    }
                }
            }
        }
    }
}
