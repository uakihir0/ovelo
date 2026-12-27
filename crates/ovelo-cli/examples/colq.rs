//! Query the resolved color value of an arsc entry inside an apk.

fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let Some(res) = ovelo_dexrt::res::ApkResources::open(bytes) else { return };
    for id in 0x7f06_0000u32..0x7f06_0300 {
        let name = res.entry_name(id).unwrap_or("");
        if name.contains("surface_container") || name.contains("sys_color_light_surface") || name.contains("sys_color_dark_surface") {
            if let Some(ev) = res.entry_value(id) {
                println!("{id:#x} {name} dt={:#x} data={:#x} ref={}", ev.data_type, ev.data, res.entry_name(ev.data).unwrap_or(""));
            }
        }
    }
}
