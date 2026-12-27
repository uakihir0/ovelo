//! Scan an apk's arsc for entries whose value references a target res id.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).expect("read");
    let target = u32::from_str_radix(&args[2], 16).expect("hex");
    let res = ovelo_dexrt::res::ApkResources::open(bytes).expect("open");
    for (id, name) in res.entry_names_iter() {
        if let Some(ev) = res.entry_value(id) {
            if ev.data == target && id != target {
                println!(
                    "REF id={id:#010x} {}/{name} type={:#04x} data={:#010x} str={:?}",
                    res.type_name(id).unwrap_or("?"),
                    ev.data_type,
                    ev.data,
                    ev.string
                );
            }
        }
    }
    // also scan style items
    for (sid, items) in res.style_items_dbg_all() {
        for (a, ev) in &items {
            if ev.data == target {
                let sname = res.entry_name(sid).unwrap_or("?");
                println!("STYLE {:?}/{} attr={a:#010x} -> {target:#010x}", res.type_name(sid), sname);
            }
        }
    }
    println!("done");
}
