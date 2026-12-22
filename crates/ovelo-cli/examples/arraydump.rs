#![allow(missing_docs)]
//! dump array resource items for given hex ids
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    for a in &args[2..] {
        let id = u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap();
        println!("{id:#x} name={:?}", res.resource_name(id));
        let items = res.array_items(id);
        println!("  items={}", items.len());
        for (i, it) in items.iter().take(12).enumerate() {
            println!("  [{i}] type={:#x} data={:#x} str={:?}", it.data_type, it.data, it.string);
        }
    }
}
