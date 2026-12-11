#![allow(missing_docs)]
use ovelo_apk::{
    manifest::parse_axml,
    zip::{parse_central_directory, read_entry, ZipLimits},
};
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let pat = std::env::args().nth(2).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &ZipLimits::default()).unwrap();
    for e in &ents {
        if !e.name.starts_with("res/") || !e.name.ends_with(".xml") { continue }
        let Ok(xml) = read_entry(&bytes, e) else { continue };
        let Ok(els) = parse_axml(&xml) else { continue };
        for el in &els {
            if el.name.contains(&pat) {
                let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                println!("{} <{}> {}", e.name, el.name, attrs.join(" ").chars().take(150).collect::<String>());
            }
        }
    }
}
