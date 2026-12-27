#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let bytes = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    for id in [0x7f1301b4u32, 0x7f1301b5, 0x7f1301b6, 0x7f1301b7] {
        println!("{id:#x} -> {:?}", r.string_of(id));
    }
    // what references 0x7f090001 anywhere in styles/layouts?
    for (lid, lpath) in r.file_paths_iter() {
        if let Some(doc) = r.document(lid) {
            for el in doc.iter() {
                for a in &el.attrs {
                    let s = format!("{:?}", a.value);
                    if s.contains("7f090001") {
                        println!("{lpath} <{}> {}={s}", el.name, a.name);
                    }
                }
            }
        }
    }
}
