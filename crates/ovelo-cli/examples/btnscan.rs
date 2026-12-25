#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let path = std::env::args().nth(1).expect("apk");
    let bytes = std::fs::read(&path).expect("read");
    let Some(r) = ApkResources::open(bytes) else { return };
    for id in 0x7f000000u32..0x80000000 {
        if r.type_name(id).as_deref() != Some("layout") { continue; }
        let Some(doc) = r.document(id) else { continue };
        for e in doc.iter() {
            if e.name.contains("Button") {
                let parts: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                println!("{id:#x} {} {}", e.name, parts.join(" "));
            }
        }
    }
}
