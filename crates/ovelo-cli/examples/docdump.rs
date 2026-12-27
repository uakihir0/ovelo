//! Dump rendered document/page structure of an apk resource for inspection.

use ovelo_dexrt::res::ApkResources;
fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob.clone()).unwrap();
    let id = u32::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap();
    println!("name={:?} path={:?}", res.entry_name(id), res.file_path(id));
    if let Some(els) = res.document(id) {
        for e in els.iter().take(20) {
            println!("d{} {} attrs={:?}", e.depth, e.name, e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect::<Vec<_>>());
        }
    } else { println!("no document"); }
}
