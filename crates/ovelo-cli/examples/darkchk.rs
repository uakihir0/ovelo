#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    let theme = u32::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap();
    println!("dark: {}", ovelo_dexrt::res::theme_chain_is_dark(&res, theme));
    // walk names manually for verification
    let mut cur = theme;
    for _ in 0..24 {
        let nm = res.entry_name(cur).unwrap_or("?");
        println!("{cur:#x} {nm}");
        let Some((par, _)) = res.styles_dbg(cur) else { break };
        if par == 0 || par == cur { break }
        cur = par;
    }
}
