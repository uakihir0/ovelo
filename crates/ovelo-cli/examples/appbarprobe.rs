#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let path = std::env::args().nth(1).expect("apk");
    let bytes = std::fs::read(&path).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    let abl = r.attr_id_named("appBarLayoutStyle").expect("abl attr");
    let cp = r.attr_id_named("colorPrimary").expect("cp attr");
    println!("appBarLayoutStyle={abl:#x} colorPrimary={cp:#x}");
    // which styles define appBarLayoutStyle (themes)
    let users = r.styles_with_attr(abl);
    for (sid, name) in users.iter().take(12) {
        let ev = r.style_item(*sid, abl).unwrap();
        println!("theme {sid:#x} {name}: appBarLayoutStyle dt={:#x} data={:#x}", ev.data_type, ev.data);
        if ev.data_type == 0x01 {
            let target = ev.data;
            let tname = r.resource_name(target).unwrap_or("-".into());
            println!("   -> style {target:#x} {tname}");
            // android:background in that style?
            for (k, v) in r.style_attrs(target) {
                let an = r.attr_name(k).map(|s| s.to_string()).unwrap_or_else(|| format!("{k:#x}"));
                println!("      {an} dt={:#x} data={:#x} str={:?}", v.data_type, v.data, v.string);
            }
        }
    }
    // colorPrimary value in those themes
    for (sid, name) in users.iter().take(12) {
        if let Some(ev) = r.style_item(*sid, cp) {
            println!("theme {sid:#x} {name}: colorPrimary dt={:#x} data={:#x}", ev.data_type, ev.data);
        }
    }
}
