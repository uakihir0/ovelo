//! Print style parent chain with names.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).expect("read");
    let start = u32::from_str_radix(&args[2], 16).expect("hex");
    let res = ovelo_dexrt::res::ApkResources::open(bytes).expect("open");
    let names: std::collections::HashMap<u32, String> = res.entry_names_dbg().into_iter().collect();
    let mut cur = Some(start);
    for _ in 0..12 {
        let Some(st) = cur else { break };
        let nm = names.get(&st).cloned().unwrap_or_default();
        let par = res.style_parent(st);
        println!("{st:#x} {nm} parent={:x?}", par.map(|p| (p, names.get(&p).cloned().unwrap_or_default())));
        cur = par;
    }
}
