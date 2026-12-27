//! Dump framework resource entries used for theme/widget seeding.

use ovelo_dexrt::res::ApkResources;
fn main() {
    // The framework arsc is a bare table, not an apk zip — ApkResources
    // may expect a zip; try wrapping.
    let blob = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    match ApkResources::open(blob) {
        Some(res) => {
            let pat = std::env::args().nth(2).unwrap_or_default();
            let mut n = 0;
            for (id, nm) in res.entry_names_iter() {
                if nm.contains(&pat) {
                    println!("{id:#x} {nm}");
                    n += 1;
                    if n > 40 { break }
                }
            }
        }
        None => println!("OPEN-FAIL"),
    }
}
