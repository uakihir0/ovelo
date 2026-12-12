//! resdump — dump resource entries matching a name filter from a raw
//! resources.arsc with their config buckets. Analysis tooling for
//! resource-resolution investigations (cont.1542 fossify night chain).
//!
//! usage: cargo run -p ovelo-apk --example resdump -- <resources.arsc> [name-filter]

fn main() {
    let path = std::env::args().nth(1).expect("path to resources.arsc");
    let filter = std::env::args().nth(2).unwrap_or_default();
    let data = std::fs::read(&path).expect("read");
    let pkgs = ovelo_apk::parse_arsc(&data).expect("parse");
    for pkg in &pkgs {
        for t in &pkg.types {
            if t.name != "color" {
                continue;
            }
            for e in &t.entries {
                if !e.key.contains(&filter) {
                    continue;
                }
                let v = e
                    .value
                    .as_ref()
                    .map(|v| format!("type={:#x} data={:#x} str={:?}", v.data_type, v.data, v.string))
                    .unwrap_or_else(|| "complex".into());
                println!("{} {} [{:#x}] cfg={} {}", pkg.name, e.key, e.res_id, e.config, v);
            }
        }
    }
}
