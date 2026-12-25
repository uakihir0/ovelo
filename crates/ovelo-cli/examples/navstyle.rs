use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob.clone()).unwrap();
    // name of attr 0x7f040136 and 0x7f040134
    for a in [0x7f040136u32, 0x7f040134] {
        println!("attr {a:#x} name={:?}", res.attr_name(a));
    }
    // chase the color reference chain from 0x7f060297
    let mut cur = 0x7f060297u32;
    for _ in 0..8 {
        match res.entry_value(cur) {
            Some(ev) => {
                println!("color {cur:#x} dt={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
                if ev.data_type == 0x01 { cur = ev.data; } else { break }
            }
            None => { println!("color {cur:#x} NO ENTRY (framework?)"); break }
        }
    }
    // what does the app theme bind colorSurface(0x7f040134) and 0x7f040136 to?
    // find the app theme: read manifest theme via ovelo_apk inspect
    let ai = ovelo_apk::inspect_apk(&blob).unwrap();
    let theme = ai.manifest.theme.unwrap_or(0);
    println!("app theme = {theme:#x} name={:?}", res.entry_name(theme));
    let mut cur = theme;
    for _ in 0..10 {
        let Some((par, items)) = res.styles_dbg(cur) else { println!("chain end {cur:#x}"); break };
        let nm = res.entry_name(cur).unwrap_or("?").to_string();
        println!("theme chain {cur:#x} {nm} parent={par:#x}");
        for (k, v) in &items {
            if *k == 0x7f040134 || *k == 0x7f040136 {
                println!("    binds {k:#x} dt={:#x} data={:#x} str={:?}", v.data_type, v.data, v.string);
            }
        }
        if par == 0 || par == cur { break }
        cur = par;
    }
}
