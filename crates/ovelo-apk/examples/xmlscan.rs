//! xmlscan — dump the full element/attr tree of one compiled res xml.
use ovelo_apk::manifest::Value;
use ovelo_apk::zip::{parse_central_directory, read_entry, ZipLimits};

fn fmt(v: &Value) -> String {
    match v {
        Value::Str(s) => format!("str:{s}"),
        Value::Int(i) => format!("int:{i:#x}"),
        Value::Bool(b) => format!("bool:{b}"),
        Value::Reference(r) => format!("ref:{r:#x}"),
        Value::Float(f) => format!("float:{f}"),
        Value::Other { data_type, data } => format!("other(t:{data_type:#x}):{data:#x}"),
        _ => "?".into(),
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("apk path");
    let want = std::env::args().nth(2).expect("res file e.g. res/color/mtrl_switch_track_tint.xml");
    let bytes = std::fs::read(&path).expect("read apk");
    let (_cd, entries) = parse_central_directory(&bytes, &ZipLimits::default()).expect("cd");
    for e in &entries {
        if e.name != want {
            continue;
        }
        let data = read_entry(&bytes, e).expect("read entry");
        let els = ovelo_apk::manifest::parse_axml(&data).expect("axml");
        for el in &els {
            let attrs: Vec<String> = el
                .attrs
                .iter()
                .map(|a| format!("{}={}#{:x}", a.name, fmt(&a.value), a.res_id))
                .collect();
            println!("{}<{} {}>", "  ".repeat(el.depth), el.name, attrs.join(" "));
        }
    }
}
