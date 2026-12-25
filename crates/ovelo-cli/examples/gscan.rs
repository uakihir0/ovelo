#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let bytes = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    for (id, path) in r.file_paths_iter() {
        if path.contains("drawable") && path.ends_with(".xml") {
            if let Some(doc) = r.document(id) {
                let names: Vec<&str> = doc.iter().map(|e| e.name.as_str()).collect();
                if names.iter().any(|n| n.contains("gradient")) {
                    println!("{id:#x} {path} root={}", names.first().unwrap_or(&"?"));
                }
            }
        }
    }
}
