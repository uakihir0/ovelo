#![allow(missing_docs)]
//! dump array resource items for given hex ids, chasing string references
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
        let mut holes = 0;
        for (i, it) in items.iter().enumerate() {
            let chase = if it.data_type == 0x01 {
                match res.string_of(it.data) {
                    Some(s) => format!("ok {:?}", &s[..s.len().min(24)]),
                    None => {
                        holes += 1;
                        "MISSING".to_string()
                    }
                }
            } else {
                format!("direct {:?}", it.string)
            };
            if i < 8 || holes > 0 {
                println!("  [{i}] type={:#x} data={:#x} -> {}", it.data_type, it.data, chase);
            }
        }
        println!("  holes={holes}/{}", items.len());
    }
}
