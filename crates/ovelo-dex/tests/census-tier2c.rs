//! Accurate post-tier-2b census: methods compilable today, and precise
//! remaining blocker families. Run:
//! cargo test -p ovelo-dex --test census-tier2c -- --ignored --nocapture
use ovelo_dex::{decode_all, DexFile};

fn supported(op: u8) -> bool {
    matches!(op,
        0x00..=0x0d | 0x0e..=0x11 | 0x12..=0x19 |
        0x1a..=0x27 | 0x28..=0x2c | 0x31 |
        0x2d..=0x3d | 0x44..=0x51 | 0x52..=0x6d |
        0x6e..=0x72 | 0x74..=0x78 |
        0x7b..=0x8f |
        0x90..=0xaf | 0xb0..=0xcf | 0xd0..=0xe2)
}
fn family(op: u8) -> &'static str {
    match op {
        0xfa | 0xfb => "invoke-polymorphic",
        0xfc | 0xfd => "invoke-custom",
        0xfe | 0xff => "method-handle-const",
        _ if supported(op) => "supported",
        _ => "other",
    }
}
#[test]
#[ignore]
fn census_tier2c() {
    let dir = std::env::var("CENSUS_DEX_DIR").unwrap_or_else(|_| "/tmp/feeder-dex".into());
    let mut total=0usize; let mut compilable=0usize; let mut tryblocked=0usize;
    let mut divintry=0usize;
    let mut firstfam=std::collections::HashMap::<&'static str,usize>::new();
    let mut anyfam=std::collections::HashMap::<&'static str,usize>::new();
    let mut combos=std::collections::HashMap::<String,usize>::new();
    let mut fna=std::collections::HashMap::<String,usize>::new();
    let mut invk=std::collections::HashMap::<&str,usize>::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let p=entry.unwrap().path();
        if p.extension().is_none_or(|e| e!="dex") { continue }
        let dex=DexFile::open(std::fs::read(&p).unwrap()).unwrap();
        for (_cidx,em) in dex.methods().unwrap() {
            if em.code_off==0 { continue }
            total+=1;
            let Some(Some(code))=dex.code_item(em.code_off).ok() else { continue };
            let Ok(table)=decode_all(&code.insns) else { continue };
            let division_in_try = !code.tries.is_empty() && table.iter().any(|i| {
                matches!(i.opcode, 0x93|0x94|0x9e|0x9f|0xb3|0xb4|0xbe|0xbf|0xd3|0xd4|0xdb|0xdc)
                    && code.tries.iter().any(|t| i.offset >= t.start_addr && i.offset < t.start_addr + t.insn_count as u32)
            });
            if division_in_try {
                divintry += 1;
            }
            let mut fams=std::collections::BTreeSet::new();
            let mut first=None;
            for ins in table.iter().filter(|i| !i.is_payload()) {
                let f=family(ins.opcode);
                if f!="supported" {
                    fams.insert(f);
                    if first.is_none() { first=Some(f); }
                }
            }
            for ins in table.iter().filter(|i| matches!(i.opcode, 0x24|0x25)) {
                if let Some(idx)=ins.idx {
                    let desc=dex.type_descriptor(idx).unwrap_or_default();
                    let elem=desc.strip_prefix('[').unwrap_or(&desc).to_string();
                    *fna.entry(elem).or_default()+=1;
                }
            }
            for ins in table.iter().filter(|i| !i.is_payload()) {
                let k = match ins.opcode {
                    0x6e|0x74 => Some("virtual"),
                    0x6f|0x75 => Some("super"),
                    0x70|0x76 => Some("direct"),
                    0x71|0x77 => Some("static"),
                    0x72|0x78 => Some("interface"),
                    _ => None,
                };
                if let Some(k) = k { *invk.entry(k).or_default() += 1; }
            }
            if fams.is_empty() { compilable+=1; }
            if !code.tries.is_empty() { tryblocked+=1; }
            if let Some(f)=first { *firstfam.entry(f).or_default()+=1; }
            for f in &fams { *anyfam.entry(*f).or_default()+=1; }
            if !fams.is_empty() {
                let combo=fams.iter().copied().collect::<Vec<_>>().join("+");
                *combos.entry(combo).or_default()+=1;
            }
        }
    }
    println!("total {total}; compilable today {compilable} ({:.1}%)",compilable as f64/total as f64*100.0);
    println!("division inside try in {divintry} methods");
    println!("methods with tries anywhere {tryblocked} ({:.1}%)",tryblocked as f64/total as f64*100.0);
    let primitive_fna: usize = fna.iter().filter(|(k,_)| matches!(k.as_str(), "Z"|"B"|"S"|"C"|"I"|"F"|"J"|"D")).map(|(_,n)| *n).sum();
    println!("filled-new-array primitive-element sites {primitive_fna}");
    println!("invoke sites by kind: {:?}", invk);
    let mut v = anyfam.iter().collect::<Vec<_>>(); v.sort_by_key(|x|std::cmp::Reverse(x.1));
    println!("== methods containing blocker family ==");
    for (f,n) in v { println!("{f:>22} {n:>6} ({:.1}%)",*n as f64/total as f64*100.0); }
    let mut v = firstfam.iter().collect::<Vec<_>>(); v.sort_by_key(|x|std::cmp::Reverse(x.1));
    println!("== first blocker family in decode order ==");
    for (f,n) in v { println!("{f:>22} {n:>6} ({:.1}%)",*n as f64/total as f64*100.0); }
    let mut v = combos.iter().collect::<Vec<_>>(); v.sort_by_key(|x|std::cmp::Reverse(x.1));
    println!("== top blocker combos ==");
    for (f,n) in v.into_iter().take(20) { println!("{n:>6} {f}"); }
}
