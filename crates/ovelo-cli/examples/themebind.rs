//! Dump how each style binds a given attr id.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).expect("read");
    let attr = u32::from_str_radix(&args[2], 16).expect("hex");
    let res = ovelo_dexrt::res::ApkResources::open(bytes).expect("open");
    let mut n = 0;
    for (sid, items) in res.style_items_dbg_all() {
        for (a, ev) in &items {
            if *a == attr {
                let nm = res.entry_names_dbg().into_iter().find(|(id,_)| *id==sid).map(|(_,n)| n).unwrap_or_default();
                println!("style {sid:#x} {nm} dt={:#x} data={:#x}", ev.data_type, ev.data);
                n += 1;
                if n > 14 { return; }
            }
        }
    }
}
