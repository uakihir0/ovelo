//! Dump overlay-related resource entries of an apk.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).expect("read");
    let id = u32::from_str_radix(&args[2], 16).expect("hex");
    let res = ovelo_dexrt::res::ApkResources::open(bytes).expect("open");
    for (sid, items) in res.style_items_dbg_all() {
        if sid == id {
            for (a, ev) in &items {
                println!("attr={:#010x} type={:#04x} data={:#010x} str={:?}", a, ev.data_type, ev.data, ev.string);
            }
        }
    }
    if let Some(ev) = res.entry_value(id) {
        println!("entry type={:#04x} data={:#010x} str={:?}", ev.data_type, ev.data, ev.string);
    }
}
