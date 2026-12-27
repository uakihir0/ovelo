//! Walk the parent chain of a style inside an apk, printing each ancestor.

fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let Some(res) = ovelo_dexrt::res::ApkResources::open(bytes) else { return };
    let mut cur = u32::from_str_radix(std::env::args().nth(2).unwrap().trim_start_matches("0x"), 16).unwrap();
    for _ in 0..14 {
        let name = res.entry_name(cur).unwrap_or("?");
        println!("style {cur:#x} {name}");
        match res.style_parent(cur) {
            Some(p) if p != 0 => cur = p,
            _ => break,
        }
    }
}
