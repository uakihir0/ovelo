//! Find AutoCompleteTextView elements in layouts and dump their attrs.
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    for (id, path) in res.file_paths_iter() {
        if res.type_name(id) != Some("layout") { continue; }
        let Some(doc) = res.document(id) else { continue; };
        for el in doc.iter() {
            if el.name.contains("AutoCompleteTextView") || el.name == "AutoCompleteTextView" {
                println!("{path}: <{}>", el.name);
                let parts: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                println!("    {}", parts.join(" "));
            }
        }
    }
}
