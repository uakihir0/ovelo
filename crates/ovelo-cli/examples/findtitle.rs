//! Locate the title string resource of an apk activity or app.

use ovelo_dexrt::res::ApkResources;
fn main() {
    let blob = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let res = ApkResources::open(blob).unwrap();
    for (id, nm) in res.entry_names_iter() {
        if nm.contains("Toolbar.Title") || nm.contains("Widget.AppCompat.Toolbar") {
            println!("{id:#x} {nm}");
        }
    }
}
