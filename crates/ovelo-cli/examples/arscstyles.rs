//! Inspect style entries and attribute ownership in an APK resources table.
use ovelo_apk::{parse_arsc, parse_central_directory, read_entry};
use std::fs;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let target: u32 = u32::from_str_radix(&std::env::args().nth(2).unwrap(), 16).unwrap();
    let attr: u32 = std::env::args().nth(3).map(|a| u32::from_str_radix(&a, 16).unwrap()).unwrap_or(0);
    let data = fs::read(&apk).unwrap();
    let entries = parse_central_directory(&data, &Default::default()).unwrap();
    let ce = entries.1.iter().find(|e| e.name == "resources.arsc").unwrap();
    let arsc = read_entry(&data, ce).unwrap();
    for pkg in parse_arsc(&arsc).unwrap() {
        for t in &pkg.types {
            if t.name != "style" { continue; }
            for e in &t.entries {
                if attr != 0 {
                    if e.items.iter().any(|(k, _)| *k == attr) {
                        println!("style 0x{:x} cfg={} defines attr 0x{:x} (parent=0x{:x} key={})", e.res_id, e.config, attr, e.parent, e.key);
                    }
                } else if e.res_id == target {
                    println!("id=0x{:x} cfg={} parent=0x{:x} items={} key={}", e.res_id, e.config, e.parent, e.items.len(), e.key);
                for (k, v) in &e.items {
                    println!("  attr 0x{:x} = type 0x{:x} data 0x{:x}", k, v.data_type, v.data);
                }
                }
            }
        }
    }
}
