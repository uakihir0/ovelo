#![allow(missing_docs)]
//! map layout res ids to file paths
use ovelo_apk::{parse_arsc, parse_central_directory, read_entry};
use std::fs;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let data = fs::read(&apk).unwrap();
    let entries = parse_central_directory(&data, &Default::default()).unwrap();
    let ce = entries.1.iter().find(|e| e.name == "resources.arsc").unwrap();
    let arsc = read_entry(&data, ce).unwrap();
    let want: Vec<u32> = std::env::args().skip(2).map(|a| u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap()).collect();
    for pkg in parse_arsc(&arsc).unwrap() {
        for t in &pkg.types {
            for e in &t.entries {
                if want.contains(&e.res_id) {
                    println!("0x{:x} type={} key={} val={:?}", e.res_id, t.name, e.key, e.value.as_ref().map(|v| (v.data_type, format!("{:#x}", v.data))));
                }
            }
        }
        // resolve string pool for values
    }
}
