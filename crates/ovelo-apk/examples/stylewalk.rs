//! Walk style inheritance chains and print selected attributes.
use ovelo_apk::{arsc::EntryValue, parse_arsc};

type StyleMap = std::collections::HashMap<u32, (String, u32, Vec<(u32, EntryValue)>)>;
fn main() {
    let data = std::fs::read("/tmp/anki.arsc").expect("read");
    let pkgs = parse_arsc(&data).expect("parse");
    let start: u32 = 0x7f130479;
    // collect all style entries across configs (default preferred)
    let mut styles: StyleMap = Default::default();
    for pkg in &pkgs {
        for t in &pkg.types {
            if t.name != "style" { continue; }
            for e in &t.entries {
                if e.config != "default" { continue; }
                styles.insert(e.res_id, (e.key.clone(), e.parent, e.items.clone()));
            }
        }
    }
    let mut cur = start;
    for depth in 0..24 {
        let Some((name, parent, items)) = styles.get(&cur) else {
            println!("{depth}: {cur:#x} MISSING"); break;
        };
        let interesting: Vec<String> = items.iter().filter(|(k, _)| {
            matches!(*k, 0x7f040259 | 0x7f040366 | 0x7f040368 | 0x1010034 | 0x7f0400a3)
        }).map(|(k, v)| format!("{k:#x}=t{:x}d{:x}", v.data_type, v.data)).collect();
        println!("{depth}: {cur:#x} {name} parent={parent:#x} items={} interesting={interesting:?}", items.len());
        if *parent == 0 || *parent == cur {
            // dot inference
            if let Some((base, _)) = name.rsplit_once('.') {
                let hit = styles.iter().find(|(_, (n, _, _))| n == base);
                if let Some((id, _)) = hit { cur = *id; continue; }
            }
            break;
        }
        cur = *parent;
    }
    // also dump Widget.Design.BottomNavigationView chain
    println!("--- Widget.Material3.BottomNavigationView chain:");
    let mut cur = 0x7f1304eau32;
    for depth in 0..24 {
        let Some((name, parent, items)) = styles.get(&cur) else {
            println!("{depth}: {cur:#x} MISSING"); break;
        };
        let interesting: Vec<String> = items.iter().filter(|(k, _)| {
            matches!(*k, 0x7f040259 | 0x7f040366 | 0x7f040368 | 0x1010034 | 0x7f040258)
        }).map(|(k, v)| format!("{k:#x}=t{:x}d{:x}", v.data_type, v.data)).collect();
        println!("{depth}: {cur:#x} {name} parent={parent:#x} items={} interesting={interesting:?}", items.len());
        if *parent == 0 || *parent == cur {
            if let Some((base, _)) = name.rsplit_once('.') {
                let hit = styles.iter().find(|(_, (n, _, _))| n == base);
                if let Some((id, _)) = hit { cur = *id; continue; }
            }
            break;
        }
        cur = *parent;
    }
}
