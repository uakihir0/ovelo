#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let bytes = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    let ff = r.attr_id_named("fontFamily").unwrap_or(0);
    let aff = r.attr_id_named("android:fontFamily").unwrap_or(0);
    println!("fontFamily attr={ff:#x}");
    for id in [ff, aff, 0x0101003c] {
        if id == 0 { continue }
        for (sid, name) in r.styles_with_attr(id).iter().take(10) {
            let ev = r.style_item(*sid, id).unwrap();
            println!("style {sid:#x} {name}: fontFamily dt={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
        }
    }
    // what type is 0x7f08?
    println!("type of 0x7f080000: {:?}", r.type_name(0x7f080000));
}
