//! Print the app theme id + parent chain names for caps-lane analysis.
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    // find the application theme: scan manifest is complex — instead
    // print all styles whose parent is a framework (0x0103xxxx) id
    for (id, name) in res.entry_names_iter() {
        if res.type_name(id) != Some("style") { continue; }
        if !name.contains("Theme") && !name.starts_with("App") { continue; }
        if let Some(par) = res.style_parent(id) {
            if par >= 0x0100_0000 && par < 0x0104_0000 {
                println!("{id:#x} {name} parent-framework={par:#x}");
            }
        }
    }
}
