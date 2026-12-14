//! Quick style-chain dump for the Fossify Contacts FAB.

type StyleMap = std::collections::HashMap<u32, (String, u32, Vec<(u32, ovelo_apk::arsc::EntryValue)>)>;
fn main() {
    let data = std::fs::read("/tmp/contacts-arsc/resources.arsc").expect("read");
    let pkgs = ovelo_apk::parse_arsc(&data).expect("parse");
    let start: u32 = 0x7f1204e1;
    let mut styles: StyleMap = Default::default();
    let mut names: std::collections::HashMap<u32, String> = Default::default();
    for pkg in &pkgs {
        for t in &pkg.types {
            for e in &t.entries {
                names.insert(e.res_id, e.key.clone());
                if t.name != "style" || e.config != "default" { continue; }
                styles.insert(e.res_id, (e.key.clone(), e.parent, e.items.clone()));
            }
        }
    }
    let shape = 0x7f04042fu32; let corner = 0x7f040172u32;
    println!("attr-name-check: shape={:?} corner={:?}", names.get(&shape), names.get(&corner));
    let mut cur = start;
    for depth in 0..20 {
        let Some((name, parent, items)) = styles.get(&cur) else {
            println!("{depth}: {cur:#x} MISSING"); break;
        };
        let hits: Vec<String> = items.iter().filter(|(k,_)| {
            let kn = names.get(k).cloned().unwrap_or_default();
            kn.contains("shapeAppearance") || kn.contains("cornerSize")
        }).map(|(k,v)| format!("{}=t{:x}d{:x}", names.get(k).cloned().unwrap_or(format!("{k:#x}")), v.data_type, v.data)).collect();
        println!("{depth}: {cur:#x} {name} parent={parent:#x} hits={hits:?}");
        if *parent == 0 || *parent == cur {
            if let Some((base, _)) = name.rsplit_once('.') {
                if let Some((id, _)) = styles.iter().find(|(_, (n, _, _))| n == base) { cur = *id; continue; }
            }
            break;
        }
        cur = *parent;
    }
}
