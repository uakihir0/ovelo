use ovelo_dexrt::res::ApkResources;
fn main() {
    let path = std::env::args().nth(1).expect("apk");
    let bytes = std::fs::read(&path).unwrap();
    let r = ApkResources::open(bytes).unwrap();
    let id = u32::from_str_radix(
        std::env::args().nth(2).unwrap().trim_start_matches("0x"),
        16,
    )
    .unwrap();
    println!("name: {:?}", r.entry_name(id));
    println!("value: {:?}", r.entry_value(id));
    if let Some(items) = r.array_items(id).into_iter().enumerate().next() {
        println!("array items: {:?}", items);
    }
    // check the document for selector xml
    if let Some(doc) = r.document(id) {
        for el in doc.iter().take(8) {
            println!(
                "el: {:?} attrs={:?}",
                el.name,
                el.attrs
                    .iter()
                    .map(|a| format!("{}={:?}", a.name, a.value))
                    .collect::<Vec<_>>()
            );
        }
    }
}
