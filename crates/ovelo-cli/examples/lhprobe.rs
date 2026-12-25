#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let bytes = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    for (lid, lpath) in r.file_paths_iter() {
        if !lpath.contains("layout") { continue }
        if let Some(doc) = r.document(lid) {
            let txt: Vec<String> = doc.iter().flat_map(|e| e.texts.clone()).collect();
            let attrs: Vec<String> = doc.iter().flat_map(|e| e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect::<Vec<_>>()).collect();
            let joined = attrs.join(" ");
            if joined.contains("STATUS") || joined.contains("status") || txt.iter().any(|t| t.contains("STATUS")) {
                println!("== {lpath}");
                for e in doc.iter() {
                    let line: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    println!("  {} {}", e.name, line.join(" "));
                }
            }
        }
    }
}
