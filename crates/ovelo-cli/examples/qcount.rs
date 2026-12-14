//! Count style-table item counts and print large or empty styles.
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    // scan all style ids, print name+itemcount for the big ones
    let mut rows = vec![];
    for e in 0u32..0x200 {
        let id = 0x7f100000u32 | e;
        if let Some(n) = res.resource_name(id) {
            let (_, items) = res.styles_dbg(id).unwrap_or((0, vec![]));
            rows.push((items.len(), n.to_string(), id));
        }
    }
    rows.sort();
    rows.reverse();
    for (c, n, id) in rows.iter().take(8) { println!("{c:4} {id:#x} {n}"); }
    println!("-- empties:");
    let empt: Vec<_> = rows.iter().filter(|(c,_,_)| *c==0).collect();
    println!("zero-item styles: {}", empt.len());
    for (c,n,id) in rows.iter().filter(|(c,_,_)| *c>0).take(0) { let _=(c,n,id); }
    let total = rows.len();
    println!("total styles: {total}");
    // specifically the appcompat base theme
    for (c,n,id) in &rows {
        if n.contains("Theme.AppCompat") && !n.contains("Dialog") && !n.contains("Overlay") {
            println!("appcompat-chain {c:4} {id:#x} {n}");
        }
    }
}
