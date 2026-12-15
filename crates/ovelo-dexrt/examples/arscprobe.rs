//! Probe binary for inspecting Android binary resource tables.

use ovelo_dexrt::res::ApkResources;

fn main() {
    let bytes = std::fs::read("/Users/N3275/.ovelo/store/apks/6a89be96b5ec39f5e2b11bd61dc7031f4b88261b324ab13af5743fbc62f0cddb").unwrap();
    let res = ApkResources::open(bytes).unwrap();
    let csh = res.attr_id_named("colorSurfaceContainerHigh").unwrap();
    for id in [0x7f12001du32, 0x7f12000d, 0x7f1203bb] {
        let name = res.entry_name(id).unwrap_or("?").to_string();
        let hit = res.style_item(id, csh).map(|ev| format!("dt={:#x} data={:#x}", ev.data_type, ev.data));
        println!("{id:#x} {name} csh={hit:?}");
    }
}
