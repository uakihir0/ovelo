#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let path = std::env::args().nth(1).expect("apk");
    let bytes = std::fs::read(&path).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    let cb = r.attr_id_named("cardBackgroundColor");
    println!("cardBackgroundColor attr={cb:?}");
    if let Some(cb) = cb {
        let users = r.styles_with_attr(cb);
        for (sid, name) in users.iter().take(8) {
            let ev = r.style_item(*sid, cb).unwrap();
            println!("style {sid:#x} {name}: dt={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
            if ev.data_type == 0x01 {
                if let Some(inner) = r.entry_value(ev.data) {
                    println!("   -> {:#x} dt={:#x} data={:#x}", ev.data, inner.data_type, inner.data);
                }
            }
        }
        // does the manifest theme define it?
        let info = ovelo_apk::inspect_apk(&std::fs::read(&path).unwrap()).unwrap();
        if let Some(t) = info.manifest.theme {
            println!("app theme={t:#x} cardbg={:?}", r.style_item(t, cb).map(|e| (e.data_type, e.data)));
        }
    }
    // framework colorBackgroundFloating / colorBackground equivalents
    for (name, id) in [("colorBackgroundFloating", 0x010105c6u32), ("colorBackground", 0x01010054u32)] {
        println!("framework {name} {id:#x}: themed={:?}", r.style_item(0, id).map(|e| (e.data_type, e.data)));
    }
}
