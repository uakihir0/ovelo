//! Find resource entries binding a target attribute or value inside an apk.

use ovelo_dexrt::res::ApkResources;
fn main() {
    let blob = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let attr = u32::from_str_radix(&std::env::args().nth(2).unwrap(), 16).unwrap();
    let res = ApkResources::open(blob).unwrap();
    for (sid, items) in res.style_items_dbg_all() {
        for (a, ev) in &items {
            if *a == attr {
                let nm = res.entry_names_iter().find(|(i,_)| *i == sid).map(|(_,n)| n.to_string()).unwrap_or_default();
                println!("style {sid:#x} {nm} binds dt={:#x} data={:#x}", ev.data_type, ev.data);
            }
        }
    }
}
