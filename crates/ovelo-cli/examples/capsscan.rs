//! Probe the textAppearance hop for button styles.
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    const CAPS: u32 = 0x0101_038c;
    const TEXT_APPEARANCE: u32 = 0x0101_0034;
    for probe in [
        "Widget.Material3.Button",
        "Widget.MaterialComponents.Button",
        "Widget.AppCompat.Button",
    ] {
        let Some(sid) = res.style_id_by_name(probe) else {
            println!("{probe} absent"); continue;
        };
        // direct caps
        let direct = res.style_item(sid, CAPS).map(|e| format!("{:#x}", e.data));
        // textAppearance chain
        let ta = res.style_item(sid, TEXT_APPEARANCE).map(|e| (e.data_type, format!("{:#x}", e.data)));
        println!("{probe} {sid:#x} caps_direct={direct:?} textAppearance={ta:?}");
        if let Some(ev) = res.style_item(sid, TEXT_APPEARANCE) {
            if ev.data_type == 0x01 && ev.data != 0 {
                let an = res.entry_name(ev.data).unwrap_or("?").to_string();
                let caps = res.style_item(ev.data, CAPS).map(|e| format!("{:#x}", e.data));
                println!("   appearance {:#x}({an}) caps={caps:?}", ev.data);
            }
        }
    }
    // also: what does a typical app theme bind for materialButtonStyle?
    if let Some(mattr) = res.attr_id_named("materialButtonStyle") {
        let hits = res.styles_with_attr(mattr);
        println!("styles binding materialButtonStyle: {}", hits.len());
        for (id, name) in hits.iter().take(5) {
            if name.contains("Theme") {
                let v = res.style_item(*id, mattr).map(|e| format!("dt={:#x} data={:#x}", e.data_type, e.data));
                println!("  {id:#x} {name} = {v:?}");
            }
        }
    }
}
