#![allow(missing_docs)]
use ovelo_apk::{parse_arsc, parse_central_directory, read_entry};
use std::fs;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let data = fs::read(&apk).unwrap();
    let entries = parse_central_directory(&data, &Default::default()).unwrap();
    let ce = entries.1.iter().find(|e| e.name == "resources.arsc").unwrap();
    let arsc = read_entry(&data, ce).unwrap();
    for pkg in parse_arsc(&arsc).unwrap() {
        for t in &pkg.types {
            for e in &t.entries {
                for (k, v) in &e.items {
                    if v.data == 0x7f090001 {
                        println!("type={} style/entry 0x{:x} cfg={} key={} attr=0x{:x}", t.name, e.res_id, e.config, e.key, k);
                    }
                }
                if let Some(v) = &e.value {
                    if v.data == 0x7f090001 {
                        println!("VALUE type={} 0x{:x} cfg={} key={}", t.name, e.res_id, e.config, e.key);
                    }
                }
            }
        }
    }
}
