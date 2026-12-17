//! Static approximation of tier-3 static/direct lane eligibility.
//! Run: cargo test -p ovelo-dex --test census-tier3lane -- --ignored --nocapture
use ovelo_dex::{decode_all, DexFile};

fn filtered_owner(owner: &str) -> bool {
    owner.starts_with("Ljava/")
        || owner.starts_with("Ljavax/")
        || owner.starts_with("Landroid/")
        || owner.starts_with("Landroidx/")
        || owner.starts_with("Lkotlin/")
        || owner.starts_with("Lkotlinx/")
        || owner.starts_with("Lj$/")
        || owner.starts_with("Lorg/bouncycastle/")
        || owner.starts_with("Lorg/koin/")
        || owner.starts_with("Lio/ktor/")
        || owner.starts_with("Lorg/json/")
        || owner.starts_with("Lorg/apache/")
        || owner.starts_with("Lorg/w3c/")
        || owner.starts_with("Lorg/xml/")
        || owner.starts_with("Lorg/xmlpull/")
        || owner.starts_with("Lorg/chromium/")
        || owner.starts_with("Lorg/conscrypt/")
        || owner.starts_with("Ldalvik/")
        || owner.starts_with("Lsun/")
        || owner.starts_with("Lokhttp3/")
        || owner.starts_with("Lokio/")
        || owner.starts_with("Lgofeedandroid/")
        || owner.starts_with("Ljunit/")
        || owner.starts_with("Lcoil3/")
        || owner.starts_with("Lcom/android/")
        || owner.starts_with("Lcom/sun/")
        || owner.starts_with("Lcom/google/android/")
        || owner.starts_with("Lorg/fdroid/")
        || owner.starts_with("Lorg/ietf/")
        || owner.starts_with("Lorg/jsoup/")
}

#[test]
#[ignore]
fn census_tier3lane() {
    let dir = std::env::var("CENSUS_DEX_DIR").unwrap_or_else(|_| "/tmp/feeder-dex".into());
    let mut sites = 0usize;
    let mut owner_filtered = 0usize;
    let mut unresolved_external = 0usize;
    let mut constructor = 0usize;
    let mut synchronized = 0usize;
    let mut no_code = 0usize;
    let mut upper_bound = 0usize;
    let mut owner_examples = std::collections::HashMap::<String, usize>::new();
    fn proto_sig(dex: &DexFile, pidx: u16) -> String {
        let Ok(p) = dex.proto(pidx as u32) else { return "?".into() };
        let ret = dex.type_descriptor(p.return_type_idx).unwrap_or_else(|_| "?".into());
        let params = dex
            .proto_params(p)
            .unwrap_or_default()
            .into_iter()
            .map(|t| dex.type_descriptor(t as u32).unwrap_or_else(|_| "?".into()))
            .collect::<Vec<_>>()
            .join("");
        format!("({params}){ret}")
    }
    let mut dexes = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().is_none_or(|e| e != "dex") { continue }
        dexes.push(DexFile::open(std::fs::read(&p).unwrap()).unwrap());
    }
    // Method indices are dex-local, so resolve approximately by the dex-visible
    // identity (owner, name, prototype). This captures multidex definitions but
    // does not model superclass inheritance; unresolved therefore remains a
    // conservative lower/upper-bound mixture and is reported separately.
    let mut defined = std::collections::HashMap::new();
    for dex in &dexes {
        for (_, em) in dex.methods().unwrap() {
            if let Ok(mid) = dex.method(em.method_idx) {
                let owner = dex.type_descriptor(mid.class_idx as u32).unwrap_or_default();
                let name = dex.string(mid.name_idx).unwrap_or_default();
                let key = (owner, name, proto_sig(dex, mid.proto_idx));
                defined.insert(key, em);
            }
        }
    }
    for dex in &dexes {
        for (_, em) in dex.methods().unwrap() {
            if em.code_off == 0 { continue }
            let Some(Some(code)) = dex.code_item(em.code_off).ok() else { continue };
            let Ok(table) = decode_all(&code.insns) else { continue };
            for ins in table.iter().filter(|i| matches!(i.opcode, 0x70 | 0x71 | 0x76 | 0x77)) {
                sites += 1;
                let Some(midx) = ins.idx else { unresolved_external += 1; continue };
                let Ok(mid) = dex.method(midx) else { unresolved_external += 1; continue };
                let owner = dex.type_descriptor(mid.class_idx as u32).unwrap_or_default();
                let name = dex.string(mid.name_idx).unwrap_or_default();
                if filtered_owner(&owner) {
                    owner_filtered += 1;
                    *owner_examples.entry(owner).or_default() += 1;
                    continue;
                }
                if name.starts_with('<') {
                    constructor += 1;
                    continue;
                }
                let key = (owner, name, proto_sig(dex, mid.proto_idx));
                let Some(target) = defined.get(&key) else {
                    unresolved_external += 1;
                    continue;
                };
                if target.access_flags & 0x20 != 0 {
                    synchronized += 1;
                    continue;
                }
                if target.code_off == 0 {
                    no_code += 1;
                    continue;
                }
                upper_bound += 1;
            }
        }
    }
    println!("static/direct sites {sites}");
    println!("upper-bound lane eligible (before host/fp/init/hotness gates) {upper_bound} ({:.1}%)", upper_bound as f64 / sites as f64 * 100.0);
    println!("owner-filtered {owner_filtered}; unresolved/external {unresolved_external}; constructor {constructor}; synchronized {synchronized}; no-code {no_code}");
    let mut examples = owner_examples.iter().collect::<Vec<_>>();
    examples.sort_by_key(|x| std::cmp::Reverse(x.1));
    println!("top filtered owners:");
    for (owner, n) in examples.into_iter().take(15) { println!("{n:>7} {owner}"); }
}
