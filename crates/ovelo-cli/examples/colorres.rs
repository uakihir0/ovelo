//! Resolve color entries to hex.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).expect("read");
    let res = ovelo_dexrt::res::ApkResources::open(bytes).expect("open");
    for a in &args[2..] {
        let id = u32::from_str_radix(a, 16).expect("hex");
        match res.entry_value(id) {
            Some(ev) => println!("{id:#x}: dt={:#x} data={:#x} type={:?}", ev.data_type, ev.data, res.type_name(id)),
            None => println!("{id:#x}: missing"),
        }
        // also print resource name
        for (nid, nm) in res.entry_names_dbg() {
            if nid == id { println!("  name={nm}"); }
        }
    }
}
