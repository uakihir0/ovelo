#![allow(missing_docs)]
//! Dump every res/menu*.xml document's item elements + attrs.

use ovelo_dexrt::res::ApkResources;
fn main() {
    let path = std::env::args().nth(1).expect("apk path");
    let bytes = std::fs::read(&path).expect("read apk");
    let Some(r) = ApkResources::open(bytes) else {
        println!("open failed");
        return;
    };
    for id in 0x7f000000u32..0x80000000 {
        if r.type_name(id).as_deref() != Some("menu") {
            continue;
        }
        let Some(doc) = r.document(id) else { continue };
        println!("== menu {id:#x}");
        for e in doc.iter() {
            if e.name == "item" {
                let mut parts = vec![];
                for a in &e.attrs {
                    parts.push(format!("{}={:?}", a.name, a.value));
                }
                println!("  d{} item {}", e.depth, parts.join(" "));
            }
        }
    }
}
