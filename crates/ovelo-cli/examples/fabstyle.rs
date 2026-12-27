//! Inspect style resolution for floating-action-button widgets in an apk.

use ovelo_dexrt::res::ApkResources;
fn main() {
    let blob = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let res = ApkResources::open(blob).unwrap();
    // find base fab widget styles
    for (id, nm) in res.entry_names_iter() {
        if nm.starts_with("Widget.Material3.FloatingActionButton") || nm.starts_with("Base.Widget.Material3.FloatingActionButton") {
            println!("{id:#x} {nm}");
            if let Some((_p, items)) = res.styles_dbg(id) {
                for (a, ev) in &items {
                    let an = res.attr_name(*a).unwrap_or("?");
                    if an.contains("backgroundTint") || an.contains("containerColor") || an.contains("Color") {
                        println!("   {an} dt={:#x} data={:#x}", ev.data_type, ev.data);
                    }
                }
            }
        }
    }
}
