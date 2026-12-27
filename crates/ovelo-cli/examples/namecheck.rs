//! Verify resource name resolution consistency inside an apk.

fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let Some(res) = ovelo_dexrt::res::ApkResources::open(bytes) else { println!("open fail"); return };
    for id in [0x7f13000du32, 0x7f130011, 0x7f130012, 0x7f130013] {
        println!("{id:#x} = {}", res.entry_name(id).unwrap_or("?"));
    }
}
