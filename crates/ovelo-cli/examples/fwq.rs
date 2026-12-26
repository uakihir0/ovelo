#![allow(missing_docs)]
// dump system color values from a framework resources.arsc
fn main() {
    let data = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let Some(res) = ovelo_dexrt::res::ApkResources::open(data) else { println!("open fail"); return };
    for id in 0x0106_0000u32..0x0106_0200 {
        if let Some(name) = res.entry_name(id) {
            if let Some(ev) = res.entry_value(id) {
                if ev.data_type == 0x1c || ev.data_type == 0x1d || (ev.data_type >= 0x1c && ev.data_type <= 0x1f) || ev.data_type == 0x02 {
                    println!("{id:#010x} {name} dt={:#x} data={:#010x}", ev.data_type, ev.data);
                } else {
                    println!("{id:#010x} {name} dt={:#x} data={:#010x}", ev.data_type, ev.data);
                }
            }
        }
    }
}
