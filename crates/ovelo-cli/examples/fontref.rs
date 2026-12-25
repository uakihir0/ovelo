#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let bytes = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    // find res id of fk.ttf
    for (id, path) in r.file_paths_iter() {
        if path.ends_with("fk.ttf") {
            println!("fk.ttf id={id:#x}");
            // scan layouts for fontFamily referencing it or @font
            for (lid, lpath) in r.file_paths_iter() {
                if lpath.contains("layout") {
                    if let Some(doc) = r.document(lid) {
                        for el in doc.iter() {
                            for a in &el.attrs {
                                if a.name.contains("fontFamily") || a.name.contains("font") {
                                    println!("{lpath} <{}> {}={:?}", el.name, a.name, a.value);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
