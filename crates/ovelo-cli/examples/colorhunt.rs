//! Scan an apk's arsc for color entries matching a target RGB hex.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).expect("read");
    let target = u32::from_str_radix(&args[2], 16).expect("hex") & 0xffffff;
    let res = ovelo_dexrt::res::ApkResources::open(bytes).expect("open");
    for (id, name) in res.entry_names_iter() {
        if res.type_name(id) != Some("color") {
            continue;
        }
        if let Some(ev) = res.entry_value(id) {
            if ev.data & 0xffffff == target {
                println!("HIT id={id:#010x} color/{name} data={:#010x} str={:?}", ev.data, ev.string);
            }
        }
    }
    println!("scan done");
}
