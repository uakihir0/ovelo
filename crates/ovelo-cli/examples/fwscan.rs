//! Scan the real framework resources.arsc (extracted from a Robolectric
//! android-all jar) for style chains — ground truth for framework modeling.
use ovelo_apk::arsc::parse_arsc;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let pkgs = parse_arsc(&blob).unwrap();
    // find all style entries
    type StyleMap = std::collections::HashMap<u32, (String, u32, Vec<(u32, ovelo_apk::arsc::EntryValue)>)>;
    let mut styles: StyleMap = Default::default();
    let mut names: std::collections::HashMap<u32, String> = Default::default();
    let mut attrnames: std::collections::HashMap<u32, String> = Default::default();
    for p in &pkgs {
        for t in &p.types {
            for e in &t.entries {
                names.insert(e.res_id, format!("{}:{}", t.name, e.key));
                if t.name == "style" {
                    if let Some(_v) = &e.value { }
                    styles.insert(e.res_id, (e.key.clone(), e.parent, e.items.clone()));
                }
                if t.name == "attr" {
                    attrnames.insert(e.res_id, e.key.clone());
                }
            }
        }
    }
    if args.len() > 2 {
        let mut cur = u32::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap();
        for _ in 0..12 {
            let Some((nm, par, items)) = styles.get(&cur) else { println!("{cur:#x} <not a style or missing>"); break };
            println!("{cur:#x} {nm} parent={par:#x}");
            let (nm, par, items) = (nm.clone(), *par, items.clone());
            let _ = (&nm, &items);
            for (k, v) in items.iter() {
                let an = attrnames.get(k).map(|s| s.as_str()).unwrap_or("?");
                if an.contains("extAppearance") || an.contains("AllCaps") || an.contains("textColor") || an.contains("textSize") {
                    println!("    {an} dt={:#x} data={:#x}", v.data_type, v.data);
                }
            }
            if par == 0 || par == cur { break }
            cur = par;
        }
    } else {
        // search mode: print all style names containing a substring + their caps items
        let needle = std::env::args().nth(1).unwrap();
        for (id, (nm, _par, items)) in &styles {
            if nm.contains(&needle) {
                let caps: Vec<String> = items.iter().filter(|(k, _)| attrnames.get(k).map(|a| a == "textAllCaps").unwrap_or(false)).map(|(_, v)| format!("{:#x}", v.data)).collect();
                println!("{id:#x} {nm} caps={caps:?}");
            }
        }
    }
}
