//! Dump selected resource-table entries for debugging resource resolution.
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    for id in [0x7f100008u32, 0x7f100188, 0x7f0300c6] {
        println!("{id:#x} name={:?} entry={:?}", res.resource_name(id), res.entry_value(id).map(|e| (e.data_type, format!("{:#x}", e.data))));
    }
    // scan for any style entries at all
    let mut found = 0;
    for id in 0x7f100000u32..0x7f101000 {
        if res.resource_name(id).is_some() {
            if found < 6 { println!("  exists {id:#x} {:?}", res.resource_name(id)); }
            found += 1;
        }
    }
    println!("type-0x10 entries: {found}");
}
