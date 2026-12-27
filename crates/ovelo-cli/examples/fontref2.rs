#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let bytes = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    for (id, path) in r.file_paths_iter() {
        if path.ends_with("RV.ttf") {
            println!("RV.ttf id={id:#x}");
        }
        if path.contains("font") {
            println!("font file {id:#x} {path}");
        }
    }
    // scan ALL xml docs (layouts + styles + values) for fontFamily
    for (lid, lpath) in r.file_paths_iter() {
        if let Some(doc) = r.document(lid) {
            for el in doc.iter() {
                for a in &el.attrs {
                    if a.name.contains("fontFamily") {
                        println!("{lpath} <{}> {}={:?}", el.name, a.name, a.value);
                    }
                }
            }
        }
    }
}
