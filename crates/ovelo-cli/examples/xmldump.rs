#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let path = std::env::args().nth(1).expect("apk");
    let id = u32::from_str_radix(std::env::args().nth(2).unwrap().trim_start_matches("0x"), 16).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    println!("name: {:?}", r.entry_name(id));
    let Some(els) = r.document(id) else { println!("no document"); return; };
    for e in els.iter() {
        let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
        println!("{}{} [{}]", "  ".repeat(e.depth as usize), e.name, attrs.join(" "));
    }
}
