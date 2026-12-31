#![allow(missing_docs)]
//! Search binary XML resources for an attribute or element name.
use ovelo_dexrt::res::ApkResources;

fn main() {
    let path = std::env::args().nth(1).expect("apk path");
    let needle = std::env::args().nth(2).unwrap_or_else(|| "layoutDescription".into());
    let bytes = std::fs::read(&path).expect("read apk");
    let Some(r) = ApkResources::open(bytes) else {
        println!("open failed");
        return;
    };
    for ty in 1u32..0x30 {
        for entry in 0u32..0x2000 {
            let id = 0x7f00_0000u32 | (ty << 16) | entry;
            let Some(path) = r.file_path(id) else { continue };
            let Some(els) = r.document(id) else { continue };
            for el in els.iter() {
                let elhit = el.name.contains(&needle);
                let attrs: Vec<_> = el
                    .attrs
                    .iter()
                    .filter(|a| a.name.contains(&needle))
                    .collect();
                if elhit || !attrs.is_empty() {
                    println!(
                        "{id:#x} type={:?} entry={:?} path={path} d{} {}",
                        r.type_name(id),
                        r.entry_name(id),
                        el.depth,
                        el.name
                    );
                    for a in attrs {
                        println!("  attr {}={:?}", a.name, a.value);
                    }
                }
            }
        }
    }
}
