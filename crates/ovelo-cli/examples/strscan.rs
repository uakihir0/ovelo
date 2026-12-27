#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let blob = std::fs::read(&apk).unwrap();
    let res = ApkResources::open(blob).unwrap();
    let mut total = 0; let mut corrupt = 0; let mut good_examples = vec![]; let mut bad_examples = vec![];
    for id in 0x7f100000u32..0x7f140000 {
        if let Some(name) = res.resource_name(id) {
            if !name.contains(":string/") { continue; }
            if let Some(v) = res.string_of(id) {
                total += 1;
                let bad = v.contains('\u{fffd}') || v.chars().any(|c| (c as u32) < 0x20 && c != '\n' && c != '\t');
                if bad { corrupt += 1; if bad_examples.len() < 3 { bad_examples.push((name.clone(), v.clone())); } }
                else if good_examples.len() < 5 { good_examples.push((name.clone(), v.clone())); }
            }
        }
    }
    println!("total={total} corrupt={corrupt}");
    for (n, v) in good_examples { println!("GOOD {n} = {:?}", v.chars().take(30).collect::<String>()); }
    for (n, v) in bad_examples { println!("BAD {n} = {:?}", v.chars().take(30).collect::<String>()); }
}
