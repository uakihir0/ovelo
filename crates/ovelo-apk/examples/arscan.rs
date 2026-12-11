//! arscan — find resource ids by key-name filter across all types.
use ovelo_apk::parse_arsc;
fn main() {
    let path = std::env::args().nth(1).expect("resources.arsc path");
    let filter = std::env::args().nth(2).unwrap_or_default();
    let data = std::fs::read(&path).expect("read");
    let pkgs = parse_arsc(&data).expect("parse");
    for pkg in &pkgs {
        for t in &pkg.types {
            for e in &t.entries {
                if !filter.is_empty() && !e.key.contains(&filter) {
                    continue;
                }
                let v = e
                    .value
                    .as_ref()
                    .map(|v| format!("t:{:#x} d:{:#x} {:?}", v.data_type, v.data, v.string))
                    .unwrap_or_else(|| "complex".into());
                println!("{}/{} [{:#x}] cfg={} {}", t.name, e.key, e.res_id, e.config, v);
            }
        }
    }
}
