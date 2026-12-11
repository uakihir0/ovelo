//! vecscan — scan an apk's res/*.xml for vector drawables and dump their
//! path-level attrs (fillType/fillColor/viewport). Analysis tooling for the
//! material-drawable tint/winding investigation (cont.1558).
//!
//! usage: cargo run -p ovelo-apk --example vecscan -- <apk-path> [filter]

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
    let filter = std::env::args().nth(2).unwrap_or_default();
    let bytes = std::fs::read(&path).expect("read apk");
    let (_cd, entries) = parse_central_directory(&bytes, &ZipLimits::default()).expect("cd");
    let mut hits = 0;
    for e in &entries {
        if !e.name.starts_with("res/") || !e.name.ends_with(".xml") {
            continue;
        }
        let Ok(data) = read_entry(&bytes, e) else { continue };
        let Ok(els) = ovelo_apk::manifest::parse_axml(&data) else { continue };
        if !els.iter().any(|el| el.name == "vector") {
            continue;
        }
        let mut lines = Vec::new();
        for el in &els {
            let mut attrs = Vec::new();
            for a in &el.attrs {
                let ln = &a.name;
                if matches!(
                    ln.as_str(),
                    "viewportWidth"
                        | "viewportHeight"
                        | "width"
                        | "height"
                        | "fillType"
                        | "fillColor"
                        | "strokeColor"
                        | "strokeWidth"
                        | "fillAlpha"
                        | "tint"
                        | "tintMode"
                ) {
                    attrs.push(format!("{ln}={}", fmt(&a.value)));
                }
            }
            if !attrs.is_empty() {
                lines.push(format!("{}<{} {}>", "  ".repeat(el.depth), el.name, attrs.join(" ")));
            }
        }
        let joined = lines.join("\n");
        if !filter.is_empty() && !joined.contains(&filter) && !e.name.contains(&filter) {
            continue;
        }
        println!("== {}", e.name);
        println!("{joined}");
        hits += 1;
    }
    eprintln!("{hits} vector drawables matched");
}
