//! Dump a vector drawable's viewport and first path data.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).expect("read");
    let id = u32::from_str_radix(&args[2], 16).expect("hex");
    let res = ovelo_dexrt::res::ApkResources::open(bytes).expect("open");
    if let Some(els) = res.document(id) {
        for el in els.iter().take(8) {
            let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
            println!("d{} {} {}", el.depth, el.name, attrs.join(" "));
        }
    } else { println!("no document"); }
}
