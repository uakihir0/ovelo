//! Look up a resource entry by name inside an apk.

use ovelo_dexrt::res::ApkResources;
fn main() {
    let blob = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let res = ApkResources::open(blob).unwrap();
    let pat = std::env::args().nth(2).unwrap();
    for (id, nm) in res.entry_names_iter() {
        if nm.contains(&pat) {
            println!("{id:#x} {nm}");
        }
    }
}
