use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    let id = res.typed_id_named("roulette_main_vector_animation", "drawable");
    println!("id = {:?}", id.map(|i| format!("{i:#x}")));
    if let Some(els) = id.and_then(|i| res.document(i)) {
        for el in els.iter().take(6) {
            println!("  d{} {} attrs={:?}", el.depth, el.name, el.attrs.iter().map(|a| (a.name.clone(), format!("{:?}", a.value))).collect::<Vec<_>>());
        }
    } else { println!("no doc"); }
}
