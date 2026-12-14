//! Scan compiled layout XML resources for toolbar attributes.
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    // scan layout resources for toolbar elements; dump attrs
    for e in 0u32..0x400 {
        let id = 0x7f0e0000u32 | e;  // layout type guess — scan several types
        for t in [0x0eu32, 0x0d, 0x0c, 0x0f] {
            let id = (0x7fu32 << 24) | (t << 16) | e;
            if let Some(doc) = res.document(id) {
                let mut has_tb = false;
                for el in doc.iter() {
                    if el.name.to_lowercase().contains("toolbar") { has_tb = true; }
                }
                if has_tb {
                    println!("layout {id:#x}");
                    for el in doc.iter() {
                        if el.name.to_lowercase().contains("toolbar") {
                            for a in &el.attrs {
                                println!("  tb attr {:?} = {:?}", a.name, a.value);
                            }
                        }
                    }
                }
            }
        }
        let _ = id;
    }
}
