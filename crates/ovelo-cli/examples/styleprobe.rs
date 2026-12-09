use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    let style = u32::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap();
    let (parent, items) = res.styles_dbg(style).unwrap_or((0, vec![]));
    println!("style {style:#x} parent={parent:#x} items={}", items.len());
    for (k, v) in &items {
        let name = res.attr_name(*k).unwrap_or("?").to_string();
        println!("  {k:#x} {name} dt={:#x} data={:#x} str={:?}", v.data_type, v.data, v.string);
    }
    if let Some(tint) = res.attr_id_named("backgroundTint") {
        println!("backgroundTint attr = {tint:#x} resolved = {:?}", res.style_item(style, tint).map(|e| (e.data_type, format!("{:#x}", e.data), e.string.clone())));
    }
    if let Some(tint) = res.attr_id_named("materialButtonStyle") {
        println!("materialButtonStyle attr = {tint:#x} theme-value = {:?}", res.style_item(style, tint).map(|e| (e.data_type, format!("{:#x}", e.data), e.string.clone())));
    }
    for (k, v) in res.style_attrs(style) {
        let name = res.attr_name(k).unwrap_or("?").to_string();
        println!("  chased {k:#x} {name} dt={:#x} data={:#x}", v.data_type, v.data);
    }
}
