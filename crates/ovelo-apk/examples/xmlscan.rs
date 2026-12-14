//! Dump a compiled XML resource from an APK as indented elements.
use ovelo_apk::zip::{parse_central_directory, read_entry, ZipLimits};
fn main() {
    let path = std::env::args().nth(1).expect("apk path");
    let target = std::env::args().nth(2).expect("entry name");
    let bytes = std::fs::read(&path).expect("read apk");
    let (_cd, entries) = parse_central_directory(&bytes, &ZipLimits::default()).expect("cd");
    for e in &entries {
        if e.name != target { continue; }
        let data = read_entry(&bytes, e).expect("entry");
        let els = ovelo_apk::manifest::parse_axml(&data).expect("axml");
        for el in &els {
            let mut s = format!("{}{}", "  ".repeat(el.depth), el.name);
            for a in &el.attrs {
                s.push_str(&format!(" {}={:?}", a.name, a.value));
            }
            println!("{}", s);
        }
    }
}
