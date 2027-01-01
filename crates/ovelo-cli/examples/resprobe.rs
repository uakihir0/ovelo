//! Resource identity probe: type/name/xml for ids.
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    for a in &args[2..] {
        let id = u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap();
        let path = res.file_path(id).unwrap_or("?");
        println!("{id:#x} path={path} ev={:?}", res.entry_value(id).map(|e| (e.data_type, format!("{:#x}", e.data), e.string.clone())));
        if let Some(doc) = res.document(id) {
            for el in doc.iter().take(4) {
                println!("  d{} {} attrs={:?}", el.depth, el.name, el.attrs.iter().map(|x| x.name.clone()).collect::<Vec<_>>());
            }
        } else {
            println!("  no-xml-doc");
        }
    }
}
