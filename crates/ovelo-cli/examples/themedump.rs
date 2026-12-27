//! Dump the resolved theme attribute values of an apk.

use ovelo_dexrt::res::ApkResources;
fn main() {
    let blob = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let pat = std::env::args().nth(2).unwrap();
    let res = ApkResources::open(blob).unwrap();
    for (id, nm) in res.entry_names_iter() {
        if nm == pat {
            println!("theme {id:#x} {nm}");
            let mut cur = Some(id);
            for _ in 0..8 {
                let Some(st) = cur else { break };
                if let Some((p, items)) = res.styles_dbg(st) {
                    println!(" chain {st:#x} parent={p:#x}");
                    for (a, ev) in &items {
                        let an = res.attr_name(*a).unwrap_or("?");
                        if an.contains("olor") {
                            println!("   {an} dt={:#x} data={:#x}", ev.data_type, ev.data);
                        }
                    }
                    cur = if p != 0 { Some(p) } else { None };
                } else { break }
            }
        }
    }
}
